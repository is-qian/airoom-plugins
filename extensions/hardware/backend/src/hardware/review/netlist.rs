use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Default)]
pub(super) struct Part<'a> {
    pub(super) mpn: &'a str,
    pub(super) footprint: &'a str,
    pub(super) functions: BTreeMap<&'a str, &'a str>,
    pub(super) power: BTreeMap<&'a str, (&'a str, &'a str)>,
    pub(super) value: &'a str,
    pub(super) library: &'a str,
    pub(super) kind: &'a str,
    pub(super) pins: BTreeMap<&'a str, &'a str>,
    pub(super) fitted: bool,
}

impl<'a> Part<'a> {
    pub(super) fn net(&self, pin: &str) -> &'a str {
        self.pins.get(pin).copied().unwrap_or("")
    }

    pub(super) fn bridges(&self, a: &str, b: &str) -> bool {
        self.fitted
            && a != b
            && !a.is_empty()
            && !b.is_empty()
            && self.pins.len() == 2
            && self.pins.values().any(|n| *n == a)
            && self.pins.values().any(|n| *n == b)
    }
}

pub(super) struct Circuit<'a> {
    pub(super) parts: BTreeMap<&'a str, Part<'a>>,
    pub(super) populated: BTreeSet<&'a str>,
    pub(super) grounded: BTreeSet<&'a str>,
}

pub(super) fn read<'a>(doc: &'a roxmltree::Document<'_>) -> Result<Circuit<'a>> {
    let bad = || invalid("Incomplete or ambiguous KiCad netlist");
    let root = doc.root_element();
    let mut parts = BTreeMap::new();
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
        let symbol = c.children().find(|n| n.has_tag_name("libsource"));
        let library = symbol.and_then(|n| n.attribute("lib")).unwrap_or("");
        let kind = symbol.and_then(|n| n.attribute("part")).unwrap_or("");
        let fitted = !c
            .children()
            .any(|n| n.has_tag_name("property") && n.attribute("name") == Some("dnp"));
        if parts
            .insert(
                reference,
                Part {
                    value,
                    library,
                    kind,
                    mpn,
                    footprint: field("footprint").rsplit(':').next().unwrap_or(""),
                    fitted,
                    ..Default::default()
                },
            )
            .is_some()
        {
            return Err(bad());
        }
    }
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
            let role = pin.attribute("pintype").unwrap_or("");
            if let Some(label) = pin
                .attribute("pinfunction")
                .filter(|_| !role.contains("no_connect"))
            {
                part.functions.insert(number, label);
            }
            if matches!(role, "power_in" | "power_out") {
                part.power
                    .insert(number, (role, pin.attribute("pinfunction").unwrap_or("")));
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
    Ok(Circuit {
        parts,
        populated,
        grounded,
    })
}

pub(super) fn ohms(value: &str) -> Option<f64> {
    use std::sync::LazyLock;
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

pub(super) fn capacitance_nf(value: &str) -> Option<f64> {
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
