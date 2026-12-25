use super::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Port {
    reference: String,
    face: Face,
    clearance: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plug: Option<SidePlug>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct SidePlug {
    width: f64,
    height: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    projection: Option<f64>,
}

struct Passage<'a> {
    port: &'a Port,
    rect: Rect,
    setback: Option<f64>,
}

impl Port {
    fn resolve(&self, board: &Board) -> Result<Passage<'_>> {
        let part = board
            .parts
            .iter()
            .find(|p| p.reference == self.reference)
            .filter(|_| board.references.get(&self.reference) == Some(&1))
            .ok_or_else(|| invalid(&format!("Missing or ambiguous port: {}", self.reference)))?;
        if !(0.2..=10.).contains(&self.clearance) {
            return Err(invalid("Use 0.2–10 mm clearance on each side of a port"));
        }
        let [x, y, u, v] = part.rect;
        let [w, h, t] = board.size;
        let margin = self.clearance * 2.;
        let height = part.height;
        let mid = if part.back {
            -height / 2.
        } else {
            t + height / 2.
        };
        let (along, span, setback) = match self.face {
            Face::North => (x, u, y - v / 2.),
            Face::South => (x, u, h - y - v / 2.),
            Face::West => (y, v, x - u / 2.),
            Face::East => (y, v, w - x - u / 2.),
            Face::Top => {
                if part.back || self.plug.is_some() {
                    return Err(invalid(
                        "Use a front component for a top window and plan.plug for vertical access",
                    ));
                }
                return Ok(Passage {
                    port: self,
                    rect: [x, y, u + margin, v + margin],
                    setback: None,
                });
            }
        };
        Ok(Passage {
            port: self,
            rect: [along, mid, span + margin, height + margin],
            setback: Some(setback),
        })
    }
}

impl Plan {
    pub fn evaluate(&self, b: &mut Board) -> Result<(Vec<Shape>, Vec<String>, Value)> {
        if self.mount_refs.len() + self.mounts.len() > 12 || self.ports.len() > 20 {
            return Err(invalid("Use at most 12 posts and 20 linked windows"));
        }
        let mut resolved = self.clone();
        let mut mounts = vec![];
        for r in &self.mount_refs {
            let index = b
                .hole_refs
                .iter()
                .position(|name| name.as_ref() == Some(r))
                .ok_or_else(|| invalid(&format!("Missing or ambiguous mounting hole: {r}")))?;
            resolved.mounts.push(index + 1);
            mounts.push(json!({"reference":r,"index":index+1,"hole":b.holes[index]}));
        }
        for p in &mut b.parts {
            if let Some(&height) = self.heights.get(&p.reference) {
                p.height = height;
            }
        }
        let mut seen = BTreeSet::new();
        let mut passages = vec![];
        for port in &self.ports {
            if !seen.insert(&port.reference) {
                return Err(invalid("Use one linked window per component"));
            }
            let passage = port.resolve(b)?;
            if port.face == Face::Top {
                resolved.openings.push(passage.rect);
            } else {
                resolved.sides.push(Side {
                    face: port.face,
                    rect: passage.rect,
                });
            }
            passages.push(passage);
        }
        let (mut shapes, mut issues) = resolved.build(b)?;
        let mut ports = vec![];
        for passage in passages {
            let port = passage.port;
            let mut record =
                json!({"reference":port.reference,"face":port.face,"rect":passage.rect});
            if let Some(offset) = passage.setback {
                let reach = offset + self.wall + self.gap;
                record["reach"] = json!(reach.max(0.));
                if let Some(plug) = &port.plug {
                    let sweep = passage.sweep(plug, b, offset, reach, &mut issues)?;
                    let [_, _, width, height] = passage.rect;
                    record["clearancePerSide"] =
                        json!([(width - plug.width) / 2., (height - plug.height) / 2.]);
                    if let Some(projection) = plug.projection {
                        if !(0.0..=600.).contains(&projection) {
                            return Err(invalid("Use a plug projection of 0–600 mm"));
                        }
                        let spare = projection - reach.max(0.);
                        record["spare"] = json!(spare);
                        if spare < -1e-9 {
                            issues.insert(format!(
                                "{} · plug too short by {:.3} mm to reach footprint",
                                port.reference, -spare
                            ));
                        }
                    }
                    let [_, _, t] = b.size;
                    if sweep.at[2] < t && sweep.at[2] + sweep.size[2] > 0. && offset > 1e-9 {
                        issues.insert(format!("{} · plug path crosses PCB", port.reference));
                    }
                    for &index in &resolved.mounts {
                        let [x, y, _] = b.holes[index - 1];
                        let [a, c, z] = sweep.at;
                        let [u, v, h] = sweep.size;
                        if ((z < 0. && z + h > -self.bottom)
                            || (self.lid_screws && z + h > t && z < t + self.headroom))
                            && hits(
                                [a + u / 2., -c - v / 2., u, v],
                                x,
                                y,
                                self.post_diameter / 2.,
                            )
                        {
                            issues.insert(format!(
                                "{} · plug path near post #{index}",
                                port.reference
                            ));
                        }
                    }
                    record["sweep"] = json!(sweep);
                    shapes.push(sweep);
                }
            }
            ports.push(record);
        }
        let mut links = json!({"mounts":mounts,"ports":ports});
        if let Some(screw) = &resolved.screw {
            links["screws"] = screw.check(&resolved, b, &shapes, &mut issues)?;
        }
        Ok((shapes, issues.into_iter().collect(), links))
    }
}

impl Passage<'_> {
    fn sweep(
        &self,
        plug: &SidePlug,
        b: &Board,
        offset: f64,
        reach: f64,
        issues: &mut BTreeSet<String>,
    ) -> Result<Shape> {
        let [w, h, t] = b.size;
        let [along, mid, u, v] = self.rect;
        let (width, height) = (plug.width, plug.height);
        if !(0.1..=200.).contains(&width) || !(0.1..=200.).contains(&height) {
            return Err(invalid("Use a 0.1–200 mm side plug width and height"));
        }
        let reference = &self.port.reference;
        if reach > 1e-9 && (width + 0.4 > u + 1e-9 || height + 0.4 > v + 1e-9) {
            issues.insert(format!(
                "{reference} · plug requires 0.2 mm per side in the wall opening"
            ));
        }
        // Translate a constant section from outside the wall to the outward footprint face.
        let length = reach.max(0.) + 5.;
        let across = along - width / 2.;
        let (x, y, dx, dy) = match self.port.face {
            Face::North => (across, offset - length, width, length),
            Face::South => (across, h - offset, width, length),
            Face::West => (offset - length, across, length, width),
            Face::East => (w - offset, across, length, width),
            Face::Top => return Err(invalid("Use plan.plug for top access")),
        };
        let z = mid - height / 2.;
        for p in &b.parts {
            let low = if p.back { -p.height } else { t };
            if p.reference != *reference
                && z < low + p.height + 0.2
                && z + height + 0.2 > low
                && near([x + dx / 2., y + dy / 2., dx, dy], p.rect)
            {
                issues.insert(format!("{reference} · plug path near {}", p.reference));
            }
        }
        Ok(Shape::cuboid("sweep", [x, y, z], [dx, dy, height]))
    }
}
