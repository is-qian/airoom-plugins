use super::*;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Rule {
    nets: BTreeSet<String>,
    reference: String,
    planes: BTreeSet<String>,
    size: f64,
    drill: f64,
    clearance: f64,
    radius: f64,
}
impl Rule {
    fn validate(&self) -> Result<()> {
        if self.nets.is_empty()
            || self.nets.len() > 16
            || self.nets.contains(&self.reference)
            || self
                .nets
                .iter()
                .chain([&self.reference])
                .any(|n| n.trim().is_empty())
            || !(2..=8).contains(&self.planes.len())
            || self.planes.iter().any(|p| !p.ends_with(".Cu"))
            || !(0.1..=3.).contains(&self.size)
            || !(0.05..self.size).contains(&self.drill)
            || !(0.01..=2.).contains(&self.clearance)
            || !(0.1..=10.).contains(&self.radius)
        {
            return Err(invalid("Specify 1–16 signal nets, a separate reference, 2–8 saved reference planes and valid via dimensions in mm"));
        }
        Ok(())
    }

    fn fills(&self, pcb: &Node) -> Result<Vec<Vec<Vec<Point>>>> {
        self.planes
            .iter()
            .map(|layer| {
                let area = pcb
                    .all("zone")
                    .filter(|z| z.field("net") == self.reference && z.get("keepout").is_none())
                    .flat_map(|z| z.all("filled_polygon"))
                    .filter(|p| p.field("layer") == layer)
                    .map(signals::polygon)
                    .collect::<Result<Vec<_>>>()?;
                if area.is_empty() {
                    return Err(invalid(
                        "Missing reference plane. Save a refilled native board first",
                    ));
                }
                Ok(area)
            })
            .collect()
    }
}

fn covered(at: Point, areas: &[Vec<Vec<Point>>], budget: &mut usize) -> Result<bool> {
    for area in areas {
        if !signals::contains(area, at, budget)? {
            return Ok(false);
        }
    }
    Ok(true)
}

fn through(v: &Node) -> bool {
    v.get("layers")
        .is_some_and(|x| matches!((x.val(1), x.val(2)), ("F.Cu", "B.Cu") | ("B.Cu", "F.Cu")))
}

pub(in crate::hardware) struct Batch {
    rule: Rule,
    pub ops: Vec<Value>,
    pub rows: Vec<Value>,
}

