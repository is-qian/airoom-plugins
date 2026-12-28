use super::{
    netlist::{ohms, Circuit},
    *,
};
use std::collections::{BTreeMap, BTreeSet};

const SOURCE: &str = "TI SLVA689A · Table 2-1 · Eq. 1, 5, 6";
const RC: f64 = 0.8473;

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    mode_khz: Option<u16>,
    cap_pf: Option<f64>,
    tolerance_pct: Option<f64>,
    vol_v: Option<f64>,
    sink_ma: Option<f64>,
    high_min_v: Option<f64>,
    high_max_v: Option<f64>,
}

impl Input {
    fn validate(&self) -> Result<()> {
        if self
            .mode_khz
            .is_some_and(|n| !matches!(n, 100 | 400 | 1000))
            || self.cap_pf.is_some_and(|n| !(0.001..=1e9).contains(&n))
            || self
                .tolerance_pct
                .is_some_and(|n| !(0.0..100.).contains(&n))
            || self
                .sink_ma
                .is_some_and(|n| !(0.000001..=1000.).contains(&n))
            || [self.vol_v, self.high_min_v, self.high_max_v]
                .into_iter()
                .flatten()
                .any(|v| !(0.000001..=1000.).contains(&v))
            || self
                .high_min_v
                .zip(self.high_max_v)
                .is_some_and(|(a, b)| a > b)
            || self.vol_v.zip(self.high_min_v).is_some_and(|(a, b)| a >= b)
        {
            return Err(invalid(
                "Check I2C mode, pF, resistance tolerance and pin limits",
            ));
        }
        Ok(())
    }
}

fn signal(s: &str) -> Option<(&'static str, String)> {
    let name = s.rsplit('/').next()?.to_ascii_uppercase();
    name.split(['_', '-']).find_map(|s| {
        let base = s.trim_end_matches(|c: char| c.is_ascii_digit());
        let role = match base {
            "SDA" => "SDA",
            "SCL" => "SCL",
            _ => return None,
        };
        Some((role, name.replacen(role, "#", 1)))
    })
}

#[derive(Default)]
struct Line<'a> {
    roles: BTreeSet<&'static str>,
    pins: Vec<(&'a str, &'a str)>,
}

fn lines<'a>(c: &'a Circuit) -> Result<BTreeMap<&'a str, Line<'a>>> {
    let mut lines = BTreeMap::<&str, Line>::new();
    for p in c.parts.values().filter(|p| p.fitted) {
        for (&pin, &net) in &p.pins {
            for (kind, _) in [signal(net), p.functions.get(pin).and_then(|n| signal(n))]
                .into_iter()
                .flatten()
            {
                if net.len() > 128 {
                    return Err(invalid("I2C net name too long"));
                }
                lines.entry(net).or_default().roles.insert(kind);
                if lines.len() > 32 {
                    return Err(invalid("More than 32 I2C lines"));
                }
            }
        }
    }
    for (&r, p) in c.parts.iter().filter(|(_, p)| p.fitted) {
        for (&pin, &net) in &p.pins {
            if let Some(line) = lines.get_mut(net) {
                if line.pins.len() >= 64 || r.len() > 64 || pin.len() > 32 || p.value.len() > 128 {
                    return Err(invalid("Too many I2C pins or oversized device fields"));
                }
                line.pins.push((r, pin));
            }
        }
    }
    Ok(lines)
}

