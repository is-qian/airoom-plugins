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

type Point = [f64; 2];
const EPS: f64 = 0.000002;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Pair {
    nets: [String; 2],
    width: f64,
    gap: f64,
    layer: String,
}

pub(super) struct PairPlan {
    tracks: Vec<Value>,
    pub report: Value,
}
impl PairPlan {
    pub fn operations(&self) -> Value {
        json!({"board":[{"add":self.tracks}]})
    }
    pub fn verify(&self, d: &Design) -> Result<()> {
        let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
        let mut actual: Vec<_> = pcb
            .all("segment")
            .filter(|s| {
                self.report["nets"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|n| n == s.field("net"))
            })
            .collect();
        for item in &self.tracks {
            let t = &item["track"];
            let close = |p: Point, q: &Value| {
                (0..2).all(|j| q[j].as_f64().is_some_and(|v| (v - p[j]).abs() < EPS))
            };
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
                .ok_or_else(|| invalid("KiCad pair readback differs from the proposed geometry"))?;
            actual.swap_remove(idx);
        }
        if !actual.is_empty() {
            return Err(invalid("Unexpected additional differential traces"));
        }
        Ok(())
    }
}

impl Pair {
    pub fn plan(&self, d: &Design) -> Result<PairPlan> {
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
                if !pad
                    .get("layers")
                    .is_some_and(|l| l.values.iter().any(|v| *v == self.layer || *v == "*.Cu"))
                {
                    return Err(invalid("Pair pad is not available on this layer"));
                }
                let [x, y] = fp.xy("at")?;
                let [u, v] = pad.xy("at")?;
                let (s, c) = fp.rotation()?.sin_cos();
                pads[i].push([x + u * c + v * s, y - u * s + v * c]);
            }
        }
        if pads.iter().any(|p| p.len() != 2) {
            return Err(invalid("Pair needs exactly two pads per net"));
        }
        // Try each routing axis. A pair must keep polarity at both ends.
        for axis in [0, 1] {
            let cross = 1 - axis;
            for p in &mut pads {
                p.sort_by(|a, b| a[axis].total_cmp(&b[axis]));
            }
            if (0..2).any(|end| (pads[0][end][axis] - pads[1][end][axis]).abs() > EPS) {
                continue;
            }
            let mid = |k: usize| (pads[0][k][cross] + pads[1][k][cross]) / 2.;
            let pitch = |k: usize| pads[0][k][cross] - pads[1][k][cross];
            let sep = self.width + self.gap;
            if (mid(0) - mid(1)).abs() > EPS
                || pitch(0) * pitch(1) <= 0.
                || (0..2).any(|k| pitch(k).abs() + EPS < sep)
            {
                continue;
            }
            let span = pads[0][1][axis] - pads[0][0][axis];
            let fan = |k| ((pitch(k).abs() - sep) / 2.).max(0.);
            let coupled = span - fan(0) - fan(1);
            if coupled < EPS {
                continue;
            }
            let mut tracks = vec![];
            for (i, ends) in pads.iter().enumerate() {
                let mut points = vec![ends[0]];
                for (k, &end) in ends.iter().enumerate() {
                    if fan(k) < EPS {
                        continue;
                    }
                    let mut point = end;
                    point[axis] += if k == 0 { fan(k) } else { -fan(k) };
                    point[cross] = mid(k) + (point[cross] - mid(k)).signum() * sep / 2.;
                    points.push(point)
                }
                points.push(ends[1]);
                for p in points.windows(2) {
                    tracks.push(json!({"track":{"net":self.nets[i],"layer":self.layer,"width":self.width,"from":p[0],"to":p[1]}}));
                }
            }
            let uncoupled = (fan(0) + fan(1)) * 2f64.sqrt();
            return Ok(PairPlan {
                tracks,
                report: json!({"nets":self.nets,"layer":self.layer,"width":self.width,"gap":self.gap,"coupledMm":coupled,"fanoutMm":uncoupled,"lengthMm":coupled+uncoupled}),
            });
        }
        Err(invalid("Pair needs aligned horizontal or vertical pad rows, equal polarity and room for symmetric 45 degree escapes"))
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
