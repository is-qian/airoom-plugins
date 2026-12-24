use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::hardware::routing) struct Detour {
    pub(super) step: f64,
    pub(super) max_offset: f64,
    pub(super) clearance: f64,
    via: Option<Via>,
}

#[derive(Clone, Copy)]
struct State {
    cost: (u16, u16, u16, u16, u16),
    changed: bool,
    prev: i32,
}

impl Detour {
    pub(super) fn search(
        &self,
        pair: &Pair,
        pcb: &Node,
        centers: [Point; 2],
        fan: [f64; 2],
    ) -> Result<Vec<Station>> {
        let pitch = pair.width + pair.gap;
        let step = self.step;
        if !(pitch..=20.).contains(&step)
            || !(step..=32. * step).contains(&self.max_offset)
            || !(0.01..=10.).contains(&self.clearance)
        {
            return Err(invalid("Use detour step ≥ width + gap, maxOffset from 1 to 32 steps and positive clearance in mm"));
        }
        let forward = unit(sub(centers[1], centers[0]))?;
        let side = normal(forward);
        let a = add(centers[0], forward, fan[0]);
        let b = add(centers[1], forward, -fan[1]);
        let run = dot(sub(b, a), forward);
        let count = (run / step).floor() as usize;
        if !(2..=256).contains(&count) {
            return Err(invalid("Use 2–256 steps along the differential trunk"));
        }
        let mut layers = vec![pair.layer.as_str()];
        let mut via_radius = 0.;
        if let Some(v) = &self.via {
            if !(0.05..=5.).contains(&v.drill)
                || !(v.drill + 0.01..=10.).contains(&v.size)
                || v.to == pair.layer
                || !v.to.ends_with(".Cu")
                || !pcb
                    .get("layers")
                    .is_some_and(|ls| ls.children.iter().any(|l| l.val(1) == v.to))
                || 2. * step < v.size + self.clearance
            {
                return Err(invalid("Specify a different enabled copper layer, valid via size and drill, and step ≥ (size + clearance) / 2"));
            }
            layers.push(&v.to);
            via_radius = v.size.max(pair.width) + pair.gap / 2.;
        }
        let mut own_pads = vec![];
        let mut obstacles = board_copper(pcb)?;
        let names: BTreeMap<_, _> = pcb
            .all("net")
            .filter(|n| !n.val(2).is_empty())
            .map(|n| (n.val(1), n.val(2)))
            .collect();
        for fp in pcb.all("footprint") {
            for pad in fp.all("pad") {
                let raw = pad.field("net");
                if !pair
                    .nets
                    .iter()
                    .any(|n| n == names.get(raw).copied().unwrap_or(raw))
                {
                    obstacles.push(pad_copper(fp, pad)?);
                } else if self.via.is_some() {
                    own_pads.push(pad_copper(fp, pad)?);
                }
            }
        }
        // Include the outer rail at a 45 degree miter, even at a grid corner.
        let radius = pair.width / 2. + pitch / 2. / (std::f64::consts::PI / 8.).cos();
        let corridor = Copper {
            a,
            b,
            radius: radius.max(via_radius) + self.max_offset,
            layer: if layers.len() > 1 {
                "*.Cu"
            } else {
                &pair.layer
            },
        };
        obstacles.retain(|c| corridor.conflicts(c, self.clearance));
        let span = (self.max_offset / step).floor() as i32;
        let size = (2 * span + 1) as usize;
        if count * size * 3 * layers.len() * obstacles.len() > 4_000_000 {
            return Err(invalid(
                "Detour search too large. Narrow the corridor or use guide points",
            ));
        }
        let pos = |col: usize, row: i32| {
            let offset = if col == 0 {
                0.
            } else if col == count {
                run
            } else {
                (run - step * count as f64) / 2. + col as f64 * step
            };
            add(add(a, forward, offset), side, row as f64 * step)
        };
        // Keep the incoming direction so a bend cannot reverse from +45 to -45.
        let index =
            |l: usize, row: i32, dir: i32| l * size * 3 + ((row + span) * 3 + dir + 1) as usize;
        let mut states = vec![vec![None::<State>; layers.len() * size * 3]; count + 1];
        states[0][index(0, 0, 0)] = Some(State {
            cost: (0, 0, 0, 0, 0),
            changed: false,
            prev: 0,
        });
        for col in 1..=count {
            for row in -span..=span {
                for (l, &layer) in layers.iter().enumerate() {
                    for dir in -1i32..=1 {
                        let prior = row - dir;
                        if prior.abs() > span || ((col == 1 || col == count) && dir != 0) {
                            continue;
                        }
                        let mut best = None::<State>;
                        for prev in -1i32..=1 {
                            if (prev - dir).abs() > 1 {
                                continue;
                            }
                            let Some(s) = states[col - 1][index(l, prior, prev)] else {
                                continue;
                            };
                            let mut cost = s.cost;
                            cost.1 += u16::from(dir != 0);
                            cost.2 += u16::from(dir != prev);
                            cost.3 += row.unsigned_abs() as u16;
                            cost.4 += l as u16;
                            if cost.2 <= 32 && best.is_none_or(|old| cost < old.cost) {
                                best = Some(State {
                                    cost,
                                    prev,
                                    changed: false,
                                });
                            }
                        }
                        if best.is_some() {
                            let edge = Copper {
                                a: pos(col - 1, prior),
                                b: pos(col, row),
                                radius,
                                layer,
                            };
                            if obstacles.iter().any(|c| edge.conflicts(c, self.clearance)) {
                                best = None;
                            }
                        }
                        // Reserve two straight steps through the stack for the via pair and its flares.
                        if dir == 0 && col >= 2 && layers.len() == 2 {
                            if let Some(s) = states[col - 2][index(1 - l, row, 0)] {
                                let mut cost = s.cost;
                                cost.0 += 1;
                                cost.2 += 1;
                                cost.3 += 2 * row.unsigned_abs() as u16;
                                cost.4 += 1;
                                let zone = Copper {
                                    a: pos(col - 2, row),
                                    b: pos(col, row),
                                    radius: via_radius,
                                    layer: "*.Cu",
                                };
                                if cost.2 <= 32
                                    && best.is_none_or(|old| cost < old.cost)
                                    && !obstacles
                                        .iter()
                                        .chain(&own_pads)
                                        .any(|c| zone.conflicts(c, self.clearance))
                                {
                                    best = Some(State {
                                        cost,
                                        prev: 0,
                                        changed: true,
                                    });
                                }
                            }
                        }
                        states[col][index(l, row, dir)] = best;
                    }
                }
            }
        }
        let (mut col, mut l, mut row, mut dir) = (count, 0, 0, 0);
        let mut result = vec![];
        while col > 0 {
            let state = states[col][index(l,row,dir)].ok_or_else(|| {
                invalid("No clear differential path in the search corridor. Review obstacles or provide guide points.")
            })?;
            if state.changed {
                let mut v = self.via.clone().ok_or_else(sexpr::bad)?;
                v.to = layers[l].into();
                result.push(Station {
                    at: pos(col - 1, row),
                    via: Some(v),
                });
                l = 1 - l;
                col -= 2;
            } else {
                col -= 1;
                row -= dir;
                if state.prev != dir {
                    result.push(station(pos(col, row)));
                }
                dir = state.prev;
            }
        }
        result.reverse();
        Ok(result)
    }
}

