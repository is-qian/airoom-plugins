use super::*;
use sha2::{Digest, Sha256};

pub async fn run(d: &Design) -> Result<Value> {
    let mut checks = Vec::new();
    let mut rows = Vec::new();
    for (name, action, available) in [
        ("ERC", Action::Erc, d.schematic.is_some()),
        ("DRC", Action::Drc, d.board.is_some()),
        (
            "Gerber",
            Action::Fabrication,
            d.schematic.is_some() && d.board.is_some() && fabrication::worker().is_some(),
        ),
    ] {
        if !available {
            checks.push(json!([name, "skipped"]));
            rows.push(json!([name, "skipped", "Missing input or runtime"]));
            continue;
        }
        let report = if matches!(action, Action::Fabrication) {
            fabrication::run(d, None).await
        } else {
            cli::run(d, action, 0).await
        };
        match report {
            Ok(result) => {
                let entries = result["rows"]
                    .as_array()
                    .ok_or_else(|| invalid("Malformed report"))?;
                let status = if let Some(s) = result["status"].as_str() {
                    s
                } else if result["skippedLibraries"] != 0
                    || (name == "DRC" && result["schematic_parity_checked"] != true)
                {
                    "incomplete"
                } else if entries.is_empty() {
                    "clear"
                } else {
                    "findings"
                };
                checks.push(json!([
                    name,
                    status,
                    entries.len(),
                    result["pads"],
                    result["nets"]
                ]));
                for row in entries {
                    let mut fields = row.as_array().unwrap().clone();
                    fields.insert(0, json!(name));
                    rows.push(json!(fields))
                }
            }
            Err(e) => {
                checks.push(json!([name, "failed"]));
                rows.push(json!([name, "failed", e.to_string()]));
            }
        }
    }
    let mut result = json!({"checks":checks,"rows":rows,"checkedAt":chrono::Utc::now().to_rfc3339(),"scope":"ERC, DRC with parity and fresh copper export only"});
    result["revision"] = json!(d.revision);
    Ok(result)
}

pub fn identify(result: &mut Value, path: &str, room: Option<&str>, version: Option<String>) {
    let key = json!([path, room, result["revision"], version]);
    result["contextId"] = json!(format!("{:x}", Sha256::digest(key.to_string())));
    result["path"] = json!(path);
    result["version"] = json!(version);
}