fn budget(
    input: &Input,
    voltage: Option<[f64; 2]>,
    resistance: Option<f64>,
    shunt: f64,
    mut note: impl FnMut(&str, &str, String),
) -> Value {
    let limits = input.mode_khz.map(|mode| match mode {
        100 => (1000., 400.),
        400 => (300., 400.),
        _ => (120., 550.),
    });
    let mut missing = vec![];
    if limits.is_none() {
        missing.push("modeKhz")
    }
    for (k, v) in [
        ("capPf", input.cap_pf),
        ("sinkMa", input.sink_ma),
        ("volV", input.vol_v),
        ("highMinV", input.high_min_v),
        ("highMaxV", input.high_max_v),
    ] {
        if v.is_none() {
            missing.push(k)
        }
    }
    if !missing.is_empty() {
        note("unverified", "i2c.inputs", missing.join(", "));
    }
    if let Some([lo, hi]) = voltage {
        if let Some(min) = input.high_min_v.filter(|v| lo < *v - 1e-9) {
            note("error", "i2c.domain", format!("{lo:.4} < {min:.4} V"));
        }
        if let Some(max) = input.high_max_v.filter(|v| hi > *v + 1e-9) {
            note("error", "i2c.domain", format!("{hi:.4} > {max:.4} V"));
        }
    }
    let cap = input.cap_pf.filter(|pf| *pf + 1e-9 >= shunt);
    if cap != input.cap_pf {
        note("unverified", "i2c.shunt", format!("{shunt:.3} pF"));
    }
    if let Some((_, max)) = limits {
        let load = cap.unwrap_or(shunt);
        if load > max + 1e-9 {
            note("error", "i2c.load", format!("{load:.3} > {max} pF"));
        }
    }
    let min = match (voltage, input.sink_ma, input.vol_v) {
        (Some([lo, hi]), Some(i), Some(v)) if v < lo => Some((hi - v) * 1000. / i),
        (Some([lo, _]), _, Some(v)) if v >= lo => {
            note("unverified", "i2c.vol", format!("{v} ≥ {lo} V"));
            None
        }
        _ => None,
    };
    let max = limits.zip(cap).map(|((ns, _), pf)| ns * 1000. / (RC * pf));
    let tol = input.tolerance_pct.unwrap_or_default() / 100.;
    let nominal_min = min.map(|r| r / (1. - tol));
    let nominal_max = max.map(|r| r / (1. + tol));
    if let Some((a, b)) = nominal_min.zip(nominal_max).filter(|(a, b)| a > b) {
        note("error", "i2c.window", format!("{a:.3} > {b:.3} Ω"));
    }
    let rise = resistance
        .zip(cap)
        .map(|(r, pf)| RC * r * (1. + tol) * pf / 1000.);
    if let Some((ns, (limit, _))) = rise
        .zip(limits)
        .filter(|(ns, (limit, _))| *ns > *limit + 1e-9)
    {
        note("error", "i2c.rise", format!("{ns:.3} > {limit} ns"));
    }
    if let Some((r, a)) = resistance.zip(nominal_min).filter(|(r, a)| *r < *a - 1e-9) {
        note("error", "i2c.sink", format!("{r:.3} < {a:.3} Ω"));
    }
    let required_ma = voltage
        .zip(input.vol_v)
        .zip(resistance)
        .filter(|(([lo, _], vol), _)| vol < lo)
        .map(|(([_, hi], vol), r)| (hi - vol) * 1000. / (r * (1. - tol)));
    let max_pf = limits
        .zip(resistance)
        .map(|((ns, pf), r)| f64::min(pf, ns * 1000. / (RC * r * (1. + tol))));
    json!({"requiredMa":required_ma,"maxPf":max_pf,"minOhms":nominal_min,"maxOhms":nominal_max,"riseNs":rise,
        "limitNs":limits.map(|t|t.0),"limitPf":limits.map(|t|t.1)})
}

