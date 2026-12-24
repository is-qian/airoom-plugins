use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(in crate::hardware::routing) struct Detour {
    pub(super) step: f64,
    pub(super) max_offset: f64,
    pub(super) clearance: f64,
}

#[derive(Clone, Copy)]
struct State {
    cost: (u16, u16, u16),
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
                }
            }
        }
        // Include the outer rail at a 45 degree miter, even at a grid corner.
        let radius = pair.width / 2. + pitch / 2. / (std::f64::consts::PI / 8.).cos();
        let corridor = Copper {
            a,
            b,
            radius: radius + self.max_offset,
            layer: &pair.layer,
        };
        obstacles.retain(|c| corridor.conflicts(c, self.clearance));
        let span = (self.max_offset / step).floor() as i32;
        let size = (2 * span + 1) as usize;
        if count * size * 3 * obstacles.len() > 4_000_000 {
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
        let index = |row: i32, dir: i32| ((row + span) * 3 + dir + 1) as usize;
        let mut states = vec![vec![None::<State>; size * 3]; count + 1];
        states[0][index(0, 0)] = Some(State {
            cost: (0, 0, 0),
            prev: 0,
        });
        for col in 1..=count {
            for row in -span..=span {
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
                        let Some(s) = states[col - 1][index(prior, prev)] else {
                            continue;
                        };
                        let cost = (
                            s.cost.0 + u16::from(dir != 0),
                            s.cost.1 + u16::from(dir != prev),
                            s.cost.2 + row.unsigned_abs() as u16,
                        );
                        if cost.1 <= 32 && best.is_none_or(|old| cost < old.cost) {
                            best = Some(State { cost, prev });
                        }
                    }
                    if best.is_none() {
                        continue;
                    }
                    let edge = Copper {
                        a: pos(col - 1, prior),
                        b: pos(col, row),
                        radius,
                        layer: &pair.layer,
                    };
                    if !obstacles.iter().any(|c| edge.conflicts(c, self.clearance)) {
                        states[col][index(row, dir)] = best;
                    }
                }
            }
        }
        let (mut row, mut dir) = (0, 0);
        let mut result = vec![];
        for col in (1..=count).rev() {
            let state = states[col][index(row,dir)].ok_or_else(|| {
                invalid("No clear differential path in the search corridor. Review obstacles or provide guide points.")
            })?;
            row -= dir;
            if state.prev != dir {
                result.push(station(pos(col - 1, row)));
            }
            dir = state.prev;
        }
        result.reverse();
        Ok(result)
    }
}

pub(in crate::hardware::routing) fn verify_detour(
    report: &mut Value,
    pcb: &Node,
    lines: &[&Node],
) -> Result<()> {
    let clearance = report["detour"]["clearance"]
        .as_f64()
        .ok_or_else(sexpr::bad)?;
    let nets = report["nets"].as_array().ok_or_else(sexpr::bad)?;
    let own = |s: &Node| nets.iter().any(|n| n == s.field("net"));
    let layer = report["layer"].as_str().ok_or_else(sexpr::bad)?;
    let mut shapes = vec![];
    for fp in pcb.all("footprint") {
        for pad in fp.all("pad").filter(|p| !own(p)) {
            shapes.push(pad_copper(fp, pad)?);
        }
    }
    for s in pcb
        .all("segment")
        .filter(|s| !own(s) && s.field("layer") == layer)
    {
        shapes.push(Copper {
            a: s.xy("start")?,
            b: s.xy("end")?,
            layer,
            radius: diameter(s, "width")? / 2.,
        });
    }
    for via in pcb.all("via") {
        let a = via.xy("at")?;
        shapes.push(Copper {
            a,
            b: a,
            radius: diameter(via, "size")? / 2.,
            layer: "*.Cu",
        });
    }
    let mut nearby = vec![];
    let mut min = f64::INFINITY;
    for o in shapes
        .iter()
        .filter(|o| o.layer == layer || o.layer == "*.Cu")
    {
        let mut gap = f64::INFINITY;
        for line in lines {
            gap = gap.min(
                separation(o.a, o.b, line.xy("start")?, line.xy("end")?)
                    - o.radius
                    - diameter(line, "width")? / 2.,
            );
        }
        if gap + EPS < clearance {
            return Err(invalid(
                "Saved pair violates requested obstacle clearance. Review fanouts and layer.",
            ));
        }
        if gap < clearance + 2. && nearby.len() < 64 {
            nearby.push(json!([o.a, o.b, o.radius]));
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
}
