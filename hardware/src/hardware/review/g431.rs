use super::*;
use std::collections::{BTreeMap, BTreeSet};

const SOURCE: &str = "ST DS12589 Rev 6";
const VDD: [&str; 4] = ["16", "32", "48", "64"];
const VSS: [&str; 4] = ["15", "31", "47", "63"];

#[derive(Default)]
struct Part<'a> {
    value: &'a str,
    kind: &'a str,
    pins: BTreeMap<&'a str, &'a str>,
    fitted: bool,
}

impl<'a> Part<'a> {
    fn net(&self, pin: &str) -> &'a str {
        self.pins.get(pin).copied().unwrap_or("")
    }
    fn bridges(&self, a: &str, b: &str) -> bool {
        self.fitted
            && a != b
            && !a.is_empty()
            && !b.is_empty()
            && self.pins.len() == 2
            && self.pins.values().any(|n| *n == a)
            && self.pins.values().any(|n| *n == b)
    }
}

fn capacitance_nf(value: &str) -> Option<f64> {
    let value = value.trim().trim_end_matches(['F', 'f']).trim_end();
    let (n, factor) = match value.chars().next_back()? {
        'p' | 'P' => (value.strip_suffix(['p', 'P'])?, 0.001),
        'n' | 'N' => (value.strip_suffix(['n', 'N'])?, 1.),
        'u' | 'U' | 'µ' | 'μ' => (value.strip_suffix(['u', 'U', 'µ', 'μ'])?, 1000.),
        _ => return None,
    };
    let n = n.trim_end().parse::<f64>().ok()? * factor;
    (n.is_finite() && n > 0.).then_some(n)
}

fn model(s: &str) -> bool {
    let Some(s) = s.strip_prefix("STM32G431R") else {
        return false;
    };
    matches!(
        s.as_bytes(),
        [
            b'6' | b'8' | b'B',
            b'T',
            b'x' | b'X' | b'6' | b'7' | b'3',
            ..
        ]
    )
}

