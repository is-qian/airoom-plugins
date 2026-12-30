use super::*;
use sha2::{Digest, Sha256};
use std::{fs, process::Stdio, time::Duration};

pub(super) fn worker() -> Option<PathBuf> {
    sibling("airoom-gerber")
}
pub(super) fn sibling(name: &str) -> Option<PathBuf> {
    let name = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let mut dir = std::env::current_exe().ok()?.parent()?.to_owned();
    if cfg!(test) && dir.ends_with("deps") {
        dir.pop();
    }
    #[cfg(test)]
    if let Some(tools) = std::env::var_os("AIROOM_TEST_HARDWARE_TOOLS") {
        dir = PathBuf::from(tools);
    }
    let exe = dir.join(name);
    exe.is_file().then_some(exe)
}

pub(super) async fn verify(dir: &Path, layers: usize) -> Result<Value> {
    for entry in fs::read_dir(dir.join("fab"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "gbr" || e == "drl") {
            let text = project::read(&path)?;
            if path.extension().is_some_and(|e| e == "gbr") && !text.trim_end().ends_with("M02*")
                || path.extension().is_some_and(|e| e == "drl") && !text.trim_end().ends_with("M30")
            {
                return Err(invalid("Incomplete Gerber or drill file"));
            }
        }
    }
    let exe = worker().ok_or_else(|| invalid("airoom-gerber unavailable"))?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.arg(layers.to_string())
        .current_dir(dir)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(35), cmd.status())
        .await
        .map_err(|_| invalid("Copper verification timed out"))??;
    if !status.success() {
        return Err(invalid(
            "Copper verification failed or exceeded resource limits",
        ));
    }
    let mut result: Value = serde_json::from_str(&project::read(&dir.join("copper.json"))?)?;
    let mut files = std::collections::BTreeMap::new();
    for entry in fs::read_dir(dir.join("fab"))? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "gbr" || e == "drl") {
            files.insert(
                path.file_name().unwrap().to_string_lossy().into_owned(),
                format!("{:x}", Sha256::digest(project::read(&path)?)),
            );
        }
    }
    result["files"] = json!(files);
    result["engine"] = json!("Backplane 69730fe");
    Ok(result)
}

pub(super) async fn generate(d: &Design, root: &Path, package: bool) -> Result<Value> {
    export(d, root, package, package).await
}

async fn export(d: &Design, root: &Path, package: bool, all_layers: bool) -> Result<Value> {
    if !d.issues.is_empty() || d.schematic.is_none() {
        return Err(invalid("Complete schematic required"));
    }
    let pcb = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    let layers = sexpr::Node::parse(&d.files[pcb])?
        .get("layers")
        .ok_or_else(sexpr::bad)?
        .children
        .iter()
        .map(|n| n.val(1))
        .filter(|n| n.ends_with(".Cu"))
        .map(String::from)
        .collect::<Vec<_>>();
    if !(2..=32).contains(&layers.len())
        || layers
            .iter()
            .any(|s| !s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'))
    {
        return Err(invalid("Unsupported copper stack"));
    }
    if cli::stage(d, &root.join("input"))? != 0 && package {
        return Err(invalid("Unresolved libraries"));
    }
    let mut plots = layers.clone();
    if all_layers {
        plots.extend(
            [
                "F.Mask",
                "B.Mask",
                "F.Silkscreen",
                "B.Silkscreen",
                "F.Paste",
                "B.Paste",
                "Edge.Cuts",
            ]
            .map(String::from),
        );
    }
    for (args, out, source) in [
        (
            vec!["sch", "export", "netlist", "--format", "kicadxml"],
            "nets.xml",
            d.schematic.as_ref().unwrap(),
        ),
        (
            vec![
                "pcb",
                "export",
                "gerbers",
                "--no-protel-ext",
                "--layers",
                &plots.join(","),
            ],
            "fab",
            pcb,
        ),
        (
            vec!["pcb", "export", "drill", "--excellon-separate-th"],
            "fab",
            pcb,
        ),
    ] {
        output(d, root, source, &args, out).await?;
    }
    if all_layers {
        let stem = pcb
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or_else(sexpr::bad)?;
        for layer in plots {
            let name = format!("{stem}-{}.gbr", layer.replace('.', "_"));
            if !root.join("fab").join(name).is_file() {
                return Err(invalid("Missing Gerber layer"));
            }
        }
        for suffix in ["PTH", "NPTH"] {
            if !root
                .join("fab")
                .join(format!("{stem}-{suffix}.drl"))
                .is_file()
            {
                return Err(invalid("Missing drill output"));
            }
        }
    }
    verify(root, layers.len()).await
}

pub(super) async fn output(
    d: &Design,
    root: &Path,
    source: &Path,
    args: &[&str],
    out: &str,
) -> Result<()> {
    let mut command = cli::for_design(d, root)?;
    command
        .current_dir(root)
        .args(args)
        .arg("-o")
        .arg(out)
        .arg(root.join("input").join(source))
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = tokio::time::timeout(Duration::from_secs(30), command.status())
        .await
        .map_err(|_| invalid("Export timeout"))??;
    if !status.success() {
        return Err(invalid("KiCad failed to export requested file"));
    }

    Ok(())
}
pub(super) async fn run(d: &Design, existing: Option<&Path>) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    if let Some(workspace) = existing {
        let original = export(d, tmp.path(), false, true).await?;
        return compare(d, workspace, tmp.path(), &original).await;
    }
    let mut report = generate(d, tmp.path(), false).await?;
    report["batchSource"] = json!("fresh_export");
    Ok(report)
}

