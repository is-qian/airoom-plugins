use super::*;

pub(in crate::hardware) async fn run(
    design: Design,
    xml: Value,
    reference: String,
) -> Result<Value> {
    let mut report = tokio::task::spawn_blocking(move || {
        let text = xml["xml"].as_str().ok_or_else(sexpr::bad)?;
        let db = library_index::Index::open()?;
        let pcb = design.board.as_ref().map(|p| design.files[p].as_str());
        let mut report = scan(
            text,
            pcb,
            Some(Selection::Review(&reference)),
            &db,
            Some(&design),
        )?;
        report["skippedLibraries"] = xml["skippedLibraries"].clone();
        Ok::<_, AiRoomError>(report)
    })
    .await
    .map_err(|_| invalid("Cannot review component"))??;
    let source = documents::find(report["mpn"].as_str().unwrap_or(""), "pdf");
    let mut excerpts = Vec::new();
    let mut table = Value::Null;
    let status = match source {
        None => "unregistered",
        Some(s) if s.sha256.is_none() => "link_only",
        Some(s) => match s.cached() {
            None => "missing_or_invalid",
            Some(bytes) => match documents::extract(bytes).await {
                Ok(text) => {
                    table = review::read_limits(
                        report["mpn"].as_str().unwrap_or(""),
                        s.sha256.as_deref(),
                        &text,
                    );
                    excerpts = topics(&text);
                    if excerpts.is_empty() {
                        "no_hits"
                    } else {
                        "page_leads"
                    }
                }
                Err(_) => "extraction_failed",
            },
        },
    };
    report["pdfTable"] = table;
    report["supplyLimits"] = review::supply_limits(report["mpn"].as_str().unwrap_or(""));
    report["pdf"] = source.map(|s| s.describe()).unwrap_or(Value::Null);
    report["pdfStatus"] = json!(status);
    report["excerpts"] = json!(excerpts);
    Ok(report)
}

pub(super) fn assess(doc: &roxmltree::Document, part: &Value, pins: &Value) -> Result<Value> {
    let reference = part[0].as_str().ok_or_else(sexpr::bad)?;
    let mut nets = BTreeMap::new();
    for net in doc.descendants().filter(|n| n.has_tag_name("net")) {
        let nodes = || net.children().filter(|n| n.has_tag_name("node"));
        let count = nodes().count();
        for node in nodes().filter(|n| n.attribute("ref") == Some(reference)) {
            let pin = node.attribute("pin").ok_or_else(sexpr::bad)?;
            let info = (
                net.attribute("name").unwrap_or(""),
                node.attribute("pintype").unwrap_or(""),
                count,
            );
            if nets.insert(pin, info).is_some() {
                return Err(invalid("Ambiguous pin net"));
            }
        }
    }
    let mut attention = 0;
    let mut rows = Vec::new();
    for row in pins["rows"].as_array().ok_or_else(sexpr::bad)? {
        let (net, kind, n) = nets
            .get(row[0].as_str().ok_or_else(sexpr::bad)?)
            .copied()
            .unwrap_or_default();
        let connection = if n == 0 {
            "no_net_record"
        } else if n == 1 && kind.starts_with("power_in") {
            "single_power_pin"
        } else if n == 1 {
            "single_endpoint"
        } else {
            "multiple_endpoints"
        };
        if matches!(connection, "single_power_pin" | "no_net_record")
            || !matches!(row[4].as_str(), Some("matched" | "no_vendor_data"))
        {
            attention += 1
        }
        rows.push(json!([
            row[0], row[1], row[2], row[3], row[4], net, kind, connection
        ]));
    }
    Ok(
        json!({"ref":reference,"value":part[1],"mpn":part[2],"footprint":part[3],"symbol":part[4],
        "candidate":part[7],"notes":part[8],"sheetLink":part[6],"vendorMatched":pins["vendorMatched"],
        "pinSource":pins["source"],"attention":attention,"pinCount":rows.len(),
        "columns":["Pin","Symbol","Pad","Vendor","Result","Net","Type","Connectivity"],"rows":rows,
        "scope":"Schematic endpoints and pin identities only. PDF leads require independent review. No electrical verdict."}),
    )
}

fn topics(text: &str) -> Vec<Value> {
    let terms: &[(&str, &[&str])] = &[
        (
            "operating",
            &[
                "recommended operating",
                "operating conditions",
                "operating voltage",
            ],
        ),
        ("absolute", &["absolute maximum", "absolute max."]),
        (
            "pins",
            &[
                "pin assignment",
                "pin description",
                "pin configuration",
                "pinout",
                "pin functions",
            ],
        ),
        (
            "application",
            &[
                "typical application",
                "application circuit",
                "application information",
                "decoupling",
                "bypass capacitor",
            ],
        ),
        (
            "package",
            &[
                "package information",
                "package dimensions",
                "mechanical data",
                "package outline",
            ],
        ),
    ];
    let mut found = BTreeSet::new();
    let mut result = Vec::new();
    for (i, page) in text.split_terminator('\x0c').enumerate() {
        for raw in page.lines() {
            let clean = raw
                .replace('\u{200b}', "")
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            let line = clean.to_ascii_lowercase();
            if line.contains("...") || line.contains(". . .") {
                continue;
            }
            for &(key, words) in terms {
                if !found.contains(key) && words.iter().any(|w| line.contains(w)) {
                    result.push(json!({"topic":key,"page":i+1,"line":clean.chars().take(220).collect::<String>()}));
                    found.insert(key);
                }
            }
            if found.len() == terms.len() {
                return result;
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn headings_are_distinct_from_limits_and_contents() {
        let hits=topics("Absolute maximum . . . 14\x0cRecommended operating conditions\nPin functions\x0cAbsolute maximum ratings\nPin functions");
        assert_eq!(hits.len(), 3);
        assert_eq!(hits[0]["page"], 2);
        assert_eq!(hits[2]["topic"], "absolute");
        assert_eq!(hits[2]["page"], 3);
    }
    #[test]
    fn single_power_and_missing_nets_need_review() {
        let xml = r#"<nets><net name="VDD"><node ref="U1" pin="1" pintype="power_in"/></net><net name="B"><node ref="U10" pin="2"/></net></nets>"#;
        let part = json!(["U1", "MCU", "", "", "", "", "", "TEST", "missing_mpn"]);
        let pins =
            json!({"rows":[["1","VDD","1","","no_vendor_data"],["2","A","2","","no_vendor_data"]]});
        let r = assess(&roxmltree::Document::parse(xml).unwrap(), &part, &pins).unwrap();
        assert_eq!(r["attention"], 2);
        assert_eq!(r["rows"][0][7], "single_power_pin");
        assert_eq!(r["rows"][1][7], "no_net_record");
        assert_eq!(r["mpn"], "");
        let duplicate = xml.replace("U10", "U1").replace("pin=\"2\"", "pin=\"1\"");
        assert!(assess(
            &roxmltree::Document::parse(&duplicate).unwrap(),
            &part,
            &pins
        )
        .is_err());
    }
}
