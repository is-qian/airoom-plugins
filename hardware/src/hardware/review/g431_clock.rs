use super::{
    g431::capacitance_nf,
    netlist::{Circuit, Part},
    *,
};
use std::sync::LazyLock;

fn mhz(value: &str) -> Option<f64> {
    static FREQ: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"^([0-9]+(?:\.[0-9]+)?)\s*(MHz|[kK]Hz|Hz)(?:\s+CMOS)?$").unwrap()
    });
    let captures = FREQ.captures(value.trim())?;
    let n = captures[1].parse::<f64>().ok()?
        / match &captures[2] {
            "MHz" => 1.,
            "Hz" => 1e6,
            _ => 1000.,
        };
    (n.is_finite() && n > 0.).then_some(n)
}

pub(super) fn screen(c: &Circuit, r: &str, m: &Part, rows: &mut Vec<Value>) -> Result<Vec<Value>> {
    let (input, output, gnd) = (m.net("5"), m.net("6"), m.net("15"));
    let mut clocks = vec![];
    for (&id, p) in &c.parts {
        let active = p.kind == "ASE-xxxMHz";
        let passive = matches!(p.kind, "Crystal" | "Crystal_Small");
        if !p.fitted || !(active || passive) {
            continue;
        }
        let pins = if active {
            vec![p.net("3")]
        } else {
            vec![p.net("1"), p.net("2")]
        };
        if !pins
            .iter()
            .any(|n| !n.is_empty() && (*n == input || *n == output))
        {
            continue;
        }
        if clocks.len() >= 8 {
            return Err(invalid("Too many HSE candidates"));
        }
        let valid = if active {
            p.net("3") == input && input != output
        } else {
            p.bridges(input, output)
        };
        let valid = valid
            && !input.is_empty()
            && input != m.net("16")
            && input != gnd
            && !c.grounded.contains(input)
            && (active || (output != m.net("16") && output != gnd && !c.grounded.contains(output)));
        let freq = mhz(p.value);
        let source = if active {
            "ST DS12589 pp.46,98"
        } else {
            "ST DS12589 pp.46,100–101"
        };
        let mut note = |severity: &str, rule: &str| {
            rows.push(json!([
                severity,
                rule,
                r,
                "PF0 (5) / PF1 (6)",
                input,
                output,
                id,
                p.value,
                source
            ]))
        };
        if !valid {
            note("unverified", "hse.path");
        }
        match freq {
            None => note("unverified", "hse.frequency"),
            Some(n) if n > 48. || (!active && n < 4.) => note("warning", "hse.range"),
            Some(n) if active && n > 26. => note("unverified", "hse.scaling"),
            _ => {}
        }
        let mut caps = vec![];
        if active {
            if p.net("2") != gnd
                || gnd.is_empty()
                || !c.populated.contains(p.net("4"))
                || p.net("4") == gnd
                || c.grounded.contains(p.net("4"))
                || p.net("1") != p.net("4")
            {
                note("unverified", "hse.enable");
            }
            if p.mpn == "ASE-8.000MHZ-L-C-T" && freq.is_some_and(|f| (f - 8.).abs() > 1e-6) {
                note("warning", "hse.part");
            }
        } else if valid {
            for net in [input, output] {
                let found = c
                    .parts
                    .iter()
                    .filter(|(_, q)| matches!(q.kind, "C" | "C_Small") && q.bridges(net, gnd))
                    .take(9)
                    .map(|(&cap, q)| {
                        let pf = capacitance_nf(q.value).map(|n| n * 1000.);
                        json!({"ref":cap, "value":q.value, "pf":pf})
                    })
                    .collect::<Vec<_>>();
                if found.len() > 8 {
                    return Err(invalid("Too many HSE load capacitors"));
                }
                if found.len() != 1 || !found[0]["pf"].is_number() {
                    rows.push(json!(["unverified", "hse.load", r, id, net, source]));
                }
                caps.push(found);
            }
        }
        clocks.push(
            json!({"ref":id,"active":active,"value":p.value,"mpn":p.mpn,"mhz":freq,
            "input":input,"output":output,"connected":valid,"caps":caps,
            "enable":if active {p.net("1")}else{""},"vdd":if active {p.net("4")}else{""}}),
        );
    }
    if clocks.len() > 1 {
        rows.push(json!(["unverified", "hse.multiple", r, input, output]));
    }
    Ok(clocks)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BASE: &str = r#"<export><components><comp ref="U1"/>
        <comp ref="Y1"><libsource part="ASE-xxxMHz"/><value>8 MHz CMOS</value></comp>
        </components><nets><net name="H"><node ref="U1" pin="5"/><node ref="Y1" pin="3"/></net>
        <net name="V"><node ref="U1" pin="16"/><node ref="Y1" pin="4"/><node ref="Y1" pin="1"/></net>
        <net name="GND"><node ref="U1" pin="15"/><node ref="Y1" pin="2"/></net></nets></export>"#;
    fn audit(xml: &str) -> (Value, Vec<Value>) {
        let doc = roxmltree::Document::parse(xml).unwrap();
        let c = netlist::read(&doc).unwrap();
        let mut rows = vec![];
        let clocks = screen(&c, "U1", &c.parts["U1"], &mut rows).unwrap();
        (json!(clocks), rows)
    }
    #[test]
    fn active_clock_is_not_a_crystal() {
        let (clock, rows) = audit(BASE);
        assert!(rows.is_empty());
        assert_eq!(clock[0]["mhz"], 8.);
        assert_eq!(clock[0]["caps"], json!([]));
        for (old, new, rule) in [
            ("8 MHz", "26.1MHz", "hse.scaling"),
            ("8 MHz", "49 MHz", "hse.range"),
            ("8 MHz", "8 mHz", "hse.frequency"),
            ("pin=\"5\"", "pin=\"6\"", "hse.path"),
            ("pin=\"1\"", "pin=\"9\"", "hse.enable"),
        ] {
            assert_eq!(audit(&BASE.replace(old, new)).1[0][1], rule);
        }
        assert_eq!(
            audit(&BASE.replace("<value>", "<property name=\"dnp\"/><value>")).0,
            json!([])
        );
    }
    #[test]
    fn passive_loads_require_both_nets() {
        let xml = r#"<export><components><comp ref="U1"/>
        <comp ref="Y1"><libsource part="Crystal"/><value>8000 kHz</value></comp>
        <comp ref="C1"><libsource part="C"/><value>12pF</value></comp>
        <comp ref="C2"><libsource part="C"/><value>0.012n</value></comp>
        </components><nets>
        <net name="A"><node ref="U1" pin="5"/><node ref="Y1" pin="1"/><node ref="C1" pin="1"/></net>
        <net name="B"><node ref="U1" pin="6"/><node ref="Y1" pin="2"/><node ref="C2" pin="1"/></net>
        <net name="GND"><node ref="U1" pin="15"/><node ref="C1" pin="2"/><node ref="C2" pin="2"/></net></nets></export>"#;
        let (clock, rows) = audit(xml);
        assert!(rows.is_empty());
        assert_eq!(clock[0]["caps"][1][0]["pf"], 12.);
        assert_eq!(audit(&xml.replace("0.012n", "?")).1[0][1], "hse.load");
        assert_eq!(audit(&xml.replace("8000", "3999")).1[0][1], "hse.range");
    }
}