pub(super) async fn review(
    d: &Design,
    workspace: &Path,
    has_batch: bool,
) -> Result<(Value, Option<Result<Value>>)> {
    let tmp = tempfile::tempdir()?;
    let original = export(d, tmp.path(), false, has_batch).await?;
    let saved = if has_batch {
        Some(compare(d, workspace, tmp.path(), &original).await)
    } else {
        None
    };
    Ok((original, saved))
}

async fn compare(d: &Design, workspace: &Path, root: &Path, original: &Value) -> Result<Value> {
    let pcb = d.board.as_ref().ok_or_else(sexpr::bad)?;
    let (fingerprint, files) = batch(workspace, pcb)?;
    if files.is_empty() {
        return Err(invalid("No .gbr or .drl files under fab/"));
    }
    let fresh = root.join("fresh");
    fs::rename(root.join("fab"), &fresh)?;
    fs::remove_file(root.join("copper.json"))?;
    fs::create_dir(root.join("fab"))?;
    let mut expected = original["files"]
        .as_object()
        .ok_or_else(sexpr::bad)?
        .keys()
        .filter(|name| name.ends_with(".gbr"))
        .collect::<std::collections::BTreeSet<_>>();
    let layers = expected.len();
    let mut changed = vec![];
    for (name, text) in files {
        if name.ends_with(".gbr") {
            if !expected.remove(&name) {
                changed.push(json!(["unexpected layer", name]));
            } else if normalized(&text) != normalized(&project::read(&fresh.join(&name))?) {
                changed.push(json!(["layer differs", name]));
            }
        }
        fs::write(root.join("fab").join(name), text)?;
    }
    for name in expected {
        changed.push(json!(["missing layer", name]));
    }
    let mut report = verify(
        root,
        original["layers"].as_u64().ok_or_else(sexpr::bad)? as usize,
    )
    .await?;
    if batch(workspace, pcb)?.0 != fingerprint {
        return Err(invalid("Fabrication files changed"));
    }
    report["gerbers"] = json!({"expected":layers,"differences":changed.len()});
    if report["drills"].is_null() {
        changed.push(json!(["drill unverified", "Update airoom-gerber"]));
    }
    if !changed.is_empty() || original["status"] != "matched" {
        if report["status"] == "matched" {
            report["status"] = json!("incomplete")
        }
        if original["status"] != "matched" {
            changed.push(json!(["fresh copper unverified"]));
        }
        report["rows"]
            .as_array_mut()
            .ok_or_else(sexpr::bad)?
            .extend(changed);
    }
    if report["drills"]["status"] == "different" || report["gerbers"]["differences"] != 0 {
        report["status"] = json!("failed");
    }
    report["batchSource"] = json!("fab");
    report["batchRevision"] = json!(fingerprint);
    Ok(report)
}

pub(super) fn batch(root: &Path, pcb: &Path) -> Result<(String, Vec<(String, String)>)> {
    let path = root.join(pcb.with_file_name("fab"));
    let mut files = Vec::new();
    if !path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Ok((String::new(), files));
    }
    if !path.canonicalize()?.starts_with(root) {
        return Err(invalid("External fab directory"));
    }
    let mut size = 0;
    for (i, entry) in fs::read_dir(path)?.enumerate() {
        if i >= 256 {
            return Err(invalid("Too many fabrication files"));
        }
        let item = entry?;
        let name = item
            .file_name()
            .into_string()
            .map_err(|_| invalid("Invalid fabrication filename"))?;
        if !name.ends_with(".gbr") && !name.ends_with(".drl") {
            continue;
        }
        if !item.file_type()?.is_file() || name.contains(['\\', ':']) {
            return Err(invalid("Invalid fabrication input"));
        }
        let text = project::read(&item.path())?;
        size += text.len();
        if size > 32 * 1024 * 1024 {
            return Err(invalid("Fabrication batch exceeds 32 MiB"));
        }
        files.push((name, text));
    }
    if files.is_empty() {
        return Ok((String::new(), files));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut hash = Sha256::new();
    for (name, text) in &files {
        hash.update(name);
        hash.update([0]);
        hash.update(Sha256::digest(text));
    }
    Ok((format!("{:x}", hash.finalize()), files))
}

fn normalized(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|s| !s.starts_with("%TF.CreationDate,") && !s.starts_with("G04 Created by KiCad"))
        .collect()
}
