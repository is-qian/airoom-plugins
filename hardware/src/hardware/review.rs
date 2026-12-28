mod engineering;
mod firmware;
mod g431;
mod g431_clock;
mod i2c;
mod limits;
mod mosfet;
mod netlist;
mod power;
mod tables;
mod usb;
use super::*;
use sha2::{Digest, Sha256};
pub(super) use tables::read_limits;

#[derive(Default)]
struct Review {
    checks: Vec<Value>,
    rows: Vec<Value>,
    metadata: serde_json::Map<String, Value>,
}

impl Review {
    fn check(&mut self, name: &str, status: &str, mut entries: Vec<Value>, details: &Value) {
        if entries.is_empty() && matches!(status, "incomplete" | "failed" | "skipped") {
            entries.push(json!(["unverified", status]));
        }
        self.checks.push(json!([
            name,
            status,
            entries.len(),
            details["pads"],
            details["nets"]
        ]));
        for row in entries {
            let Some(mut fields) = row.as_array().cloned() else {
                continue;
            };
            let kind = fields.first().and_then(Value::as_str).unwrap_or_default();
            if !matches!(
                kind,
                "error" | "warning" | "exclusion" | "unverified" | "info"
            ) {
                let severity = match kind {
                    "short"
                    | "open"
                    | "drill missing"
                    | "drill extra"
                    | "drill file functions"
                    | "layer differs"
                    | "missing layer"
                    | "unexpected layer" => "error",
                    "parser"
                    | "input"
                    | "unresolved"
                    | "drill unverified"
                    | "drill omitted"
                    | "fresh copper unverified"
                    | "unknown stock"
                    | "no straight track"
                    | "length excludes arc" => "unverified",
                    _ if name == "DFM" || name == "Placement" => "error",
                    _ => "warning",
                };
                fields.insert(0, json!(severity));
            }
            fields.insert(0, json!(name));
            if !matches!(name, "ERC" | "DRC") {
                let digest = format!("{:x}", Sha256::digest(json!(fields).to_string()));
                fields.push(json!(format!("#{}", &digest[..12])));
            }
            self.rows.push(Value::Array(fields));
        }
    }

    fn unavailable(&mut self, name: &str, status: &str, reason: &str) {
        self.check(
            name,
            status,
            vec![json!(["unverified", status, reason])],
            &Value::Null,
        );
    }

    fn record(&mut self, name: &str, report: Result<Value>) {
        let mut r = match report {
            Ok(r) => r,
            Err(e) => return self.unavailable(name, "failed", &e.to_string()),
        };
        let Value::Array(mut rows) = r["rows"].take() else {
            return self.unavailable(name, "failed", "Invalid report");
        };
        let status = if r["skippedLibraries"].as_u64().unwrap_or_default() > 0 {
            rows.push(json!([
                "unverified",
                "skipped libraries",
                r["skippedLibraries"].to_string()
            ]));
            "incomplete"
        } else if name == "DRC" && r["schematic_parity_checked"] != true {
            rows.push(json!(["unverified", "schematic parity"]));
            "incomplete"
        } else if name == "Batch"
            && (r["drills"]["status"] == "different"
                || r["gerbers"]["differences"].as_u64().unwrap_or_default() > 0)
        {
            "different"
        } else if let Some(status) = r["status"].as_str() {
            status
        } else if rows.is_empty() {
            "clear"
        } else {
            "findings"
        };
        self.check(name, status, rows, &r);
        if name == "Batch" {
            for key in ["gerbers", "drills", "batchRevision"] {
                self.metadata.insert(key.into(), r[key].take());
            }
        } else if name == "CubeMX" {
            self.metadata
                .insert("firmware".into(), r["firmware"].take());
        } else if name == "Power" {
            self.metadata.insert("power".into(), r["power"].take());
        } else if name == "I2C" {
            self.metadata.insert("i2c".into(), r["i2c"].take());
        } else if name == "MOSFET" {
            self.metadata.insert("mosfet".into(), r["mosfet"].take());
        } else if name == "USB-C" {
            self.metadata.insert("usbC".into(), r["ports"].take());
        } else if name == "G431" {
            self.metadata.insert("g431".into(), r["devices"].take());
        }
    }