pub(super) fn audit(xml: &str, board: Option<&str>) -> Result<Value> {
    let bad = || invalid("Incomplete or ambiguous KiCad netlist");
    let doc = roxmltree::Document::parse(xml).map_err(|_| bad())?;
    let root = doc.root_element();
    let mut parts = BTreeMap::new();
    let mut mcus = vec![];
    let mut rows = vec![];
    let mut evidence = vec![];
    for c in root
        .children()
        .find(|n| n.has_tag_name("components"))
        .ok_or_else(bad)?
        .children()
        .filter(|n| n.has_tag_name("comp"))
    {
        let reference = c
            .attribute("ref")
            .filter(|s| !s.is_empty())
            .ok_or_else(bad)?;
        let field = |name: &str| {
            c.children()
                .find(|n| n.has_tag_name(name))
                .and_then(|n| n.text())
                .unwrap_or("")
        };
        let value = field("value");
        let mpn = c
            .children()
            .find(|n| n.has_tag_name("property") && n.attribute("name") == Some("MPN"))
            .and_then(|n| n.attribute("value"))
            .unwrap_or("");
        let kind = c
            .children()
            .find(|n| n.has_tag_name("libsource"))
            .and_then(|n| n.attribute("part"))
            .unwrap_or("");
        let fitted = !c
            .children()
            .any(|n| n.has_tag_name("property") && n.attribute("name") == Some("dnp"));
        if parts
            .insert(
                reference,
                Part {
                    value,
                    kind,
                    fitted,
                    ..Default::default()
                },
            )
            .is_some()
        {
            return Err(bad());
        }
        if !fitted
            || ![value, mpn, kind]
                .iter()
                .any(|s| s.starts_with("STM32G431"))
        {
            continue;
        }
        let footprint = field("footprint").rsplit(':').next().unwrap_or("");
        let id = if matches!(mpn, "" | "~") { value } else { mpn };
        if !model(id)
            || !footprint.starts_with("LQFP-64_")
            || [kind, value]
                .iter()
                .any(|s| s.starts_with("STM32") && (!model(s) || s.get(..12) != id.get(..12)))
        {
            rows.push(json!([
                "unverified",
                "package",
                reference,
                value,
                mpn,
                footprint,
                "Confirm LQFP64 pinout",
                SOURCE,
                "p.46"
            ]));
            continue;
        }
        mcus.push(reference);
    }
    if mcus.len() > 32 {
        return Err(invalid("Too many G431 devices to screen"));
    }
    let layout = if mcus.is_empty() {
        None
    } else {
        board.map(sexpr::Node::parse).transpose()?
    };
    let mut pads = BTreeMap::new();
    if let Some(pcb) = &layout {
        let nets = pcb
            .all("net")
            .map(|n| (n.val(1), n.val(2)))
            .collect::<BTreeMap<_, _>>();
        for fp in pcb.all("footprint") {
            let reference = fp.prop("Reference");
            if !parts.contains_key(reference) || production::FootprintFlags::read(fp).dnp {
                continue;
            }
            for pad in fp.all("pad") {
                let raw = pad.field("net");
                let net = nets
                    .get(raw)
                    .copied()
                    .filter(|s| !s.is_empty())
                    .unwrap_or(raw);
                let at = (|| -> Result<_> {
                    let [x, y] = fp.xy("at")?;
                    let [u, w] = pad.xy("at")?;
                    let (s, c) = fp.rotation()?.sin_cos();
                    Ok((net, x + u * c + w * s, y - u * s + w * c, fp.field("layer")))
                })()
                .ok();
                pads.entry((reference, pad.val(1)))
                    .and_modify(|p| *p = None)
                    .or_insert(at);
            }
        }
    }
    let mut nearest = BTreeSet::new();
    let mut net_names = BTreeSet::new();
    let mut populated = BTreeSet::new();
    let mut grounded = BTreeSet::new();
    for net in root
        .children()
        .find(|n| n.has_tag_name("nets"))
        .ok_or_else(bad)?
        .children()
        .filter(|n| n.has_tag_name("net"))
    {
        let name = net
            .attribute("name")
            .filter(|s| !s.is_empty())
            .ok_or_else(bad)?;
        if !net_names.insert(name) {
            return Err(bad());
        }
        let mut devices = BTreeSet::new();
        for pin in net.children().filter(|n| n.has_tag_name("node")) {
            let r = pin.attribute("ref").ok_or_else(bad)?;
            let number = pin.attribute("pin").ok_or_else(bad)?;
            let Some(part) = parts.get_mut(r) else {
                continue;
            };
            if part.pins.insert(number, name).is_some() {
                return Err(bad());
            }
            if part.fitted
                && !pin
                    .attribute("pintype")
                    .unwrap_or("")
                    .contains("no_connect")
            {
                devices.insert(r);
            }
        }
        if devices.len() >= 2 {
            populated.insert(name);
        }
        if matches!(
            name.rsplit('/').next(),
            Some("GND" | "VSS" | "AGND" | "DGND" | "0")
        ) {
            grounded.insert(name);
        }
    }
    let mut shared = BTreeMap::new();
    for r in &mcus {
        *shared
            .entry((parts[r].net("16"), parts[r].net("15")))
            .or_insert(0usize) += 1;
    }
    for &r in &mcus {
        let m = &parts[r];
        let (v, g) = (m.net("16"), m.net("15"));
        let returns = VSS
            .into_iter()
            .chain(["27"])
            .map(|p| m.net(p))
            .filter(|s| !s.is_empty())
            .collect::<BTreeSet<_>>();
        for (role, pins, base) in [
            ("VDD", &VDD[..], v),
            ("VSS", &VSS[..], g),
            ("VDDA", &["29"][..], ""),
            ("VSSA", &["27"][..], ""),
            ("VBAT", &["1"][..], ""),
            ("VREF+", &["28"][..], ""),
        ] {
            for &pin in pins {
                let net = m.net(pin);
                let supply = !matches!(role, "VSS" | "VSSA");
                let issue = if net.is_empty() || !populated.contains(net) {
                    Some(("error", "supply.open"))
                } else if supply && returns.contains(net) {
                    Some(("error", "supply.short"))
                } else if (supply && grounded.contains(net))
                    || (!supply
                        && matches!(
                            net.rsplit('/').next(),
                            Some("VDD" | "VCC" | "VDD33" | "3V3" | "+3V3" | "+5V")
                        ))
                {
                    Some(("warning", "supply.polarity"))
                } else if !base.is_empty() && base != net {
                    Some(("warning", "supply.split"))
                } else {
                    None
                };
                if let Some((severity, rule)) = issue {
                    rows.push(json!([
                        severity, rule, r, pin, role, net, base, SOURCE, "pp.46,68"
                    ]));
                }
            }
        }
        let mut small = vec![];
        let mut bulk = vec![];
        let mut reset = vec![];
        let mut down = vec![];
        let mut up = vec![];
        let (nrst, boot) = (m.net("7"), m.net("61"));
        for (&reference, part) in &parts {
            if matches!(
                part.kind,
                "C" | "C_Small" | "C_Polarized" | "C_Polarized_Small"
            ) {
                let Some(n) = capacitance_nf(part.value) else {
                    continue;
                };
                if part.bridges(v, g) {
                    if (n - 100.).abs() < 1e-6 {
                        small.push(reference)
                    }
                    if (n - 4700.).abs() < 1e-6 {
                        bulk.push(reference)
                    }
                }
                if part.bridges(nrst, g) && (n - 100.).abs() < 1e-6 {
                    reset.push(reference)
                }
            } else if matches!(part.kind, "R" | "R_Small") {
                if part.bridges(boot, g) {
                    down.push(reference)
                }
                if part.bridges(boot, v) {
                    up.push(reference)
                }
            }
        }
        let required = shared[&(v, g)];
        for (rule, found, needed) in [
            ("bypass.100nF", &small, 4 * required),
            ("bypass.4u7", &bulk, required),
        ] {
            if found.len() < needed && !v.is_empty() && !g.is_empty() && v != g {
                rows.push(json!([
                    "warning",
                    rule,
                    r,
                    v,
                    g,
                    format!("{} / {needed}", found.len()),
                    found.join(", "),
                    SOURCE,
                    "p.68"
                ]));
            }
        }
        if nrst.is_empty() || nrst == v || nrst == g || reset.is_empty() {
            rows.push(json!([
                "unverified",
                "reset.network",
                r,
                "7",
                "PG10-NRST",
                nrst,
                "Check reset mode and 100 nF",
                SOURCE,
                "pp.116–117"
            ]));
        }
        if boot.is_empty()
            || (boot != v && boot != g && down.is_empty() == up.is_empty())
            || (boot == v && !down.is_empty())
            || (boot == g && !up.is_empty())
        {
            rows.push(json!([
                "unverified",
                "boot.bias",
                r,
                "61",
                "PB8-BOOT0",
                boot,
                "Check bias and nBOOT_SEL",
                SOURCE,
                "p.19"
            ]));
        }
        let mut distances = vec![];
        if layout.is_some() && !small.is_empty() {
            let position = |reference: &str, pin: &str| {
                pads.get(&(reference, pin))
                    .copied()
                    .flatten()
                    .filter(|(net, _, _, _)| *net == v)
            };
            for pin in VDD {
                let candidate = position(r, pin).and_then(|(_, x, y, side)| {
                    small
                        .iter()
                        .filter_map(|&cap| {
                            let terminal = parts[cap].pins.iter().find(|(_, n)| **n == v)?.0;
                            let (_, a, b, face) = position(cap, terminal)?;
                            Some((cap, (x - a).hypot(y - b), face != side))
                        })
                        .min_by(|a, b| a.1.total_cmp(&b.1))
                });
                if let Some((cap, mm, opposite)) = candidate {
                    distances.push(json!({"pin":pin,"cap":cap,"mm":mm,"opposite":opposite}));
                    if !nearest.insert(cap) {
                        rows.push(json!([
                            "unverified",
                            "bypass.shared",
                            r,
                            pin,
                            cap,
                            SOURCE,
                            "p.68"
                        ]));
                    }
                } else {
                    rows.push(json!([
                        "unverified",
                        "bypass.layout",
                        r,
                        pin,
                        v,
                        SOURCE,
                        "p.68"
                    ]));
                }
            }
        }
        evidence.push(json!({
            "ref":r, "distances":distances, "vdd":v, "vss":g,
            "vdda":m.net("29"), "vssa":m.net("27"), "vref":m.net("28"), "vbat":m.net("1"),
            "bypass":small, "bulk":bulk, "railDevices":required,
            "nrst":nrst, "reset":reset, "boot":boot, "down":down, "up":up
        }));
    }
    let status = if !rows.is_empty() {
        "findings"
    } else if mcus.is_empty() {
        "not_applicable"
    } else {
        "screened"
    };
    Ok(json!({"rows":rows,"status":status,"devices":evidence,"source":SOURCE}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn xml() -> String {
        let mut components = String::from(
            r#"<comp ref="U1"><value>STM32G431RBTx</value><footprint>Package_QFP:LQFP-64_10x10mm</footprint></comp>"#,
        );
        let mut nets = BTreeMap::<&str, String>::new();
        for (net, pins) in [
            ("A", "1 16 28 29 32 48 64"),
            ("B", "15 27 31 47 63"),
            ("C", "7"),
            ("D", "61"),
        ] {
            for pin in pins.split_whitespace() {
                nets.entry(net)
                    .or_default()
                    .push_str(&format!(r#"<node ref="U1" pin="{pin}"/>"#));
            }
        }
        for (r, value, net) in [
            ("C1", "100n", "A"),
            ("C2", "100 nF", "A"),
            ("C3", "0.1µF", "A"),
            ("C4", "0.1u", "A"),
            ("C5", "4.7uF", "A"),
            ("C6", "100nF", "C"),
            ("R1", "10k", "D"),
        ] {
            let kind = &r[..1];
            components.push_str(&format!(
                r#"<comp ref="{r}"><value>{value}</value><libsource part="{kind}"/></comp>"#
            ));
            for (n, p) in [(net, 1), ("B", 2)] {
                nets.get_mut(n)
                    .unwrap()
                    .push_str(&format!(r#"<node ref="{r}" pin="{p}"/>"#));
            }
        }
        let nets = nets
            .into_iter()
            .map(|(n, pins)| format!(r#"<net name="{n}">{pins}</net>"#))
            .collect::<String>();
        format!("<export><components>{components}</components><nets>{nets}</nets></export>")
    }
    #[test]
    fn requires_matching_package_and_fitted_passives() {
        let sample = xml();
        assert_eq!(audit(&sample, None).unwrap()["status"], "screened");
        for (old, new, rule) in [
            ("LQFP-64", "LQFP-48", "package"),
            (
                "<value>100n</value>",
                "<property name=\"dnp\"/><value>100n</value>",
                "bypass.100nF",
            ),
            ("4.7uF", "1u", "bypass.4u7"),
            ("100nF", "1n", "reset.network"),
            (
                "<value>10k",
                "<property name=\"dnp\"/><value>10k",
                "boot.bias",
            ),
            ("<node ref=\"U1\" pin=\"32\"/>", "", "supply.open"),
        ] {
            let r = audit(&sample.replace(old, new), None).unwrap();
            assert_eq!(r["rows"][0][1], rule, "{r}");
        }
    }
    #[test]
    fn supply_short_and_duplicate_pin_are_not_clean() {
        let pin = r#"<node ref="U1" pin="16"/>"#;
        let sample = xml().replace("name=\"B\">", &format!("name=\"B\">{pin}"));
        assert!(audit(&sample, None).is_err());
        let r = audit(&sample.replacen(pin, "", 1), None).unwrap();
        assert_eq!(r["rows"][0][1], "supply.short");
    }
    #[test]
    fn rotated_back_pad_and_shared_candidate() {
        let mut pcb = String::from(
            r#"(kicad_pcb (footprint "mcu" (property "Reference" "U1") (at 10 20 90)(layer "F.Cu")"#,
        );
        for pin in VDD {
            pcb.push_str(&format!(r#"(pad "{pin}" (at 2 0) (net "A"))"#));
        }
        pcb.push_str(r#")(footprint "cap" (property "Reference" "C2") (at 13 22)(layer "B.Cu")(pad "1" (at 0 0)(net "A"))))"#);
        let r = audit(&xml(), Some(&pcb)).unwrap();
        assert_eq!(
            r["devices"][0]["distances"][0],
            json!({"pin":"16","cap":"C2","mm":5.,"opposite":true})
        );
        assert_eq!(r["rows"][0][1], "bypass.shared");
    }
}
