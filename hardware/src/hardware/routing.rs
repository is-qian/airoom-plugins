use super::*;
use sexpr::Node;
use std::collections::BTreeMap;

pub(super) fn failures(engine: &Value) -> Option<Value> {
    let mut rows = vec![];
    let mut count = 0;
    for (i, op) in engine["board"]["results"].as_array()?.iter().enumerate() {
        if !op["routed"].is_array() {
            continue;
        }
        let failed = op["failed"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let pending = op["unrouted"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or_default();
        let n = op["failed_total"].as_u64().unwrap_or(failed.len() as u64) as usize + pending.len();
        if n == 0 && op["budgeted"] != true && op["applied"] != false {
            continue;
        }
        count += n.max(1);
        let unknown = Value::Null;
        for r in failed
            .iter()
            .chain(pending)
            .chain((n == 0).then_some(&unknown))
            .take(12 - rows.len())
        {
            let hint = if r["budgeted"] == true || (!r.is_object() && op["budgeted"] == true) {
                "budget"
            } else if r["pad_escape_impossible"] == true {
                "escape"
            } else {
                match r["blockers"][0]["kind"].as_str() {
                    Some("keepout" | "edge" | "hole") => "boundary",
                    Some("via" | "track") => "copper",
                    _ => "corridor",
                }
            };
            let advice = match hint {
                "budget" => "Route smaller batches, starting with constrained nets.",
                "escape" => "Inspect pad fanout and adjacent component spacing.",
                "boundary" => "Check the edge, holes and keepouts before changing the route.",
                "copper" => "Inspect existing copper and consider a local detour or layer change.",
                _ => "Measure the corridor and check permitted layers.",
            };
            let net = r.as_str().or_else(|| r["net"].as_str()).unwrap_or("?");
            let row = json!({"operation":i+1,"net":net,"why":r["why"],"hint":hint,"advice":advice,"frontier":r["frontier"],
                "blockers":r["blockers"],"atomic":op["atomic"]==true,"budgeted":op["budgeted"]==true});
            if row.to_string().len() <= 1600 {
                rows.push(row)
            } else {
                rows.push(json!({"operation":i+1,"net":net.chars().take(100).collect::<String>(),"hint":hint,"advice":advice,"truncated":true}))
            }
        }
    }
    (count > 0).then(|| json!({"count":count,"failures":rows}))
}

mod escape;
mod local;
pub(super) mod priority;
pub(super) mod stitch;
pub(super) use local::Local;
mod path;
pub(super) use escape::Escape;
pub(super) use path::separation;

type Point = [f64; 2];
const EPS: f64 = 0.000002;

#[derive(Clone, Copy)]
struct Copper<'a> {
    a: Point,
    b: Point,
    radius: f64,
    layer: &'a str,
}

impl Copper<'_> {
    fn conflicts(&self, other: &Self, clearance: f64) -> bool {
        (self.layer == other.layer || self.layer == "*.Cu" || other.layer == "*.Cu")
            && separation(self.a, self.b, other.a, other.b) + EPS
                < self.radius + other.radius + clearance
    }
}

fn diameter(n: &Node, key: &str) -> Result<f64> {
    n.get(key).ok_or_else(sexpr::bad)?.num(1)
}

fn pad_copper<'a>(fp: &Node, pad: &'a Node) -> Result<Copper<'a>> {
    let [x, y] = fp.xy("at")?;
    let [u, v] = pad.xy("at")?;
    let (s, c) = fp.rotation()?.sin_cos();
    let a = [x + u * c + v * s, y - u * s + v * c];
    let [w, h] = pad.xy("size")?;
    let radius = if pad.val(3) == "circle" {
        w.max(h)
    } else {
        w.hypot(h)
    } / 2.;
    let layer = pad
        .get("layers")
        .and_then(|l| l.values.iter().find(|k| k.ends_with(".Cu")))
        .copied()
        .unwrap_or("*.Cu");
    Ok(Copper {
        a,
        b: a,
        radius,
        layer,
    })
}

fn board_copper<'a>(pcb: &'a Node) -> Result<Vec<Copper<'a>>> {
    let mut obstacles = vec![];
    for item in &pcb.children {
        let c = match item.tag() {
            "segment" => Copper {
                a: item.xy("start")?,
                b: item.xy("end")?,
                radius: diameter(item, "width")? / 2.,
                layer: item.field("layer"),
            },
            "via" => Copper {
                a: item.xy("at")?,
                b: item.xy("at")?,
                radius: diameter(item, "size")? / 2.,
                layer: "*.Cu",
            },
            _ => continue,
        };
        obstacles.push(c);
    }
    Ok(obstacles)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pair {
    nets: [String; 2],
    width: f64,
    gap: f64,
    layer: String,
    #[serde(default)]
    guide: Vec<path::Station>,
    tune: Option<path::Tune>,
    detour: Option<path::Detour>,
}

