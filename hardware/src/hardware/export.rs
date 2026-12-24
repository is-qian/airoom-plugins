use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

pub(super) async fn prepare(
    root: PathBuf,
    room: Option<&str>,
    path: String,
    mut d: Design,
) -> Result<Value> {
    let pcb = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    let sch = d
        .schematic
        .as_ref()
        .ok_or_else(|| invalid("Schematic required"))?;
    let (erc, drc) = tokio::try_join!(cli::run(&d, Action::Erc, 0), cli::run(&d, Action::Drc, 0))?;
    if drc["schematic_parity_checked"] != true
        || [&erc, &drc]
            .iter()
            .any(|c| c["skippedLibraries"] != 0 || !c["rows"].as_array().is_some_and(Vec::is_empty))
    {
        return Err(invalid(
            "Resolve ERC, DRC, exclusions, parity and skipped libraries before exporting",
        ));
    }
    let temp = tempfile::tempdir()?;
    let dir = temp.path();
    let copper = fabrication::generate(&d, dir, true).await?;
    if copper["status"] != "matched" || copper["audited"] != true {
        return Err(invalid("Copper verification incomplete or mismatched"));
    }
    for (source, args, name) in [
        (
            sch,
            vec![
                "sch",
                "export",
                "bom",
                "--fields",
                "Reference,Value,Footprint,MPN",
                "--labels",
                "Reference,Value,Footprint,MPN",
            ],
            "bom.csv",
        ),
        (
            pcb,
            vec!["pcb", "export", "pos", "--units", "mm", "--format", "csv"],
            "placement.csv",
        ),
        (
            pcb,
            vec!["pcb", "export", "step", "--board-only"],
            "board.step",
        ),
    ] {
        fabrication::output(&d, dir, source, &args, name).await?;
    }
    let nets = report::netlist(&project::read(&dir.join("nets.xml"))?)?;
    let refs = nets["rows"]
        .as_array()
        .ok_or_else(sexpr::bad)?
        .iter()
        .filter(|r| r[0] == "component")
        .filter_map(|r| r[1].as_str())
        .collect::<BTreeSet<_>>();
    if refs.is_empty() || refs.len() as u64 != nets["components"] {
        return Err(invalid("Expected uniquely annotated components"));
    }
    let mut files = BTreeMap::<PathBuf, Vec<u8>>::new();
    for name in ["bom.csv", "placement.csv"] {
        let data = project::read(&dir.join(name))?;
        let report = report::bom(&data)?;
        let rows = report["rows"].as_array().ok_or_else(sexpr::bad)?;
        let actual = rows
            .iter()
            .filter_map(|r| r[0].as_str())
            .collect::<BTreeSet<_>>();
        if rows.len() != actual.len() || actual != refs {
            return Err(invalid(&format!(
                "{name} references differ from netlist. Check grouping, DNP and exclusions"
            )));
        }
        files.insert(name.into(), data.into_bytes());
    }
    // Check the freshly generated positions, even if the workspace has an older CSV.
    d.files.insert(
        pcb.with_file_name("placement.csv"),
        project::read(&dir.join("placement.csv"))?,
    );
    let checks = production::run(&d)?;
    if checks["checks"][0][1] != "clear" {
        return Err(invalid("Check placement references, coordinates and sides"));
    }
    files.insert(
        "production.json".into(),
        serde_json::to_vec_pretty(&checks)?,
    );
    let step = project::read(&dir.join("board.step"))?;
    if !step.contains("END-ISO-10303-21;") {
        return Err(invalid("Incomplete board STEP"));
    }
    files.insert("board.step".into(), step.into_bytes());
    for (name, value) in [
        ("netlist", &nets),
        ("erc", &erc),
        ("drc", &drc),
        ("copper", &copper),
    ] {
        files.insert(
            format!("{name}.json").into(),
            serde_json::to_vec_pretty(value)?,
        );
    }
    let (_, batch) = fabrication::batch(dir, Path::new("board.kicad_pcb"))?;
    for (name, text) in batch {
        files.insert(Path::new("fab").join(name), text.into_bytes());
    }
    let artifacts = files
        .iter()
        .map(|(key, data)| json!({"path":key,"sha256":format!("{:x}",Sha256::digest(data))}))
        .collect::<Vec<_>>();
    let folder = format!(
        "hw-fab-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let version = if cli::native(&d) {
        Some(cli::BP.to_owned())
    } else {
        cli::version().await
    };
    let mut report = json!({"schemaVersion":1,"checks":checks["checks"],"version":version,"artifacts":artifacts,"folder":folder,"source":path,"revision":d.revision,"status":"draft","manufacturing":"not_verified","step":"board_only","components":refs.len(),"layers":copper["layers"],"pads":copper["pads"],"copper":copper["status"]});
    files.insert("review.json".into(), serde_json::to_vec_pretty(&report)?);
    if snapshot(root.clone(), path.clone()).await?.revision != d.revision {
        return Err(invalid("Source changed during export"));
    }
    report["proposal"] = json!(proposal::stage(
        root,
        room,
        Some((path, d.revision)),
        folder,
        files
    )?);
    Ok(report)
}
