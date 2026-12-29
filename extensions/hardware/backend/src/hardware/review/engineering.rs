use super::*;

pub(super) async fn verify(
    review: &mut Review,
    root: &Path,
    path: &str,
    design: &Design,
    plan: &Value,
) {
    for (key, name) in [("assembly", "Assembly"), ("simulation", "Simulation")] {
        let Some(input) = plan.get(key) else { continue };
        review.metadata.insert(
            format!("{key}Revision"),
            json!(format!("{:x}", Sha256::digest(input.to_string()))),
        );
        let result = if key == "assembly" {
            assembly(root, path, design, input).await
        } else {
            simulation(design, input).await
        };
        match result {
            Err(e) => review.unavailable(name, "failed", &e.to_string()),
            Ok((data, rows)) => {
                let status = if rows.iter().any(|r| r[0] == "unverified") {
                    "incomplete"
                } else if rows.is_empty() {
                    "screened"
                } else {
                    "findings"
                };
                review.check(name, status, rows, &Value::Null);
                review.metadata.insert(key.into(), data);
            }
        }
    }
}

async fn assembly(
    root: &Path,
    path: &str,
    d: &Design,
    input: &Value,
) -> Result<(Value, Vec<Value>)> {
    let request = serde_json::from_value(
        json!({"action":"solid","path":path,"revision":d.revision,"plan":input}),
    )?;
    let result = enclosure::solid::run(root.to_owned(), None, request, true).await?;
    if result["revision"] != d.revision {
        return Err(invalid("Missing linked assembly revision"));
    }
    let mut rows: Vec<Value> = result["issues"]
        .as_array()
        .ok_or_else(|| invalid("Missing assembly checks"))?
        .iter()
        .map(|v| json!(["error", "assembly", v]))
        .collect();
    let coverage = &result["coverage"];
    if !coverage["missing"].as_array().is_some_and(Vec::is_empty)
        || coverage["included"] != coverage["total"]
    {
        rows.push(json!(["unverified", "missing STEP", coverage["missing"]]));
    }
    if result["motion"].is_object() && !result["motion"]["sweep"].is_object() {
        rows.push(json!(["unverified", "sampled motion only"]));
    }
    if result["motion"]["sweep"]["status"] == "unresolved"
        || result["removal"]["skipped"].as_u64().is_some_and(|n| n > 0)
    {
        rows.push(json!(["unverified", "motion or removal coverage"]));
    }
    Ok((result, rows))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DcCheck {
    plan: Value,
    net: String,
    min_v: f64,
    max_v: f64,
}

async fn simulation(d: &Design, input: &Value) -> Result<(Value, Vec<Value>)> {
    let DcCheck {
        mut plan,
        net,
        min_v,
        max_v,
    } = serde_json::from_value(input.clone())?;
    if net.trim().is_empty()
        || min_v > max_v
        || !plan["models"].is_object()
        || ["parts", "tran", "target", "probe"]
            .iter()
            .any(|key| plan.get(key).is_some())
    {
        return Err(invalid(
            "DC check needs schematic models, one net and an ordered voltage range",
        ));
    }
    plan["probe"] = json!([net]);
    let req = serde_json::from_value(json!({"action":"simulate","plan":plan}))?;
    let data = ipc::execute(d, &req, true).await?;
    let values = data["dc"]
        .as_array()
        .ok_or_else(|| invalid("No DC samples"))?;
    if values.is_empty() || values.len() != plan["sweep"].as_array().map_or(1, Vec::len) {
        return Err(invalid("Missing DC sweep samples"));
    }
    let mut rows = Vec::new();
    for (i, value) in values.iter().enumerate() {
        let volts = value
            .as_f64()
            .ok_or_else(|| invalid("Invalid DC voltage"))?;
        if !(min_v..=max_v).contains(&volts) {
            rows.push(json!([
                "error",
                "dc range",
                net,
                i + 1,
                volts,
                min_v,
                max_v
            ]));
        }
    }
    Ok((
        json!({"net":net,"minV":min_v,"maxV":max_v,"result":data}),
        rows,
    ))
}
