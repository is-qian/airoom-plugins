use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, fs, process::Stdio, time::Duration};
use tokio::process::Command;

fn input(value: &Value) -> Result<(&str, Vec<u8>)> {
    let ext = value["ext"].as_str().ok_or_else(sexpr::bad)?;
    if !matches!(
        ext,
        "json" | "zip" | "epro" | "epro2" | "eprj" | "eprj2" | "epcb" | "esch"
    ) {
        return Err(invalid("Select an EasyEDA project or export"));
    }
    let encoded = value["data"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 11184812)
        .ok_or_else(|| invalid("Input limit is 8 MiB"))?;
    let bytes = STANDARD
        .decode(encoded)
        .map_err(|_| invalid("Invalid project data"))?;
    if ext == "json" {
        let v: Value = serde_json::from_slice(&bytes)?;
        if v.get("result").is_some()
            || !(v.get("head").is_some() && v.get("canvas").is_some()
                || v.get("docType").is_some()
                || v.get("editorVersion").is_some())
        {
            return Err(invalid("Expected an EasyEDA drawing, not a part record"));
        }
    }
    Ok((ext, bytes))
}

pub(super) async fn run(root: PathBuf, room: Option<&str>, req: Request) -> Result<Value> {
    if !req.path.is_empty() || req.revision.is_some() {
        return Err(invalid("Import creates a separate project"));
    }
    let plan = req.plan.ok_or_else(sexpr::bad)?;
    let name = plan["name"]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() <= 64
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        })
        .ok_or_else(|| invalid("Use a short project name with letters, numbers, _ or -"))?;
    let inputs = plan["files"]
        .as_array()
        .filter(|f| (1..=2).contains(&f.len()))
        .ok_or_else(|| invalid("Choose a project or a schematic and PCB pair"))?;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let bin =
        cli::runtime("bp-17.3/bin/kicad-cli").ok_or_else(|| invalid("Backplane KiCad required"))?;
    let mut command = Command::new(bin);
    command
        .current_dir(dir)
        .env("KICAD_CONFIG_HOME", dir.join("config"))
        .args(["import", "-o", &format!("./{name}")])
        .stdin(Stdio::null())
        .stdout(fs::File::create(dir.join("messages"))?)
        .stderr(fs::File::create(dir.join("diagnostics"))?)
        .kill_on_drop(true);
    let mut digests = vec![];
    let mut total = 0;
    let mut pair = inputs.len() == 2;
    for (i, item) in inputs.iter().enumerate() {
        let (ext, bytes) = input(item)?;
        total += bytes.len();
        if total > 8 * 1024 * 1024 {
            return Err(invalid("Project inputs exceed 8 MiB"));
        }
        let file = format!("input{i}.{ext}");
        fs::write(dir.join(&file), &bytes)?;
        if bytes.starts_with(b"PK") || ext == "zip" {
            if pair {
                return Err(invalid("Import one project archive at a time"));
            }
            let mut check = cli::utility("python3");
            check
                .current_dir(dir)
                .args(["-I", "-S", "-c", include_str!("archive_check.py"), &file])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .kill_on_drop(true);
            if !matches!(tokio::time::timeout(Duration::from_secs(6),check.status()).await,Ok(Ok(s)) if s.success())
            {
                return Err(invalid(
                    "Archive check failed. Check paths, file count, size and Python 3",
                ));
            }
        }
        digests.push(json!({"ext":ext,"sha256":format!("{:x}",Sha256::digest(bytes))}));
        let sch = dir.join("drawing1.json").is_file();
        let pcb = dir.join("drawing3.json").is_file();
        if sch || pcb {
            pair = sch && pcb;
            if sch {
                command.arg("drawing1.json");
            }
            if pcb {
                command.arg("drawing3.json");
            }
        } else {
            command.arg(file);
        }
    }
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unsafe {
        command.pre_exec(|| {
            for (key, max) in [
                (libc::RLIMIT_FSIZE, 8u64 << 20),
                #[cfg(target_os = "linux")]
                (libc::RLIMIT_AS, 4 << 30),
                (libc::RLIMIT_CPU, 60),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: max as _,
                    rlim_max: max as _,
                };
                if libc::setrlimit(key, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    if !matches!(tokio::time::timeout(Duration::from_secs(90),command.status()).await,Ok(Ok(s)) if s.success())
    {
        return Err(invalid(
            "KiCad could not import this design. Check the source format and layers",
        ));
    }
    let mut messages = vec![];
    for log in ["messages", "diagnostics"] {
        let text = project::read(&dir.join(log))?.replace(&format!("{}/", dir.display()), "");
        messages.extend(
            text.lines()
                .take(80)
                .map(|s| s.chars().take(360).collect::<String>()),
        );
    }
    let file = format!("{name}.kicad_pro");
    let design = Design::open(dir, &file)?;
    if !design.issues.is_empty() || (pair && (design.board.is_none() || design.schematic.is_none()))
    {
        return Err(invalid(
            "Incomplete project or sheet hierarchy. No files saved",
        ));
    }
    for entry in fs::read_dir(dir)? {
        let path = PathBuf::from(entry?.file_name());
        if path.extension().is_some_and(|e| {
            matches!(
                e.to_str(),
                Some("kicad_pcb" | "kicad_sch" | "kicad_dru" | "kicad_pro")
            )
        }) && !design.files.contains_key(&path)
        {
            return Err(invalid(
                "Additional boards or unlinked sheets detected. Export one design at a time",
            ));
        }
    }
    let mut result = json!({"messages":messages,"inputs":digests,"pages":design.pages.len(),"board":design.board.is_some(),"files":design.files.keys().collect::<Vec<_>>()});
    for (present, key, action) in [
        (design.schematic.is_some(), "erc", Action::Erc),
        (design.board.is_some(), "drc", Action::Drc),
    ] {
        if present {
            let mut report = cli::run(&design, action, 0).await?;
            let rows = report["rows"].as_array_mut().ok_or_else(sexpr::bad)?;
            let count = rows.len();
            rows.truncate(30);
            report["total"] = json!(count);
            result[key] = report;
        }
    }
    let folder = format!(
        "hw-v-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let project = format!("{folder}/{file}");
    let record = json!({"project":project,"parent":project,"revision":design.fingerprint(Path::new(&folder)),"baseRevision":"","created":chrono::Utc::now().to_rfc3339(),"note":"EasyEDA import","edit":null});
    let mut files = BTreeMap::new();
    for (key, text) in design.files {
        if text.contains(dir.to_string_lossy().as_ref()) {
            return Err(invalid("Imported library contains a temporary path"));
        }
        files.insert(key, text.into_bytes());
    }
    files.extend(design.steps);
    files.insert(
        "airoom-version.json".into(),
        serde_json::to_vec_pretty(&record)?,
    );
    files.insert(
        "airoom-import.json".into(),
        serde_json::to_vec_pretty(&result)?,
    );
    result["project"] = json!(project);
    result["proposal"] = json!(proposal::stage(root, room, None, folder, files)?);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_part_records_and_native_files() {
        let data = STANDARD.encode(br#"{"result":{},"editorVersion":"x"}"#);
        for ext in ["json", "kicad_pcb", "../json"] {
            assert!(input(&json!({"ext":ext,"data":data})).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "Backplane KiCad and Python 3"]
    async fn archived_drawings_require_both_outputs() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let make = r##"
import zipfile
with zipfile.ZipFile('pair.zip','w') as z:
    z.writestr('A.json','{"head":{"docType":"1","editorVersion":"6.5.42","x":"0","y":"0"},"canvas":"CA~1000~800~#FFFFFF~yes~#CCCCCC~10~1000~800~line~10~pixel~5~0~0","shape":["W~100 100 200 100~#008800~1~0~none~gge1~0"]}')
    z.writestr('B.json','{"head":{"docType":"3","editorVersion":"6.5.42","x":"0","y":"0"},"canvas":"CA~1000~1000~#000000~yes~#FFFFFF~10~1000~1000~line~0.5~mil~1~45~visible~0.5~0~0","shape":["TRACK~1~10~~100 100 500 100 500 400 100 400 100 100~gge1~0"],"layers":["1~TopLayer~#FF0000~true~true~true","2~BottomLayer~#0000FF~true~false~true","10~BoardOutLine~#FF00FF~true~false~false"]}')
"##;
        assert!(cli::utility("python3")
            .current_dir(root)
            .args(["-I", "-S", "-c", make])
            .status()
            .await
            .unwrap()
            .success());
        let data = STANDARD.encode(fs::read(root.join("pair.zip")).unwrap());
        let req=serde_json::from_value(json!({"action":"project_import","plan":{"name":"Demo","files":[{"ext":"zip","data":data}]}})).unwrap();
        let result = query(root, req, false).await.unwrap();
        assert_eq!(result["board"], true);
        assert_eq!(result["pages"], 1);
        assert!(result["drc"]["total"].is_number() && result["erc"]["total"].is_number());
        let rel = result["project"].as_str().unwrap();
        assert!(!root.join(rel).exists());
        proposal::finish(root, None, result["proposal"].as_str().unwrap(), true).unwrap();
        let saved = Design::open(root, rel).unwrap();
        assert!(saved.board.is_some() && saved.schematic.is_some());
    }
}
