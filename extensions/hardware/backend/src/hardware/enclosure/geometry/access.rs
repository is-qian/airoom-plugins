use super::*;

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(in crate::hardware::enclosure) struct Screw {
    diameter: f64,
    length: f64,
    length_tolerance: f64,
    grip_tolerance: f64,
    min_engagement: f64,
    tip_clearance: f64,
    head_diameter: f64,
    head_height: f64,
    driver_diameter: f64,
    reach: f64,
    handle_diameter: f64,
}

impl Screw {
    pub(super) fn check(
        &self,
        plan: &Plan,
        board: &Board,
        shapes: &[Shape],
        issues: &mut BTreeSet<String>,
    ) -> Result<Value> {
        let [w, h, t] = board.size;
        let closed = plan.lid_screws;
        let rim = t + plan.headroom;
        let grip = if closed { rim + plan.wall } else { t };
        if plan.mounts.is_empty() {
            return Err(invalid("Select mounting holes for the screw check"));
        }
        if !(0.5..=10.).contains(&self.diameter)
            || !(1.0..=200.).contains(&self.length)
            || !(0.0..self.length).contains(&self.length_tolerance)
            || !(0.0..grip).contains(&self.grip_tolerance)
            || !(0.1..=60.).contains(&self.min_engagement)
            || !(0.0..=60.).contains(&self.tip_clearance)
            || !(self.diameter..=40.).contains(&self.head_diameter)
            || !(0.1..=40.).contains(&self.head_height)
            || !(0.5..=40.).contains(&self.driver_diameter)
            || !(0.1..=300.).contains(&self.reach)
            || !(self.driver_diameter..=100.).contains(&self.handle_diameter)
        {
            return Err(invalid("Check screw, tolerance and driver dimensions"));
        }

        let depth = self.length - grip;
        let variation = self.length_tolerance + self.grip_tolerance;
        let tip_gap = plan.bottom - (depth + variation);
        let length_min = grip + self.min_engagement + variation;
        let length_max = grip + plan.bottom - self.tip_clearance - variation;
        let length_range =
            (length_min <= length_max + 1e-9).then_some([length_min, length_max.max(length_min)]);
        let head_top = grip + self.head_height;
        let shoulder = head_top + self.reach;
        let head_r = self.head_diameter / 2.;
        let mut results = vec![];
        for &index in &plan.mounts {
            let [x, y, hole] = board.holes[index - 1];
            let radial = (hole - self.diameter) / 2.;
            let mut problems = BTreeSet::new();
            if radial <= 0. {
                problems.insert("screw does not clear through hole".to_owned());
            }
            if self.diameter <= plan.bore {
                problems.insert("screw diameter does not exceed pilot".to_owned());
            }
            if depth - variation < self.min_engagement - 1e-9 {
                problems.insert("insufficient minimum penetration".to_owned());
            }
            if tip_gap < self.tip_clearance - 1e-9 {
                problems.insert("insufficient pilot bottom clearance".to_owned());
            }
            let on_board = |diameter| {
                let rect = [x, y, diameter, diameter];
                if board.outline.is_empty() {
                    fits(rect, w, h, 0.)
                } else {
                    profile::contains(&board.outline, rect)
                }
            };
            if self.head_diameter <= hole
                || !on_board(self.head_diameter)
                || (closed && plan.openings.iter().any(|r| hits(*r, x, y, head_r)))
                || board
                    .holes
                    .iter()
                    .enumerate()
                    .any(|(i, &[a, b, d])| i + 1 != index && (a - x).hypot(b - y) < head_r + d / 2.)
            {
                problems.insert("screw head lacks a full seat".to_owned());
            }
            if !closed && head_top + 0.2 > rim + 1e-9 {
                problems.insert("screw head too high for lid".to_owned());
            }
            for &other in &plan.mounts {
                let [a, b, _] = board.holes[other - 1];
                if other != index && (a - x).hypot(b - y) < self.head_diameter + 0.2 {
                    problems.insert(format!("screw head near #{other}"));
                }
            }
            let mut min_reach: f64 = 0.;
            // The wider handle covers the shaft sweep above its shoulder.
            for (name, start, diameter) in [
                ("head", grip, self.head_diameter),
                ("driver", head_top, self.driver_diameter),
                ("handle", shoulder, self.handle_diameter),
            ] {
                let mut obstacle = |height: f64, label: &str| {
                    if name == "handle" {
                        min_reach = min_reach.max(height + 0.2 - head_top);
                    }
                    if start < height + 0.2 - 1e-9 {
                        problems.insert(format!("{name} path near {label}"));
                    }
                };
                let fits_tray = if board.outline.is_empty() {
                    fits([x, y, diameter, diameter], w, h, 0.2 - plan.gap)
                } else {
                    on_board(diameter + 0.4)
                };
                if !fits_tray {
                    obstacle(rim, "tray wall");
                }
                for p in &board.parts {
                    if !p.back && hits(p.rect, x, y, diameter / 2.) {
                        obstacle(t + p.height, &p.reference);
                    }
                }
            }
            // Disconnect plugs before service, then reconnect with the screw seated.
            for s in shapes.iter().filter(|s| s.kind == "sweep") {
                let [a, b, z] = s.at;
                let [u, v, d] = s.size;
                if z < head_top + 0.2
                    && z + d + 0.2 > grip
                    && hits([a + u / 2., -b - v / 2., u, v], x, y, head_r)
                {
                    problems.insert("screw head obstructs plug path".to_owned());
                }
            }
            issues.extend(problems.iter().map(|p| format!("#{index} · {p}")));
            results.push(json!({
                "index":index, "reference":board.hole_refs[index-1],"hole":[x,y,hole],
                "grip":grip,"penetration":[depth-variation,depth+variation],
                "tipGap":tip_gap,"radialGap":radial,"problems":problems,
                "lengthRange":length_range,"minReach":min_reach,
            }));
        }
        Ok(json!(results))
    }
}
