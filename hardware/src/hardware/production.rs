use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Profile {
    source: String,
    date: String,
    min_trace: f64,
    min_drill: f64,
    #[serde(default)]
    max_length: BTreeMap<String, f64>,
    #[serde(default)]
    stock: BTreeMap<String, Part>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    available: u64,
    lifecycle: String,
}

pub(super) struct FootprintFlags {
    pub board_only: bool,
    pub dnp: bool,
    pub exclude_bom: bool,
    pub exclude_pos: bool,
}

impl FootprintFlags {
    pub fn read(part: &Node) -> Self {
        let has = |key: &str| part.get("attr").is_some_and(|a| a.values.contains(&key));
        Self {
            board_only: has("board_only"),
            dnp: has("dnp") || part.field("dnp") == "yes",
            exclude_bom: has("exclude_from_bom"),
            exclude_pos: has("exclude_from_pos_files"),
        }
    }
}

pub fn run(d: &Design) -> Result<Value> {
    let path = d.board.as_ref().ok_or_else(|| invalid("Select a PCB"))?;
    let pcb = Node::parse(&d.files[path])?;
    let mut checks = Vec::new();
    let mut rows = Vec::new();
    let mut refs = BTreeMap::new();
    let mut duplicate = BTreeSet::new();
    for part in pcb.all("footprint") {
        let r = part.prop("Reference");
        let flags = FootprintFlags::read(part);
        if flags.dnp || flags.exclude_pos {
            continue;
        }
        if r.is_empty() || refs.insert(r, part).is_some() {
            duplicate.insert(r);
        }
    }
    if !duplicate.is_empty() {
        return Err(invalid("Missing or duplicate placement references"));
    }
    let mut rotation = false;
    let pos = path.with_file_name("placement.csv");
    if let Some(text) = d.files.get(&pos) {
        let mut reader = csv::Reader::from_reader(text.as_bytes());
        let header = reader
            .headers()
            .map_err(|_| invalid("Invalid placement header"))?;
        let index = |name: &str| {
            header
                .iter()
                .position(|v| v == name)
                .ok_or_else(|| invalid("Use a KiCad mm placement CSV"))
        };
        let (i, x, y, side) = (
            index("Ref")?,
            index("PosX")?,
            index("PosY")?,
            index("Side")?,
        );
        let rot = header.iter().position(|name| name == "Rot");
        rotation = rot.is_some();
        let mut seen = BTreeSet::new();
        for row in reader.records() {
            let row = row.map_err(|_| invalid("Malformed placement row"))?;
            let r = &row[i];
            if !seen.insert(r.to_owned()) {
                rows.push(json!(["duplicate", r]));
                continue;
            }
            let Some(part) = refs.get(r) else {
                rows.push(json!(["unexpected", r]));
                continue;
            };
            let want = match part.field("layer") {
                "F.Cu" => "top",
                "B.Cu" => "bottom",
                _ => "unknown",
            };
            if row.get(side) != Some(want) {
                rows.push(json!(["placement side", r, &row[side], want]))
            }
            if let Some(col) = rot {
                let degrees = part.rotation()?.to_degrees();
                if !row[col].parse::<f64>().is_ok_and(|n| {
                    let diff = (n - degrees).rem_euclid(360.);
                    diff.min(360. - diff) <= 0.01 && diff.is_finite()
                }) {
                    rows.push(json!([
                        "placement rotation",
                        r,
                        &row[col],
                        format!("{degrees:.4}")
                    ]));
                }
            }
            let [a, b] = part.xy("at")?;
            for (col, v, axis) in [(x, a, "X"), (y, -b, "Y")] {
                if !row[col].parse::<f64>().is_ok_and(|n| (n - v).abs() <= 0.01) {
                    rows.push(json!([
                        "placement coordinate",
                        r,
                        axis,
                        &row[col],
                        format!("{v:.4}")
                    ]))
                }
            }
        }
        for r in refs.keys().filter(|r| !seen.contains(**r)) {
            rows.push(json!(["missing", r]))
        }
        checks.push(json!([
            "Placement",
            if refs.is_empty() {
                "incomplete"
            } else if rows.is_empty() {
                "clear"
            } else {
                "findings"
            },
            rows.len()
        ]));
    } else {
        checks.push(json!(["Placement", "skipped"]));
    }
    let key = path.with_extension("factory.json");
    let Some(text) = d.files.get(&key) else {
        checks.push(json!(["DFM", "skipped"]));
        checks.push(json!(["MPN", "skipped"]));
        return Ok(json!({"rows":rows,"checks":checks,"placementRotation":rotation,"profile":key}));
    };
    let profile: Profile = serde_json::from_str(text)?;
    if !(0.001..=10.).contains(&profile.min_drill)
        || !(0.001..=10.).contains(&profile.min_trace)
        || profile.source.trim().is_empty()
        || chrono::NaiveDate::parse_from_str(&profile.date, "%Y-%m-%d").is_err()
        || profile.max_length.values().any(|v| *v <= 0.)
    {
        return Err(invalid("Invalid process dimensions, date or source"));
    }
    let start = rows.len();
    let mut lengths = BTreeMap::<&str, f64>::new();
    let names = pcb
        .all("net")
        .map(|n| (n.val(1), n.val(2)))
        .collect::<BTreeMap<_, _>>();
    for track in pcb.all("segment").chain(pcb.all("arc")) {
        let width = track.get("width").ok_or_else(sexpr::bad)?.num(1)?;
        let net = track.field("net");
        let net = names.get(net).copied().unwrap_or(net);
        let [a, b] = track.xy("start")?;
        let [x, y] = track.xy("end")?;
        if width < profile.min_trace {
            rows.push(json!([
                "trace",
                net,
                format!("{width} < {} mm", profile.min_trace),
                format!("({a}, {b})")
            ]));
        }
        if track.tag() == "arc" {
            rows.push(json!(["length excludes arc", net]));
            continue;
        }
        *lengths.entry(net).or_default() += (a - x).hypot(b - y);
    }
    for (name, limit) in &profile.max_length {
        if let Some(v) = lengths.get(name.as_str()) {
            if v > limit {
                rows.push(json!([
                    "copper length",
                    name,
                    format!("{v:.3} > {limit} mm")
                ]))
            }
        } else {
            rows.push(json!(["no straight track", name]))
        }
    }
    for n in pcb
        .all("via")
        .chain(pcb.all("footprint").flat_map(|p| p.all("pad")))
    {
        if let Some(drill) = n.get("drill") {
            let diameter = if drill.val(1) == "oval" {
                drill.num(2)?.min(drill.num(3)?)
            } else {
                drill.num(1)?
            };
            if diameter < profile.min_drill {
                rows.push(json!([
                    "drill",
                    n.field("uuid"),
                    format!("{diameter} < {} mm", profile.min_drill)
                ]))
            }
        }
    }
    checks.push(json!([
        "DFM",
        if rows.len() > start {
            "findings"
        } else {
            "clear"
        },
        rows.len() - start
    ]));
    let start = rows.len();
    let mut needed = BTreeMap::<String, BTreeSet<String>>::new();
    for page in &d.pages {
        let sch = Node::parse(&d.files[Path::new(page["path"].as_str().unwrap())])?;
        for s in sch.all("symbol") {
            let r = s.prop("Reference");
            if r.starts_with('#') || s.field("dnp") == "yes" || s.field("in_bom") == "no" {
                continue;
            }
            let mpn = s.prop("MPN");
            if matches!(mpn, "" | "~") {
                rows.push(json!(["missing MPN", r]));
                continue;
            }
            needed.entry(mpn.into()).or_default().insert(r.into());
        }
    }
    for (mpn, parts) in &needed {
        let qty = parts.len() as u64;
        let Some(stock) = profile.stock.get(mpn) else {
            rows.push(json!(["unknown stock", mpn, qty.to_string()]));
            continue;
        };
        if stock.available < qty || stock.lifecycle != "active" {
            rows.push(json!([
                mpn,
                stock.lifecycle,
                format!("{} / {qty}", stock.available),
                parts.iter().cloned().collect::<Vec<_>>().join(", ")
            ]));
        }
    }
    checks.push(json!([
        "MPN",
        if needed.is_empty() || !d.issues.is_empty() || d.pages.len() > 1 {
            "incomplete"
        } else if rows.len() > start {
            "findings"
        } else {
            "clear"
        },
        rows.len() - start
    ]));
    Ok(
        json!({"rows":rows,"checks":checks,"placementRotation":rotation,"profile":key,"origin":profile.source,"asOf":profile.date,"scope":"Local snapshot, single board quantity. Straight track sums exclude vias and arcs. Placement assumes absolute KiCad mm, Y inverted. Rot is compared modulo 360 when provided. Verify machine conventions and polarity separately."}),
    )
}