pub(super) fn screen(c: &Circuit, rails: &power::Voltages, plan: Option<&Value>) -> Result<Value> {
    let mut inputs: BTreeMap<String, Input> = match plan {
        None => BTreeMap::new(),
        Some(v) => serde_json::from_value(v.clone())
            .map_err(|_| invalid("Expected I2C inputs by exact net"))?,
    };
    let lines = lines(c)?;
    let partner = |net: &str| {
        let (role, key) = signal(net)?;
        let sheet = net.rsplit_once('/').map(|x| x.0);
        let mut matches = lines.keys().copied().filter(|other| {
            other.rsplit_once('/').map(|x| x.0) == sheet
                && signal(other).is_some_and(|(r, k)| r != role && k == key)
        });
        let peer = matches.next()?;
        matches.next().is_none().then_some(peer)
    };
    let mut rows = vec![];
    let mut results = vec![];
    let mut pull_rails = BTreeMap::new();
    for (&net, line) in &lines {
        let input = inputs.remove(net).unwrap_or_default();
        input.validate()?;
        let mut pulls = vec![];
        let mut targets = BTreeSet::new();
        let mut conductance = 0.;
        let mut valid = true;
        let mut caps = vec![];
        let mut shunt = 0.;
        let mut endpoints = vec![];
        for &(r, pin) in &line.pins {
            let p = &c.parts[r];
            let other = p
                .pins
                .values()
                .copied()
                .find(|n| *n != net)
                .filter(|_| p.pins.len() == 2);
            if matches!(p.kind, "R" | "R_Small") {
                let target = other.unwrap_or("");
                let value = ohms(p.value).filter(|v| (0.001..=1e12).contains(v));
                let known = rails.contains_key(target) && !lines.contains_key(target);
                if !known || value.is_none() {
                    valid = false;
                    let rule = if c.grounded.contains(target) {
                        "i2c.down"
                    } else if !known {
                        "i2c.path"
                    } else {
                        "i2c.value"
                    };
                    rows.push(json!(["unverified", rule, r, net, target, p.value]));
                }
                if known {
                    targets.insert(target);
                }
                if let Some(v) = value {
                    conductance += 1. / v;
                }
                pulls.push(
                    json!({"ref":r,"rail":target,"value":p.value,"ohms":value,"known":known}),
                );
            } else if matches!(p.kind, "C" | "C_Small")
                && other.is_some_and(|n| c.grounded.contains(n))
            {
                let pf = netlist::capacitance_nf(p.value)
                    .map(|n| n * 1000.)
                    .filter(|v| *v <= 1e12);
                if let Some(v) = pf {
                    shunt += v;
                } else {
                    rows.push(json!(["unverified", "i2c.cap", r, net, p.value]));
                }
                caps.push(json!({"ref":r,"pf":pf}));
            } else {
                endpoints.push((r, pin));
            }
        }
        let device = endpoints.first().map(|p| p.0).unwrap_or_default();
        let peer = partner(net);
        if let Some(peer) = peer {
            if let Some(b) = plan.and_then(|v| v[peer]["modeKhz"].as_u64()) {
                if input.mode_khz.is_some_and(|a| u64::from(a) != b) {
                    rows.push(json!(["unverified", "i2c.mode", device, net, peer]));
                }
            }
        } else {
            rows.push(json!(["unverified", "i2c.peer", device, net]));
        }
        let res = pulls
            .first()
            .and_then(|v| v["ref"].as_str())
            .unwrap_or(device);
        let shared = line.roles.len() != 1 || c.grounded.contains(net) || rails.contains_key(net);
        if shared {
            rows.push(json!(["unverified", "i2c.shared", device, net]));
        }
        if endpoints.len() < 2 {
            rows.push(json!(["unverified", "i2c.endpoints", device, net]));
        }
        if targets.is_empty() {
            rows.push(json!(["unverified", "i2c.missing", device, net]));
        } else if targets.len() > 1 {
            rows.push(json!([
                "unverified",
                "i2c.mixed",
                res,
                net,
                targets.iter().copied().collect::<Vec<_>>().join(", ")
            ]));
        }
        let rail = targets
            .first()
            .copied()
            .filter(|_| targets.len() == 1 && valid && !shared);
        if let Some(n) = rail {
            if let Some((other, supply)) =
                peer.and_then(|other| pull_rails.get(other).map(|v| (other, *v)))
            {
                if supply != n {
                    rows.push(json!([
                        "unverified",
                        "i2c.split",
                        res,
                        net,
                        n,
                        other,
                        supply
                    ]));
                }
            }
            pull_rails.insert(net, n);
            for &(id, pin) in &endpoints {
                let part = &c.parts[id];
                let other = part
                    .power
                    .iter()
                    .filter(|(_, (kind, _))| *kind == "power_in")
                    .map(|(pin, _)| part.net(pin))
                    .filter(|v| rails.contains_key(v))
                    .collect::<BTreeSet<_>>();
                if !other.is_empty() && !other.contains(n) {
                    rows.push(json!([
                        "unverified",
                        "i2c.supply",
                        id,
                        net,
                        pin,
                        n,
                        other.into_iter().collect::<Vec<_>>().join(", ")
                    ]));
                }
            }
        }
        let voltage = rail.and_then(|n| rails[n]);
        if let Some(n) = rail.filter(|_| voltage.is_none()) {
            rows.push(json!(["unverified", "i2c.voltage", res, net, n]));
        }
        let resistance = rail.map(|_| 1. / conductance);
        let calc = budget(
            &input,
            voltage,
            resistance,
            shunt,
            |severity, rule, detail| {
                rows.push(json!([severity, rule, res, net, detail, SOURCE]));
            },
        );
        results.push(json!({"net":net,"peer":peer,"roles":line.roles,"pins":endpoints,"pulls":pulls,"caps":caps,
            "shuntPf":shunt,"rail":rail,"voltageV":voltage,"ohms":resistance,"budget":calc}));
        if rows.len() > 256 {
            return Err(invalid("Too many I2C findings"));
        }
    }
    if !inputs.is_empty() {
        return Err(invalid("I2C profile names an unknown line"));
    }
    let status = if rows.iter().any(|r| r[0] == "unverified") {
        "incomplete"
    } else if !rows.is_empty() {
        "findings"
    } else if results.is_empty() {
        "not_applicable"
    } else {
        "screened"
    };
    Ok(json!({"rows":rows,"status":status,"i2c":{"lines":results,"source":SOURCE,"inputs":plan}}))
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<export><components>
      <comp ref="U1"/><comp ref="J1"/>
      <comp ref="R1"><libsource part="R"/><value>1K5</value></comp>
      <comp ref="R2"><libsource part="R_Small"/><value>1500</value></comp>
      <comp ref="R3"><libsource part="R"/><property name="dnp"/><value>1.5 kΩ</value></comp>
      <comp ref="C1"><libsource part="C"/><value>12pF</value></comp>
      </components><nets>
      <net name="/A/I2C1_SDA"><node ref="U1" pin="2" pinfunction="SDA"/><node ref="J1" pin="1"/><node ref="R1" pin="1"/><node ref="R3" pin="1"/><node ref="C1" pin="1"/></net>
      <net name="/A/I2C1_SCL"><node ref="U1" pin="3"/><node ref="J1" pin="2"/><node ref="R2" pin="1"/></net>
      <net name="V"><node ref="U1" pin="1" pintype="power_in" pinfunction="VCC"/><node ref="R1" pin="2"/><node ref="R2" pin="2"/><node ref="R3" pin="2"/></net>
      <net name="GND"><node ref="C1" pin="2"/></net>
      </nets></export>"#;
    const SDA: &str = "/A/I2C1_SDA";
    const SCL: &str = "/A/I2C1_SCL";
    fn plan() -> Value {
        let values =
            json!({"modeKhz":400,"capPf":200,"sinkMa":3,"volV":0.4,"highMinV":2.4,"highMaxV":3.6});
        json!({(SDA):values,(SCL):values})
    }
    fn run(xml: &str, inputs: &Value, tol: f64) -> Result<Value> {
        let doc = roxmltree::Document::parse(xml).unwrap();
        let c = netlist::read(&doc)?;
        let supply = power::audit(&c, Some(&json!({"V":{"volts":3.3,"toleranceV":tol}})))?;
        screen(&c, &supply.voltages, Some(inputs))
    }
    fn has(r: &Value, rule: &str) -> bool {
        r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row[1] == rule)
    }
    fn close(v: &Value, n: f64) {
        assert!((v.as_f64().unwrap() - n).abs() < 1e-5, "{v} vs {n}");
    }
    #[test]
    fn ti_example_and_worst_case_tolerances() {
        let mut p = plan();
        let r = run(XML, &p, 0.).unwrap();
        assert_eq!(r["status"], "screened", "{r}");
        let line = &r["i2c"]["lines"][1];
        assert_eq!(line["peer"], SCL);
        assert_eq!(line["shuntPf"], 12.);
        let b = &line["budget"];
        close(&b["minOhms"], 966.6666667);
        close(&b["maxOhms"], 300000. / (0.8473 * 200.));
        close(&b["riseNs"], 254.19);
        p[SDA]["tolerancePct"] = json!(5);
        let r = run(XML, &p, 0.1).unwrap();
        let b = &r["i2c"]["lines"][1]["budget"];
        close(&b["minOhms"], 1052.631579);
        close(&b["maxOhms"], 1686.027887);
        close(&b["riseNs"], 266.8995);
        close(&b["requiredMa"], 3. / 1.425);
        close(&b["maxPf"], 300. * 200. / 266.8995);
        let r = run(XML, &p, 0.31).unwrap();
        assert!(has(&r, "i2c.domain"));
    }
    #[test]
    fn parallel_pullups_and_untrusted_paths() {
        let parallel = XML.replace(r#"<property name="dnp"/>"#, "");
        let r = run(&parallel, &plan(), 0.).unwrap();
        close(&r["i2c"]["lines"][1]["ohms"], 750.);
        assert!(has(&r, "i2c.sink"));
        let pin = r#"<node ref="R3" pin="2"/>"#;
        for (target, rule) in [
            ("GND", "i2c.down"),
            ("unknown", "i2c.path"),
            ("other", "i2c.mixed"),
        ] {
            let extra = if target == "other" {
                r#"<node ref="J1" pin="3" pintype="power_in"/>"#
            } else {
                ""
            };
            let xml = parallel
                .replace(pin, "")
                .replace(
                    "</nets>",
                    &format!(r#"<net name="{target}">{pin}{extra}</net></nets>"#),
                )
                .replace(r#"<net name="GND"><node ref="C1" pin="2"/></net>"#, "");
            let r = run(&xml, &plan(), 0.).unwrap();
            assert!(has(&r, rule), "{r}");
            assert!(r["i2c"]["lines"][1]["ohms"].is_null());
            assert!(r["i2c"]["lines"][1]["budget"]["riseNs"].is_null());
        }
        for value in ["0R", "N/A", "4k7 5%"] {
            let r = run(&XML.replace("1K5", value), &plan(), 0.).unwrap();
            assert!(has(&r, "i2c.value"));
            assert!(r["i2c"]["lines"][1]["ohms"].is_null());
        }
    }
    #[test]
    fn timing_load_and_shunt_limits() {
        for (mode, ns, pf) in [(100, 1000., 400.), (400, 300., 400.), (1000, 120., 550.)] {
            let mut p = plan();
            p[SDA]["modeKhz"] = json!(mode);
            p[SDA]["capPf"] = json!(pf);
            let r = run(XML, &p, 0.).unwrap();
            assert_eq!(has(&r, "i2c.mode"), mode != 400);
            assert_eq!(r["i2c"]["lines"][1]["budget"]["limitNs"], ns);
            assert!(!has(&r, "i2c.load"));
            assert_eq!(has(&r, "i2c.rise"), mode != 100);
            assert_eq!(has(&r, "i2c.window"), mode != 100);
            p[SDA]["capPf"] = json!(pf + 1.);
            assert!(has(&run(XML, &p, 0.).unwrap(), "i2c.load"));
        }
        let r = run(&XML.replace("12pF", "2n2"), &plan(), 0.).unwrap();
        assert!(has(&r, "i2c.cap"));
        let r = run(&XML.replace("12pF", "2.2nF"), &plan(), 0.).unwrap();
        assert!(has(&r, "i2c.shunt") && has(&r, "i2c.load"));
        assert!(r["i2c"]["lines"][1]["budget"]["riseNs"].is_null());
    }
    #[test]
    fn unknowns_and_cross_sheet_aliases_are_not_clear() {
        let r = run(XML, &json!({}), 0.).unwrap();
        assert!(has(&r, "i2c.inputs"));
        assert!(r["i2c"]["lines"][1]["budget"]["minOhms"].is_null());
        let doc = roxmltree::Document::parse(XML).unwrap();
        let c = netlist::read(&doc).unwrap();
        let r = screen(&c, &power::audit(&c, None).unwrap().voltages, Some(&plan())).unwrap();
        assert!(has(&r, "i2c.voltage"));
        assert!(r["i2c"]["lines"][1]["budget"]["minOhms"].is_null());
        assert!(has(
            &run(&XML.replace(SCL, "/B/I2C1_SCL"), &json!({}), 0.).unwrap(),
            "i2c.peer"
        ));
        assert!(has(
            &run(
                &XML.replace("pinfunction=\"SDA\"", "pinfunction=\"SCL\""),
                &plan(),
                0.
            )
            .unwrap(),
            "i2c.shared"
        ));
        let xml = XML.replace(SDA, "/wire").replace(SCL, "/SCLK");
        let r = run(&xml, &json!({}), 0.).unwrap();
        assert_eq!(r["i2c"]["lines"].as_array().unwrap().len(), 1);
        assert_eq!(
            run(&xml.replace("SDA", "PA9"), &json!({}), 0.).unwrap()["status"],
            "not_applicable"
        );
    }
    #[test]
    fn split_supplies_and_absent_pulls_require_review() {
        let pin = r#"<node ref="R2" pin="2"/>"#;
        let xml = XML.replace(pin, "").replace(
            "</nets>",
            &format!(
                r#"<net name="VB"><node ref="J1" pin="3" pintype="power_in"/>{pin}</net></nets>"#
            ),
        );
        let r = run(&xml, &plan(), 0.).unwrap();
        for rule in ["i2c.supply", "i2c.split", "i2c.voltage"] {
            assert!(has(&r, rule), "{r}");
        }
        let r = run(
            &XML.replace("<value>1500", r#"<property name="dnp"/><value>1500"#),
            &plan(),
            0.,
        )
        .unwrap();
        assert!(has(&r, "i2c.missing"));
        assert!(r["i2c"]["lines"][0]["budget"]["riseNs"].is_null());
    }

    #[test]
    fn review_keeps_rail_and_line_evidence_separate() {
        let mut report = Review::default();
        report.record("I2C", run(XML, &plan(), 0.4));
        assert_eq!(report.checks[0][1], "findings");
        assert_eq!(report.rows[0][0], "I2C");
        assert_eq!(report.rows[0][2], "i2c.domain");
        assert_eq!(report.rows[0][3], "R2");
        assert_eq!(report.rows[0][4], SCL);
        assert_eq!(
            report.metadata["i2c"]["lines"][0]["pins"][0],
            json!(["J1", "2"])
        );
        let id = |mut v: Value| {
            identify(&mut v, "example.kicad_pro", None, None);
            v["contextId"].clone()
        };
        assert_ne!(
            id(json!({"powerRevision":"a"})),
            id(json!({"i2cRevision":"a"}))
        );
        assert_ne!(
            id(json!({"powerRevision":"a"})),
            id(json!({"powerRevision":"a","i2cRevision":"b"}))
        );
    }

    #[test]
    fn stale_or_invalid_inputs_are_rejected() {
        for bad in [
            json!({"SDA":{}}),
            json!({(SDA):{"capPF":1}}),
            json!({(SDA):{"sinkMa":0}}),
            json!({(SDA):{"modeKhz":125}}),
            json!({(SDA):{"tolerancePct":100}}),
            json!({(SDA):{"highMaxV":1,"highMinV":2}}),
        ] {
            assert!(run(XML, &bad, 0.).is_err());
        }
    }
}
