use super::*;
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{fs, process::Stdio, time::Duration};
mod board;
mod geometry;
mod parameters;
mod profile;
mod sketch;
pub(in crate::hardware) mod solid;
mod tooling;
use board::Board;
use geometry::Plan;

pub(super) fn worker() -> Option<PathBuf> {
    let exe = if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    };
    dirs::data_local_dir()
        .map(|d| d.join("dev.airoom.desktop/cad-v1").join(exe))
        .filter(|p| p.is_file())
}

async fn export(dir: &Path, python: PathBuf) -> Result<()> {
    let mut cmd = tokio::process::Command::new(python);
    cmd.current_dir(dir)
        .args(["-I", "-B", "-c", include_str!("export.py")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(45), cmd.status())
        .await
        .map_err(|_| invalid("CAD export timed out"))??;
    if !status.success() {
        return Err(invalid(
            "CAD export or solid validation failed. Check the geometry and CAD runtime",
        ));
    }
    Ok(())
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Version {
    schema_version: u32,
    folder: String,
    created: String,
    board: String,
    revision: String,
    plan: Plan,
    artifacts: Vec<Value>,
}

fn history(root: &Path, board: &str) -> Result<Vec<Version>> {
    let mut history = vec![];
    for entry in fs::read_dir(root)?.take(30000).flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("hw-case-") || !entry.file_type().is_ok_and(|m| m.is_dir()) {
            continue;
        }
        let file = entry.path().join("enclosure.json");
        if !file
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && m.len() < 65536)
        {
            continue;
        }
        let Ok(text) = project::read(&file) else {
            continue;
        };
        let Ok(v) = serde_json::from_str::<Version>(&text) else {
            continue;
        };
        if v.schema_version == 1 && v.board == board && v.folder == name {
            history.push(v)
        }
        if history.len() >= 100 {
            break;
        }
    }
    history.sort_by(|a, b| b.created.cmp(&a.created));
    Ok(history)
}

fn parse(plan: Option<Value>, board: &Board) -> Result<Plan> {
    match plan {
        Some(v) if v.to_string().len() <= 16384 => Ok(serde_json::from_value(v)?),
        Some(_) => Err(invalid("Enclosure plan exceeds 16 KiB")),
        None => Ok(Plan::suggested(board)),
    }
}

