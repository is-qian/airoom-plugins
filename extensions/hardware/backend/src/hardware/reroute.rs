use super::*;
use sexpr::Node;

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Change {
    uuid: String,
    width: f64,
    #[serde(default)]
    via_points: Vec<[f64; 2]>,
    #[serde(default)]
    extra: f64,
    bends: Option<u8>,
}
fn length(a: [f64; 2], b: [f64; 2]) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

pub(super) fn plan(d: &Design, change: Option<Value>) -> Result<(Value, Option<Value>)> {
    let pcb = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
    if change.is_some() && d.schematic.is_none() {
        return Err(invalid("Complete schematic required"));
    }
    patch(&d.files[pcb], change)
}

fn same_width(segment: &Node, expected: &Value) -> bool {
    segment
        .field("width")
        .parse::<f64>()
        .ok()
        .zip(expected.as_f64())
        .is_some_and(|(a, b)| (a - b).abs() < 0.000001)
}

pub(super) fn verify(d: &Design, plan: &Value) -> Result<()> {
    let key = d.board.as_ref().ok_or_else(sexpr::bad)?;
    let board = Node::parse(&d.files[key])?;
    let ops = &plan["board"];
    let matches = if let Some(tracks) = ops[1]["add"].as_array() {
        if board
            .all("segment")
            .any(|s| s.field("uuid") == ops[0]["delete"])
        {
            return Err(invalid("Original segment still present"));
        }
        tracks.iter().all(|item| {
            let t = &item["track"];
            board.all("segment").any(|s| {
                let point = |key: &str, expected: &Value| {
                    s.xy(key).is_ok_and(|p| {
                        (0..2).all(|i| {
                            expected[i]
                                .as_f64()
                                .is_some_and(|v| (p[i] - v).abs() < 0.000001)
                        })
                    })
                };
                s.field("net") == t["net"]
                    && s.field("layer") == t["layer"]
                    && same_width(s, &t["width"])
                    && ((point("start", &t["from"]) && point("end", &t["to"]))
                        || (point("start", &t["to"]) && point("end", &t["from"])))
            })
        })
    } else {
        board
            .all("segment")
            .any(|s| s.field("uuid") == ops[0]["set"]["id"] && same_width(s, &ops[0]["width"]))
    };
    if !matches {
        return Err(invalid("Saved traces do not match requested geometry"));
    }
    Ok(())
}

