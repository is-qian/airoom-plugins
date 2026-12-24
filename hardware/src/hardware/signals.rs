use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 2];
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct MatchGroup {
    nets: Vec<String>,
    max_delta_mm: Option<f64>,
    timing: Option<Timing>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Timing {
    ps_per_mm: BTreeMap<String, f64>,
    via_ps: Option<f64>,
    max_skew_ps: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(super) struct ReturnPath {
    net: String,
    reference: String,
    planes: BTreeMap<String, String>,
    stitch_mm: Option<f64>,
}

#[derive(Default)]
struct Route<'a> {
    lines: Vec<(&'a str, Point, Point)>,
    vias: Vec<Point>,
    arcs: bool,
    pads: usize,
}
impl Route<'_> {
    fn length(&self) -> Option<f64> {
        (!self.lines.is_empty() && !self.arcs)
            .then(|| self.lines.iter().map(|(_, a, b)| distance(*a, *b)).sum())
    }
    fn delay(&self, t: &Timing) -> Option<f64> {
        if self.pads != 2 {
            return None;
        }
        self.length()?;
        let mut sum = if self.vias.is_empty() {
            0.
        } else {
            self.vias.len() as f64 * t.via_ps?
        };
        for (layer, a, b) in &self.lines {
            sum += distance(*a, *b) * t.ps_per_mm.get(*layer)?;
        }
        Some(sum)
    }
}
fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn span(values: impl Iterator<Item = Option<f64>>) -> Option<f64> {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for v in values {
        let n = v?;
        lo = lo.min(n);
        hi = hi.max(n);
    }
    Some(hi - lo)
}

// Slice each filled polygon along the trace. Even/odd crossings retain interior cutouts.
fn gap(a: Point, b: Point, polys: &[Vec<Point>], budget: &mut usize) -> Result<Option<Point>> {
    let len = distance(a, b);
    if len < 1e-6 {
        return Err(sexpr::bad());
    }
    let (dx, dy) = ((b[0] - a[0]) / len, (b[1] - a[1]) / len);
    let local = |[x, y]: Point| {
        (
            (x - a[0]) * dx + (y - a[1]) * dy,
            (y - a[1]) * dx - (x - a[0]) * dy,
        )
    };
    let mut intervals = vec![];
    for poly in polys {
        *budget = budget
            .checked_sub(poly.len())
            .ok_or_else(|| invalid("Return path geometry budget exceeded. Check fewer nets"))?;
        let mut cuts = vec![];
        let (mut x, mut y) = local(*poly.last().ok_or_else(sexpr::bad)?);
        for &p in poly {
            let (u, v) = local(p);
            if (y > 0.) != (v > 0.) {
                cuts.push(x + (u - x) * y / (y - v))
            }
            (x, y) = (u, v);
        }
        cuts.sort_by(f64::total_cmp);
        for c in cuts.chunks_exact(2) {
            intervals.push((c[0], c[1]))
        }
    }
    intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut end: f64 = 0.;
    for (u, v) in intervals {
        if u > end + 1e-6 {
            break;
        }
        end = end.max(v);
    }
    Ok((end + 1e-6 < len).then_some([a[0] + dx * end, a[1] + dy * end]))
}

pub(super) struct Report {
    pub checks: usize,
    pub issues: Vec<Value>,
    pub rows: Vec<Value>,
}
impl Report {
    fn limit(&mut self, kind: &str, name: &str, value: Option<f64>, max: f64) -> Result<()> {
        if !(0.0..=1e9).contains(&max) {
            return Err(invalid("Invalid signal constraint limit"));
        }
        self.checks += 1;
        if !value.is_some_and(|x| x <= max + 1e-6) {
            self.issues.push(json!([kind, name, value, max]))
        }
        Ok(())
    }
}

pub(super) fn check(pcb: &Node, groups: &[MatchGroup], paths: &[ReturnPath]) -> Result<Report> {
    let mut out = Report {
        checks: 0,
        issues: vec![],
        rows: vec![],
    };
    if groups.is_empty() && paths.is_empty() {
        return Ok(out);
    }
    let valid = |s: &str| !s.trim().is_empty() && s.len() <= 128;
    if groups.len() + paths.len() > 32 || groups.iter().map(|g| g.nets.len()).sum::<usize>() > 64 {
        return Err(invalid(
            "Check at most 32 signal rules and 64 group members at once",
        ));
    }
    let names: BTreeMap<_, _> = pcb
        .all("net")
        .filter(|n| !n.val(2).is_empty())
        .map(|n| (n.val(1), n.val(2)))
        .collect();
    let resolve = |id| names.get(id).copied().unwrap_or(id);
    let mut routes = BTreeMap::<&str, Route>::new();
    for fp in pcb.all("footprint") {
        for p in fp.all("pad") {
            routes.entry(resolve(p.field("net"))).or_default().pads += 1
        }
    }
    for item in &pcb.children {
        let name = resolve(item.field("net"));
        match item.tag() {
            "segment" => routes.entry(name).or_default().lines.push((
                item.field("layer"),
                item.xy("start")?,
                item.xy("end")?,
            )),
            "via" => routes.entry(name).or_default().vias.push(item.xy("at")?),
            "arc" => routes.entry(name).or_default().arcs = true,
            _ => (),
        }
    }
    for g in groups {
        if g.nets.len() < 2
            || g.nets.iter().any(|x| !valid(x))
            || g.nets.iter().collect::<BTreeSet<_>>().len() != g.nets.len()
            || (g.max_delta_mm.is_none() && g.timing.is_none())
        {
            return Err(invalid(
                "Match groups require distinct nets and a length or timing limit",
            ));
        }
        let mut members = vec![];
        let name = g.nets.join(" / ");
        let delta = span(g.nets.iter().map(|n| routes.get(n.as_str())?.length()));
        if let Some(max) = g.max_delta_mm {
            out.limit("maxDeltaMm", &name, delta, max)?
        }
        let mut skew = None;
        if let Some(t) = &g.timing {
            if t.ps_per_mm.is_empty()
                || t.ps_per_mm
                    .iter()
                    .any(|(k, v)| !k.ends_with(".Cu") || *v <= 0. || *v > 1e6)
                || t.via_ps.is_some_and(|v| !(0.0..=1e6).contains(&v))
            {
                return Err(invalid(
                    "Supply positive psPerMm for each routed layer and nonnegative viaPs",
                ));
            }
            skew = span(g.nets.iter().map(|n| routes.get(n.as_str())?.delay(t)));
            out.limit("maxSkewPs", &name, skew, t.max_skew_ps)?;
        }
        for n in &g.nets {
            let route = routes.get(n.as_str());
            members.push(json!({"net":n,"mm":route.and_then(Route::length),"ps":g.timing.as_ref().and_then(|t|route?.delay(t)),"vias":route.map(|r|r.vias.len())}));
        }
        out.rows.push(
            json!({"members":members,"deltaMm":delta,"skewPs":skew,"timing":g.timing.is_some()}),
        )
    }
    let mut budget = 15_000_000usize;
    let layers: Vec<_> = pcb
        .get("layers")
        .into_iter()
        .flat_map(|l| &l.children)
        .map(|v| v.val(1))
        .filter(|s| s.ends_with(".Cu"))
        .collect();
    for rule in paths {
        let net = &rule.net;
        if !valid(net)
            || !valid(&rule.reference)
            || net == &rule.reference
            || rule.planes.is_empty()
            || rule.planes.iter().any(|(s, p)| {
                s == p || !layers.contains(&s.as_str()) || !layers.contains(&p.as_str())
            })
            || rule.stitch_mm.is_some_and(|v| !(0.0..=1000.).contains(&v))
        {
            return Err(invalid("Supply different signal/reference nets and a reference layer for each routed layer"));
        }
        let Some(route) = routes
            .get(net.as_str())
            .filter(|r| !r.lines.is_empty() && !r.arcs)
        else {
            out.limit("returnPath", net, None, 0.)?;
            continue;
        };
        let mut fills = BTreeMap::<&str, Vec<Vec<Point>>>::new();
        for z in pcb
            .all("zone")
            .filter(|z| resolve(z.field("net")) == rule.reference && z.get("keepout").is_none())
        {
            for poly in z.all("filled_polygon") {
                let plane = poly.field("layer");
                if !rule.planes.values().any(|p| p == plane) {
                    continue;
                }
                let points = poly
                    .get("pts")
                    .ok_or_else(sexpr::bad)?
                    .children
                    .iter()
                    .map(|p| {
                        if p.tag() != "xy" {
                            return Err(sexpr::bad());
                        }
                        Ok([p.num(1)?, p.num(2)?])
                    })
                    .collect::<Result<Vec<_>>>()?;
                if points.len() < 3 {
                    return Err(sexpr::bad());
                }
                fills.entry(plane).or_default().push(points)
            }
        }
        let mut gaps = 0;
        let mut first = Value::Null;
        let mut missing = BTreeSet::new();
        for &(layer, a, b) in &route.lines {
            let Some((plane, area)) = rule
                .planes
                .get(layer)
                .and_then(|p| Some((p, fills.get(p.as_str())?)))
            else {
                missing.insert(layer);
                continue;
            };
            if let Some(at) = gap(a, b, area, &mut budget)? {
                if gaps == 0 {
                    first = json!({"layer":layer,"plane":plane,"at":at})
                }
                gaps += 1;
            }
        }
        out.limit(
            "returnPath",
            net,
            missing.is_empty().then_some(gaps as f64),
            0.,
        )?;
        let mut far = 0;
        let mut via_at = None;
        if let Some(mm) = rule.stitch_mm {
            let ground = pcb
                .all("via")
                .filter(|v| resolve(v.field("net")) == rule.reference)
                .filter(|v| {
                    v.get("layers").is_some_and(|l| {
                        matches!((l.val(1), l.val(2)), ("F.Cu", "B.Cu") | ("B.Cu", "F.Cu"))
                    })
                })
                .map(|v| v.xy("at"))
                .collect::<Result<Vec<_>>>()?;
            for &p in &route.vias {
                budget = budget
                    .checked_sub(ground.len())
                    .ok_or_else(|| invalid("Stitching search budget exceeded"))?;
                if !ground.iter().any(|&q| distance(p, q) <= mm + 1e-6) {
                    far += 1;
                    via_at.get_or_insert(p);
                }
            }
            out.limit("missingStitch", net, Some(far as f64), 0.)?;
        }
        out.rows.push(json!({"net":net,"reference":rule.reference,"segments":route.lines.len(),"gaps":gaps,"firstGap":first,
            "missingLayers":missing,"vias":route.vias.len(),"stitchMm":rule.stitch_mm,"missingStitch":far,"firstVia":via_at}))
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skew_requires_each_layer_and_via_delay() {
        let board = Node::parse(
            "(kicad_pcb (net 1 A)
            (footprint R (pad 1 (net 1))(pad 2 (net B))(pad 3 (net C)))
            (footprint S (pad 1 (net 1))(pad 2 (net B))(pad 3 (net C)))
            (segment (net 1)(start 0 0)(end 3 4)(layer F.Cu))
            (segment (net B)(start 0 0)(end 6 0)(layer F.Cu))
            (segment (net B)(start 6 0)(end 7 0)(layer B.Cu))
            (via (net B)(at 6 0))
            (segment (net C)(start 0 0)(end 6 0)(layer B.Cu)))",
        )
        .unwrap();
        let cfg = json!({"nets":["A","B","C"],"maxDeltaMm":2,"timing":{"psPerMm":{"F.Cu":6,"B.Cu":7},"viaPs":9,"maxSkewPs":22}});
        let run = |v: Value| check(&board, &[serde_json::from_value(v).unwrap()], &[]);
        let result = run(cfg.clone()).unwrap();
        assert_eq!(result.checks, 2);
        assert_eq!(result.rows[0]["deltaMm"], 2.);
        assert_eq!(result.rows[0]["skewPs"], 22.);
        assert!(result.issues.is_empty());
        let mut bad = cfg.clone();
        bad["timing"]["viaPs"] = Value::Null;
        assert_eq!(
            run(bad).unwrap().issues[0],
            json!(["maxSkewPs", "A / B / C", null, 22.])
        );
        let mut tight = cfg.clone();
        tight["timing"]["maxSkewPs"] = json!(21.9);
        tight["maxDeltaMm"] = json!(1.9);
        assert_eq!(run(tight).unwrap().issues.len(), 2);
        let mut missing = cfg.clone();
        missing["timing"]["psPerMm"] = json!({"F.Cu":6});
        assert!(run(missing).unwrap().rows[0]["skewPs"].is_null());
        let mut duplicate = cfg;
        duplicate["nets"][2] = json!("A");
        assert!(run(duplicate).is_err())
    }
    #[test]
    fn plane_cuts_include_narrow_slots_and_allow_overlapping_fills() {
        let rect = |l, r| vec![[l, -2.], [r, -2.], [r, 2.], [l, 2.]];
        let a = [0., 0.];
        let b = [9., 0.];
        let mut budget = 100;
        let mut slices = vec![rect(-1., 3.01), rect(3.02, 10.)];
        assert_eq!(gap(a, b, &slices, &mut budget).unwrap(), Some([3.01, 0.]));
        slices.push(rect(3., 4.));
        assert!(gap(b, a, &slices, &mut budget).unwrap().is_none());
        let ring = vec![
            [-1., -1.],
            [10., -1.],
            [10., 1.],
            [-1., 1.],
            [-1., -1.],
            [4., -0.1],
            [4., 0.1],
            [5., 0.1],
            [5., -0.1],
            [4., -0.1],
            [-1., -1.],
        ];
        assert_eq!(gap(a, b, &[ring], &mut budget).unwrap(), Some([4., 0.]));
        assert!(gap(a, b, &slices, &mut 1).is_err());
    }
    #[test]
    fn return_paths_need_mapped_fills_and_through_stitches() {
        let text = "(kicad_pcb (layers (0 F.Cu signal)(2 In1.Cu power)(31 B.Cu signal))
        (segment (net D)(layer F.Cu)(start 0 0)(end 4 0))
        (via (net D)(at 4 0))
        (via (net GND)(at 4 1)(layers F.Cu B.Cu))
        (zone (net GND)(filled_polygon (layer In1.Cu)(pts (xy -1 -1)(xy 6 -1)(xy 6 2)(xy -1 2)))))";
        let run = |s: &str| {
            check(
                &Node::parse(s).unwrap(),
                &[],
                &[serde_json::from_value(
                    json!({"net":"D","reference":"GND","planes":{"F.Cu":"In1.Cu"},"stitchMm":1}),
                )
                .unwrap()],
            )
            .unwrap()
        };
        assert!(run(text).issues.is_empty());
        for s in [
            text.replace("F.Cu B.Cu", "F.Cu In1.Cu"),
            text.replace("at 4 1", "at 4 1.01"),
        ] {
            assert_eq!(run(&s).issues[0][0], "missingStitch");
        }
        assert_eq!(
            run(&text.replace("(filled_polygon", "(polygon")).rows[0]["missingLayers"],
            json!(["F.Cu"])
        );
        assert_eq!(
            run(&text.replace("(segment", "(arc")).issues[0][0],
            "returnPath"
        );
    }
}
