use super::*;
use std::{fs, process::Stdio, time::Duration};
pub(super) fn available() -> bool {
    cli::runtime("bp-17.3/bin/kicad-cli").is_some() && cli::runtime("ipc-v1/bin/python").is_some()
}

pub(super) async fn run(d: &Design, req: &Request) -> Result<Value> {
    execute(d, req, false).await
}

pub(super) async fn execute(d: &Design, req: &Request, verify_dc: bool) -> Result<Value> {
    let python = cli::runtime("ipc-v1/bin/python")
        .ok_or_else(|| invalid("IPC Python environment missing"))?;
    let runtime = cli::runtime("bp-17.3").ok_or_else(|| invalid("Backplane KiCad missing"))?;
    if !d.issues.is_empty() {
        return Err(invalid("Incomplete schematic"));
    }
    let (source, mut parameters) = match req.action {
        Action::Simulate => (&d.schematic, json!({"simulation":req.plan})),
        _ => (&d.board, json!({})),
    };
    let source = source
        .as_ref()
        .ok_or_else(|| invalid("Missing IPC input"))?;
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    if verify_dc {
        parameters["verifyDc"] = json!(true);
    }
    if parameters.to_string().len() > 16384 {
        return Err(invalid("IPC request exceeds 16 KiB"));
    }
    if parameters["simulation"].get("models").is_some() {
        let nets = cli::run(d, Action::Netlist, 0).await?;
        if nets["components"].as_u64().unwrap_or(0) > 96 || nets["nets"].as_u64().unwrap_or(0) > 65
        {
            return Err(invalid(
                "Simulation supports up to 96 references and 65 nets",
            ));
        }
        parameters["netlist"] = nets;
    }
    fs::write(root.join("request.json"), serde_json::to_vec(&parameters)?)?;
    cli::stage(d, &root.join("input"))?;
    let file = root.join("input").join(source);
    let mut cmd = tokio::process::Command::new(python);
    cmd.args(["-I", "-B", "-c", include_str!("ipc.py")])
        .arg(runtime)
        .arg(&file)
        .current_dir(root)
        .kill_on_drop(true)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let status = tokio::time::timeout(Duration::from_secs(32), cmd.status())
        .await
        .map_err(|_| invalid("IPC timeout"))??;
    if !status.success() {
        return Err(invalid(
            "Backplane IPC failed. Check document support, reference values or circuit inputs.",
        ));
    }
    let result: Value = serde_json::from_str(&project::read(&root.join("result.json"))?)?;
    Ok(result)
}
