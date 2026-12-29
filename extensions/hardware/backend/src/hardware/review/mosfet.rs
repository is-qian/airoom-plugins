use super::{
    netlist::{ohms, Circuit, Part},
    power::Voltages,
    *,
};
use std::collections::BTreeMap;

type Range = [f64; 2];

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Drive {
    gate_on_v: Option<Range>,
    gate_off_v: Option<Range>,
    drive_v: Option<f64>,
    off_v: Option<f64>,
    leakage_ua: Option<f64>,
    tolerance_pct: Option<f64>,
    vgs_min_v: Option<f64>,
    vgs_max_v: Option<f64>,
}

impl Drive {
    fn validate(&self) -> Result<()> {
        let bounded = |v: f64| (-1000.0..=1000.).contains(&v);
        if [self.gate_on_v, self.gate_off_v]
            .into_iter()
            .flatten()
            .any(|[l, h]| !bounded(l) || !bounded(h) || l > h)
            || self.leakage_ua.is_some_and(|v| !(0.0..=1e6).contains(&v))
            || self
                .tolerance_pct
                .is_some_and(|v| !(0.0..100.).contains(&v))
            || self.drive_v.is_some_and(|v| !bounded(v) || v <= 0.)
            || self.off_v.is_some_and(|v| !bounded(v) || v < 0.)
            || self.off_v.zip(self.drive_v).is_some_and(|(a, b)| a >= b)
            || self.vgs_min_v.is_some_and(|v| !bounded(v) || v >= 0.)
            || self.vgs_max_v.is_some_and(|v| !bounded(v) || v <= 0.)
        {
            return Err(invalid(
                "Check MOSFET gate intervals, drive and signed VGS limits",
            ));
        }
        Ok(())
    }

    fn high_z(&self, ohms: f64, n: bool, mut issue: impl FnMut(&str, &str, String)) -> Value {
        let (Some(ua), Some(pct)) = (self.leakage_ua, self.tolerance_pct) else {
            issue(
                "unverified",
                "fet.leakage",
                "leakageUa, tolerancePct".into(),
            );
            return Value::Null;
        };
        let current = ua * 1e-6;
        let worst = ohms * (1. + pct / 100.);
        let drive = current * worst;
        let limit = self
            .off_v
            .filter(|_| current > 0.)
            .map(|v| v / (current * (1. + pct / 100.)));
        if let Some(max) = self.off_v.filter(|v| drive > v + 1e-9) {
            issue("error", "fet.highZ", format!("{drive:.4} > {max:.4} V"));
        }
        let rating = if n {
            self.vgs_max_v
        } else {
            self.vgs_min_v.map(|v| -v)
        };
        if let Some(max) = rating.filter(|v| drive > v + 1e-9) {
            issue(
                "unverified",
                "fet.highZClamp",
                format!("{drive:.4} > {max:.4} V"),
            );
        }
        json!({"worstOhms":worst,"driveV":drive,"maxOhms":limit})
    }

