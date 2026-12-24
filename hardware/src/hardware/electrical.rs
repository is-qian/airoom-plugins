use super::*;
use sexpr::Node;
use std::collections::BTreeMap;

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Profile {
    microstrip: Option<[f64; 2]>,
    copper_um: Option<f64>,
    current_a: BTreeMap<String, f64>,
    thermal: BTreeMap<String, [f64; 4]>,
    pairs: Vec<(String, String, f64)>,
    reference: Option<(String, String)>,
}
#[derive(Default)]
struct Trace {
    length: f64,
    min: f64,
    max: f64,
    squares: f64,
    vias: usize,
    arcs: usize,
    inner: bool,
    samples: usize,
    gaps: usize,
    unsupported: bool,
}
fn impedance(width: f64, [height, er]: [f64; 2]) -> f64 {
    let u = width / height;
    let eff = (er + 1.) / 2. + (er - 1.) / 2. / (1. + 12. / u).sqrt();
    if u <= 1. {
        60. / eff.sqrt() * (8. / u + u / 4.).ln()
    } else {
        120. * std::f64::consts::PI / eff.sqrt() / (u + 1.393 + 0.667 * (u + 1.444).ln())
    }
}

fn inside([x, y]: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut a = poly[poly.len() - 1];
    let mut hit = false;
    for &b in poly {
        if (a[1] > y) != (b[1] > y) && x < (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0] {
            hit = !hit
        }
        a = b;
    }
    hit
}
pub fn analyse(text: &str, plan: Option<&Value>) -> Result<Value> {
    let cfg: Profile = match plan {
        Some(v) if v.to_string().len() <= 16384 => serde_json::from_value(v.clone())?,
        None => Profile::default(),
        _ => return Err(invalid("Electrical profile exceeds 16 KiB")),
    };
    if cfg
        .microstrip
        .is_some_and(|[h, e]| !(0.01..=10.).contains(&h) || !(1.0..=20.).contains(&e))
        || cfg.copper_um.is_some_and(|t| !(1.0..=500.).contains(&t))
        || cfg.current_a.values().any(|i| !(0.0..=1000.).contains(i))
        || (!cfg.current_a.is_empty() && cfg.copper_um.is_none())
    {
        return Err(invalid(
            "Check substrate height, relative permittivity, current and copper thickness",
        ));
    }
    let pcb = Node::parse(text)?;
    let names = pcb
        .all("net")
        .map(|n| (n.val(1), n.val(2)))
        .collect::<BTreeMap<_, _>>();
    let resolve = |id| names.get(id).copied().unwrap_or(id);
    let mut rows = vec![];
    let mut fills = vec![];
    let mut edges = 0;
    if let Some((net, layer)) = &cfg.reference {
        if net.is_empty() || !layer.ends_with(".Cu") {
            return Err(invalid("Expected reference net and copper layer"));
        }
        for z in pcb.all("zone").filter(|z| resolve(z.field("net")) == net) {
            for shape in z
                .all("filled_polygon")
                .filter(|p| p.field("layer") == layer)
            {
                let pts = shape.get("pts").ok_or_else(sexpr::bad)?;
                let poly = pts
                    .children
                    .iter()
                    .map(|n| {
                        if n.tag() == "xy" {
                            Ok([n.num(1)?, n.num(2)?])
                        } else {
                            Err(sexpr::bad())
                        }
                    })
                    .collect::<Result<Vec<_>>>()?;
                if poly.len() < 3 {
                    return Err(sexpr::bad());
                }
                edges += poly.len();
                fills.push(poly);
            }
        }
        rows.push(json!([
            "Reference",
            net,
            layer,
            format!("{} filled polygons", fills.len()),
            if fills.is_empty() {
                "not checked"
            } else {
                "centreline samples only"
            }
        ]));
    }
    let mut nets = BTreeMap::<&str, Trace>::new();
    let mut budget = 10_000_000usize;
    for s in &pcb.children {
        if !matches!(s.tag(), "via" | "arc" | "segment") {
            continue;
        }
        let name = resolve(s.field("net"));
        let t = nets.entry(name).or_default();
        if s.tag() == "via" {
            t.vias += 1;
            continue;
        }
        if s.tag() == "arc" {
            t.arcs += 1;
            continue;
        }
        let [x, y] = s.xy("start")?;
        let [u, v] = s.xy("end")?;
        let len = (x - u).hypot(y - v);
        let width = s.get("width").ok_or_else(sexpr::bad)?.num(1)?;
        if width < 0.001 {
            return Err(sexpr::bad());
        }
        t.length += len;
        t.squares += len / width;
        t.min = if t.min == 0. { width } else { width.min(t.min) };
        t.max = t.max.max(width);
        t.inner |= !matches!(s.field("layer"), "F.Cu" | "B.Cu");
        if let Some((net, layer)) = &cfg.reference {
            if fills.is_empty() || name == net {
                continue;
            }
            let steps = (len / 0.25).ceil().max(1.) as usize;
            let cost = (steps + 1).saturating_mul(edges);
            if layer == s.field("layer") || cost > budget {
                t.unsupported = true;
                continue;
            }
            budget -= cost;
            for i in 0..=steps {
                let k = i as f64 / steps as f64;
                t.samples += 1;
                if !fills
                    .iter()
                    .any(|p| inside([x + k * (u - x), y + k * (v - y)], p))
                {
                    t.gaps += 1
                }
            }
        }
    }
    for (&name, t) in &nets {
        let mut row = vec![
            name.to_string(),
            format!("{:.3} mm", t.length),
            format!("{} vias · {} arcs excluded", t.vias, t.arcs),
        ];
        if let Some(stack) = cfg.microstrip.filter(|_| !t.inner && t.min > 0.) {
            row.push(format!(
                "Z₀ ≈ {:.2}–{:.2} Ω",
                impedance(t.max, stack),
                impedance(t.min, stack)
            ));
        }
        if t.samples > 0 {
            row.push(format!("plane gaps {}/{}", t.gaps, t.samples))
        }
        if t.unsupported || t.inner {
            row.push("partial coverage".into())
        }
        if let Some(um) = cfg.copper_um.filter(|_| t.length > 0.) {
            let r = 0.01724 * t.squares / um;
            row.push(format!("ΣR ≈ {:.3} mΩ", r * 1000.));
            if let Some(i) = cfg.current_a.get(name) {
                row.push(format!(
                    "series estimate {:.3} mV · {:.3} mW",
                    1000. * i * r,
                    1000. * i * i * r
                ))
            }
        }
        rows.push(json!(row));
    }
    for name in cfg
        .current_a
        .keys()
        .filter(|n| !nets.get(n.as_str()).is_some_and(|t| t.length > 0.))
    {
        rows.push(json!(["missing trace", name]))
    }
    for (a, b, tolerance) in cfg.pairs {
        if tolerance < 0. || a == b {
            return Err(invalid("Invalid pair tolerance or repeated net"));
        }
        let valid = |n: &String| {
            nets.get(n.as_str())
                .filter(|t| t.arcs + t.vias == 0 && t.length > 0.)
        };
        if let (Some(x), Some(y)) = (valid(&a), valid(&b)) {
            let delta = (x.length - y.length).abs();
            rows.push(json!([
                "ΔL",
                a,
                b,
                format!("{delta:.4} mm"),
                if delta > tolerance {
                    "over limit"
                } else {
                    "within length tolerance"
                }
            ]));
        } else {
            rows.push(json!([
                "ΔL",
                a,
                b,
                "incomplete: check net names, arcs and vias"
            ]))
        }
    }
    let refs = pcb
        .all("footprint")
        .map(|p| p.prop("Reference"))
        .collect::<std::collections::BTreeSet<_>>();
    for (r, [ambient, watts, theta, limit]) in cfg.thermal {
        if !(-273.0..=1000.).contains(&ambient)
            || !(0.0..=1e5).contains(&watts)
            || !(0.0..=1e6).contains(&theta)
            || !(-273.0..=1000.).contains(&limit)
        {
            return Err(invalid("Check thermal parameters"));
        }
        let tj = ambient + watts * theta;
        if !refs.contains(r.as_str()) {
            rows.push(json!(["missing reference", r]));
            continue;
        }
        rows.push(json!([
            r,
            format!("Tj ≈ {tj:.2} °C"),
            format!("margin {:.2} °C", limit - tj),
            if tj > limit { "over limit" } else { "estimate" }
        ]));
    }
    Ok(
        json!({"rows":rows,"scope":"Straight trace totals only. Assumed microstrip and series copper at 20 °C. Sampled filled zones. Lumped thermal estimates. No field or thermal solver."}),
    )
}