impl Batch {
    pub fn prepare(d: &Design, input: Value) -> Result<Self> {
        let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(|| invalid("PCB required"))?])?;
        Self::search(&pcb, serde_json::from_value(input)?)
    }
    fn search(pcb: &Node, rule: Rule) -> Result<Self> {
        rule.validate()?;
        if pcb.get("arc").is_some() {
            return Err(invalid("Stitching requires straight tracks"));
        }
        let areas = rule.fills(pcb)?;
        let mut obstacles = board_copper(pcb)?;
        for f in pcb.all("footprint") {
            for p in f.all("pad") {
                obstacles.push(pad_copper(f, p)?);
            }
        }
        let mut budget = 30_000_000usize;
        let mut ground = vec![];
        let mut ops = vec![];
        let mut rows = vec![];
        for v in pcb
            .all("via")
            .filter(|v| v.field("net") == rule.reference && through(v))
        {
            let p = v.xy("at")?;
            if covered(p, &areas, &mut budget)? {
                ground.push(p)
            }
        }
        for net in &rule.nets {
            let mut found = false;
            for v in pcb.all("via").filter(|v| v.field("net") == net) {
                if !through(v) || rows.len() >= 64 {
                    return Err(invalid("Check at most 64 signal through vias"));
                }
                found = true;
                let p = v.xy("at")?;
                let dist = |q: Point| (p[0] - q[0]).hypot(p[1] - q[1]);
                let existing = ground
                    .iter()
                    .copied()
                    .filter(|&q| dist(q) <= rule.radius + EPS)
                    .min_by(|a, b| dist(*a).total_cmp(&dist(*b)));
                let mut chosen = existing;
                if existing.is_none() {
                    let start = (diameter(v, "size")? + rule.size) / 2. + rule.clearance;
                    if start <= rule.radius {
                        'ring: for i in 0..=12 {
                            let r = start + (rule.radius - start) * i as f64 / 12.;
                            for j in 0..32 {
                                let (s, c) = (std::f64::consts::TAU * j as f64 / 32.).sin_cos();
                                let at =
                                    [p[0] + r * c, p[1] + r * s].map(|x| (x * 1e6).round() / 1e6);
                                let via = Copper {
                                    a: at,
                                    b: at,
                                    radius: rule.size / 2.,
                                    layer: "*.Cu",
                                };
                                budget = budget
                                    .checked_sub(obstacles.len())
                                    .ok_or_else(|| invalid("Stitch search budget exceeded"))?;
                                if obstacles.iter().any(|o| via.conflicts(o, rule.clearance))
                                    || !covered(at, &areas, &mut budget)?
                                {
                                    continue;
                                }
                                obstacles.push(via);
                                ground.push(at);
                                ops.push(json!({"via":{"net":rule.reference,"at":at,"size":rule.size,"drill":rule.drill}}));
                                chosen = Some(at);
                                break 'ring;
                            }
                        }
                    }
                }
                rows.push(json!({"net":net,"signal":p,"at":chosen,"distance":chosen.map(dist),"added":existing.is_none() && chosen.is_some()}));
            }
            if !found {
                return Err(invalid("Each selected net must have signal vias"));
            }
        }
        Ok(Self { rule, ops, rows })
    }
    pub fn complete(&self) -> bool {
        self.rows.iter().all(|r| r["at"].is_array())
    }
    pub fn verify(&self, d: &Design) -> Result<()> {
        let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
        let areas = self.rule.fills(&pcb)?;
        let mut budget = 30_000_000;
        for row in &self.rows {
            let at: Point = serde_json::from_value(row["at"].clone())?;
            let found = pcb.all("via").any(|v| {
                through(v)
                    && v.field("net") == self.rule.reference
                    && v.xy("at")
                        .is_ok_and(|p| (0..2).all(|i| (p[i] - at[i]).abs() < EPS))
                    && (row["added"] != true
                        || [("size", self.rule.size), ("drill", self.rule.drill)]
                            .iter()
                            .all(|(k, x)| diameter(v, k).is_ok_and(|a| (a - x).abs() < EPS)))
            });
            if !found || !covered(at, &areas, &mut budget)? {
                return Err(invalid(
                    "Saved return via or reference fill could not be verified",
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(extra: &str, planes: Value, radius: f64) -> Result<Batch> {
        let poly = "(pts (xy -4 -4)(xy 4 -4)(xy 4 4)(xy -4 4))";
        let s=format!("(kicad_pcb(zone(net GND)(filled_polygon(layer In1.Cu){poly})(filled_polygon(layer In2.Cu){poly}))(via(net D)(at 0 0)(size 0.6)(layers F.Cu B.Cu)){extra})");
        Batch::search(
            &Node::parse(&s)?,
            serde_json::from_value(
                json!({"reference":"GND","nets":["D"],"size":0.6,"drill":0.3,"clearance":0.2,"radius":radius,"planes":planes}),
            )?,
        )
    }
    #[test]
    fn new_via_avoids_tracks_and_reuses_ground() {
        let planes = json!(["In1.Cu", "In2.Cu"]);
        let b = run(
            "(segment(layer F.Cu)(start 0 0)(end 3 0)(width 0.2))",
            planes.clone(),
            1.,
        )
        .unwrap();
        assert!(b.complete());
        assert_eq!(b.ops.len(), 1);
        assert_ne!(b.ops[0]["via"]["at"][1], 0.);
        let b = run(
            "(via(net GND)(at 0 1)(size 0.6)(layers F.Cu B.Cu))",
            planes,
            1.,
        )
        .unwrap();
        assert!(b.complete() && b.ops.is_empty());
    }
    #[test]
    fn no_room_or_missing_plane() {
        assert!(!run("", json!(["In1.Cu", "In2.Cu"]), 0.79)
            .unwrap()
            .complete());
        assert!(run("", json!(["In1.Cu"]), 1.).is_err());
        assert!(run("", json!(["In1.Cu", "B.Cu"]), 1.).is_err());
    }
}