    fn production(&mut self, d: &Design) {
        if d.board.is_none() {
            return self.unavailable("Production", "skipped", "Missing PCB");
        }
        let report = match production::run(d) {
            Ok(r) => r,
            Err(e) => return self.unavailable("Production", "failed", &e.to_string()),
        };
        let mut rows = report["rows"].as_array().unwrap().iter();
        for check in report["checks"].as_array().unwrap() {
            let name = check[0].as_str().unwrap();
            let mut status = check[1].as_str().unwrap();
            let mut entries = rows
                .by_ref()
                .take(check[2].as_u64().unwrap_or_default() as usize)
                .cloned()
                .collect::<Vec<_>>();
            if status == "skipped" {
                entries.push(json!([
                    "unverified",
                    if name == "Placement" {
                        "Missing placement.csv"
                    } else {
                        "Missing project factory.json"
                    }
                ]));
            } else if name == "Placement" && report["placementRotation"] != true {
                entries.push(json!(["unverified", "Missing Rot column"]));
                status = "incomplete";
            }
            self.check(name, status, entries, &Value::Null);
        }
    }

    fn evidence(&mut self, d: &Design) {
        if d.schematic.is_none() || !d.issues.is_empty() {
            return self.unavailable("Evidence", "skipped", "Complete schematic required");
        }
        let report = match catalog::run(d, Action::Evidence, "") {
            Ok(r) => r,
            Err(e) => return self.unavailable("Evidence", "failed", &e.to_string()),
        };
        let mut rows = vec![];
        for row in report["rows"].as_array().unwrap() {
            let note = row[2].as_str().unwrap_or("");
            if row[0] == "shared sheet" || row[0] == "same origin" {
                rows.push(json!(["unverified", row[0], row[1], row[2]]));
            } else if !note.is_empty() && note != "PCB only" {
                rows.push(json!(["unverified", "component", row[0], row[1], note]));
            }
        }
        self.check(
            "Evidence",
            if rows.is_empty() {
                "screened"
            } else {
                "incomplete"
            },
            rows,
            &Value::Null,
        );
    }

    fn finish(self, d: &Design) -> Value {
        let count = |s: &str| self.rows.iter().filter(|row| row[1] == s).count();
        let incomplete = self
            .checks
            .iter()
            .filter(|c| matches!(c[1].as_str(), Some("skipped" | "failed" | "incomplete")))
            .count();
        let summary = json!({
            "errors":count("error"), "warnings":count("warning"), "unverified":count("unverified"),
            "excluded":count("exclusion"), "incomplete":incomplete
        });
        let mut result = Value::Object(self.metadata);
        result["summary"] = summary;
        result["checks"] = json!(self.checks);
        result["rows"] = Value::Array(self.rows);
        result["checkedAt"] = json!(chrono::Utc::now().to_rfc3339());
        result["revision"] = json!(d.revision);
        result["scope"]=json!("Automated screening only. Verify datasheet conditions, layout, option bytes, assembly and physical hardware separately.");
        result
    }
}

pub(super) fn supply_limits(mpn: &str) -> Value {
    json!(limits::lookup(mpn))
}