    fn check(
        &self,
        source: Option<Range>,
        n: bool,
        mut issue: impl FnMut(&str, &str, String),
    ) -> Value {
        let vgs = |gate: Option<Range>| gate.zip(source).map(|([lo, hi], [a, b])| [lo - b, hi - a]);
        let on = vgs(self.gate_on_v);
        let off = vgs(self.gate_off_v);
        let mut missing = vec![];
        for (key, known) in [
            ("gateOnV", self.gate_on_v.is_some()),
            ("gateOffV", self.gate_off_v.is_some()),
            ("driveV", self.drive_v.is_some()),
            ("offV", self.off_v.is_some()),
            ("vgsMinV", self.vgs_min_v.is_some()),
            ("vgsMaxV", self.vgs_max_v.is_some()),
        ] {
            if !known {
                missing.push(key);
            }
        }
        if !missing.is_empty() {
            issue("unverified", "fet.inputs", missing.join(", "));
        }
        for (state, range) in [("ON", on), ("OFF", off)] {
            let Some([lo, hi]) = range else { continue };
            if let Some(min) = self.vgs_min_v.filter(|v| lo < v - 1e-9) {
                issue(
                    "error",
                    "fet.rating",
                    format!("{state} {lo:.4} < {min:.4} V"),
                );
            }
            if let Some(max) = self.vgs_max_v.filter(|v| hi > v + 1e-9) {
                issue(
                    "error",
                    "fet.rating",
                    format!("{state} {hi:.4} > {max:.4} V"),
                );
            }
        }
        // Change sign for P-channel parts only after testing the signed absolute limits.
        let drive = on.map(|[lo, hi]| if n { lo } else { -hi });
        let residual = off.map(|[lo, hi]| if n { hi } else { -lo });
        if let Some((actual, min)) = drive.zip(self.drive_v).filter(|(v, min)| *v < min - 1e-9) {
            issue("error", "fet.drive", format!("{actual:.4} < {min:.4} V"));
        }
        if let Some((actual, max)) = residual.zip(self.off_v).filter(|(v, max)| *v > max + 1e-9) {
            issue("error", "fet.off", format!("{actual:.4} > {max:.4} V"));
        }
        json!({"sourceV":source,"onVgs":on,"offVgs":off,"driveV":drive,"residualV":residual})
    }
}

fn channel(kind: &str) -> Option<&'static str> {
    match kind {
        "Q_NMOS" | "2N7000" | "2N7002" | "BSS138" | "AO3400A" => Some("N"),
        "Q_PMOS" | "BSS84" | "AO3401A" => Some("P"),
        _ => {
            let (name, order) = kind.rsplit_once('_')?;
            if !matches!(order, "GSD" | "GDS" | "SDG" | "SGD" | "DSG" | "DGS") {
                return None;
            }
            match name {
                "Q_NMOS" => Some("N"),
                "Q_PMOS" => Some("P"),
                _ => None,
            }
        }
    }
}

fn pin<'a>(part: &Part<'a>, role: &str) -> Option<&'a str> {
    let mut matches = part
        .functions
        .iter()
        .filter(|(number, f)| **f == role || f.split_once('_') == Some((role, **number)));
    let (&number, _) = matches.next()?;
    matches.next().is_none().then_some(number)
}

fn polarity(d: &Part, anode: &str, cathode: &str) -> Option<bool> {
    let a = d.net(pin(d, "A")?);
    let k = d.net(pin(d, "K")?);
    Some(a == anode && k == cathode)
}

fn protection(
    c: &Circuit,
    rails: &Voltages,
    n: bool,
    source: &str,
    drain: &str,
    mut issue: impl FnMut(&str, &str, String),
) -> Result<Vec<Value>> {
    let mut loads = vec![];
    for (&r, p) in &c.parts {
        if !p.fitted
            || !matches!(p.kind, "L" | "L_Small")
            || p.pins.len() != 2
            || !p.pins.values().any(|&net| net == drain)
        {
            continue;
        }
        if loads.len() >= 8 || r.len() > 64 {
            return Err(invalid("Too many MOSFET load branches or long reference"));
        }
        let other = p
            .pins
            .values()
            .copied()
            .find(|&net| net != drain)
            .unwrap_or("");
        if other.len() > 128 {
            return Err(invalid("MOSFET load net too long"));
        }
        let simple = if n {
            c.grounded.contains(source) && rails.contains_key(other)
        } else {
            rails.contains_key(source) && c.grounded.contains(other)
        };
        let mut diodes = vec![];
        for (&id, d) in &c.parts {
            if !d.bridges(drain, other)
                || !matches!(d.kind, "D" | "D_Small" | "D_Schottky" | "D_Schottky_Small")
            {
                continue;
            }
            if diodes.len() >= 8 || id.len() > 64 {
                return Err(invalid("Too many flyback diodes or long reference"));
            }
            let correct = if !simple {
                None
            } else if n {
                polarity(d, drain, other)
            } else {
                polarity(d, other, drain)
            };
            if correct == Some(false) {
                issue(
                    "error",
                    "fet.flybackPolarity",
                    format!("{r} · {id} · {drain} ↔ {other}"),
                );
            } else if correct.is_none() {
                issue("unverified", "fet.flyback", format!("{r} · {id}"));
            }
            diodes.push(json!({"ref":id,"correct":correct}));
        }
        if diodes.is_empty() {
            issue(
                "unverified",
                "fet.flyback",
                format!("{r} · {drain} ↔ {other}"),
            );
        }
        loads.push(json!({"ref":r,"net":other,"diodes":diodes}));
    }
    Ok(loads)
}

