use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Settings {
    via_cost_mm: f64,
}

fn variants(mut plan: Value) -> Result<(Settings, Vec<Value>)> {
    let bad = || {
        invalid("Search needs optimizeLocal, routePair.detour or one atomic route operation on a saved board")
    };
    let obj = plan.as_object_mut().ok_or_else(bad)?;
    let settings: Settings = serde_json::from_value(obj.remove("search").ok_or_else(bad)?)?;
    if !(0.0..=1000.).contains(&settings.via_cost_mm)
        || obj
            .keys()
            .filter(|k| !matches!(k.as_str(), "constraints" | "expect"))
            .count()
            != 1
    {
        return Err(bad());
    }
    let mut list = vec![plan.clone()];
    if plan.get("optimizeLocal").is_some() {
        for fraction in [0.5, 0.75] {
            let mut v = plan.clone();
            let local = &mut v["optimizeLocal"];
            let parts = match local {
                Value::Array(a) => a.as_mut_slice(),
                one => std::slice::from_mut(one),
            };
            for p in parts {
                let radius = p["radius"].as_f64().ok_or_else(bad)?;
                let step = p["step"].as_f64().ok_or_else(bad)?;
                if radius >= step && step > 0. {
                    p["radius"] = json!((fraction * radius / step).floor().max(1.) * step);
                }
            }
            if !list.contains(&v) {
                list.push(v)
            }
        }
    } else if let Some(detour) = plan["routePair"].get("detour") {
        let span = detour["maxOffset"].as_f64().ok_or_else(bad)?;
        let step = detour["step"].as_f64().ok_or_else(bad)?;
        if step <= 0. || span < step {
            return Err(bad());
        }
        for k in [2., 3.] {
            let mut v = plan.clone();
            v["routePair"]["detour"]["maxOffset"] = json!((span / step / k).floor().max(1.) * step);
            if !list.contains(&v) {
                list.push(v)
            }
        }
        if detour.get("via").is_some() {
            let mut v = plan.clone();
            v["routePair"]["detour"]
                .as_object_mut()
                .unwrap()
                .remove("via");
            list.push(v)
        }
    } else {
        let op = &plan["board"][0];
        if plan["board"].as_array().map(Vec::len) != Some(1)
            || op["atomic"] != true
            || op.as_object().ok_or_else(bad)?.keys().any(|k| {
                !matches!(
                    k.as_str(),
                    "route" | "atomic" | "ripup" | "width" | "layers" | "via" | "vias" | "budget"
                )
            })
        {
            return Err(bad());
        }
        op["route"]
            .as_array()
            .filter(|a| {
                !a.is_empty()
                    && a.len() <= 32
                    && a.iter().all(|n| n.as_str().is_some_and(|s| !s.is_empty()))
            })
            .ok_or_else(bad)?;
        let mut reverse = plan.clone();
        reverse["board"][0]["route"]
            .as_array_mut()
            .unwrap()
            .reverse();
        if reverse != plan {
            list.push(reverse)
        }
        if op["vias"] != false {
            for mut v in list.clone() {
                v["board"][0]["vias"] = json!(false);
                list.push(v)
            }
        }
    }
    if list.len() < 2 {
        return Err(invalid(
            "No distinct routing alternatives in this search range",
        ));
    }
    Ok((settings, list))
}

fn score(x: &Value, cost: f64) -> Option<f64> {
    if x["status"] != "preview"
        || x["pcb"]["arcs"] != 0
        || x["pcb"]["total"] != 0
        || x["drc"]["schematic_parity_checked"] != true
        || ["erc", "drc"]
            .iter()
            .any(|k| x[*k]["total"] != 0 || x[*k]["skippedLibraries"] != 0)
        || ["netlist", "bom"]
            .iter()
            .any(|k| x[*k]["removed"]["count"] != 0 || x[*k]["added"]["count"] != 0)
        || x["changed"].as_array()?.is_empty()
    {
        return None;
    }
    let length = x["pcb"]["lengthMm"]
        .as_object()?
        .values()
        .map(Value::as_f64)
        .sum::<Option<f64>>()?;
    let result = length + cost * x["pcb"]["vias"].as_u64()? as f64;
    (result.is_finite() && length > 0.).then_some(result)
}

fn retry_blocked(plan: &Value, report: &Value) -> Option<Value> {
    let failed = report["routing"]["failures"].as_array()?;
    let mut retry = plan.clone();
    let nets = retry
        .get_mut("board")?
        .get_mut(0)?
        .get_mut("route")?
        .as_array_mut()?;
    nets.sort_by_key(|net| !failed.iter().any(|r| r["net"] == *net));
    (retry != *plan).then_some(retry)
}

