use super::*;
use sha2::{Digest, Sha256};
use std::{fs, process::Stdio, sync::LazyLock, time::Duration};
use tokio::process::Command;

#[derive(Deserialize)]
pub(super) struct Source {
    pub mpn: String,
    pub vendor: String,
    pub kind: String,
    pub url: String,
    pub sha256: Option<String>,
    ratings: Option<String>,
    evidence: Option<String>,
}
static SOURCES: LazyLock<Vec<Source>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("sources.json")).expect("component sources")
});

pub(super) fn find(mpn: &str, kind: &str) -> Option<&'static Source> {
    SOURCES
        .iter()
        .find(|s| s.mpn.eq_ignore_ascii_case(mpn) && s.kind == kind)
}

pub(in crate::hardware) fn search(term: &str, rows: &mut Vec<Value>) {
    for s in SOURCES
        .iter()
        .filter(|s| s.kind != "pinout" && s.mpn.to_ascii_lowercase().contains(term))
    {
        rows.push(json!([
            "MPN",
            s.mpn,
            s.vendor,
            s.ratings.as_deref().unwrap_or(""),
            s.url,
            s.evidence.as_deref().unwrap_or("")
        ]));
    }
}

impl Source {
    fn digest(&self) -> Result<&str> {
        self.sha256
            .as_deref()
            .ok_or_else(|| invalid("Reference link only. No pinned file for this part"))
    }
    fn file(&self) -> Result<PathBuf> {
        Ok(library_index::cache()?.join(self.digest()?))
    }
    fn check(&self, bytes: &[u8]) -> Result<()> {
        if format!("{:x}", Sha256::digest(bytes)) != self.digest()?
            || (self.kind == "pdf" && !bytes.starts_with(b"%PDF-"))
        {
            return Err(invalid("Unexpected document. Check the vendor revision"));
        }
        Ok(())
    }
    pub fn cached(&self) -> Option<Vec<u8>> {
        let file = self.file().ok()?;
        let meta = file.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 12 * 1024 * 1024 {
            return None;
        }
        let data = fs::read(file).ok()?;
        self.check(&data).ok()?;
        Some(data)
    }
    pub fn describe(&self) -> Value {
        json!({"vendor":self.vendor,"mpn":self.mpn,"url":self.url,"kind":self.kind,
            "sha256":self.sha256,"cached":self.cached().is_some(),"ratings":self.ratings,"evidence":self.evidence})
    }
}

async fn execute(cmd: &mut Command) -> Result<()> {
    let status = tokio::time::timeout(
        Duration::from_secs(25),
        cmd.kill_on_drop(true)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status(),
    )
    .await
    .map_err(|_| invalid("Document operation timed out"))??;
    if !status.success() {
        return Err(invalid(
            "Document operation failed. Check network or local tools",
        ));
    }
    Ok(())
}

pub(in crate::hardware) async fn run(req: &Request, agent: bool) -> Result<Value> {
    let plan = req
        .plan
        .as_ref()
        .ok_or_else(|| invalid("Supply plan.mpn"))?;
    let source = find(
        plan["mpn"].as_str().unwrap_or(""),
        plan["kind"].as_str().unwrap_or("pdf"),
    )
    .ok_or_else(|| invalid("Unknown component source"))?;
    if matches!(req.action, Action::ComponentFetch) {
        if agent {
            return Err(invalid("Only the user can download documents"));
        }
        let file = source.file()?;
        if source.cached().is_none() {
            let tmp = tempfile::NamedTempFile::new_in(library_index::cache()?)?;
            execute(
                Command::new("curl")
                    .args([
                        "-q",
                        "--fail",
                        "--silent",
                        "--location",
                        "--proto",
                        "=https",
                        "--max-redirs",
                        "4",
                        "--max-time",
                        "20",
                        "--max-filesize",
                        "12582912",
                        "-o",
                    ])
                    .arg(tmp.path())
                    .arg(&source.url),
            )
            .await?;
            let bytes = fs::read(tmp.path())?;
            source.check(&bytes)?;
            tmp.persist(file).map_err(|e| e.error)?;
        }
        return Ok(source.describe());
    }
    if source.kind != "pdf" {
        return Err(invalid("Use component_pins for MCU data"));
    }
    let data = source
        .cached()
        .ok_or_else(|| invalid("Download this PDF from the component panel first"))?;
    let text = extract(data).await?;
    let term = req.query.trim().to_lowercase();
    if term.is_empty() {
        return Err(invalid("Supply a document search term"));
    }
    let mut rows = Vec::new();
    for (i, page) in text.split_terminator('\x0c').enumerate() {
        for line in page.lines() {
            let clean = line
                .replace('\u{200b}', "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            if !clean.is_empty() && clean.to_lowercase().contains(&term) {
                rows.push(json!([
                    format!("p.{}", i + 1),
                    clean.chars().take(300).collect::<String>()
                ]));
                break;
            }
        }
    }
    let total = rows.len();
    let rows = rows
        .into_iter()
        .skip(req.offset)
        .take(20)
        .collect::<Vec<_>>();
    Ok(
        json!({"source":source.describe(),"rows":rows,"matches":total,"offset":req.offset,"scope":"First matching line per PDF page. Verify tables visually."}),
    )
}

pub(super) async fn extract(data: Vec<u8>) -> Result<String> {
    let tmp = tempfile::tempdir()?;
    let input = tmp.path().join("source.pdf");
    let output = tmp.path().join("pages.txt");
    fs::write(&input, data)?;
    execute(
        Command::new("pdftotext")
            .args(["-layout", "-enc", "UTF-8"])
            .arg(input)
            .arg(&output),
    )
    .await?;
    project::read(&output)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_corrupt_or_unpinned_data() {
        for s in SOURCES.iter() {
            assert!(s.url.starts_with("https://"));
            assert!(s.check(b"%PDF-corrupt").is_err());
            if let Some(hash) = &s.sha256 {
                assert_eq!(hash.len(), 64);
                assert!(hash.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        assert!(find("UNKNOWN", "pdf").is_none());
    }
    #[tokio::test]
    async fn agents_cannot_request_downloads() {
        let req = serde_json::from_value(
            json!({"action":"component_fetch","plan":{"mpn":"STM32G431RBT6"}}),
        )
        .unwrap();
        assert!(run(&req, true)
            .await
            .unwrap_err()
            .to_string()
            .contains("Only the user"));
        assert!(
            !tool()["function"]["parameters"]["properties"]["action"]["enum"]
                .to_string()
                .contains("component_fetch")
        );
    }
}