pub async fn run(d: &Design, root: &Path, path: &str, plan: Option<&Value>) -> Result<Value> {
    let mut report = Review::default();
    for (name, action, available) in [
        ("ERC", Action::Erc, d.schematic.is_some()),
        ("DRC", Action::Drc, d.board.is_some()),
    ] {
        if available {
            report.record(name, cli::run(d, action, 0).await)
        } else {
            report.unavailable(name, "skipped", "Missing input")
        }
    }
    let power = plan.and_then(|v| v.get("power"));
    let bus = plan.and_then(|v| v.get("i2c"));
    let fw = plan.and_then(|v| v.get("firmware"));
    let gates = plan.and_then(|v| v.get("mosfet"));
    for (key, inputs) in [
        ("powerRevision", power),
        ("i2cRevision", bus),
        ("mosfetRevision", gates),
        ("firmwareRevision", fw),
    ] {
        if let Some(inputs) = inputs {
            report.metadata.insert(
                key.into(),
                json!(format!("{:x}", Sha256::digest(inputs.to_string()))),
            );
        }
    }
    let screen = async {
        if d.schematic.is_none() {
            return Err(invalid("Missing schematic"));
        }
        let net = cli::run(d, Action::Components, 0).await?;
        let doc = roxmltree::Document::parse(net["xml"].as_str().ok_or_else(sexpr::bad)?)
            .map_err(|_| invalid("Invalid netlist"))?;
        let circuit = netlist::read(&doc)?;
        if let Some(input) = fw {
            report.record(
                "CubeMX",
                firmware::screen(&circuit, input).map(|mut r| {
                    r["skippedLibraries"] = net["skippedLibraries"].clone();
                    r
                }),
            );
        }
        let supplies = power::audit_board(
            &circuit,
            power,
            d.board.as_ref().map(|p| d.files[p].as_str()),
        );
        let empty = power::Voltages::new();
        let rails = supplies.as_ref().map_or(&empty, |s| &s.voltages);
        let lines = i2c::screen(&circuit, rails, bus);
        let switches = mosfet::screen(&circuit, rails, gates);
        for (name, result) in [
            (
                "G431",
                g431::screen(&circuit, d.board.as_ref().map(|p| d.files[p].as_str())),
            ),
            ("USB-C", usb::screen(&circuit)),
            ("Power", supplies.map(|s| s.report)),
            ("I2C", lines),
            ("MOSFET", switches),
        ] {
            report.record(
                name,
                result.map(|mut r| {
                    r["skippedLibraries"] = net["skippedLibraries"].clone();
                    r
                }),
            );
        }
        Ok(())
    }
    .await;
    if let Err(e) = screen {
        if fw.is_some() {
            report.unavailable("CubeMX", "failed", &e.to_string());
        }
        for name in ["G431", "USB-C", "Power", "I2C", "MOSFET"] {
            report.unavailable(
                name,
                if d.schematic.is_none() {
                    "skipped"
                } else {
                    "failed"
                },
                &e.to_string(),
            );
        }
    }
    report.production(d);
    report.evidence(d);
    let batch = d
        .board
        .as_ref()
        .map(|pcb| fabrication::batch(root, pcb).map(|b| b.0))
        .transpose();
    let has_batch = matches!(&batch, Ok(Some(id)) if !id.is_empty());
    let available = d.schematic.is_some() && d.board.is_some() && fabrication::worker().is_some();
    if available {
        match fabrication::review(d, root, has_batch).await {
            Ok((fresh, saved)) => {
                report.record("Gerber", Ok(fresh));
                if let Some(result) = saved {
                    report.record("Batch", result);
                }
            }
            Err(e) => {
                report.unavailable("Gerber", "failed", &e.to_string());
                if has_batch {
                    report.unavailable("Batch", "skipped", "Fresh export failed")
                }
            }
        }
    } else {
        report.unavailable("Gerber", "skipped", "Missing input or runtime");
        if has_batch {
            report.unavailable("Batch", "skipped", "Missing input or runtime")
        }
    }
    match batch {
        Err(e) => report.unavailable("Batch", "failed", &e.to_string()),
        Ok(id) => {
            if !has_batch {
                report.unavailable("Batch", "skipped", "No saved .gbr or .drl files in fab/")
            }
            if let (Some(id), Some(pcb)) = (id, d.board.as_ref()) {
                if fabrication::batch(root, pcb)?.0 != id {
                    return Err(invalid("Fabrication files changed. Refresh the project"));
                }
                if report
                    .metadata
                    .get("batchRevision")
                    .is_some_and(|checked| checked != &id)
                {
                    return Err(invalid("Fabrication files changed during verification"));
                }
                report.metadata.insert("batchRevision".into(), json!(id));
            }
        }
    }
    if let Some(plan) = plan {
        engineering::verify(&mut report, root, path, d, plan).await;
    }
    Ok(report.finish(d))
}

pub fn identify(result: &mut Value, path: &str, room: Option<&str>, version: Option<String>) {
    let mut key = json!([path, room, result["revision"], version]);
    if let Some(id) = result.get("batchRevision") {
        key.as_array_mut().unwrap().push(id.clone());
    }
    if let Some(id) = result.get("powerRevision") {
        key.as_array_mut().unwrap().push(id.clone());
    }
    if let Some(id) = result.get("i2cRevision") {
        key.as_array_mut().unwrap().push(json!({"i2c":id}));
    }
    if let Some(id) = result.get("firmwareRevision") {
        key.as_array_mut().unwrap().push(json!({"firmware":id}));
    }
    if let Some(id) = result.get("mosfetRevision") {
        key.as_array_mut().unwrap().push(json!({"mosfet":id}));
    }
    for name in ["simulationRevision", "assemblyRevision"] {
        if let Some(id) = result.get(name) {
            key.as_array_mut().unwrap().push(json!({(name):id}));
        }
    }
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