pub(super) struct RoutePlan {
    tracks: Vec<Value>,
    pub report: Value,
}
impl RoutePlan {
    pub fn operations(&self) -> Value {
        json!({"board":[{"add":self.tracks}]})
    }
    pub fn verify(&mut self, d: &Design) -> Result<()> {
        let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
        let included = |s: &&Node| {
            self.report["nets"]
                .as_array()
                .unwrap()
                .iter()
                .any(|n| n == s.field("net"))
        };
        let mut actual: Vec<_> = pcb.all("segment").filter(included).collect();
        let mut vias: Vec<_> = pcb.all("via").filter(included).collect();
        if pcb.all("arc").any(|n| included(&n)) {
            return Err(invalid("Unexpected arc on routed net"));
        }
        let (lines, holes) = (actual.clone(), vias.clone());
        for item in &self.tracks {
            let t = &item["track"];
            let close = |p: Point, q: &Value| {
                (0..2).all(|j| q[j].as_f64().is_some_and(|v| (v - p[j]).abs() < EPS))
            };
            if let Some(v) = item.get("via") {
                let idx = vias
                    .iter()
                    .position(|s| {
                        v["net"] == s.field("net")
                            && s.xy("at").is_ok_and(|p| close(p, &v["at"]))
                            && s.get("layers")
                                .is_some_and(|l| l.val(1) == "F.Cu" && l.val(2) == "B.Cu")
                            && ["size", "drill"].iter().all(|k| {
                                s.field(k)
                                    .parse::<f64>()
                                    .is_ok_and(|x| (x - v[*k].as_f64().unwrap()).abs() < EPS)
                            })
                    })
                    .ok_or_else(|| invalid("KiCad via readback differs from proposed route"))?;
                vias.swap_remove(idx);
                continue;
            }
            let idx = actual
                .iter()
                .position(|s| {
                    let (Ok(a), Ok(b)) = (s.xy("start"), s.xy("end")) else {
                        return false;
                    };
                    t["net"] == s.field("net")
                        && t["layer"] == s.field("layer")
                        && s.field("width")
                            .parse::<f64>()
                            .is_ok_and(|w| (w - t["width"].as_f64().unwrap()).abs() < EPS)
                        && ((close(a, &t["from"]) && close(b, &t["to"]))
                            || (close(b, &t["from"]) && close(a, &t["to"])))
                })
                .ok_or_else(|| {
                    invalid("KiCad route readback differs from the proposed geometry")
                })?;
            actual.swap_remove(idx);
        }
        if !actual.is_empty() || !vias.is_empty() {
            return Err(invalid("Unexpected additional traces on routed nets"));
        }
        if self.report.get("balls").is_some() {
            escape::measure(&mut self.report, &pcb, &lines, &holes)
        } else {
            path::measure(&mut self.report, &lines, &holes)?;
            if self.report["detour"].is_object() {
                path::verify_detour(&mut self.report, &pcb)?;
            }
            Ok(())
        }
    }
}

impl Pair {
    pub fn plan(&self, d: &Design) -> Result<RoutePlan> {
        let pcb = Node::parse(
            &d.files[d
                .board
                .as_ref()
                .ok_or_else(|| invalid("Pair needs a PCB"))?],
        )?;
        if d.schematic.is_none()
            || self.nets[0] == self.nets[1]
            || self.nets.iter().any(|s| s.trim().is_empty())
            || !(0.01..=10.).contains(&self.width)
            || !(0.01..=10.).contains(&self.gap)
            || !matches!(self.layer.as_str(), "F.Cu" | "B.Cu")
        {
            return Err(invalid(
                "Pair needs schematic, distinct nets, outer copper and positive width/gap in mm",
            ));
        }
        let names: BTreeMap<_, _> = pcb
            .all("net")
            .filter(|n| !n.val(2).is_empty())
            .map(|n| (n.val(1), n.val(2)))
            .collect();
        let index = |s: &Node| {
            let raw = s.field("net");
            let net = names.get(raw).copied().unwrap_or(raw);
            self.nets.iter().position(|n| n == net)
        };
        if pcb
            .children
            .iter()
            .any(|s| matches!(s.tag(), "segment" | "arc" | "via" | "zone") && index(s).is_some())
        {
            return Err(invalid("Pair needs two unrouted nets without signal zones"));
        }
        let mut pads = [vec![], vec![]];
        for fp in pcb.all("footprint") {
            for pad in fp.all("pad") {
                let Some(i) = index(pad) else { continue };
                let layers = &pad.get("layers").ok_or_else(sexpr::bad)?.values;
                let [x, y] = fp.xy("at")?;
                let [u, v] = pad.xy("at")?;
                let (s, c) = fp.rotation()?.sin_cos();
                pads[i].push(([x + u * c + v * s, y - u * s + v * c], layers.as_slice()));
            }
        }
        if pads.iter().any(|p| p.len() != 2) {
            return Err(invalid("Pair needs exactly two pads per net"));
        }
        self.generate(&pcb, pads)
    }
}

#[test]
fn budget_and_skipped_nets_survive_truncation() {
    let r = failures(
        &json!({"board":{"results":[{"routed":[],"budgeted":true,"unrouted":["D1","D2"]},
    {"routed":[],"failed_total":60,"failed":[{"net":"D3","blockers":[{"kind":"edge"}]}]}]}}),
    )
    .unwrap();
    assert_eq!(r["count"], 62);
    assert_eq!(r["failures"][0]["hint"], "budget");
    assert_eq!(r["failures"][2]["hint"], "boundary");
    assert!(
        failures(&json!({"board":{"results":[{"routed":[],"already_connected":2}]}})).is_none()
    );
}
