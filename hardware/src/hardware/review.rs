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

pub(super) fn probe(design: &Design, reference: &str) -> Result<Value> {
    let mut rows = Vec::new();
    let mut files = std::collections::BTreeSet::new();
    let mut ambiguous = false;
    for (index, path) in design.board.iter().map(|p| (0, p.as_path())).chain(
        design
            .pages
            .iter()
            .enumerate()
            .filter_map(|(i, p)| Some((i + 1, Path::new(p["path"].as_str()?)))),
    ) {
        if !files.insert(path) {
            continue;
        }
        let doc = sexpr::Node::parse(&design.files[path])?;
        let board = index == 0;
        for item in doc.all(if board { "footprint" } else { "symbol" }) {
            let legacy = item
                .all("fp_text")
                .find(|n| n.val(1) == "reference")
                .map(|n| n.val(2))
                .unwrap_or("");
            let r = match item.prop("Reference") {
                "" => legacy,
                v => v,
            };
            if r != reference {
                continue;
            }
            let [x, y] = item.xy("at")?;
            if !board
                && design
                    .pages
                    .iter()
                    .filter(|p| p["path"] == path.to_string_lossy().as_ref())
                    .count()
                    > 1
            {
                ambiguous = true;
            }
            rows.push(json!([
                reference,
                if board { "pcb" } else { "schematic" },
                index.to_string(),
                path,
                x.to_string(),
                y.to_string(),
                item.prop("Value"),
                item.field("layer")
            ]));
        }
    }
    let pcb = rows.iter().filter(|r| r[1] == "pcb").count();
    let sheets = rows.len() - pcb;
    Ok(
        json!({"columns":["Ref","View","Index","File","X mm","Y mm","Value","Layer"],
        "rows":rows,"pcb":pcb,"symbols":sheets,"sharedSheet":ambiguous,"incomplete":!design.issues.is_empty()}),
    )
}
