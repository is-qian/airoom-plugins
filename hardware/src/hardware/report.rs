use super::*;

fn bad() -> AiRoomError {
    invalid("Incomplete or unsupported KiCad report")
}

pub fn bom(text: &str) -> Result<Value> {
    let mut csv = csv::Reader::from_reader(text.as_bytes());
    let columns = csv
        .headers()
        .map_err(|_| bad())?
        .iter()
        .map(String::from)
        .collect::<Vec<_>>();
    if columns.is_empty() {
        return Err(bad());
    }
    let rows = csv
        .records()
        .map(|r| {
            r.map(|row| row.iter().map(String::from).collect::<Vec<_>>())
                .map_err(|_| bad())
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(json!({"columns":columns,"rows":rows}))
}

pub fn netlist(text: &str) -> Result<Value> {
    Ok(netlist_with_flags(text)?.0)
}

#[derive(Default)]
pub(super) struct NetlistFlags {
    pub dnp: std::collections::BTreeSet<String>,
    pub exclude_bom: std::collections::BTreeSet<String>,
}

pub(super) fn netlist_with_flags(text: &str) -> Result<(Value, NetlistFlags)> {
    let mut flags = NetlistFlags::default();
    let doc = roxmltree::Document::parse(text).map_err(|_| bad())?;
    let root = doc.root_element();
    if !root.has_tag_name("export") {
        return Err(bad());
    }
    let mut rows = Vec::new();
    let comps = root
        .children()
        .find(|n| n.has_tag_name("components"))
        .ok_or_else(bad)?;
    for c in comps.children().filter(|n| n.has_tag_name("comp")) {
        let field = |name: &str| {
            c.children()
                .find(|n| n.has_tag_name(name))
                .and_then(|n| n.text())
                .unwrap_or("")
        };
        let sheet = c
            .children()
            .find(|n| n.has_tag_name("sheetpath"))
            .and_then(|n| n.attribute("names"))
            .unwrap_or("");
        let reference = c.attribute("ref").ok_or_else(bad)?;
        for prop in c.children().filter(|n| n.has_tag_name("property")) {
            match prop.attribute("name") {
                Some("dnp") => {
                    flags.dnp.insert(reference.into());
                }
                Some("exclude_from_bom") => {
                    flags.exclude_bom.insert(reference.into());
                }
                _ => {}
            }
        }
        rows.push(json!([
            "component",
            reference,
            field("value"),
            field("footprint"),
            sheet
        ]));
    }
    let count = rows.len();
    let nets = root
        .children()
        .find(|n| n.has_tag_name("nets"))
        .ok_or_else(bad)?;
    for net in nets.children().filter(|n| n.has_tag_name("net")) {
        let mut pins = vec![];
        for pin in net.children().filter(|n| n.has_tag_name("node")) {
            pins.push(format!(
                "{}.{}",
                pin.attribute("ref").ok_or_else(bad)?,
                pin.attribute("pin").ok_or_else(bad)?
            ));
        }
        rows.push(json!([
            "net",
            net.attribute("name").ok_or_else(bad)?,
            pins.join(" · ")
        ]));
    }
    Ok((
        json!({"components":count,"nets":rows.len()-count,"rows":rows}),
        flags,
    ))
}

#[cfg(test)]
pub fn check(text: &str, erc: bool, pages: usize) -> Result<Value> {
    parse_check(text, erc, pages, false)
}

pub fn parse_check(text: &str, erc: bool, pages: usize, parity: bool) -> Result<Value> {
    let doc: Value = serde_json::from_str(text)?;
    let schema = if erc { "erc" } else { "drc" };
    if doc["$schema"] != format!("https://schemas.kicad.org/{schema}.v1.json")
        || !["error", "warning", "exclusion"].iter().all(|s| {
            doc["included_severities"]
                .as_array()
                .is_some_and(|a| a.iter().any(|v| v == s))
        })
    {
        return Err(bad());
    }
    let mut rows = Vec::new();
    let (mut errors, mut warnings, mut excluded) = (0, 0, 0);
    let mut add = |group: &str, items: &Value| -> Result<()> {
        for entry in items.as_array().ok_or_else(bad)? {
            let severity = entry["severity"].as_str().ok_or_else(bad)?;
            match severity {
                "error" => errors += 1,
                "warning" => warnings += 1,
                "exclusion" => excluded += 1,
                _ => return Err(bad()),
            }
            let details = entry["items"]
                .as_array()
                .ok_or_else(bad)?
                .iter()
                .map(|v| v["description"].as_str().ok_or_else(bad))
                .collect::<Result<Vec<_>>>()?;
            let mut objects = entry["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| {
                    if let Some(id) = v["uuid"].as_str().filter(|s| !s.is_empty()) {
                        id.to_owned()
                    } else {
                        v["description"].to_string()
                    }
                })
                .collect::<Vec<_>>();
            objects.sort();
            let positions = entry["items"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|v| {
                    Some(format!(
                        "({:.3}, {:.3})",
                        v["pos"]["x"].as_f64()?,
                        v["pos"]["y"].as_f64()?
                    ))
                })
                .collect::<Vec<_>>();
            use sha2::{Digest, Sha256};
            let id = json!([
                schema,
                group,
                entry["type"],
                objects,
                if objects.is_empty() {
                    &entry["description"]
                } else {
                    &Value::Null
                }
            ]);
            let digest = format!("{:x}", Sha256::digest(id.to_string()));
            rows.push(json!([
                severity,
                group,
                entry["type"].as_str().ok_or_else(bad)?,
                entry["description"].as_str().ok_or_else(bad)?,
                details.join(" · "),
                positions.join(" "),
                format!("#{}", &digest[..12])
            ]));
        }
        Ok(())
    };
    if erc {
        let sheets = doc["sheets"].as_array().ok_or_else(bad)?;
        if sheets.len() != pages || pages == 0 {
            return Err(bad());
        }
        for sheet in sheets {
            add(
                sheet["path"].as_str().ok_or_else(bad)?,
                &sheet["violations"],
            )?;
        }
    } else {
        if parity {
            add("schematic_parity", &doc["schematic_parity"])?;
        }
        for key in ["violations", "unconnected_items"] {
            add(key, &doc[key])?;
        }
    }
    Ok(
        json!({"errors":errors,"warnings":warnings,"excluded":excluded,"rows":rows,"schematic_parity_checked":parity}),
    )
}