pub(in crate::hardware::routing) fn verify_detour(report: &mut Value, pcb: &Node) -> Result<()> {
    let clearance = report["detour"]["clearance"]
        .as_f64()
        .ok_or_else(sexpr::bad)?;
    let nets = report["nets"].as_array().ok_or_else(sexpr::bad)?;
    let own = |s: &Node| nets.iter().any(|n| n == s.field("net"));
    let mut shapes = vec![];
    for fp in pcb.all("footprint") {
        for pad in fp.all("pad").filter(|p| !own(p)) {
            shapes.push(pad_copper(fp, pad)?);
        }
    }
    let mut check = vec![];
    for item in &pcb.children {
        let c = match item.tag() {
            "segment" => Copper {
                a: item.xy("start")?,
                b: item.xy("end")?,
                layer: item.field("layer"),
                radius: diameter(item, "width")? / 2.,
            },
            "via" => {
                let a = item.xy("at")?;
                Copper {
                    a,
                    b: a,
                    layer: "*.Cu",
                    radius: diameter(item, "size")? / 2.,
                }
            }
            _ => continue,
        };
        if own(item) {
            check.push(c)
        } else {
            shapes.push(c)
        }
    }
    if check.len() * shapes.len() > 8_000_000 {
        return Err(invalid("Too many objects for obstacle readback"));
    }
    let mut nearby = vec![];
    let mut min = f64::INFINITY;
    for o in &shapes {
        let mut gap = f64::INFINITY;
        for c in &check {
            if c.layer == o.layer || c.layer == "*.Cu" || o.layer == "*.Cu" {
                gap = gap.min(separation(o.a, o.b, c.a, c.b) - o.radius - c.radius);
            }
        }
        if gap + EPS < clearance {
            return Err(invalid(
                "Saved pair violates requested obstacle clearance. Review fanouts and layer.",
            ));
        }
        if gap < clearance + 2. && nearby.len() < 64 {
            nearby.push(json!([o.a, o.b, o.radius, o.layer]));
        }
        min = min.min(gap);
    }
    report["geometry"]["obstacles"] = json!(nearby);
    report["detour"]["observedMm"] = json!(min.is_finite().then_some(min));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(obstacles: &str, limit: f64) -> Result<Vec<Station>> {
        let spec: Pair = serde_json::from_value(
            json!({"nets":["P","N"],"width":0.2,"gap":0.25,"layer":"F.Cu",
            "detour":{"step":0.5,"maxOffset":limit,"clearance":0.2}}),
        )?;
        let board = format!("(kicad_pcb {obstacles})");
        spec.detour.as_ref().unwrap().search(
            &spec,
            &Node::parse(&board)?,
            [[0., 0.], [25., 0.]],
            [0.5; 2],
        )
    }

    #[test]
    fn switch_sides_between_blockers_and_respect_search_limits() {
        let blocks = "(segment(start 6 -6)(end 6 1)(width 0.2)(layer F.Cu))
            (segment(start 19 -1)(end 19 6)(width 0.2)(layer F.Cu))";
        let turns = path(blocks, 4.).unwrap();
        assert!(turns.iter().any(|s| s.at[1] > 1.5));
        assert!(turns.iter().any(|s| s.at[1] < -1.5));
        assert!(path(blocks, 1.).is_err());
        assert!(path(&blocks.replace("F.Cu", "B.Cu"), 4.)
            .unwrap()
            .is_empty());
        assert!(path("", 1000.).is_err());
    }

    #[test]
    fn only_switch_layers_when_needed_and_check_through_clearance() {
        let search = |obstacles: &str, to: &str| {
            let pair: Pair = serde_json::from_value(
                json!({"nets":["P","N"],"layer":"F.Cu","width":0.2,"gap":0.25,"detour":{"step":0.5,"maxOffset":1,"clearance":0.3,"via":{"to":to,"size":0.6,"drill":0.3}}}),
            )?;
            let board =
                format!("(kicad_pcb (layers (0 F.Cu signal) (1 In1.Cu signal)) {obstacles})");
            pair.detour.as_ref().unwrap().search(
                &pair,
                &Node::parse(&board)?,
                [[0., 0.], [25., 0.]],
                [0.5; 2],
            )
        };
        let wall = "(segment(start 12 -4)(end 12 4)(width 0.2)(layer F.Cu))";
        let stations = search(wall, "In1.Cu").unwrap();
        assert_eq!(
            stations
                .iter()
                .filter_map(|s| s.via.as_ref().map(|v| v.to.as_str()))
                .collect::<Vec<_>>(),
            ["In1.Cu", "F.Cu"]
        );
        assert!(search("", "In1.Cu").unwrap().is_empty());
        assert!(search(wall, "F.Cu").is_err());
        assert!(search(wall, "In2.Cu").is_err());
        assert!(search(
            &format!("{wall} {}", wall.replace("F.Cu", "In1.Cu")),
            "In1.Cu"
        )
        .is_err());
        assert!(search(&format!("{wall} (via(at 12 0)(size 3))"), "In1.Cu").is_err());
    }
}
