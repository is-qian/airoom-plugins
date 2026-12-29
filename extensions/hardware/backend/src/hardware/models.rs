use super::*;
use std::{fs, process::Stdio, time::Duration};

fn prepare(text: &str, d: &Design, dir: &Path) -> Result<String> {
    let pcb = sexpr::Node::parse(text)?;
    components::project_lib::check_models(d, &pcb)?;
    let mut result = text.to_owned();
    let base = cli::library()
        .map(|base| base.join("3dmodels"))
        .filter(|p| p.is_dir())
        .ok_or_else(|| invalid("Missing model library"))?;
    for f in pcb.all("footprint") {
        for m in f.all("model") {
            let raw = m.val(1);
            if let Some(file) = raw
                .strip_prefix("${KIPRJMOD}/")
                .filter(|n| n.ends_with(".step") && components::lcsc::asset(n))
            {
                let key = d
                    .board
                    .as_ref()
                    .ok_or_else(sexpr::bad)?
                    .with_file_name(file);
                let data = d
                    .steps
                    .get(&key)
                    .ok_or_else(|| invalid("Missing project STEP file"))?;
                fs::write(dir.join(file), data)?;
                continue;
            }
            let relative=["${KICAD10_3DMODEL_DIR}/","${KICAD9_3DMODEL_DIR}/","${KICAD8_3DMODEL_DIR}/","${KISYS3DMOD}/"]
                .iter().find_map(|p|raw.strip_prefix(p))
                .ok_or_else(||invalid("GLB requires standard KiCad model library references. Use PCBA 3D for envelopes."))?;
            if relative.split('/').count() != 2
                || relative.split('/').any(|p| {
                    p.is_empty()
                        || p.starts_with('.')
                        || !p
                            .chars()
                            .all(|c| c.is_ascii_alphanumeric() || "._- +()".contains(c))
                })
                || !relative.to_ascii_lowercase().ends_with(".step")
            {
                return Err(invalid("Only library STEP models are supported"));
            }
            let path = base.join(relative);
            if path.exists() && !path.canonicalize()?.starts_with(&base) {
                return Err(invalid("External model"));
            }
        }
    }
    for key in ["KICAD8_3DMODEL_DIR", "KICAD9_3DMODEL_DIR", "KISYS3DMOD"] {
        result = result.replace(&format!("${{{key}}}/"), "${KICAD10_3DMODEL_DIR}/");
    }
    Ok(result)
}

pub(super) async fn run(d: &Design, agent: bool) -> Result<Value> {
    let bin = cli::runtime("bp-17.3/bin/kicad-cli")
        .ok_or_else(|| invalid("Backplane runtime missing"))?;
    let file = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(
        root.join("board.kicad_pcb"),
        prepare(&d.files[file], d, root)?,
    )?;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.current_dir(root)
        .env("KICAD_CONFIG_HOME", root.join("config"))
        .env(
            "KICAD10_3DMODEL_DIR",
            cli::library()
                .map(|base| base.join("3dmodels"))
                .filter(|p| p.is_dir())
                .ok_or_else(|| invalid("Missing model library"))?,
        )
        .args([
            "pcb",
            "export",
            "glb",
            "--include-pads",
            "--include-tracks",
            "--no-dnp",
            "--model-report",
            "models.json",
            "-o",
            "board.glb",
            "board.kicad_pcb",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = tokio::time::timeout(Duration::from_secs(45), cmd.status())
        .await
        .map_err(|_| invalid("GLB timed out"))??;
    if !status.success() {
        return Err(invalid("GLB export failed"));
    }
    let data: Value = serde_json::from_str(&project::read(&root.join("models.json"))?)?;
    let rows = data["models"]
        .as_array()
        .ok_or_else(|| invalid("Missing model report"))?
        .iter()
        .map(|m| {
            let name = m["model_path"]
                .as_str()
                .unwrap_or("")
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("");
            json!([
                m["ref"].as_str().unwrap_or(""),
                m["status"].as_str().unwrap_or("unknown"),
                name
            ])
        })
        .collect::<Vec<_>>();
    let count = rows.iter().filter(|r| r[1] == "included").count();
    let mut out = json!({"rows":rows,"included":count,"ipcVersion":"10.99.0-bp.17.3"});
    if !agent {
        let path = root.join("board.glb");
        if fs::metadata(&path)?.len() > 16 * 1024 * 1024 {
            return Err(invalid("GLB exceeds 16 MiB"));
        }
        let bytes = fs::read(path)?;
        if !bytes.starts_with(b"glTF") {
            return Err(invalid("Invalid GLB"));
        }
        out["glb"] = json!(base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            &bytes
        ));
    }
    Ok(out)
}

pub(super) async fn pcba(dir: &Path, d: &Design, [x, y]: [f64; 2], refs: &[&str]) -> Result<Value> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    fs::write(
        root.join("board.kicad_pcb"),
        prepare(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?], d, root)?,
    )?;
    let mut cmd = tokio::process::Command::new(
        cli::runtime("bp-17.3/bin/kicad-cli").ok_or_else(|| invalid("Backplane KiCad missing"))?,
    );
    cmd.current_dir(root)
        .env("KICAD_CONFIG_HOME", root.join("config"))
        .env(
            "KICAD10_3DMODEL_DIR",
            cli::library()
                .map(|base| base.join("3dmodels"))
                .filter(|p| p.is_dir())
                .ok_or_else(|| invalid("Missing model library"))?,
        )
        .args([
            "pcb",
            "export",
            "step",
            "--no-dnp",
            "--user-origin",
            &format!("{x:.6}x{y:.6}mm"),
            "--model-report",
            "models.json",
            "-o",
            "pcba.step",
            "board.kicad_pcb",
        ])
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !tokio::time::timeout(Duration::from_secs(45), cmd.status())
        .await
        .map_err(|_| invalid("PCBA STEP timeout"))??
        .success()
        || fs::metadata(root.join("pcba.step"))?.len() > 16 * 1024 * 1024
    {
        return Err(invalid("PCBA STEP failed or exceeds 16 MiB"));
    }
    let data: Value = serde_json::from_str(&project::read(&root.join("models.json"))?)?;
    let models = data["models"]
        .as_array()
        .ok_or_else(|| invalid("Missing model report"))?;
    let mut missing = vec![];
    for &r in refs {
        let mut found = models.iter().filter(|m| m["ref"] == r).peekable();
        if r.is_empty() || found.peek().is_none() || !found.all(|m| m["status"] == "included") {
            missing.push(r)
        }
    }
    fs::copy(root.join("pcba.step"), dir.join("pcba.step"))?;
    Ok(json!({"included":refs.len()-missing.len(),"total":refs.len(),"missing":missing}))
}