pub async fn run(root: PathBuf, d: Design, req: Request, agent: bool) -> Result<Value> {
    let save = matches!(req.action, Action::SaveEnclosure);
    if save && (agent || req.revision.is_none() || req.plan.is_none()) {
        return Err(invalid("Only the user can approve a checked enclosure"));
    }
    let key = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    let board = key.to_string_lossy().replace('\\', "/");
    let text = d.files[key].clone();
    let mut facts = tokio::task::spawn_blocking(move || Board::parse(&text))
        .await
        .map_err(|_| invalid("PCB analysis failed"))??;
    let default = req.plan.is_none();
    let plan = parse(req.plan, &facts)?;
    let (shapes, issues, links) = plan.evaluate(&mut facts)?;
    let cad = worker();
    let mut response = json!({"path":req.path,"revision":d.revision,"board":facts,"plan":plan,"issues":issues,"links":links,
        "cad":cad.is_some(),"scope":"Estimated envelopes only. Confirm heights, fasteners, mating and print tolerances."});
    let detailed = plan.solid_check || plan.motion.is_some();
    let options = json!({
        "pcba":detailed, "board":facts.size, "motion":plan.motion,
        "screw":plan.screw, "closed":plan.lid_screws, "mounts":links["screws"]
    });
    if (detailed || plan.timeline || plan.snaps) && cad.is_none() {
        return Err(invalid("These features require CAD runtime"));
    }
    if plan.timeline && cli::runtime("sc-0.67/solidcraft-cli").is_none() {
        return Err(invalid("Missing SolidCraft"));
    }
    let scratch = tempfile::tempdir()?;
    if detailed && issues.is_empty() {
        let dir = scratch.path();
        response["coverage"] = models::pcba(
            dir,
            &d,
            facts.origin,
            &facts
                .parts
                .iter()
                .map(|p| p.reference.as_str())
                .collect::<Vec<_>>(),
        )
        .await?;
        fs::write(dir.join("geometry.json"), serde_json::to_vec(&shapes)?)?;
        fs::write(dir.join("options.json"), serde_json::to_vec(&options)?)?;
        export(dir, cad.clone().unwrap()).await?;
        let report: Value = serde_json::from_str(&project::read(&dir.join("interference.json"))?)?;
        for key in report["conflicts"]
            .as_array()
            .ok_or_else(|| invalid("Missing collision results"))?
        {
            let key = key
                .as_str()
                .ok_or_else(|| invalid("Invalid collision pair"))?;
            response["issues"]
                .as_array_mut()
                .unwrap()
                .push(json!(format!("STEP collision: {key}")));
        }
        response["scope"]=json!("Shell and PCBA STEP intersections with imported models only. Check missing references, actual dimensions and tolerances.");
        response["interference"] = report;
        if snapshot(root.clone(), req.path.clone()).await?.revision != d.revision {
            return Err(invalid("Board changed during CAD check"));
        }
    }
    if agent {
        let parts = response["board"]["parts"].as_array_mut().unwrap();
        let total = parts.len();
        *parts = parts.drain(..).skip(req.offset).take(40).collect();
        response["totalParts"] = json!(total);
        return Ok(response);
    }
    if !save {
        response["shapes"] = json!(shapes);
        if default {
            response["history"] =
                json!(tokio::task::spawn_blocking(move || history(&root, &board))
                    .await
                    .map_err(|_| invalid("Cannot load history"))??);
        }
        return Ok(response);
    }
    if !response["issues"].as_array().unwrap().is_empty() {
        return Err(invalid("Resolve enclosure conflicts before export"));
    }
    if req.cad != Some(cad.is_some()) {
        return Err(invalid("CAD availability changed. Preview again"));
    }
    let temp = tempfile::Builder::new()
        .prefix(".airoom-case-")
        .tempdir_in(&root)?;
    let dir = temp.path();
    fs::write(dir.join("geometry.json"), serde_json::to_vec(&shapes)?)?;
    fs::write(dir.join("assembly.scad"), geometry::scad(&shapes, &facts))?;
    let mut files = vec!["assembly.scad", "geometry.json", "review.json"];
    if let Some(python) = cad {
        if detailed {
            for f in [
                "tray.step",
                "lid.step",
                "tray.stl",
                "lid.stl",
                "interference.json",
                "pcba.step",
            ] {
                fs::copy(scratch.path().join(f), dir.join(f))?;
            }
            files.push("pcba.step");
        } else {
            fs::write(
                scratch.path().join("options.json"),
                serde_json::to_vec(&options)?,
            )?;
            fs::copy(
                dir.join("geometry.json"),
                scratch.path().join("geometry.json"),
            )?;
            export(scratch.path(), python).await?;
            for f in [
                "tray.step",
                "lid.step",
                "tray.stl",
                "lid.stl",
                "interference.json",
            ] {
                fs::copy(scratch.path().join(f), dir.join(f))?;
            }
        }
        files.extend([
            "tray.step",
            "lid.step",
            "tray.stl",
            "lid.stl",
            "interference.json",
        ]);
        response["interference"] =
            serde_json::from_str(&project::read(&dir.join("interference.json"))?)?;
        if response["interference"]["conflicts"] != json!([]) {
            return Err(invalid("STEP interference detected"));
        }
        if let Some(exe) = cli::runtime("sc-0.67/solidcraft-cli") {
            for (input, output) in [
                ("tray.step", "tray-solidcraft.json"),
                ("lid.step", "lid-solidcraft.json"),
            ] {
                let mut cmd = tokio::process::Command::new(&exe);
                cmd.args(["eval", input, "--json-out", output, "--quiet"])
                    .current_dir(dir)
                    .kill_on_drop(true)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                let ok = tokio::time::timeout(Duration::from_secs(30), cmd.status())
                    .await
                    .is_ok_and(|s| s.is_ok_and(|r| r.success()));
                if !ok {
                    return Err(invalid("SolidCraft STEP evaluation failed"));
                }
                let data: Value = serde_json::from_str(&project::read(&dir.join(output))?)?;
                if !data["bodies"].as_array().is_some_and(|b| {
                    b.len() == 1
                        && b[0]["closed"] == true
                        && b[0]["volume_mm3"].as_f64().is_some_and(|v| v > 0.)
                }) {
                    return Err(invalid("SolidCraft did not confirm a closed STEP body"));
                }
                let facts = json!({"closed":true,"volume_mm3":data["bodies"][0]["volume_mm3"],"bbox":data["bodies"][0]["bbox"]});
                fs::write(dir.join(output), serde_json::to_vec_pretty(&facts)?)?;
                response["solidcraft"][input] = facts;
                files.push(output);
                if plan.timeline {
                    timeline(
                        dir,
                        &exe,
                        &shapes,
                        &response["solidcraft"][input],
                        input.trim_end_matches(".step"),
                    )
                    .await?;
                }
            }
        }
    }
    if plan.timeline {
        files.extend(["lid.json", "tray.json", "lid.sc", "tray.sc"])
    }
    fs::write(
        dir.join("review.json"),
        serde_json::to_vec_pretty(&response)?,
    )?;
    let mut artifacts = vec![];
    for name in files {
        let file = dir.join(name);
        if !file
            .symlink_metadata()
            .is_ok_and(|m| m.is_file() && (1..=16 * 1024 * 1024).contains(&m.len()))
        {
            return Err(invalid("Invalid CAD artifact"));
        }
        artifacts
            .push(json!({"path":name,"sha256":format!("{:x}",Sha256::digest(fs::read(file)?))}));
    }
    let now = chrono::Utc::now();
    let folder = format!(
        "hw-case-{}-{}",
        now.format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let record = Version {
        schema_version: 1,
        folder: folder.clone(),
        created: now.to_rfc3339(),
        board,
        revision: d.revision.clone(),
        plan,
        artifacts,
    };
    fs::write(
        dir.join("enclosure.json"),
        serde_json::to_vec_pretty(&record)?,
    )?;
    if snapshot(root.clone(), req.path).await?.revision != d.revision {
        return Err(invalid("Design changed. Refresh the project"));
    }
    proposal::finish_dir(temp, &root.join(&folder))?;
    Ok(json!(record))
}
async fn timeline(
    dir: &Path,
    exe: &Path,
    shapes: &[geometry::Shape],
    model: &Value,
    kind: &str,
) -> Result<()> {
    let script = format!("{kind}.json");
    let output = format!("{kind}.sc");
    fs::write(
        dir.join(&script),
        serde_json::to_vec_pretty(&geometry::script(shapes, kind))?,
    )?;
    let work = tempfile::tempdir()?;
    let json = work.path().join("summary.json");
    let mut cmd = tokio::process::Command::new(exe);
    cmd.current_dir(dir)
        .args([
            "run",
            &script,
            "--save",
            &output,
            "--quiet",
            "--param-check",
            "strict",
            "--json-out",
        ])
        .arg(&json)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !tokio::time::timeout(Duration::from_secs(60), cmd.status())
        .await
        .map_err(|_| invalid("SolidCraft timeline timeout"))??
        .success()
    {
        return Err(invalid("SolidCraft failed to rebuild features"));
    }
    let result: Value = serde_json::from_str(&project::read(&json)?)?;
    let bodies = result["bodies"]
        .as_array()
        .ok_or_else(|| invalid("Missing SolidCraft body"))?;
    let expected = model["volume_mm3"].as_f64().unwrap();
    if bodies.len() != 1
        || bodies[0]["closed"] != true
        || !bodies[0]["volume_mm3"]
            .as_f64()
            .is_some_and(|v| (v - expected).abs() < expected * 0.001)
    {
        return Err(invalid("SolidCraft volume mismatch"));
    }
    Ok(())
}