pub(super) async fn run(
    root: PathBuf,
    room: Option<&str>,
    mut req: Request,
    agent: bool,
) -> Result<Value> {
    let original = req.plan.take().ok_or_else(sexpr::bad)?;
    if req.path.is_empty() || req.revision.is_none() || original.to_string().len() > 98304 {
        return Err(invalid(
            "Inspect the current board and use a search plan up to 96 KiB",
        ));
    }
    let (cfg, mut plans) = variants(original)?;
    let mut rows = vec![];
    let mut best = None;
    let end = tokio::time::Instant::now() + Duration::from_secs(120);
    let mut i = 0;
    while i < plans.len() {
        let plan = &plans[i];
        let trial = Request {
            plan: Some(plan.clone()),
            path: req.path.clone(),
            revision: req.revision.clone(),
            ..serde_json::from_value(json!({"action":"native"}))?
        };
        let trial = tokio::time::timeout_at(end, one(root.clone(), room, trial, true, None)).await;
        let id = i + 1;
        let variant = if let Some(local) = plan.get("optimizeLocal") {
            let parts = local
                .as_array()
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(local));
            json!({"radii":parts.iter().map(|p|&p["radius"]).collect::<Vec<_>>()})
        } else if let Some(d) = plan["routePair"].get("detour") {
            json!({"maxOffset":d["maxOffset"],"vias":d.get("via").is_some()})
        } else {
            json!({"order":plan["board"][0]["route"],"vias":plan["board"][0]["vias"]!=false})
        };
        let mut row = match trial {
            Ok(Ok(x)) => {
                if plans.len() < 5 {
                    if let Some(retry) = retry_blocked(plan, &x) {
                        if !plans.contains(&retry) {
                            plans.push(retry)
                        }
                    }
                }
                let value = score(&x, cfg.via_cost_mm);
                if let Some(v) = value {
                    if best.is_none_or(|(_, old)| v + 1e-6 < old) {
                        best = Some((i, v));
                    }
                }
                json!({"id":id,"scoreMm":value,"status":x["status"],"lengthMm":x["pcb"]["lengthMm"],"vias":x["pcb"]["vias"],"erc":x["erc"]["total"],"drc":x["drc"]["total"],"constraints":x["pcb"]["total"],"failure":x["routing"]["failures"][0]})
            }
            Ok(Err(e)) => {
                json!({"id":id,"status":"failed","reason":e.to_string().chars().take(240).collect::<String>()})
            }
            Err(_) => {
                rows.push(json!({"id":id,"status":"timeout"}));
                break;
            }
        };
        row["variant"] = variant;
        rows.push(row);
        i += 1;
    }
    let d = snapshot(root.clone(), req.path.clone()).await?;
    if req.revision.as_ref() != Some(&d.revision) {
        return Err(invalid("Source changed during search"));
    }
    let mut report = json!({"viaCostMm":cfg.via_cost_mm,"trials":rows,"planned":plans.len()});
    let Some((i, v)) = best else {
        return Ok(json!({"status":"blocked","revision":d.revision,"search":report}));
    };
    req.plan = Some(plans[i].clone());
    report["winner"] = json!(i + 1);
    report["scoreMm"] = json!(v);
    report["selected"] = plans[i].clone();
    one(root, room, req, agent, Some(report)).await
}

pub(super) fn confirmed(x: &Value, report: &Value) -> bool {
    let winner = &report["trials"][report["winner"].as_u64().unwrap() as usize - 1];
    let length_matches = x["pcb"]["lengthMm"]
        .as_object()
        .zip(winner["lengthMm"].as_object())
        .is_some_and(|(a, b)| {
            a.len() == b.len()
                && a.iter().all(|(layer, n)| {
                    n.as_f64()
                        .zip(b.get(layer).and_then(Value::as_f64))
                        .is_some_and(|(l, r)| (l - r).abs() < 1e-6)
                })
        });
    length_matches
        && x["pcb"]["vias"] == winner["vias"]
        && score(x, report["viaCostMm"].as_f64().unwrap())
            .is_some_and(|v| (v - report["scoreMm"].as_f64().unwrap()).abs() < 1e-6)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variants_keep_board_rules_and_intent() {
        let base = json!({"board":[{"route":["A","B"],"atomic":true,"width":0.2}],"expect":{"A":["R1.1"]},"constraints":{"minWidth":{"A":0.2}},"search":{"viaCostMm":2}});
        let (_, plans) = variants(base.clone()).unwrap();
        assert_eq!(plans.len(), 4);
        for p in plans {
            for k in ["expect", "constraints"] {
                assert_eq!(p[k], base[k])
            }
            assert_eq!(p["board"][0]["width"], 0.2);
        }
        let mut bad = base;
        bad["board"][0]["atomic"] = json!(false);
        assert!(variants(bad).is_err());
    }
    #[test]
    fn failed_nets_get_first_access_without_changing_width() {
        let plan = json!({"board":[{"route":["A","B","C"],"width":0.3,"atomic":true}]});
        let x = json!({"routing":{"failures":[{"net":"B"}]}});
        let retry = retry_blocked(&plan, &x).unwrap();
        assert_eq!(retry["board"][0]["route"], json!(["B", "A", "C"]));
        assert_eq!(retry["board"][0]["width"], 0.3);
        assert!(retry_blocked(&retry, &x).is_none());
        assert!(retry_blocked(&json!({"optimizeLocal":{}}), &x).is_none());
    }
    #[test]
    fn clean_check_required_for_scoring() {
        let mut x = json!({"status":"preview","changed":["board"],"pcb":{"lengthMm":{"F.Cu":4,"B.Cu":1},"arcs":0,"vias":2,"total":0},"drc":{"total":0,"schematic_parity_checked":true,"skippedLibraries":0},"erc":{"total":0,"skippedLibraries":0}});
        assert_eq!(score(&x, 2.), None);
        for k in ["netlist", "bom"] {
            x[k] = json!({"added":{"count":0},"removed":{"count":0}});
        }
        assert_eq!(score(&x, 2.), Some(9.));
        for (k, field) in [
            ("drc", "total"),
            ("erc", "skippedLibraries"),
            ("pcb", "total"),
            ("pcb", "arcs"),
        ] {
            let mut bad = x.clone();
            bad[k][field] = json!(1);
            assert!(score(&bad, 2.).is_none())
        }
    }
}
