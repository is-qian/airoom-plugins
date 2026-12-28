use super::*;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Coupling {
    gap_mm: f64,
    tolerance_mm: f64,
    max_uncoupled_mm: f64,
}

impl Coupling {
    pub(super) fn check(
        &self,
        group: &MatchGroup,
        routes: &BTreeMap<&str, Route>,
        budget: &mut usize,
        report: &mut Report,
    ) -> Result<Value> {
        if group.nets.len() != 2
            || !(0.001..=20.).contains(&self.gap_mm)
            || !(0.0..self.gap_mm).contains(&self.tolerance_mm)
        {
            return Err(invalid(
                "Coupling requires two nets, positive edge gap and smaller nonnegative tolerance",
            ));
        }
        let mut rows = vec![];
        for i in 0..2 {
            let net = &group.nets[i];
            let mut first = None;
            let mut coupled = 0.;
            let mut uncoupled = None;
            let eligible = |n: &String| {
                routes.get(n.as_str()).filter(|r| {
                    r.pads == 2 && r.length().is_some() && r.lines.iter().all(|line| line.3 > 0.)
                })
            };
            if let (Some(a), Some(b)) = (eligible(net), eligible(&group.nets[1 - i])) {
                for &(layer, p, q, width) in &a.lines {
                    *budget = budget
                        .checked_sub(b.lines.len())
                        .ok_or_else(|| invalid("Pair geometry budget exceeded"))?;
                    let len = distance(p, q);
                    if len < 1e-6 {
                        return Err(sexpr::bad());
                    }
                    let unit = [(q[0] - p[0]) / len, (q[1] - p[1]) / len];
                    let project = |[x, y]: Point| {
                        (
                            (x - p[0]) * unit[0] + (y - p[1]) * unit[1],
                            (y - p[1]) * unit[0] - (x - p[0]) * unit[1],
                        )
                    };
                    let mut spans = vec![];
                    for &(other, r, s, w) in &b.lines {
                        if layer != other {
                            continue;
                        }
                        let (x, d) = project(r);
                        let (y, e) = project(s);
                        if (d - e).abs() > 1e-6
                            || (d.abs() - (w + width) / 2. - self.gap_mm).abs()
                                > self.tolerance_mm + 1e-6
                        {
                            continue;
                        }
                        let (lo, hi) = (x.min(y).max(0.), x.max(y).min(len));
                        if hi > lo {
                            spans.push((lo, hi))
                        }
                    }
                    // Split tracks and overlapping projections must count only once.
                    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let mut end: f64 = 0.;
                    for (lo, hi) in spans.into_iter().chain([(len, len)]) {
                        if first.is_none() && lo > end + 1e-6 {
                            first = Some(
                                json!({"layer":layer,"at":[p[0]+unit[0]*end,p[1]+unit[1]*end]}),
                            );
                        }
                        coupled += (hi - lo.max(end)).max(0.);
                        end = end.max(hi);
                    }
                }
                uncoupled = a.length().map(|l| (l - coupled).max(0.));
            }
            report.limit("uncoupledMm", net, uncoupled, self.max_uncoupled_mm)?;
            rows.push(json!({"net":net,"coupledMm":uncoupled.map(|_|coupled),"uncoupledMm":uncoupled,"first":first}));
        }
        Ok(json!(rows))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn shuffled_tracks_keep_the_same_first_gap() {
        let a = "(segment(net P)(layer F.Cu)(width 0.2)(start 0 0)(end 2 0))";
        let b = "(segment(net P)(layer F.Cu)(width 0.2)(start 3 0)(end 2 0))";
        let run = |first: &str, second: &str| {
            let text=format!("(kicad_pcb(footprint A(pad 1(net P))(pad 2(net N)))(footprint B(pad 1(net P))(pad 2(net N))){first}{second}(segment(net N)(layer F.Cu)(width 0.2)(start 2.5 0.5)(end 1 0.5)))");
            let g=serde_json::from_value(json!({"nets":["P","N"],"coupling":{"gapMm":0.3,"toleranceMm":0.01,"maxUncoupledMm":2}})).unwrap();
            check(&Node::parse(&text).unwrap(), &[g], &[]).unwrap().rows
        };
        assert_eq!(run(a, b), run(b, a));
        assert_eq!(run(b, a)[0]["coupling"][0]["first"]["at"], json!([0., 0.]));
    }

    #[test]
    fn reversed_parallel_intervals_and_layer_change() {
        let board=Node::parse("(kicad_pcb(footprint A(pad 1(net A))(pad 2(net B)))(footprint B(pad 1(net A))(pad 2(net B)))
        (segment(net A)(start 0 0)(end 10 0)(width 0.2)(layer F.Cu))
        (segment(net B)(start 5 0.5)(end 0 0.5)(width 0.2)(layer F.Cu))
        (segment(net B)(start 5 0.5)(end 8 0.5)(width 0.2)(layer F.Cu))
        (segment(net B)(start 8 0.5)(end 10 0.5)(width 0.2)(layer B.Cu)))").unwrap();
        let group=serde_json::from_value(json!({"nets":["A","B"],"coupling":{"gapMm":0.3,"toleranceMm":0.01,"maxUncoupledMm":1.9}})).unwrap();
        let out = check(&board, &[group], &[]).unwrap();
        assert_eq!(out.issues.len(), 2);
        assert_eq!(out.rows[0]["coupling"][0]["coupledMm"], 8.);
        assert_eq!(out.rows[0]["coupling"][0]["first"]["at"], json!([8., 0.]));
    }
}