pub(super) fn screen(c: &Circuit, rails: &Voltages, plan: Option<&Value>) -> Result<Value> {
    let mut inputs = match plan {
        Some(v) => serde_json::from_value::<BTreeMap<String, Drive>>(v.clone())
            .map_err(|_| invalid("Expected MOSFET inputs keyed by reference"))?,
        None => BTreeMap::new(),
    };
    let mut rows = vec![];
    let mut devices = vec![];
    for (&r, q) in &c.parts {
        if !q.fitted {
            continue;
        }
        let ch = channel(q.kind);
        let roles = ["G", "S", "D"].map(|role| pin(q, role));
        if ch.is_none()
            && !(q.kind.starts_with("Q_") && q.kind.contains("MOS"))
            && !(r.starts_with('Q') && roles.iter().all(Option::is_some))
        {
            continue;
        }
        if devices.len() >= 32
            || r.len() > 64
            || q.kind.len() > 128
            || q.pins
                .iter()
                .any(|(p, net)| p.len() > 32 || net.len() > 128)
        {
            return Err(invalid("Too many MOSFETs or oversized pin fields"));
        }
        let mut issue =
            |level: &str, rule: &str, detail: String| rows.push(json!([level, rule, r, detail]));
        let mut device = json!({"ref":r,"kind":q.kind,"channel":ch});
        let (Some(ch), [Some(g), Some(s), Some(d)], 3) = (ch, roles, q.pins.len()) else {
            issue("unverified", "fet.symbol", q.kind.into());
            devices.push(device);
            continue;
        };
        let n = ch == "N";
        let (gate, source, drain) = (q.net(g), q.net(s), q.net(d));
        device["pins"] = json!({"G":[g,gate],"S":[s,source],"D":[d,drain]});
        let input = inputs.remove(r).unwrap_or_default();
        input.validate()?;
        if gate == source || gate == drain || drain == source {
            issue(
                "unverified",
                "fet.shared",
                format!("G {gate} · S {source} · D {drain}"),
            );
            devices.push(device);
            continue;
        }
        for (role, p, net) in [("G", g, gate), ("S", s, source), ("D", d, drain)] {
            if !c.populated.contains(net) {
                issue("unverified", "fet.open", format!("{role} · {p} · {net}"));
            }
        }
        let mut bias = vec![];
        let mut clamps = vec![];
        let mut conductance = 0.;
        let mut known = true;
        let mut paths = vec![];
        let mut gate_parts = 0;
        let mut extra_pull = false;
        for (&id, p) in &c.parts {
            if !p.fitted || id == r || !p.pins.values().any(|&net| net == gate) {
                continue;
            }
            gate_parts += 1;
            if id.len() > 64 || p.value.len() > 128 || gate_parts > 32 {
                return Err(invalid("Excessive MOSFET gate network"));
            }
            if matches!(p.kind, "R" | "R_Small") && p.bridges(gate, source) {
                let value = ohms(p.value).filter(|v| *v == 0. || (1e-6..=1e12).contains(v));
                if let Some(v) = value.filter(|v| *v > 0.) {
                    conductance += 1. / v;
                } else {
                    known = false;
                    issue(
                        if value == Some(0.) {
                            "error"
                        } else {
                            "unverified"
                        },
                        "fet.biasValue",
                        format!("{id} · {}", p.value),
                    );
                }
                bias.push(json!({"ref":id,"value":p.value}));
            } else if matches!(p.kind, "D_Zener" | "D_Zener_Small") && p.bridges(gate, source) {
                let correct = if n {
                    polarity(p, source, gate)
                } else {
                    polarity(p, gate, source)
                };
                if correct != Some(true) {
                    issue("unverified", "fet.clamp", id.into());
                }
                clamps.push(json!({"ref":id,"correct":correct}));
            } else if matches!(p.kind, "R" | "R_Small") {
                let Some(net) = p.pins.values().copied().find(|&net| net != gate) else {
                    continue;
                };
                if net.len() > 128 {
                    return Err(invalid("MOSFET gate net too long"));
                }
                if rails.contains_key(net) || c.grounded.contains(net) || net == drain {
                    extra_pull = true;
                    issue(
                        "unverified",
                        "fet.pull",
                        format!("{id} · {} → {net}", p.value),
                    );
                } else if c.populated.contains(net) {
                    paths.push(json!({"ref":id,"net":net,"value":p.value}));
                } else {
                    issue("unverified", "fet.open", format!("{id} · {net}"));
                }
            } else if !p.bridges(gate, source)
                && !matches!(
                    p.kind,
                    "C" | "C_Small" | "D" | "D_Small" | "D_Zener" | "D_Zener_Small"
                )
            {
                paths.push(json!({"ref":id,"net":gate}));
            }
        }
        if bias.is_empty() {
            issue("unverified", "fet.bias", format!("{gate} ↔ {source}"));
        }
        if paths.is_empty() || c.grounded.contains(gate) || rails.contains_key(gate) {
            issue("unverified", "fet.driver", gate.into());
        }
        let src = if c.grounded.contains(source) {
            Some([0., 0.])
        } else {
            rails.get(source).copied().flatten()
        };
        if src.is_none() {
            issue("unverified", "fet.source", source.into());
        }
        let voltage = input.check(src, n, &mut issue);
        let loads = protection(c, rails, n, source, drain, &mut issue)?;
        device["paths"] = json!(paths);
        device["bias"] = json!(bias);
        let equivalent = (known && conductance > 0.).then(|| 1. / conductance);
        device["biasOhms"] = json!(equivalent);
        if let Some(resistance) = equivalent
            .filter(|_| !extra_pull && !c.grounded.contains(gate) && !rails.contains_key(gate))
        {
            device["highZ"] = input.high_z(resistance, n, &mut issue);
        }
        device["clamps"] = json!(clamps);
        device["loads"] = json!(loads);
        device["voltage"] = voltage;
        devices.push(device);
    }
    if !inputs.is_empty() {
        return Err(invalid("Unknown, unsupported or unfitted MOSFET reference"));
    }
    let status = if rows.iter().any(|r| r[0] == "unverified") {
        "incomplete"
    } else if !rows.is_empty() {
        "findings"
    } else if devices.is_empty() {
        "not_applicable"
    } else {
        "screened"
    };
    Ok(json!({"status":status,"rows":rows,"mosfet":{"devices":devices,"inputs":plan}}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Circuit<'static> {
        let part = |kind, value, pins: &[(&'static str, &'static str, &'static str)]| Part {
            kind,
            value,
            fitted: true,
            pins: pins.iter().map(|&(p, _, net)| (p, net)).collect(),
            functions: pins.iter().map(|&(p, f, _)| (p, f)).collect(),
            ..Part::default()
        };
        let pair = |a, b| [("1", "", a), ("2", "", b)];
        Circuit {
            parts: BTreeMap::from([
                (
                    "Q1",
                    part(
                        "Q_NMOS_DSG",
                        "N",
                        &[
                            ("1", "D_1", "OUT"),
                            ("2", "S_2", "GND"),
                            ("3", "G_3", "GATE"),
                        ],
                    ),
                ),
                ("R1", part("R", "47k", &pair("GATE", "GND"))),
                ("R2", part("R", "100", &pair("GATE", "PWM"))),
                (
                    "D1",
                    part("D_Zener", "Z", &[("1", "K_1", "GATE"), ("2", "A_2", "GND")]),
                ),
                ("L1", part("L", "1m", &pair("OUT", "VDD"))),
                (
                    "D2",
                    part("D", "D", &[("1", "K", "VDD"), ("2", "A", "OUT")]),
                ),
            ]),
            grounded: ["GND"].into(),
            populated: ["VDD", "OUT", "PWM", "GATE", "GND"].into(),
        }
    }

    fn rails() -> Voltages<'static> {
        BTreeMap::from([("VDD", Some([3.2, 3.4]))])
    }

    fn plan() -> Value {
        json!({"Q1":{"gateOnV":[2.5,3.4],"gateOffV":[-0.1,0.2],"driveV":2.5,"offV":0.2,"leakageUa":2,"tolerancePct":5,"vgsMinV":-1,"vgsMaxV":3.4}})
    }

    fn rules(r: &Value) -> Vec<&str> {
        r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v[1].as_str().unwrap())
            .collect()
    }

    #[test]
    fn numbered_roles_limits_and_parallel_bias() {
        let mut c = sample();
        c.parts.insert(
            "R3",
            Part {
                kind: "R",
                value: "47k",
                fitted: true,
                pins: c.parts["R1"].pins.clone(),
                ..Default::default()
            },
        );
        let r = screen(&c, &rails(), Some(&plan())).unwrap();
        assert_eq!(r["status"], "screened");
        let q = &r["mosfet"]["devices"][0];
        assert_eq!(q["pins"]["G"], json!(["3", "GATE"]));
        assert_eq!(q["biasOhms"], 23500.);
        assert_eq!(q["paths"][0]["net"], "PWM");
        assert_eq!(q["loads"][0]["diodes"][0]["correct"], true);
        assert_eq!(q["clamps"][0]["correct"], true);
        let mut bad = plan();
        bad["Q1"]["gateOnV"] = json!([2.4, 3.5]);
        bad["Q1"]["gateOffV"] = json!([-1.1, 0.3]);
        assert_eq!(
            rules(&screen(&c, &rails(), Some(&bad)).unwrap()),
            ["fet.rating", "fet.rating", "fet.drive", "fet.off"]
        );
    }

    #[test]
    fn high_side_uses_rail_bounds_and_reversed_drive() {
        let mut c = sample();
        c.parts.get_mut("Q1").unwrap().kind = "Q_PMOS_DSG";
        for p in c.parts.values_mut() {
            for net in p.pins.values_mut() {
                *net = match *net {
                    "GND" => "VDD",
                    "VDD" => "GND",
                    x => x,
                };
            }
        }
        for id in ["D1", "D2"] {
            let p = c.parts.get_mut(id).unwrap();
            p.functions = BTreeMap::from([("1", "A"), ("2", "K")]);
        }
        let mut input = json!({"Q1":{"gateOnV":[0,0.2],"gateOffV":[3.1,3.4],"driveV":3,"offV":0.3,"leakageUa":2,"tolerancePct":5,"vgsMinV":-3.4,"vgsMaxV":1}});
        let r = screen(&c, &rails(), Some(&input)).unwrap();
        assert_eq!(r["status"], "screened", "{r}");
        assert_eq!(
            r["mosfet"]["devices"][0]["voltage"]["onVgs"],
            json!([-3.4, -3.0])
        );
        input["Q1"]["gateOffV"] = json!([2.6, 3.4]);
        input["Q1"]["vgsMinV"] = json!(-3.3);
        assert_eq!(
            rules(&screen(&c, &rails(), Some(&input)).unwrap()),
            ["fet.rating", "fet.off"]
        );
        let unknown = screen(&c, &BTreeMap::from([("VDD", None)]), Some(&input)).unwrap();
        assert_eq!(rules(&unknown), ["fet.source"]);
        assert!(unknown["mosfet"]["devices"][0]["voltage"]["onVgs"].is_null());
    }

    #[test]
    fn dnp_bias_reversed_clamp_and_flyback() {
        let mut c = sample();
        c.parts.get_mut("R1").unwrap().fitted = false;
        for id in ["D1", "D2"] {
            c.parts.get_mut(id).unwrap().functions = BTreeMap::from([("1", "A"), ("2", "K")]);
        }
        let r = screen(&c, &rails(), Some(&plan())).unwrap();
        assert_eq!(rules(&r), ["fet.clamp", "fet.bias", "fet.flybackPolarity"]);
        c.parts.get_mut("D2").unwrap().fitted = false;
        c.parts.get_mut("D1").unwrap().fitted = false;
        c.parts.get_mut("R2").unwrap().fitted = false;
        assert_eq!(
            rules(&screen(&c, &rails(), None).unwrap()),
            ["fet.bias", "fet.driver", "fet.inputs", "fet.flyback"]
        );
        c.parts.get_mut("Q1").unwrap().fitted = false;
        assert_eq!(
            screen(&c, &rails(), None).unwrap()["status"],
            "not_applicable"
        );
        assert!(screen(&c, &rails(), Some(&plan())).is_err());
    }

    #[test]
    fn ambiguous_pins_and_unknown_channel_never_guess() {
        let mut c = sample();
        c.parts.get_mut("Q1").unwrap().functions.insert("3", "G_1");
        assert_eq!(rules(&screen(&c, &rails(), None).unwrap()), ["fet.symbol"]);
        let mut c = sample();
        c.parts.get_mut("Q1").unwrap().kind = "Custom";
        assert_eq!(rules(&screen(&c, &rails(), None).unwrap()), ["fet.symbol"]);
        let mut c = sample();
        c.parts.get_mut("Q1").unwrap().pins.insert("1", "GATE");
        assert_eq!(rules(&screen(&c, &rails(), None).unwrap()), ["fet.shared"]);
    }

    #[test]
    fn unknown_and_shorted_bias_do_not_report_an_equivalent() {
        for (value, severity) in [("DNI", "unverified"), ("0R", "error")] {
            let mut c = sample();
            c.parts.get_mut("R1").unwrap().value = value;
            let r = screen(&c, &rails(), Some(&plan())).unwrap();
            assert_eq!(rules(&r), ["fet.biasValue"]);
            assert_eq!(r["rows"][0][0], severity);
            assert!(r["mosfet"]["devices"][0]["biasOhms"].is_null());
        }
    }

    #[test]
    fn high_impedance_bias_needs_leakage_and_tolerance() {
        let mut input = plan();
        let read = |v: &Value| screen(&sample(), &rails(), Some(v)).unwrap();
        let result = read(&input);
        let z = &result["mosfet"]["devices"][0]["highZ"];
        assert_eq!(z["worstOhms"], 49350.);
        assert!((z["driveV"].as_f64().unwrap() - 0.0987).abs() < 1e-9);
        assert!((z["maxOhms"].as_f64().unwrap() - 95238.095238).abs() < 1e-5);
        input["Q1"]["leakageUa"] = json!(5);
        assert_eq!(rules(&read(&input)), ["fet.highZ"]);
        input["Q1"]["leakageUa"] = json!(0);
        assert!(read(&input)["mosfet"]["devices"][0]["highZ"]["maxOhms"].is_null());
        input["Q1"].as_object_mut().unwrap().remove("tolerancePct");
        assert_eq!(rules(&read(&input)), ["fet.leakage"]);
        let mut c = sample();
        c.parts.get_mut("R2").unwrap().pins.insert("2", "VDD");
        let extra = screen(&c, &rails(), Some(&input)).unwrap();
        assert!(rules(&extra).contains(&"fet.pull"));
        assert!(extra["mosfet"]["devices"][0]["highZ"].is_null());
    }

    #[test]
    fn invalid_or_stale_inputs_fail_locally_and_change_context() {
        for bad in [
            json!({"Q2":{}}),
            json!({"Q1":{"gateOnV":[3,1]}}),
            json!({"Q1":{"offV":2,"driveV":2}}),
            json!({"Q1":{"vgsMinV":3}}),
            json!({"Q1":{"threshold":2}}),
        ] {
            assert!(screen(&sample(), &rails(), Some(&bad)).is_err());
        }
        let mut a = json!({"revision":"a","mosfetRevision":"1","powerRevision":"x"});
        let mut b = a.clone();
        b["mosfetRevision"] = json!("2");
        identify(&mut a, "board", None, None);
        identify(&mut b, "board", None, None);
        assert_ne!(a["contextId"], b["contextId"]);
    }
}
