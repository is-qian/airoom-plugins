use super::{limits, netlist::Circuit, *};
use std::collections::{BTreeMap, BTreeSet};

const MODES: [&str; 3] = ["standby", "run", "peak"];
type Currents = [f64; 3];

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Input {
    volts: Option<f64>,
    #[serde(default)]
    tolerance_v: f64,
    limit_ma: Option<f64>,
    headroom_v: Option<f64>,
    extra_ma: Option<Currents>,
    #[serde(default)]
    loads_ma: BTreeMap<String, Currents>,
}

#[derive(Default)]
struct Rail<'a> {
    loads: BTreeMap<&'a str, Vec<&'a str>>,
    drivers: BTreeSet<&'a str>,
    ldo: Option<(&'a str, &'a str, &'static limits::Ldo)>,
    input: Input,
    known: Currents,
    complete: bool,
    loss: Option<Currents>,
    available_v: Option<f64>,
}

fn pins_match(part: &netlist::Part, spec: &limits::Datasheet) -> bool {
    let named = |pin: &str, name: &str, kind: &str| {
        part.power.get(pin).is_some_and(|&(role, label)| {
            role == kind
                && label
                    .split('_')
                    .next()
                    .unwrap_or("")
                    .eq_ignore_ascii_case(name)
        })
    };
    part.footprint == spec.package
        && (named(spec.ground, "GND", "power_in") || named(spec.ground, "VSS", "power_in"))
        && spec.inputs.iter().all(|p| named(p.pin, p.name, "power_in"))
        && spec
            .ldo
            .as_ref()
            .is_none_or(|l| named(l.output, "VOUT", "power_out"))
}

fn add(sum: &mut Currents, values: Currents) {
    for (s, v) in sum.iter_mut().zip(values) {
        *s += v;
    }
}

fn validate(input: &Input, rail: &Rail) -> Result<()> {
    if input.volts.is_some_and(|v| v <= 0. || v > 1000.)
        || input.tolerance_v < 0.
        || (input.tolerance_v > 0. && input.tolerance_v >= input.volts.unwrap_or(0.))
        || input.limit_ma.is_some_and(|v| v <= 0. || v > 1e6)
        || input
            .headroom_v
            .is_some_and(|v| rail.ldo.is_none() || !(0.0..=1000.).contains(&v))
        || input
            .loads_ma
            .keys()
            .any(|r| !rail.loads.contains_key(r.as_str()))
        || input
            .loads_ma
            .values()
            .chain(input.extra_ma.iter())
            .flatten()
            .any(|v| !(0.0..=1e6).contains(v))
    {
        return Err(invalid(
            "Check rail voltages, limits, load references and non-negative mA triples",
        ));
    }
    Ok(())
}

fn voltage(rail: &Rail) -> Option<(f64, f64)> {
    let v = rail.input.volts?;
    Some((v - rail.input.tolerance_v, v + rail.input.tolerance_v))
}

pub(super) type Voltages<'a> = BTreeMap<&'a str, Option<[f64; 2]>>;

pub(super) struct Audit<'a> {
    pub(super) report: Value,
    pub(super) voltages: Voltages<'a>,
}

