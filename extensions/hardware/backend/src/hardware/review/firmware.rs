use super::{netlist::Circuit, *};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    #[serde(rename = "ref")]
    reference: String,
    ioc: String,
    #[serde(default)]
    expected: BTreeMap<String, String>,
}

fn gpio(name: &str) -> Option<&str> {
    let name = name.split([' ', '(', '-', '/']).next()?;
    let b = name.as_bytes();
    if !(3..=4).contains(&b.len())
        || b[0] != b'P'
        || !matches!(b[1], b'A'..=b'K')
        || !b[2..].iter().all(u8::is_ascii_digit)
    {
        return None;
    }
    let n = name[2..].parse::<u8>().ok()?;
    (n <= 15 && (n >= 10 || b.len() == 3)).then_some(name)
}

#[derive(Default)]
struct Config<'a> {
    fields: BTreeMap<&'a str, &'a str>,
    pins: BTreeMap<&'a str, BTreeMap<&'a str, &'a str>>,
}
fn parse(text: &str) -> Result<Config<'_>> {
    let mut cfg = Config::default();
    if text.len() > 262144 {
        return Err(invalid("Select a CubeMX snapshot up to 256 KiB"));
    }
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, value)) = line.trim().split_once('=') else {
            continue;
        };
        let key = key.trim();
        let value = value.trim();
        let (map, key) = if matches!(key, "Mcu.Name" | "Mcu.CPN" | "Mcu.Package") {
            (&mut cfg.fields, key)
        } else if let Some((port, field @ ("Signal" | "GPIO_Label"))) = key.rsplit_once('.') {
            let Some(pin) = gpio(port) else { continue };
            (cfg.pins.entry(pin).or_default(), field)
        } else {
            continue;
        };
        if value.len() > 128 || value.is_empty() || map.insert(key, value).is_some() {
            return Err(invalid("Duplicate or invalid CubeMX MCU or pin assignment"));
        }
    }
    if !cfg.pins.values().any(|p| p.contains_key("Signal")) {
        return Err(invalid("Missing CubeMX GPIO Signal assignments"));
    }
    Ok(cfg)
}