fn patch(text: &str, plan: Option<Value>) -> Result<(Value, Option<Value>)> {
    let pcb = Node::parse(text)?;
    let names = pcb
        .all("net")
        .map(|n| (n.val(1), n.val(2)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let change = plan.map(serde_json::from_value::<Change>).transpose()?;
    let mut rows = vec![];
    let mut replacement = None;
    for s in pcb.all("segment") {
        let id = s.field("uuid");
        if id.is_empty() || change.as_ref().is_some_and(|c| c.uuid != id) {
            continue;
        }
        let net = s.field("net");
        let layer = s.field("layer");
        let a = s.xy("start")?;
        let b = s.xy("end")?;
        let w = s.get("width").ok_or_else(sexpr::bad)?.num(1)?;
        let name = names
            .get(net)
            .copied()
            .filter(|n| !n.is_empty())
            .unwrap_or(net);
        if change.is_none() {
            if rows.len() >= 20000 {
                return Err(invalid("Too many segments"));
            }
            rows.push(json!([
                name,
                layer,
                id,
                format!("{w}"),
                format!("{a:?}"),
                format!("{b:?}"),
                format!("{:.4}", length(a, b))
            ]));
            continue;
        }
        let c = change.as_ref().unwrap();
        if replacement.is_some()
            || s.get("locked").is_some_and(|l| l.val(1) != "no")
            || s.values.contains(&"locked")
            || pcb
                .all("group")
                .any(|g| g.get("members").is_some_and(|m| m.values.contains(&id)))
            || s.children.iter().any(|n| {
                !matches!(
                    n.tag(),
                    "start" | "end" | "width" | "layer" | "net" | "uuid" | "locked"
                )
            })
            || uuid::Uuid::parse_str(id).is_err()
            || name.is_empty()
            || net == "0"
            || (net.parse::<u32>().is_ok() && !names.contains_key(net))
            || !layer.ends_with(".Cu")
            || !layer.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')
            || !(0.05..=10.).contains(&c.width)
            || c.via_points.len() > 32
            || c.via_points.iter().flatten().any(|v| v.abs() > 10000.)
        {
            return Err(invalid(
                "Expected one unlocked, ungrouped KiCad trace, valid width and up to 32 waypoints",
            ));
        }
        let mut points = vec![a];
        if c.extra != 0. {
            let count = c.bends.unwrap_or(1);
            if !(1..=8).contains(&count)
                || !c.via_points.is_empty()
                || (a[0] != b[0] && a[1] != b[1])
            {
                return Err(invalid(
                    "Choose 1–8 bends on a horizontal or vertical trace without waypoints",
                ));
            }
            let span = length(a, b);
            let pitch = span / f64::from(count);
            // Each 45-degree ramp replaces its horizontal projection with a diagonal.
            let h = c.extra.abs() / (2. * f64::from(count) * (2f64.sqrt() - 1.));
            if h < 0.001 || pitch - 2. * h < 0.001 {
                return Err(invalid(
                    "Not enough room for this detour. Reduce the length change or bend count",
                ));
            }
            let u = (b[0] - a[0]) / span;
            let v = (b[1] - a[1]) / span;
            for i in 0..count {
                let offset = h * c.extra.signum() * if i % 2 == 0 { 1. } else { -1. };
                for x in [f64::from(i) * pitch + h, f64::from(i + 1) * pitch - h] {
                    points.push([a[0] + x * u - offset * v, a[1] + x * v + offset * u]);
                }
            }
        } else {
            if c.bends.is_some_and(|b| b != 1) {
                return Err(invalid("Bends require a signed length change"));
            }
            points.extend_from_slice(&c.via_points)
        }
        points.push(b);
        if c.width == w && points.len() == 2 {
            return Err(invalid("No route change"));
        }
        if pcb.all("zone").any(|z| {
            z.get("keepout").is_none() && (z.get("layers").is_some() || z.field("layer") == layer)
        }) {
            return Err(invalid(
                "Copper pour on trace layer. Use native editing and refill",
            ));
        }
        let mut tracks = vec![];
        let mut total = 0.;
        for p in points.windows(2) {
            let [x, y] = p[0];
            let [u, v] = p[1];
            let dist = length(p[0], p[1]);
            if dist < 0.001 {
                return Err(invalid("Duplicate or too close route points"));
            }
            total += dist;
            tracks.push(
                json!({"track":{"from":[x,y],"to":[u,v],"net":name,"width":c.width,"layer":layer}}),
            );
        }
        rows.push(json!([
            name,
            layer,
            id,
            format!("{w} → {} mm", c.width),
            format!("{:.4} → {total:.4} mm", length(a, b)),
            format!("{points:?}")
        ]));
        let ops = if tracks.len() == 1 {
            json!([{"set":{"kind":"track","id":id},"width":c.width}])
        } else {
            json!([{"delete":id},{"add":tracks}])
        };
        replacement = Some(json!({"board":ops}));
    }
    if change.is_some() && replacement.is_none() {
        return Err(invalid("Trace not found. Refresh first"));
    }
    Ok((json!({"rows":rows}), replacement))
}

#[test]
fn tuned_length_and_lock() {
    let id = "2d4647c9-7511-4703-b38f-d1d40ddd7c6b";
    let text = format!(
        r#"(kicad_pcb(net 1 SIG)(segment(start 1 1)(end 21 1)(net 1)(width 0.2)(layer "F.Cu")(uuid "{id}")))"#
    );
    let plan = Some(json!({"uuid":id,"width":0.2,"extra":2}));
    let (r, next) = patch(&text, plan.clone()).unwrap();
    assert!(r["rows"][0][4].as_str().unwrap().contains("22.0000"));
    assert_eq!(
        next.unwrap()["board"][1]["add"].as_array().unwrap().len(),
        3
    );
    for n in [2, 3, 8] {
        let (r, next) = patch(
            &text,
            Some(json!({"uuid":id,"width":0.2,"extra":-2,"bends":n})),
        )
        .unwrap();
        assert!(r["rows"][0][4].as_str().unwrap().contains("22.0000"));
        let ops = next.unwrap();
        let segments = ops["board"][1]["add"].as_array().unwrap();
        assert_eq!(segments.len(), n * 2 + 1);
        assert!(segments[0]["track"]["to"][1].as_f64().unwrap() < 1.);
        assert!(segments[2]["track"]["to"][1].as_f64().unwrap() > 1.);
    }
    for n in [0, 9] {
        assert!(patch(
            &text,
            Some(json!({"uuid":id,"width":0.2,"extra":1,"bends":n}))
        )
        .is_err())
    }
    assert!(patch(&text.replace("(segment", "(segment(locked yes)"), plan).is_err());
}