pub(super) fn audit<'a>(circuit: &Circuit<'a>, plan: Option<&Value>) -> Result<Audit<'a>> {
    let mut rails = BTreeMap::<&str, Rail>::new();
    let mut rows = vec![];
    let mut sources = BTreeMap::new();
    let mut devices = vec![];
    let mut links = vec![];
    let mut returns = BTreeSet::new();
    for part in circuit.parts.values().filter(|p| p.fitted) {
        for (&pin, &(_, label)) in &part.power {
            if matches!(
                label
                    .split('_')
                    .next()
                    .unwrap_or("")
                    .to_ascii_uppercase()
                    .as_str(),
                "GND" | "VSS" | "VSSA" | "AGND" | "DGND"
            ) {
                returns.insert(part.net(pin));
            }
        }
    }
    for (&r, part) in &circuit.parts {
        if !part.fitted {
            continue;
        }
        let profile = limits::lookup(part.mpn);
        let matched = profile.filter(|s| pins_match(part, s));
        let mut included = false;
        for (&pin, &(kind, label)) in &part.power {
            let net = part.net(pin);
            if returns.contains(net) || circuit.grounded.contains(net) {
                if kind == "power_out"
                    || matched.is_some_and(|s| s.inputs.iter().any(|p| p.pin == pin))
                {
                    rows.push(json!([
                        if returns.contains(net) {
                            "error"
                        } else {
                            "unverified"
                        },
                        "power.return",
                        r,
                        pin,
                        net
                    ]));
                }
                continue;
            }
            if net.len() > 128 || r.len() > 64 || pin.len() > 32 || part.mpn.len() > 128 {
                return Err(invalid("Power net or device identifier too long"));
            }
            included = true;
            let rail = rails.entry(net).or_default();
            if !circuit.populated.contains(net) {
                rows.push(json!(["unverified", "power.open", r, pin, label, net]));
            }
            if kind == "power_out" {
                rail.drivers.insert(r);
            } else {
                rail.loads.entry(r).or_default().push(pin);
            }
        }
        if let Some(s) = matched {
            sources.insert(part.mpn, s);
            if let Some(ldo) = &s.ldo {
                let (vin, out) = (part.net(s.inputs[0].pin), part.net(ldo.output));
                if rails.contains_key(vin) && rails.contains_key(out) {
                    links.push((vin, out, r, ldo));
                }
                if part.net("3") != vin {
                    rows.push(json!([
                        "unverified",
                        "power.enable",
                        r,
                        "3",
                        part.net("3"),
                        "DS39724 p.8"
                    ]));
                }
            }
        } else if profile.is_some() || included {
            rows.push(json!([
                "unverified",
                if profile.is_some() {
                    "power.pinout"
                } else {
                    "power.unknown"
                },
                r,
                part.mpn,
                part.footprint
            ]));
        }
        if included || profile.is_some() {
            devices.push(json!({"ref":r,"mpn":part.mpn,"matched":matched.is_some()}));
        }
        if rails.len() > 32 || devices.len() > 128 || rows.len() > 256 {
            return Err(invalid(
                "Power screen supports up to 32 rails, 128 devices and 256 pin findings",
            ));
        }
    }
    let mut ambiguous_inputs = BTreeSet::new();
    for (vin, out, r, ldo) in links {
        if rails[out].drivers.len() == 1 {
            rails.get_mut(out).unwrap().ldo = Some((vin, r, ldo));
        } else {
            ambiguous_inputs.insert(vin);
        }
    }
    let mut inputs: BTreeMap<String, Input> = match plan {
        None => BTreeMap::new(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|_| {
            invalid("Expected power inputs by exact net, with three mA values per load")
        })?,
    };
    for (&net, rail) in &mut rails {
        let input = inputs.remove(net).unwrap_or_default();
        validate(&input, rail)?;
        rail.input = input;
        if rail.drivers.len() > 1 {
            rows.push(json!([
                "unverified",
                "power.drivers",
                rail.drivers.first(),
                net,
                rail.drivers.iter().copied().collect::<Vec<_>>().join(", ")
            ]));
        } else if rail.ldo.is_none() && !rail.drivers.is_empty() {
            rows.push(json!([
                "unverified",
                "power.driver",
                rail.drivers.first(),
                net
            ]));
        }
        if rail.input.volts.is_none()
            || rail.input.limit_ma.is_none()
            || rail.input.extra_ma.is_none()
        {
            rows.push(json!(["unverified", "power.inputs", "", net]));
        }
        rail.complete = rail.input.extra_ma.is_some()
            && rail.drivers.len() <= 1
            && !ambiguous_inputs.contains(net);
        rail.known = rail.input.extra_ma.unwrap_or_default();
        for (&r, pins) in &rail.loads {
            let part = &circuit.parts[r];
            if let Some(&ma) = rail.input.loads_ma.get(r) {
                add(&mut rail.known, ma);
            } else {
                rail.complete = false;
                rows.push(json!(["unverified", "power.current", r, net]));
            }
            let Some(spec) = sources.get(part.mpn).filter(|s| pins_match(part, s)) else {
                continue;
            };
            if let Some((lo, hi)) = voltage(rail) {
                for p in spec.inputs.iter().filter(|p| pins.contains(&p.pin)) {
                    let issue = if lo < p.min_v - 1e-9 || hi > p.max_v + 1e-9 {
                        Some(("error", "power.range"))
                    } else if p.name == "VDDA" && lo < 2.4 {
                        Some(("unverified", "power.analog"))
                    } else {
                        None
                    };
                    if let Some((severity, rule)) = issue {
                        rows.push(json!([
                            severity,
                            rule,
                            r,
                            p.pin,
                            p.name,
                            net,
                            format!("{lo:.4}–{hi:.4} V"),
                            format!("{}–{} V", p.min_v, p.max_v),
                            spec.source,
                            format!("p.{}", spec.page)
                        ]));
                    }
                }
            }
        }
    }
    if !inputs.is_empty() {
        return Err(invalid("Power profile names an unknown rail"));
    }
    let mut pending = rails.keys().copied().collect::<BTreeSet<_>>();
    // Fold each downstream current into its LDO input exactly once.
    while !pending.is_empty() {
        let next = pending.iter().copied().find(|net| {
            !pending
                .iter()
                .any(|n| rails[n].ldo.is_some_and(|(vin, _, _)| vin == *net))
        });
        let Some(net) = next else {
            for &n in &pending {
                rows.push(json!(["error", "power.cycle", rails[n].drivers.first(), n]));
                rails.get_mut(n).unwrap().complete = false;
            }
            break;
        };
        pending.remove(net);
        let out = &rails[net];
        let Some((vin, r, ldo)) = out.ldo else {
            continue;
        };
        let upstream = &rails[vin];
        let complete = out.complete;
        let current = out.known;
        let iq = upstream.input.loads_ma.get(r);
        if out.input.headroom_v.is_none() {
            rows.push(json!(["unverified", "power.headroom", r, net]));
        }
        if let (Some((min_in, _)), Some((_, max_out))) = (voltage(upstream), voltage(out)) {
            let delta = min_in - max_out;
            let needed = out.input.headroom_v.unwrap_or_default();
            if delta < needed - 1e-9 {
                rows.push(json!([
                    "error",
                    "power.dropout",
                    r,
                    vin,
                    net,
                    format!("{delta:.4} V < {needed:.4} V")
                ]));
            }
            let vout = out.input.volts.unwrap();
            if (vout - ldo.nominal_v).abs() > 1e-6 {
                rows.push(json!([
                    "unverified",
                    "power.nominal",
                    r,
                    net,
                    format!("{vout} V"),
                    format!("{} V", ldo.nominal_v)
                ]));
            }
            let loss = if let Some(iq) =
                iq.filter(|_| complete && delta >= needed - 1e-9 && out.input.headroom_v.is_some())
            {
                let v = upstream.input.volts.unwrap();
                Some(std::array::from_fn(|i| (v - vout) * current[i] + v * iq[i]))
            } else {
                None
            };
            let output = rails.get_mut(net).unwrap();
            output.loss = loss;
            output.available_v = Some(delta);
        }
        let parent = rails.get_mut(vin).unwrap();
        add(&mut parent.known, current);
        parent.complete &= complete;
    }
    let mut results = vec![];
    let mut voltages = BTreeMap::new();
    for (net, rail) in rails {
        voltages.insert(net, voltage(&rail).map(|(lo, hi)| [lo, hi]));
        let driver = rail.drivers.first().copied().unwrap_or("");
        let limit = rail
            .input
            .limit_ma
            .map(|ma| rail.ldo.map_or(ma, |(_, _, l)| ma.min(l.limit_ma)));
        let ceiling = limit.or_else(|| rail.ldo.map(|(_, _, l)| l.limit_ma));
        for (mode, ma) in MODES.iter().zip(rail.known) {
            if let Some(max) = ceiling.filter(|max| ma > *max + 1e-9) {
                rows.push(json!([
                    "error",
                    "power.over",
                    driver,
                    net,
                    mode,
                    format!("{ma:.4} mA > {max:.4} mA")
                ]));
            }
        }
        let upstream = rail.ldo.map(|(n, _, _)| n);
        let margin = limit
            .filter(|_| rail.complete)
            .map(|max| rail.known.map(|ma| max - ma));
        let mw = rail
            .input
            .volts
            .filter(|_| rail.complete)
            .map(|v| rail.known.map(|ma| ma * v));
        results.push(json!({"net":net,"drivers":rail.drivers,"loads":rail.loads,"upstream":upstream,
            "knownMa":rail.known,"complete":rail.complete,"effectiveLimitMa":limit,"marginMa":margin,"powerMw":mw,"lossMw":rail.loss,"availableV":rail.available_v}));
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
    Ok(Audit {
        voltages,
        report: json!({"rows":rows,"status":status,"power":{"rails":results,"devices":devices,"sources":sources,"modes":MODES,"inputs":plan}}),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const XML: &str = r#"<export><components>
    <comp ref="J1"/><comp ref="U2"><property name="MPN" value="AP2112K-3.3TRG1"/><footprint>pkg:SOT-23-5</footprint></comp>
    <comp ref="U3"><property name="MPN" value="SN65HVD230DR"/><footprint>SOIC-8_3.9x4.9mm_P1.27mm</footprint></comp>
    <comp ref="Y1"><property name="dnp"/></comp>
    </components><nets>
    <net name="IN"><node ref="J1" pin="1"/><node ref="U2" pin="1" pintype="power_in" pinfunction="VIN_1"/><node ref="U2" pin="3"/></net>
    <net name="GND"><node ref="U2" pin="2" pintype="power_in" pinfunction="GND"/><node ref="U3" pin="2" pintype="power_in" pinfunction="GND"/></net>
    <net name="OUT"><node ref="U2" pin="5" pintype="power_out" pinfunction="VOUT"/>
    <node ref="U3" pin="3" pintype="power_in" pinfunction="VCC"/>
    <node ref="Y1" pin="4" pintype="power_in" pinfunction="Vdd"/></net>
    </nets></export>"#;
    fn input() -> Value {
        json!({"IN":{"volts":5,"toleranceV":0.25,"limitMa":500,"loadsMa":{"U2":[0.1,0.1,0.1]},"extraMa":[0,0,0]},
               "OUT":{"volts":3.3,"toleranceV":0.3,"limitMa":300,"headroomV":0.4,"loadsMa":{"U3":[1,90,250]},"extraMa":[0,10,50]}})
    }
    fn run(xml: &str, p: &Value) -> Result<Value> {
        let doc = roxmltree::Document::parse(xml).unwrap();
        audit(&netlist::read(&doc)?, Some(p)).map(|a| a.report)
    }
    fn has(r: &Value, rule: &str) -> bool {
        r["rows"].as_array().unwrap().iter().any(|v| v[1] == rule)
    }
    #[test]
    fn budgets_propagate_once_with_iq_and_ignore_dnp() {
        let r = run(XML, &input()).unwrap();
        assert_eq!(r["status"], "screened", "{r}");
        let rails = &r["power"]["rails"];
        assert_eq!(rails[0]["knownMa"], json!([1.1, 100.1, 300.1]));
        assert_eq!(rails[1]["marginMa"], json!([299., 200., 0.]));
        assert!((rails[1]["availableV"].as_f64().unwrap() - 1.15).abs() < 1e-8);
        assert!((rails[1]["lossMw"][1].as_f64().unwrap() - 170.5).abs() < 1e-8);
        assert_eq!(r["power"]["devices"].as_array().unwrap().len(), 2);
        assert_eq!(r["power"]["sources"]["SN65HVD230DR"]["page"], 6);
    }
    #[test]
    fn partial_load_preserves_overload_and_suppresses_upstream_margin() {
        let xml = XML.replace(r#"<property name="dnp"/>"#, "");
        let mut p = input();
        p["IN"]["limitMa"] = json!(300);
        let r = run(&xml, &p).unwrap();
        assert_eq!(r["status"], "incomplete");
        for rule in ["power.unknown", "power.current", "power.over"] {
            assert!(has(&r, rule));
        }
        for rail in r["power"]["rails"].as_array().unwrap() {
            assert_eq!(rail["complete"], false);
            for field in ["powerMw", "marginMa", "lossMw"] {
                assert!(rail[field].is_null());
            }
        }
    }
    #[test]
    fn bounds_use_worst_supply_and_tighter_limit() {
        let mut p = input();
        p["OUT"]["limitMa"] = json!(800);
        p["OUT"]["toleranceV"] = json!(0.31);
        p["IN"]["volts"] = json!(4);
        p["OUT"]["extraMa"][2] = json!(351);
        let r = run(XML, &p).unwrap();
        for rule in ["power.range", "power.dropout", "power.over"] {
            assert!(has(&r, rule), "{r}");
        }
        let out = &r["power"]["rails"][1];
        assert_eq!(out["effectiveLimitMa"], 600.);
        assert_eq!(out["marginMa"][2], -1.);
        assert!(out["lossMw"].is_null());
        assert!(r["rows"]
            .as_array()
            .unwrap()
            .iter()
            .any(|row| row[1] == "power.range" && row[2] == "U3" && row[3] == "3"));
    }
    #[test]
    fn never_guess_limits_from_a_family_or_wrong_package() {
        for (text, rule) in [
            ("SN65HVD230DRX", "power.unknown"),
            ("SN65HVD230DR", "power.pinout"),
        ] {
            let xml = XML
                .replace("SN65HVD230DR", text)
                .replace("SOIC-8", "SOIC-16");
            let r = run(&xml, &input()).unwrap();
            assert!(has(&r, rule));
            assert!(r["power"]["sources"].get(text).is_none());
        }
        let xml = XML.replace("VIN_1", "EN_1");
        let r = run(&xml, &json!({})).unwrap();
        assert!(has(&r, "power.driver"));
        assert!(r["power"]["rails"][1]["upstream"].is_null());
    }
    #[test]
    fn reject_stale_loads_invalid_values_and_unsupported_shapes() {
        for p in [
            json!({"bad":{}}),
            json!({"IN":{"loadsMa":{"U3":[1,2,3]}}}),
            json!({"IN":{"extraMa":[1,2]}}),
            json!({"IN":{"loadsMa":{"U2":[-1,0,2]}}}),
            json!({"IN":{"volts":1,"toleranceV":1}}),
            json!({"IN":{"headroomV":0.1}}),
            json!({"OUT":{"limit":1}}),
        ] {
            assert!(run(XML, &p).is_err());
        }
    }
    #[test]
    fn no_double_count_for_multiple_pins_cycles_or_ambiguous_drivers() {
        let xml=XML.replace(r#"<node ref="U3" pin="3""#,r#"<node ref="U3" pin="4" pintype="power_in" pinfunction="VCC"/><node ref="U3" pin="3""#);
        assert_eq!(
            run(&xml, &input()).unwrap()["power"]["rails"][0]["knownMa"][2],
            300.1
        );
        let xml = XML
            .replace(
                r#"<node ref="U2" pin="5" pintype="power_out" pinfunction="VOUT"/>"#,
                "",
            )
            .replace(
                r#"<net name="IN">"#,
                r#"<net name="IN"><node ref="U2" pin="5" pintype="power_out" pinfunction="VOUT"/>"#,
            );
        assert!(has(&run(&xml, &json!({})).unwrap(), "power.cycle"));
        let xml = XML.replace(
            r#"<net name="OUT">"#,
            r#"<net name="OUT"><node ref="J1" pin="7" pintype="power_out"/>"#,
        );
        let mut plan = input();
        plan["OUT"].as_object_mut().unwrap().remove("headroomV");
        let r = run(&xml, &plan).unwrap();
        assert!(has(&r, "power.drivers"));
        assert!(r["power"]["rails"][0]["marginMa"].is_null());
    }
}
