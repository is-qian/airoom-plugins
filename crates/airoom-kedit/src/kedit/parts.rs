

use super::{pad_rows, text2, text3, xy, Call, C, FIND_CHARS, ROWS};
use serde_json::{json, Value};

fn kind(board: bool) -> &'static str {
    if board {
        "LT_FOOTPRINT"
    } else {
        "LT_SYMBOL"
    }
}

fn name(s: &str) -> bool {
    !s.trim().is_empty()
        && !matches!(s, "." | "..")
        && !s.contains([':', '/', '\\'])
        && !s.chars().any(char::is_control)
}

fn split_id<'a>(arg: &'a Value, field: &str) -> Result<(&'a str, &'a str), String> {
    arg[field]
        .as_str()
        .and_then(|s| s.split_once(':'))
        .filter(|(nick, entry)| name(nick) && name(entry))
        .ok_or_else(|| {
            format!("{field} must be Library:Name (registered nickname and entry, no file paths)")
        })
}

pub(super) fn validate(v: &str, arg: &Value, _board: bool) -> Result<(), String> {
    let keys: &[&str] = match v {
        "lib_items" => &["library", "query", "limit", "offset"],
        "lib_item" => &["id", "limit", "offset"],
        _ => return Err(format!("unknown library op {v}")),
    };
    let fields = keys.join(", ");
    let obj = arg
        .as_object()
        .ok_or_else(|| format!("{v} takes an object with keys {fields}"))?;
    for key in obj.keys() {
        if !keys.contains(&key.as_str()) {
            return Err(format!("{v}.{key} is unknown. Valid keys are {fields}"));
        }
    }
    if obj
        .get("limit")
        .is_some_and(|n| !matches!(n.as_u64(), Some(1..=200)))
    {
        return Err(format!("{v}.limit must be an integer from 1 to 200"));
    }
    if obj
        .get("offset")
        .is_some_and(|n| n.as_u64().and_then(|i| usize::try_from(i).ok()).is_none())
    {
        return Err(format!("{v}.offset must be a non-negative integer"));
    }
    if v == "lib_items" {
        if !arg["library"].as_str().is_some_and(name)
            || obj.get("query").is_some_and(|q| !q.is_string())
        {
            return Err(
                "lib_items requires a library nickname and accepts an optional query substring"
                    .into(),
            );
        }
        return Ok(());
    }
    split_id(arg, "id")?;
    Ok(())
}

fn page(mut out: Value, arg: &Value, key: &str, rows: Vec<Value>) -> Value {
    let offset = arg["offset"].as_u64().unwrap_or(0) as usize;
    let limit = arg["limit"].as_u64().unwrap_or(ROWS as u64) as usize;
    let total = rows.len();
    let mut budget = FIND_CHARS;
    let page: Vec<Value> = rows
        .into_iter()
        .skip(offset)
        .take(limit)
        .take_while(|row| {
            let bytes = row.to_string().len();
            if budget != FIND_CHARS && bytes > budget {
                return false;
            }
            budget = budget.saturating_sub(bytes + 1);
            true
        })
        .collect();
    out["total"] = json!(total);
    out["offset"] = json!(offset);
    if offset + page.len() < total {
        out["next_offset"] = json!(offset + page.len());
    }
    out[key] = Value::Array(page);
    out
}

fn inspect(arg: &Value, board: bool, def: Value) -> Value {
    let items = || def["items"].as_array().into_iter().flatten();
    if board {
        let models: Vec<_> = items().filter_map(|it| it["filename"].as_str()).collect();
        let out = json!({"id":arg["id"],"kind":"footprint","units":"mm","models":models,
                         "description":text3(&def["description_field"])});
        let mut fp = json!({});
        fp["definition"] = def;
        let mut pads = pad_rows(&fp);
        for row in &mut pads {
            if let Some(fields) = row.as_object_mut() {
                for k in ["ref", "net", "pin", "id"] {
                    fields.remove(k);
                }
            }
        }
        page(out, arg, "pads", pads)
    } else {
        let pins =
            items()
                .filter_map(|child| {
                    let pin = &child["item"];
                    pin["@type"].as_str()?.ends_with(".SchematicPin").then(|| json!({
                "number":pin["number"],"name":pin["name"],"at":xy(&pin["position"]),
                "orientation":pin["orientation"],"electrical_type":pin["electrical_type"],
                "unit":child["unit"]["unit"].as_u64().unwrap_or(0),
                "body_style":child["body_style"]["style"].as_u64().unwrap_or(0)
            }))
                })
                .collect();
        page(
            json!({"id":arg["id"],"kind":"symbol","units":"mm",
             "unit_count":def["unit_count"],"footprint":text2(&def["footprint_field"]),
             "description":text2(&def["description_field"]),"filters":def["footprint_filters"]}),
            arg,
            "pins",
            pins,
        )
    }
}

async fn rpc(c: &dyn Call, command: &str, msg: Value) -> Result<Value, String> {
    c.call(command,msg).await.map_err(|e| {
        if ["unknown command", "no API schema", "AS_UNHANDLED", "AS_UNIMPLEMENTED"].iter().any(|s| e.contains(s)) {
            format!("{command} unavailable in this KiCad runtime. Check kicad_ipc describe or update the runtime. Native libraries also support offline lib_search/lib_inspect. {e}")
        } else { format!("{command}: {e}") }
    })
}

async fn get(
    c: &dyn Call,
    doc: &Value,
    board: bool,
    (nick, entry): (&str, &str),
) -> Result<Value, String> {
    let mut r = rpc(c,&format!("{C}GetItemsFromLibrary"),json!({
        "document":doc,"type":kind(board),"item_ids":[{"library_nickname":nick,"entry_name":entry}]
    })).await.map_err(|e| format!("{nick}:{entry}: {e}. Check lib_items for the exact entry name and reload_library if recently added."))?;
    let ty = if board {
        ".Footprint"
    } else {
        ".SchematicSymbol"
    };
    if !r["items"][0]["@type"]
        .as_str()
        .is_some_and(|s| s.ends_with(ty))
    {
        return Err(format!(
            "Expected {ty} for {nick}:{entry}. Check library type and load status."
        ));
    }
    Ok(r["items"][0].take())
}

pub(super) async fn run(
    c: &dyn Call,
    doc: &Value,
    board: bool,
    v: &str,
    arg: &Value,
) -> Result<Value, String> {
    validate(v, arg, board)?;
    match v {
        "lib_items" => {
            let nick = &arg["library"];
            let r = rpc(
                c,
                &format!("{C}GetLibraryItems"),
                json!({"type":kind(board),"nickname":[nick]}),
            )
            .await?;
            let query = arg["query"].as_str().unwrap_or("").to_lowercase();
            let mut names: Vec<_> = r["items"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|it| it["library_nickname"] == *nick)
                .filter_map(|it| it["entry_name"].as_str())
                .filter(|name| name.to_lowercase().contains(&query))
                .collect();
            names.sort_unstable();
            let ids = names
                .into_iter()
                .map(|s| json!(format!("{}:{s}", nick.as_str().unwrap())))
                .collect();
            let mut out = page(json!({"library":nick}), arg, "ids", ids);
            if out["total"] == 0 && r["items"].as_array().is_none_or(Vec::is_empty) {
                out["hint"] = json!("No loaded entries. Check lib_table nickname, plugin type and URI, then reload_library.");
            }
            Ok(out)
        }
        "lib_item" => Ok(inspect(
            arg,
            board,
            get(c, doc, board, split_id(arg, "id")?).await?,
        )),
        _ => Err("Library writes disabled".into()),
    }
}
