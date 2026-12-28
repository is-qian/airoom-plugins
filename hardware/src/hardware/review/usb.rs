use super::{netlist::Circuit, *};
use std::sync::LazyLock;

const SOURCE: &str = "ST AN5225 · passive sink · 5.1 kΩ nominal";

fn ohms(value: &str) -> Option<f64> {
    static RESISTOR: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^([0-9]+)(?:\.([0-9]+))?\s*([kKRr]?)([0-9]*)\s*(?:Ω|[oO]hm[sS]?)?$")
            .unwrap()
    });
    let m = RESISTOR.captures(value.trim())?;
    if !m[4].is_empty() && (m.get(2).is_some() || m[3].is_empty()) {
        return None;
    }
    let fraction = m.get(2).map_or(&m[4], |f| f.as_str());
    let scale = if matches!(&m[3], "k" | "K") {
        1000.
    } else {
        1.
    };
    let n = format!("{}.{fraction}", &m[1]).parse::<f64>().ok()? * scale;
    n.is_finite().then_some(n)
}

pub(super) fn screen(c: &Circuit) -> Result<Value> {
    let mut ports = vec![];
    let mut rows = vec![];
    for (&r, p) in &c.parts {
        if !p.fitted || !p.kind.starts_with("USB_C_Receptacle") {
            continue;
        }
        if ports.len() >= 32 || rows.len() >= 256 {
            return Err(invalid("Too many USB-C ports or findings"));
        }
        if p.kind != "USB_C_Receptacle_PowerOnly_6P" {
            rows.push(json!(["unverified", "usb.symbol", r, p.kind]));
            continue;
        }
        let (g, v) = (p.net("A12"), p.net("A9"));
        let (a, b) = (p.net("A5"), p.net("B5"));
        let grounds = [g, p.net("B12")];
        let supply = [v, p.net("B9")];
        for (pins, pair) in [("A12/B12", grounds), ("A9/B9", supply)] {
            if pair[0] != pair[1] || !c.populated.contains(pair[0]) {
                rows.push(json!(["unverified", "usb.rail", r, pins, pair[0], pair[1]]));
            }
        }
        if let Some(net) = supply.iter().find(|n| !n.is_empty() && grounds.contains(n)) {
            rows.push(json!(["error", "usb.short", r, "VBUS/GND", net]));
        } else if supply.iter().any(|n| c.grounded.contains(n)) || !c.grounded.contains(g) {
            rows.push(json!(["unverified", "usb.polarity", r, "VBUS/GND", v, g]));
        }
        if !a.is_empty() && a == b {
            rows.push(json!(["error", "usb.shared", r, "A5/B5", a]));
        }
        let mut cc = vec![];
        for (pin, net) in [("A5", a), ("B5", b)] {
            let mut pulls = vec![];
            let mut other = vec![];
            let short = !net.is_empty() && (grounds.contains(&net) || supply.contains(&net));
            if !net.is_empty() && !short {
                for (&id, part) in &c.parts {
                    if !part.fitted || id == r || !part.pins.values().any(|&n| n == net) {
                        continue;
                    }
                    if matches!(part.kind, "R" | "R_Small") && part.bridges(net, g) {
                        pulls.push(json!({"ref":id,"value":part.value,"ohms":ohms(part.value)}));
                    } else {
                        other.push(id);
                    }
                    if pulls.len() + other.len() > 32 {
                        return Err(invalid("Too many devices on USB-C CC line"));
                    }
                }
            }
            if short {
                rows.push(json!(["error", "usb.short", r, pin, net]));
            } else if !other.is_empty() || g.is_empty() || g != grounds[1] {
                rows.push(json!([
                    "unverified",
                    "usb.role",
                    r,
                    pin,
                    net,
                    other.join(", "),
                    SOURCE
                ]));
            } else if pulls.len() != 1 {
                rows.push(json!([
                    "unverified",
                    "usb.rd",
                    r,
                    pin,
                    net,
                    pulls.len().to_string(),
                    SOURCE
                ]));
            } else {
                let res = &pulls[0];
                let measured = res["ohms"].as_f64();
                if !measured.is_some_and(|n| (n - 5100.).abs() < 1e-6) {
                    rows.push(json!([
                        if measured.is_some() {
                            "warning"
                        } else {
                            "unverified"
                        },
                        "usb.value",
                        r,
                        pin,
                        net,
                        res["ref"],
                        res["value"],
                        SOURCE
                    ]));
                }
            }
            cc.push(json!({"pin":pin,"net":net,"pulls":pulls,"other":other}));
        }
        ports.push(json!({"ref":r,"cc":cc,"ground":grounds,"vbus":supply}));
    }
    let status = if rows.iter().any(|r| r[0] == "unverified") {
        "incomplete"
    } else if !rows.is_empty() {
        "findings"
    } else if ports.is_empty() {
        "not_applicable"
    } else {
        "screened"
    };
    Ok(json!({"ports":ports,"rows":rows,"status":status}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<export><components>
        <comp ref="J1"><libsource part="USB_C_Receptacle_PowerOnly_6P"/></comp>
        <comp ref="R2"><value>5K1</value><libsource part="R"/></comp>
        <comp ref="R3"><value>5100</value><libsource part="R_Small"/></comp>
        <comp ref="U2"/>
        </components><nets>
        <net name="A"><node ref="J1" pin="A5"/><node ref="R2" pin="1"/></net>
        <net name="B"><node ref="J1" pin="B5"/><node ref="R3" pin="1"/></net>
        <net name="GND"><node ref="J1" pin="A12"/><node ref="J1" pin="B12"/><node ref="R2" pin="2"/><node ref="R3" pin="2"/></net>
        <net name="VBUS"><node ref="J1" pin="A9"/><node ref="J1" pin="B9"/><node ref="U2" pin="1"/></net>
        </nets></export>"#;
    fn audit(xml: &str) -> Value {
        let doc = roxmltree::Document::parse(xml).unwrap();
        screen(&netlist::read(&doc).unwrap()).unwrap()
    }
    #[test]
    fn passive_only_and_unambiguous_values() {
        for value in ["5.1k", "5K1", "5100 Ω", "5.10 kOhm", "5100R"] {
            assert_eq!(ohms(value), Some(5100.));
        }
        for value in ["DNP", "5.1k1", "5M1", "5.1k 1%"] {
            assert_eq!(ohms(value), None);
        }
        let r = audit(XML);
        assert_eq!(r["status"], "screened");
        assert_eq!(r["ports"][0]["cc"][1]["pulls"][0]["ohms"], 5100.);
        for (old, new, rule) in [
            ("5K1", "51K", "usb.value"),
            ("5100", "unknown", "usb.value"),
            (
                "<value>5K1",
                r#"<property name="dnp"/><value>5K1"#,
                "usb.rd",
            ),
            ("_PowerOnly_6P", "_USB2.0", "usb.symbol"),
            ("part=\"R\"", "part=\"CC_Controller\"", "usb.role"),
            (r#"<node ref="J1" pin="B9"/>"#, "", "usb.rail"),
        ] {
            let r = audit(&XML.replace(old, new));
            assert_eq!(r["rows"][0][1], rule, "{r}");
            assert_eq!(
                r["rows"][0][0],
                if new == "51K" {
                    "warning"
                } else {
                    "unverified"
                }
            );
        }
    }
    #[test]
    fn ground_short_survives_large_return_net() {
        let mut xml = XML.replace(r#"<node ref="J1" pin="A5"/>"#, "");
        for i in 3..50 {
            xml = xml
                .replace(
                    "</components>",
                    &format!(r#"<comp ref="U{i}"/></components>"#),
                )
                .replace(
                    r#"<net name="GND">"#,
                    &format!(r#"<net name="GND"><node ref="U{i}" pin="1"/>"#),
                );
        }
        xml = xml.replace(
            r#"<net name="GND">"#,
            r#"<net name="GND"><node ref="J1" pin="A5"/>"#,
        );
        assert_eq!(audit(&xml)["rows"][0][1], "usb.short");
    }
    #[test]
    fn direct_shorts_are_errors() {
        for (from, to, rule) in [
            ("B5", "A", "usb.shared"),
            ("B5", "VBUS", "usb.short"),
            ("B9", "GND", "usb.short"),
        ] {
            let pin = format!(r#"<node ref="J1" pin="{from}"/>"#);
            let start = format!(r#"<net name="{to}">"#);
            let r = audit(
                &XML.replace(&pin, "")
                    .replace(&start, &format!("{start}{pin}")),
            );
            assert!(
                r["rows"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|row| row[0] == "error" && row[1] == rule),
                "{r}"
            );
        }
    }
}
