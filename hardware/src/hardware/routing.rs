use super::*;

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
