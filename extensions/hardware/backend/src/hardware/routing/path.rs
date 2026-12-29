use super::*;
mod search;
pub(super) use search::{verify_detour, Detour};

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Station {
    at: Point,
    via: Option<Via>,
}
#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Via {
    to: String,
    size: f64,
    drill: f64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Tune {
    extra: f64,
    bends: u8,
}

fn add(a: Point, b: Point, k: f64) -> Point {
    [a[0] + k * b[0], a[1] + k * b[1]]
}
fn sub(a: Point, b: Point) -> Point {
    add(a, b, -1.)
}
fn dot(a: Point, b: Point) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn normal([x, y]: Point) -> Point {
    [-y, x]
}
fn norm(a: Point) -> f64 {
    a[0].hypot(a[1])
}
fn unit(a: Point) -> Result<Point> {
    let l = norm(a);
    if l < 0.001 {
        return Err(invalid("Pair path has coincident points"));
    }
    Ok([a[0] / l, a[1] / l])
}
fn station(at: Point) -> Station {
    Station { at, via: None }
}

fn tune(path: &mut Vec<Station>, t: &Tune, pitch: f64) -> Result<()> {
    if !(1..=8).contains(&t.bends) || !(0.001..=1000.).contains(&t.extra.abs()) {
        return Err(invalid("Use 1–8 bends and a signed extra length in mm"));
    }
    let (i, len) = path
        .windows(2)
        .enumerate()
        .map(|(i, p)| (i, norm(sub(p[1].at, p[0].at))))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .ok_or_else(sexpr::bad)?;
    let a = path[i].at;
    let u = unit(sub(path[i + 1].at, a))?;
    let h = t.extra.abs() / (2. * f64::from(t.bends) * (2f64.sqrt() - 1.));
    let span = (len - 2. * pitch) / f64::from(t.bends);
    if span < 2. * h + pitch || h < pitch * 0.4 {
        return Err(invalid(
            "Insufficient straight length or bend height for paired tuning",
        ));
    }
    let mut points = vec![station(add(a, u, pitch))];
    for j in 0..t.bends {
        let offset = h * t.extra.signum() * if j % 2 == 0 { 1. } else { -1. };
        for x in [f64::from(j) * span + h, f64::from(j + 1) * span - h] {
            points.push(station(add(add(a, u, pitch + x), normal(u), offset)));
        }
    }
    points.push(station(add(path[i + 1].at, u, -pitch)));
    path.splice(i + 1..i + 1, points);
    Ok(())
}

