use super::*;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    #[serde(rename = "ref")]
    reference: String,
    nets: Vec<String>,
    radius: f64,
    step: f64,
    clearance: f64,
}

pub(in crate::hardware) struct Local {
    spec: Spec,
    from: Point,
    to: Point,
    layer: String,
    width: f64,
    before: Vec<f64>,
    candidates: usize,
    pub operations: Value,
}

fn board(d: &Design) -> Result<Node<'_>> {
    Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])
}

fn unlocked(item: &Node, grouped: &BTreeSet<&str>) -> bool {
    !item.values.contains(&"locked")
        && item.get("locked").is_none_or(|n| n.val(1) == "no")
        && !grouped.contains(item.field("uuid"))
        && uuid::Uuid::parse_str(item.field("uuid")).is_ok()
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Spec {
    fn index(&self, item: &Node) -> Option<usize> {
        self.nets.iter().position(|n| n == item.field("net"))
    }
    fn validate(&self) -> Result<()> {
        if self.reference.is_empty()
            || !self
                .reference
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_')
            || !(1..=8).contains(&self.nets.len())
            || self.nets.iter().collect::<BTreeSet<_>>().len() != self.nets.len()
            || self.nets.iter().any(|n| {
                n.is_empty()
                    || n.len() > 128
                    || n.parse::<u32>().is_ok()
                    || !n
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || "/_+.-".contains(c))
            })
            || !(0.05..=10.).contains(&self.step)
            || !(self.step..=10.).contains(&self.radius)
            || self.radius > 16. * self.step
            || !(0.01..=5.).contains(&self.clearance)
        {
            return Err(invalid("Use one reference, 1–8 exact independent net names, radius ≤ 10 mm, 1–16 steps of ≥ 0.05 mm and 0.01–5 mm clearance"));
        }
        Ok(())
    }

    fn lengths(&self, pcb: &Node, layer: &str, width: f64) -> Result<Vec<f64>> {
        let mut lengths = vec![0.; self.nets.len()];
        for item in &pcb.children {
            let Some(i) = self.index(item) else { continue };
            match item.tag() {
                "segment" if item.field("layer")==layer && (diameter(item,"width")?-width).abs()<EPS =>
                    lengths[i]+=distance(item.xy("start")?,item.xy("end")?),
                "segment"|"arc"|"via"|"zone"=>return Err(invalid("Local routing requires uniform single-layer tracks without arcs, vias or signal zones")),
                _=>()
            }
        }
        if lengths.iter().any(|l| *l < EPS) {
            return Err(invalid("Every selected net must have saved tracks"));
        }
        Ok(lengths)
    }
}

impl Local {
    pub fn prepare(d: &Design, value: Value) -> Result<Self> {
        let spec: Spec = serde_json::from_value(value)?;
        spec.validate()?;
        let pcb = board(d)?;
        let grouped = pcb
            .all("group")
            .filter_map(|n| n.get("members"))
            .flat_map(|m| m.values.iter().copied())
            .collect();
        let mut matches = pcb
            .all("footprint")
            .filter(|f| f.prop("Reference") == spec.reference);
        let fp = matches
            .next()
            .ok_or_else(|| invalid("Reference not found"))?;
        if d.schematic.is_none()
            || matches.next().is_some()
            || !unlocked(fp, &grouped)
            || !matches!(fp.field("layer"), "F.Cu" | "B.Cu")
            || pcb.get("arc").is_some()
        {
            return Err(invalid(
                "Need a unique unlocked, ungrouped part, schematic and PCB without track arcs",
            ));
        }
        let layer = fp.field("layer").to_string();
        let from = fp.xy("at")?;
        let mut ids = vec![];
        let mut width = 0.;
        let mut obstacles = vec![];
        for item in &pcb.children {
            match item.tag() {
                "segment" if spec.index(item).is_some() => {
                    if !unlocked(item, &grouped)
                        || item.children.iter().any(|c| {
                            !matches!(
                                c.tag(),
                                "start" | "end" | "width" | "layer" | "uuid" | "net" | "locked"
                            )
                        })
                    {
                        return Err(invalid("Cannot reroute locked, grouped or special tracks"));
                    }
                    ids.push(item.field("uuid"));
                    width = diameter(item, "width")?;
                }
                "segment" => obstacles.push(Copper {
                    a: item.xy("start")?,
                    b: item.xy("end")?,
                    radius: diameter(item, "width")? / 2.,
                    layer: item.field("layer"),
                }),
                "via" => {
                    let a = item.xy("at")?;
                    obstacles.push(Copper {
                        a,
                        b: a,
                        radius: diameter(item, "size")? / 2.,
                        layer: "*.Cu",
                    })
                }
                _ => (),
            }
        }
        let before = spec.lengths(&pcb, &layer, width)?;
        if ids.len() > 256 || !(0.05..=10.).contains(&width) {
            return Err(invalid(
                "Use at most 256 local segments of width 0.05–10 mm",
            ));
        }
        let mut start = vec![None; spec.nets.len()];
        let mut end = start.clone();
        for part in pcb.all("footprint") {
            let moving = std::ptr::eq(part, fp);
            for pad in part.all("pad") {
                let c = pad_copper(part, pad)?;
                if !moving {
                    obstacles.push(c);
                }
                if let Some(i) = spec.index(pad) {
                    let slot = if moving { &mut start[i] } else { &mut end[i] };
                    if slot.replace(c).is_some()
                        || (moving && pad.val(2) != "smd")
                        || (c.layer != layer && c.layer != "*.Cu")
                    {
                        return Err(invalid("Only independent two-pad nets with one moving SMD pad each are supported"));
                    }
                } else if moving {
                    return Err(invalid(
                        "List every pad net of the moving footprint explicitly",
                    ));
                }
            }
        }
        let pads = start
            .into_iter()
            .zip(end)
            .map(|(a, b)| {
                a.zip(b)
                    .ok_or_else(|| invalid("Need one moving and one fixed pad per net"))
            })
            .collect::<Result<Vec<_>>>()?;
        let span = (spec.radius / spec.step + 1e-8).floor() as i32;
        if (2 * span + 1).pow(2) as usize * pads.len() * obstacles.len() > 8_000_000 {
            return Err(invalid("Reduce local search radius or increase step"));
        }
        let mut best = before.iter().sum::<f64>();
        let mut to = from;
        let mut candidates = 0;
        for i in -span..=span {
            for j in -span..=span {
                let offset = [i as f64 * spec.step, j as f64 * spec.step];
                if (i == 0 && j == 0) || distance(offset, [0.; 2]) > spec.radius + EPS {
                    continue;
                }
                let mut cost = 0.;
                for &(mut pad, target) in &pads {
                    pad.a = [pad.a[0] + offset[0], pad.a[1] + offset[1]];
                    pad.b = pad.a;
                    if obstacles.iter().any(|o| pad.conflicts(o, spec.clearance)) {
                        cost = f64::INFINITY;
                        break;
                    }
                    let dx = (pad.a[0] - target.a[0]).abs();
                    let dy = (pad.a[1] - target.a[1]).abs();
                    cost += dx.max(dy) + (2f64.sqrt() - 1.) * dx.min(dy);
                }
                if cost.is_finite() {
                    candidates += 1;
                }
                if cost + EPS < best {
                    best = cost;
                    to = [from[0] + offset[0], from[1] + offset[1]];
                }
            }
        }
        if to == from {
            return Err(invalid(
                "No shorter candidate with sufficient pad clearance in the search radius",
            ));
        }
        let operations = json!([{"delete":ids},{"move":spec.reference,"to":to},
            {"route":spec.nets,"layers":[layer],"width":width,"vias":false,"atomic":true,"budget":15}]);
        Ok(Self {
            spec,
            from,
            to,
            layer,
            width,
            before,
            candidates,
            operations,
        })
    }