pub(super) fn screen(c: &Circuit, input: &Value) -> Result<Value> {
    let Input {
        reference,
        ioc,
        expected,
    } = serde_json::from_value(input.clone())?;
    let cfg = parse(&ioc)?;
    if expected.len() > 176
        || expected.iter().any(|(k, v)| {
            k.trim().is_empty() || k.len() > 128 || v.trim().is_empty() || v.len() > 128
        })
    {
        return Err(invalid(
            "Expected exact schematic net to CubeMX Signal mapping",
        ));
    }
    let part = c
        .parts
        .get(reference.as_str())
        .filter(|p| p.fitted)
        .ok_or_else(|| invalid("Select a fitted STM32 reference"))?;
    let mpn = if matches!(part.mpn, "" | "~") {
        part.value
    } else {
        part.mpn
    };
    if !mpn.starts_with("STM32") {
        return Err(invalid("Select an STM32 part"));
    }
    let mut rows = vec![];
    let field = |k: &str| cfg.fields.get(k).copied().unwrap_or("");
    let cpn = field("Mcu.CPN");
    let name = field("Mcu.Name");
    let package = field("Mcu.Package");
    let footprint = part
        .footprint
        .split('_')
        .next()
        .unwrap_or("")
        .replace('-', "");
    let id = if cpn.is_empty() { name } else { cpn };
    let wildcard = |s: &str| s.ends_with(['x', 'X']) || s.contains(['(', ')']);
    let mismatch =
        |a: &str, b: &str| !a.is_empty() && !b.is_empty() && !wildcard(a) && !wildcard(b) && a != b;
    if mismatch(id, mpn) || mismatch(package, &footprint) {
        rows.push(json!([
            "error",
            "ioc.device",
            reference,
            mpn,
            id,
            footprint,
            package
        ]));
    } else if id != mpn || package.is_empty() || footprint.is_empty() || wildcard(id) {
        rows.push(json!([
            "unverified",
            "ioc.identity",
            reference,
            mpn,
            id,
            footprint,
            package
        ]));
    }
    let mut connected = BTreeMap::new();
    for (&number, &function) in &part.functions {
        let function = function
            .strip_suffix(&format!("_{number}"))
            .unwrap_or(function);
        if let Some(port) = gpio(function) {
            if connected.insert(port, (number, part.net(number))).is_some() {
                return Err(invalid("Ambiguous STM32 pin functions"));
            }
        }
    }
    let mut pins = vec![];
    let mut seen = BTreeSet::new();
    for pin in cfg
        .pins
        .keys()
        .chain(connected.keys())
        .copied()
        .collect::<BTreeSet<_>>()
    {
        let (number, net) = connected.get(pin).copied().unwrap_or_default();
        let property = |k: &str| {
            cfg.pins
                .get(pin)
                .and_then(|m| m.get(k))
                .copied()
                .unwrap_or("")
        };
        let signal = property("Signal");
        let label = property("GPIO_Label");
        let required = expected.get(net).map_or("", String::as_str);
        let tail = net.rsplit('/').next().unwrap_or("");
        let debug = match tail {
            "SWDIO" => Some("SYS_JTMS-SWDIO"),
            "SWCLK" => Some("SYS_JTCK-SWCLK"),
            _ => None,
        };
        let target = if required.is_empty() {
            debug.unwrap_or("")
        } else {
            required
        };
        let mut status = "matched";
        let mut issue = |level: &'static str, kind: &str, want: &str| {
            if status != "error" {
                status = level
            }
            rows.push(json!([
                level, kind, reference, number, pin, net, signal, label, want
            ]));
        };
        if !required.is_empty() {
            seen.insert(net);
        }
        if net.is_empty() || net.starts_with("unconnected-") {
            if signal.is_empty() && required.is_empty() {
                continue;
            }
            issue("unverified", "ioc.open", "");
        } else if signal.is_empty() {
            issue(
                if required.is_empty() {
                    "unverified"
                } else {
                    "error"
                },
                "ioc.missing",
                required,
            );
        } else {
            if !required.is_empty() && signal != required {
                issue("error", "ioc.signal", required)
            }
            if let Some(want) = debug {
                if signal != want {
                    issue("warning", "ioc.debug", want)
                }
            } else if required.is_empty() && signal != tail {
                issue("unverified", "ioc.role", "");
            }
            if !label.is_empty() && label != tail {
                issue("warning", "ioc.label", tail)
            }
        }
        pins.push(json!({"pin":pin,"number":number,"net":net,"signal":signal,"label":label,"expected":target,"status":status}));
    }
    for (net, role) in &expected {
        if !seen.contains(net.as_str()) {
            rows.push(json!(["error", "ioc.net", reference, net, role]))
        }
    }
    let status = if rows.is_empty() {
        "screened"
    } else if rows.iter().any(|r| r[0] == "unverified") {
        "incomplete"
    } else {
        "findings"
    };
    Ok(
        json!({"status":status,"rows":rows,"firmware":{"ref":reference,"part":mpn,"device":id,"package":package,"pins":pins}}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_conflicting_or_empty_snapshots() {
        assert!(parse("PA1.Signal=GPIO_Output\nPA1 (alias).Signal=GPIO_Input").is_err());
        assert!(parse("Mcu.Name=STM32\nPA16.Signal=GPIO_Output").is_err());
        assert_eq!(
            parse("\u{feff}PA0-WKUP.Signal=GPIO_Input\r\n")
                .unwrap()
                .pins["PA0"]["Signal"],
            "GPIO_Input"
        );
    }
    #[test]
    fn compare_exact_signal_and_preserve_missing_data() {
        let xml=roxmltree::Document::parse(r#"<export><components><comp ref="U1"><value>STM32G431RBT6</value><footprint>LQFP-64_test</footprint></comp></components><nets><net name="/TX"><node ref="U1" pin="14" pinfunction="PA2_14"/></net><net name="SWCLK"><node ref="U1" pin="50" pinfunction="PA14"/></net></nets></export>"#).unwrap();
        let c = netlist::read(&xml).unwrap();
        let mut p = json!({"ref":"U1","expected":{"/TX":"USART2_TX"},"ioc":"Mcu.CPN=STM32G431RBT6\nMcu.Package=LQFP64\nPA2.Signal=USART2_TX\nPA14.Signal=SYS_JTCK-SWCLK"});
        assert_eq!(screen(&c, &p).unwrap()["status"], "screened");
        p["ioc"] = json!("Mcu.CPN=STM32G431CBT6\nPA2.Signal=GPIO_Input\nPA14.Signal=GPIO_Output");
        let r = screen(&c, &p).unwrap();
        for k in ["ioc.device", "ioc.signal", "ioc.debug"] {
            assert!(r["rows"].as_array().unwrap().iter().any(|v| v[1] == k));
        }
        p["ioc"] = json!("PA0.Signal=GPIO_Input");
        let r = screen(&c, &p).unwrap();
        assert!(r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v[1] == "ioc.missing" && v[0] == "error"));
        assert_eq!(r["status"], "incomplete");
    }
}
