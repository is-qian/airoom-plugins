use super::*;
use sexpr::Node;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    refs: Vec<String>,
    value: Option<String>,
    mpn: Option<String>,
    manufacturer: Option<String>,
    lcsc: Option<String>,
    footprint: Option<String>,
    dnp: Option<bool>,
}

fn valid(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 160
        && s == s.trim()
        && !s.chars().any(char::is_control)
        && !s.contains(['"', '\\', '$'])
}

pub(super) fn plan(d: &Design, input: &Value, verify: bool) -> Result<Value> {
    let b: Batch = serde_json::from_value(input.clone())?;
    let refs = b.refs.iter().map(String::as_str).collect::<BTreeSet<_>>();
    if !(1..=32).contains(&refs.len())
        || refs.len() != b.refs.len()
        || refs.iter().any(|r| {
            r.is_empty()
                || r.len() > 64
                || !r
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
        })
    {
        return Err(invalid("Select 1–32 unique annotated BOM references"));
    }
    if b.lcsc
        .as_deref()
        .is_some_and(|s| !components::lcsc::valid_id(s))
    {
        return Err(invalid("Invalid LCSC number"));
    }
    let mut fields = json!({});
    let mut op = json!({});
    for (key, value) in [
        ("MPN", b.mpn),
        ("LCSC Part", b.lcsc),
        ("Manufacturer", b.manufacturer),
    ] {
        if let Some(v) = value {
            if !valid(&v) {
                return Err(invalid("Invalid BOM field"));
            }
            fields[key] = json!(v);
        }
    }
    if fields != json!({}) {
        op["fields"] = fields.clone()
    }
    if let Some(value) = b.value {
        if !valid(&value) {
            return Err(invalid("Invalid part value"));
        }
        op["value"] = json!(value);
    }
    if let Some(fp) = b.footprint {
        if !valid(&fp)
            || !fp.split_once(':').is_some_and(|(lib, name)| {
                !lib.is_empty() && !name.is_empty() && !name.contains(':')
            })
            || fp.contains('/')
        {
            return Err(invalid("Use Library:Footprint"));
        }
        op["footprint"] = json!(fp);
    }
    if let Some(dnp) = b.dnp {
        op["dnp"] = json!(dnp)
    }
    if op == json!({}) {
        return Err(invalid("No BOM changes requested"));
    }
    let mut plan = json!({});
    for board in [false, true] {
        let mut seen = BTreeSet::new();
        let mut ops = vec![];
        let pages = if board {
            let Some(path) = d.board.as_deref() else {
                continue;
            };
            vec![(path, "")]
        } else {
            d.pages
                .iter()
                .map(|p| {
                    (
                        Path::new(p["path"].as_str().unwrap()),
                        p["name"].as_str().unwrap(),
                    )
                })
                .collect()
        };
        for (path, sheet) in pages {
            let parsed = Node::parse(&d.files[path])?;
            for part in parsed.all(if board { "footprint" } else { "symbol" }) {
                let r = part.prop("Reference");
                if !refs.contains(r) {
                    continue;
                }
                if !seen.insert(r)
                    || (!board && part.field("in_bom") == "no")
                    || (board && production::FootprintFlags::read(part).board_only)
                {
                    return Err(invalid(
                        "Ambiguous, excluded or mechanical part. Inspect native operations first",
                    ));
                }
                if verify {
                    let fp = if board {
                        part.val(1)
                    } else {
                        part.prop("Footprint")
                    };
                    let dnp = if board {
                        production::FootprintFlags::read(part).dnp
                    } else {
                        part.field("dnp") == "yes"
                    };
                    if op["value"]
                        .as_str()
                        .is_some_and(|v| v != part.prop("Value"))
                        || op["footprint"].as_str().is_some_and(|v| v != fp)
                        || b.dnp.is_some_and(|v| v != dnp)
                        || fields
                            .as_object()
                            .unwrap()
                            .iter()
                            .any(|(k, v)| part.prop(k) != v.as_str().unwrap())
                    {
                        return Err(invalid(&format!(
                            "{r}: saved BOM fields differ from requested changes"
                        )));
                    }
                }
                let mut change = op.clone();
                change["set"] = json!(r);
                if !sheet.is_empty() {
                    change["sheet"] = json!(sheet)
                }
                ops.push(change);
            }
        }
        if seen != refs {
            return Err(invalid("Expected one schematic symbol and a matching footprint on an existing board for every selected reference"));
        }
        plan[if board { "board" } else { "schematic" }] = json!(ops);
    }
    Ok(plan)
}