    pub fn verify(&self, old: &Design, new: &Design, clean: bool) -> Result<Value> {
        let a = board(old)?;
        let b = board(new)?;
        let after = self.spec.lengths(&b, &self.layer, self.width)?;
        let protected = |n: &&Node| {
            matches!(n.tag(), "segment" | "arc" | "via") && self.spec.index(n).is_none()
        };
        let mut unchanged = BTreeMap::new();
        for n in a.children.iter().filter(protected) {
            if unchanged.insert(n.field("uuid"), n).is_some() {
                return Err(invalid("Duplicate copper UUID"));
            }
        }
        for n in b.children.iter().filter(protected) {
            if unchanged.remove(n.field("uuid")) != Some(n) {
                return Err(invalid("Unselected copper changed"));
            }
        }
        if !unchanged.is_empty() {
            return Err(invalid("Unselected copper missing"));
        }
        let mut parts = BTreeMap::new();
        for f in a.all("footprint") {
            if parts.insert(f.field("uuid"), f).is_some() {
                return Err(invalid("Duplicate footprint UUID"));
            }
        }
        for f in b.all("footprint") {
            let old = parts.remove(f.field("uuid")).ok_or_else(sexpr::bad)?;
            let expected = if old.prop("Reference") == self.spec.reference {
                self.to
            } else {
                old.xy("at")?
            };
            if f.prop("Reference") != old.prop("Reference")
                || f.val(1) != old.val(1)
                || f.field("layer") != old.field("layer")
                || (f.rotation()? - old.rotation()?).abs() > EPS
                || distance(expected, f.xy("at")?) > EPS
                || !f.all("pad").eq(old.all("pad"))
            {
                return Err(invalid("Unexpected placement or pad change on readback"));
            }
        }
        if !parts.is_empty() {
            return Err(invalid("Footprint missing on readback"));
        }
        let saved = self.before.iter().sum::<f64>() - after.iter().sum::<f64>();
        let members = self
            .spec
            .nets
            .iter()
            .enumerate()
            .map(|(i, net)| json!({"net":net,"beforeMm":self.before[i],"afterMm":after[i]}))
            .collect::<Vec<_>>();
        Ok(
            json!({"ref":self.spec.reference,"from":self.from,"to":self.to,"candidates":self.candidates,
            "layer":self.layer,"width":self.width,"members":members,"savedMm":saved,"verified":clean && saved>EPS}),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_locked_or_grouped_items_and_broad_net_selectors() {
        let id = uuid::Uuid::new_v4().to_string();
        for flag in ["locked", "(locked yes)", "(locked)", "(locked no)"] {
            let text = format!("(segment {flag} (uuid {id}))");
            let item = Node::parse(&text).unwrap();
            assert_eq!(unlocked(&item, &BTreeSet::new()), flag == "(locked no)");
            assert!(!unlocked(&item, &BTreeSet::from([id.as_str()])));
        }
        for nets in [
            json!([]),
            json!(["/A", "/A"]),
            json!(["/A*"]),
            json!(["/D?"]),
        ] {
            let spec: Spec = serde_json::from_value(
                json!({"ref":"R1","nets":nets,"step":0.5,"radius":4,"clearance":0.2}),
            )
            .unwrap();
            assert!(spec.validate().is_err());
        }
    }
}