type Pad<'a> = (Point, &'a [&'a str]);
impl Pair {
    pub(super) fn generate(&self, pcb: &Node, mut pads: [Vec<Pad>; 2]) -> Result<RoutePlan> {
        if self.guide.len() > 32
            || self
                .guide
                .iter()
                .any(|g| g.at.iter().any(|x| x.abs() > 10000.))
        {
            return Err(invalid("Use up to 32 pair guide points in board mm"));
        }
        let mut layers = vec![self.layer.as_str()];
        for v in self.guide.iter().filter_map(|g| g.via.as_ref()) {
            if !(0.05..=5.).contains(&v.drill)
                || !(v.drill + 0.01..=10.).contains(&v.size)
                || layers.last() == Some(&v.to.as_str())
                || !pcb.get("layers").is_some_and(|l| {
                    l.children
                        .iter()
                        .any(|n| n.val(1) == v.to && v.to.ends_with(".Cu"))
                })
            {
                return Err(invalid(
                    "Through via needs size > drill and a different enabled copper destination",
                ));
            }
            layers.push(&v.to);
        }
        let end = *layers.last().unwrap();
        // Pair the closest rows, then orient the path from the first guide point.
        let distance = |i: usize| {
            (0..2)
                .map(|j| norm(sub(pads[0][j].0, pads[1][j ^ i].0)))
                .sum::<f64>()
        };
        if distance(1) < distance(0) {
            pads[1].reverse();
        }
        let mut centers = [0, 1].map(|i| add(pads[0][i].0, sub(pads[1][i].0, pads[0][i].0), 0.5));
        let dir = sub(centers[1], centers[0]);
        let fits = |i: usize| {
            pads.iter().all(|p| {
                [(i, self.layer.as_str()), (1 - i, end)]
                    .iter()
                    .all(|&(j, l)| p[j].1.contains(&l) || p[j].1.contains(&"*.Cu"))
            })
        };
        let swap = match (fits(0), fits(1)) {
            (false, false) => return Err(invalid("Pair pad not present on start or end layer")),
            (true, false) => false,
            (false, true) => true,
            (true, true) => {
                let cost = |i: usize| {
                    self.guide
                        .first()
                        .zip(self.guide.last())
                        .map_or(0., |(a, b)| {
                            norm(sub(a.at, centers[i])) + norm(sub(b.at, centers[1 - i]))
                        })
                };
                if (cost(0) - cost(1)).abs() > EPS {
                    cost(1) < cost(0)
                } else {
                    dir[usize::from(dir[0].abs() < dir[1].abs())] < 0.
                }
            }
        };
        if swap {
            centers.reverse();
            for p in &mut pads {
                p.reverse()
            }
        }
        let pitch = self.width + self.gap;
        let half = pitch / 2.;
        let delta = [0, 1].map(|i| sub(pads[0][i].0, centers[i]));
        let fan = delta.map(|d| norm(d) - half);
        if fan.iter().any(|x| *x < -EPS) {
            return Err(invalid("Pair pad pitch is smaller than width plus gap"));
        }
        let mut path = vec![station(centers[0])];
        if let Some(detour) = &self.detour {
            if !self.guide.is_empty() || self.tune.is_some() {
                return Err(invalid("Use detour without guide or tune"));
            }
            path.extend(detour.search(self, pcb, centers, fan)?);
        } else if self.guide.is_empty() {
            let u = normal(unit(delta[0])?);
            let diff = sub(centers[1], centers[0]);
            let u = if dot(u, diff) < 0. { [-u[0], -u[1]] } else { u };
            let across = dot(normal(u), diff).abs();
            let v = normal(unit(delta[1])?);
            if dot(u, v).abs() < 1e-8 {
                let v = if dot(v, diff) < 0. { [-v[0], -v[1]] } else { v };
                let corner = add(centers[0], u, dot(u, diff));
                let bevel = ((dot(u, diff) - fan[0]).min(dot(v, diff) - fan[1])) / 2.;
                if bevel < pitch {
                    return Err(invalid("Insufficient space for a chamfered corner"));
                }
                path.push(station(add(corner, u, -bevel)));
                path.push(station(add(corner, v, bevel)));
            } else if across > EPS {
                let run = (dot(u, diff) - fan[0] - fan[1] - across) / 2.;
                if run < pitch {
                    return Err(invalid(
                        "Not enough room for automatic 45 degree offset. Supply guide points",
                    ));
                }
                path.push(station(add(centers[0], u, run + fan[0])));
                path.push(station(add(centers[1], u, -run - fan[1])));
            }
        } else {
            path.extend(self.guide.clone());
        }
        path.push(station(centers[1]));
        let last = path.len() - 1;
        let start = unit(sub(path[1].at, centers[0]))?;
        let finish = unit(sub(centers[1], path[last - 1].at))?;
        let side = dot(normal(start), delta[0]).signum();
        if dot(start, delta[0]).abs() > EPS
            || dot(finish, delta[1]).abs() > EPS
            || side * dot(normal(finish), delta[1]) <= 0.
        {
            return Err(invalid("Guide must leave and enter perpendicular to the pad rows without swapping polarity"));
        }
        path[0].at = add(centers[0], start, fan[0]);
        path[last].at = add(centers[1], finish, -fan[1]);
        if dot(sub(path[1].at, path[0].at), start) < 0.001
            || dot(sub(path[last].at, path[last - 1].at), finish) < 0.001
        {
            return Err(invalid("No room for pair escape"));
        }
        if let Some(t) = &self.tune {
            tune(&mut path, t, pitch)?;
        }
        let dirs = path
            .windows(2)
            .map(|p| unit(sub(p[1].at, p[0].at)))
            .collect::<Result<Vec<_>>>()?;
        let mut tracks = vec![];

        let mut turns = 0;
        let mut coupled = 0.;
        for (i, net) in self.nets.iter().enumerate() {
            let sign = if i == 0 { side } else { -side };
            let mut prev = pads[i][0].0;
            let mut layer = self.layer.as_str();
            let mut line = |at: Point, layer: &str, dir: Option<Point>| -> Result<()> {
                let diff = sub(at, prev);
                let length = norm(diff);
                if let Some(u) = dir {
                    if dot(u, diff) < 0.001 || dot(normal(u), diff).abs() > EPS {
                        return Err(invalid("Pair turn or via too close to its neighbour"));
                    }
                    coupled += length / 2.;
                } else if length < EPS {
                    return Ok(());
                }

                tracks.push(json!({"track":{"net":net,"layer":layer,"width":self.width,"from":prev,"to":at}}));
                prev = at;
                Ok(())
            };
            let mut holes = vec![];
            line(add(path[0].at, normal(start), sign * half), layer, None)?;
            for j in 1..path.len() {
                let u = dirs[j - 1];
                let v = dirs.get(j).copied().unwrap_or(u);
                let cos = dot(u, v);
                let g = &path[j];
                if let Some(hole) = &g.via {
                    if norm(sub(u, v)) > EPS {
                        return Err(invalid("Place paired vias on a straight section"));
                    }
                    let out = ((hole.size - self.width) / 2.).max(0.);
                    let center = add(g.at, normal(u), sign * half);
                    let via = add(center, normal(u), sign * out);
                    line(add(center, u, -out), layer, Some(u))?;
                    line(via, layer, None)?;
                    holes.push(
                        json!({"via":{"net":net,"at":via,"size":hole.size,"drill":hole.drill}}),
                    );
                    layer = &hole.to;
                    line(add(center, u, out), layer, None)?;
                } else {
                    if cos < std::f64::consts::FRAC_1_SQRT_2 - 1e-8 {
                        return Err(invalid("Limit each direction change to 45 degrees"));
                    }
                    if i == 0 && cos < 1. - 1e-9 {
                        turns += 1;
                    }
                    // Intersect the offset lines so both legs keep their normal spacing.
                    let corner = add(g.at, normal(add(u, v, 1.)), sign * half / (1. + cos));
                    line(corner, layer, Some(u))?;
                }
            }
            line(pads[i][1].0, layer, None)?;
            tracks.extend(holes);
        }

        if self.detour.is_some() {
            layers.extend(
                path.iter()
                    .filter_map(|g| g.via.as_ref().map(|v| v.to.as_str())),
            );
        }
        let detour = self.detour.as_ref().map(|s| {
            json!({"clearance":s.clearance,"step":s.step,"maxOffset":s.max_offset,
            "changes":path.iter().filter_map(|g|g.via.as_ref().map(|v|json!({"at":g.at,"to":v.to,"size":v.size,"drill":v.drill}))).collect::<Vec<_>>(),
            "guide":path[1..last].iter().map(|p|p.at).collect::<Vec<_>>()})
        });
        Ok(RoutePlan {
            tracks,
            report: json!({"detour":detour,"nets":self.nets,"layer":self.layer,"layers":layers,"width":self.width,"gap":self.gap,
            "coupledMm":coupled,"fanoutMm":(fan[0]+fan[1])*2f64.sqrt(),
            "turns":turns,"viaPairs":layers.len()-1,"extraMm":self.tune.as_ref().map(|t|t.extra.abs()).unwrap_or_default()}),
        })
    }
}

pub(in crate::hardware) fn separation(a: Point, b: Point, c: Point, d: Point) -> f64 {
    let project = |p, q, r| {
        let u = sub(r, q);
        let t = if dot(u, u) == 0. {
            0.
        } else {
            (dot(sub(p, q), u) / dot(u, u)).clamp(0., 1.)
        };
        norm(sub(p, add(q, u, t)))
    };
    let opposite = |p, q, r, s| {
        let n = normal(sub(q, p));
        dot(sub(r, p), n) * dot(sub(s, p), n) < 0.
    };
    if opposite(a, b, c, d) && opposite(c, d, a, b) {
        return 0.;
    }
    project(a, c, d)
        .min(project(b, c, d))
        .min(project(c, a, b))
        .min(project(d, a, b))
}

pub(super) fn measure(report: &mut Value, lines: &[&Node], vias: &[&Node]) -> Result<()> {
    let mut observed = Vec::new();
    let mut lengths = [0.; 2];
    let mut segments = vec![];
    let mut holes = vec![];
    for s in lines.iter().chain(vias) {
        let i = usize::from(report["nets"][1] == s.field("net"));
        let (a, b, w) = if s.tag() == "segment" {
            (s.xy("start")?, s.xy("end")?, "width")
        } else {
            (s.xy("at")?, s.xy("at")?, "size")
        };
        if s.tag() == "segment" {
            segments.push(json!([i, s.field("layer"), a, b]));
        } else {
            holes.push(json!([
                i,
                a,
                s.get("size").ok_or_else(sexpr::bad)?.num(1)?,
                s.get("drill").ok_or_else(sexpr::bad)?.num(1)?
            ]));
        }
        lengths[i] += norm(sub(a, b));
        observed.push((
            i,
            s.field("layer"),
            a,
            b,
            s.get(w).ok_or_else(sexpr::bad)?.num(1)? / 2.,
        ));
    }
    let mut gap = f64::INFINITY;
    for (k, &(i, l, a, b, r)) in observed.iter().enumerate() {
        for &(j, m, c, d, s) in &observed[..k] {
            if !l.is_empty() && !m.is_empty() && l != m {
                continue;
            }
            let distance = separation(a, b, c, d);
            if i != j {
                gap = gap.min(distance - r - s)
            } else if distance < EPS && a != c && a != d && b != c && b != d {
                return Err(invalid("Differential route intersects itself"));
            }
        }
    }
    if !gap.is_finite() || gap + EPS < report["gap"].as_f64().ok_or_else(sexpr::bad)? {
        return Err(invalid("Saved pair clearance below requested gap"));
    }
    report["geometry"] = json!({"segments":segments,"vias":holes});
    report["minGapMm"] = json!(gap);
    report["lengthsMm"] = json!(lengths);
    let spread = (lengths[0] - lengths[1]).abs();
    report["deltaMm"] = json!(spread);
    report["lengthMm"] = json!((spread < EPS).then_some(lengths[0]));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate(options: Value, angle: bool) -> Result<RoutePlan> {
        let mut spec = json!({"nets":["P","N"],"layer":"F.Cu","width":0.2,"gap":0.25});
        spec.as_object_mut()
            .unwrap()
            .extend(options.as_object().unwrap().clone());
        let pair: Pair = serde_json::from_value(spec)?;
        let board = Node::parse("(kicad_pcb(layers(0 F.Cu)(2 In1.Cu)(31 B.Cu)))")?;
        let front = &["F.Cu"][..];
        let far = if angle {
            [[19., 10.], [21., 10.]]
        } else {
            [[20., 6.], [20., 4.]]
        };
        pair.generate(
            &board,
            [
                vec![([0., 1.], front), (far[0], front)],
                vec![(far[1], front), ([0., -1.], front)],
            ],
        )
    }

    #[test]
    fn automatic_offsets_and_perpendicular_rows() {
        for angle in [false, true] {
            let plan = generate(json!({}), angle).unwrap();
            assert_eq!(plan.report["turns"], 2);
            assert_eq!(plan.tracks.len(), 10);
        }
        let tuned = generate(json!({"tune":{"extra":-1,"bends":2}}), false).unwrap();
        assert_eq!(tuned.report["turns"], 8);
    }

    #[test]
    fn reject_bad_turns_vias_and_tuning() {
        for options in [
            json!({"guide":[{"at":[5,0]},{"at":[5,5]}]}),
            json!({"guide":[{"at":[5,0]},{"at":[5,0]}]}),
            json!({"guide":[{"at":[5,0],"via":{"to":"In2.Cu","size":0.6,"drill":0.3}}]}),
            json!({"guide":[{"at":[5,0],"via":{"to":"In1.Cu","size":0.3,"drill":0.4}}]}),
            json!({"guide":[{"at":[5,0],"via":{"to":"In1.Cu","size":0.6,"drill":0.3}},{"at":[10,5]}]}),
            json!({"tune":{"extra":100,"bends":1}}),
            json!({"tune":{"extra":1,"bends":0}}),
        ] {
            assert!(generate(options, false).is_err())
        }
    }

    #[test]
    fn clearance_check_counts_via_copper_on_every_layer() {
        let mut report = json!({"nets":["P","N"],"gap":0.25});
        let board = Node::parse(
            "(kicad_pcb(segment(start 0 0)(end 10 0)(width 0.2)(layer F.Cu)(net P))
        (segment(start 0 0.45)(end 10 0.45)(width 0.2)(layer F.Cu)(net N))
        (via(at 5 0.45)(size 0.6)(net N)))",
        )
        .unwrap();
        let lines = board.all("segment").collect::<Vec<_>>();
        measure(&mut report, &lines, &[]).unwrap();
        assert_eq!(report["deltaMm"], 0.);
        assert!(measure(&mut report, &lines, &[board.get("via").unwrap()]).is_err());
        assert_eq!(separation([0., 0.], [3., 3.], [1., 3.], [3., 1.]), 0.);
    }
}
