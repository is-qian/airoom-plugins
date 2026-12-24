use super::*;
use rusqlite::{params, Connection, TransactionBehavior};
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Edit {
    Create {
        text: String,
        severity: String,
        anchor: Value,
    },
    Update {
        id: String,
        version: u32,
        resolved: bool,
    },
    Delete {
        id: String,
        version: u32,
    },
}

fn valid_anchor(anchor: &Value) -> bool {
    let Some(fields) = anchor.as_object() else {
        return false;
    };
    if fields.len() == 1 {
        return anchor["ref"]
            .as_str()
            .is_some_and(|r| !r.trim().is_empty() && r.len() <= 128 && !r.contains('?'));
    }
    let Ok([x, y, w, h]) = serde_json::from_value::<[f64; 4]>(anchor["box"].clone()) else {
        return false;
    };
    fields.len() == 5
        && matches!(
            anchor["view"].as_str(),
            Some("schematic" | "front" | "back")
        )
        && anchor["index"]
            .as_u64()
            .is_some_and(|i| i < 128 && (i == 0 || anchor["view"] == "schematic"))
        && anchor["page"].as_str().is_some_and(|s| s.len() <= 1024)
        && anchor["drawing"]
            .as_str()
            .is_some_and(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        && x >= 0.
        && y >= 0.
        && w > 0.
        && h > 0.
        && x + w <= 100.000001
        && y + h <= 100.000001
}

pub(super) fn run(root: &Path, room: Option<&str>, req: Request) -> Result<Value> {
    let revision = req
        .revision
        .ok_or_else(|| invalid("Refresh before reviewing"))?;
    let scope = format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(root, room, req.path))?)
    );
    let dir = dirs::data_local_dir()
        .ok_or_else(|| invalid("Missing local data directory"))?
        .join("dev.airoom.desktop")
        .join("hardware");
    let file = dir.join("reviews.sqlite");
    if req.plan.is_none() && !file.try_exists()? {
        return Ok(json!({"items":[]}));
    }
    std::fs::create_dir_all(&dir)?;
    let mut db = Connection::open(file).map_err(|_| invalid("Cannot open local reviews"))?;
    store(&mut db, &scope, &revision, req.plan)
}

fn store(db: &mut Connection, scope: &str, revision: &str, plan: Option<Value>) -> Result<Value> {
    let failed = |_: rusqlite::Error| invalid("Cannot access local reviews");
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS issues (
        scope TEXT NOT NULL, id TEXT NOT NULL, revision TEXT NOT NULL,
        text TEXT NOT NULL, severity TEXT NOT NULL, anchor TEXT NOT NULL,
        resolved INTEGER NOT NULL DEFAULT 0, version INTEGER NOT NULL DEFAULT 1,
        updated TEXT NOT NULL, PRIMARY KEY(scope,id))",
    )
    .map_err(failed)?;
    let tx = db
        .transaction_with_behavior(if plan.is_some() {
            TransactionBehavior::Immediate
        } else {
            TransactionBehavior::Deferred
        })
        .map_err(failed)?;
    let now = chrono::Utc::now().to_rfc3339();
    if let Some(value) = plan {
        let changed = match serde_json::from_value::<Edit>(value)? {
            Edit::Create {
                text,
                severity,
                anchor,
            } => {
                let text = text.trim();
                if text.is_empty()
                    || text.chars().count() > 1000
                    || !matches!(severity.as_str(), "high" | "normal" | "low")
                    || !valid_anchor(&anchor)
                {
                    return Err(invalid("Invalid issue text, severity or location"));
                }
                let count: u32 = tx
                    .query_row("SELECT COUNT(*) FROM issues WHERE scope=?", [scope], |r| {
                        r.get(0)
                    })
                    .map_err(failed)?;
                if count >= 300 {
                    return Err(invalid(
                        "Review limit reached (300). Remove obsolete items first",
                    ));
                }
                tx.execute(
                    "INSERT INTO issues (scope,id,revision,text,severity,anchor,updated)
                     VALUES (?,?,?,?,?,?,?)",
                    params![
                        scope,
                        uuid::Uuid::new_v4().to_string(),
                        revision,
                        text,
                        severity,
                        anchor.to_string(),
                        now
                    ],
                )
            }
            Edit::Update {
                id,
                version,
                resolved,
            } => tx.execute(
                "UPDATE issues SET resolved=?,version=version+1,updated=?
                 WHERE scope=? AND id=? AND version=?",
                params![resolved, now, scope, id, version],
            ),
            Edit::Delete { id, version } => tx.execute(
                "DELETE FROM issues WHERE scope=? AND id=? AND version=?",
                params![scope, id, version],
            ),
        }
        .map_err(failed)?;
        if changed != 1 {
            return Err(invalid("Issue changed or unavailable. Refresh the list"));
        }
    }
    let mut items = vec![];
    {
        let mut statement = tx
            .prepare(
                "SELECT id,revision,text,severity,anchor,resolved,version,updated
             FROM issues WHERE scope=? ORDER BY resolved, updated DESC",
            )
            .map_err(failed)?;
        let mut rows = statement.query([scope]).map_err(failed)?;
        while let Some(row) = rows.next().map_err(failed)? {
            let string = |i: usize| row.get::<_, String>(i).map_err(failed);
            let anchor = serde_json::from_str::<Value>(&string(4)?)?;
            if !valid_anchor(&anchor) {
                return Err(invalid("Invalid stored issue location"));
            }
            items.push(json!({"id":string(0)?,"revision":string(1)?,"text":string(2)?,"severity":string(3)?,"anchor":anchor,
                "resolved":row.get::<_,bool>(5).map_err(failed)?,"version":row.get::<_,u32>(6).map_err(failed)?,"updated":string(7)?}));
        }
    }
    tx.commit().map_err(failed)?;
    Ok(json!({"items":items}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn versioned_updates_are_scoped_and_keep_original_revision() {
        let mut db = Connection::open_in_memory().unwrap();
        let mut run = |scope, revision, plan| store(&mut db, scope, revision, plan);
        let create = json!({"op":"create","severity":"high","text":"Power","anchor":{"ref":"U1"}});
        let items = run("a", "old", Some(create)).unwrap();
        let id = &items["items"][0]["id"];
        let edit = json!({"op":"update","id":id,"version":1,"resolved":true});
        assert_eq!(run("b", "old", None).unwrap()["items"], json!([]));
        assert!(run("b", "old", Some(edit.clone())).is_err());
        let next = run("a", "new", Some(edit.clone())).unwrap();
        assert_eq!(next["items"][0]["revision"], "old");
        assert_eq!(next["items"][0]["resolved"], true);
        assert!(run("a", "new", Some(edit)).is_err());
        let delete = json!({"op":"delete","id":id,"version":2});
        assert_eq!(run("a", "new", Some(delete)).unwrap()["items"], json!([]));
    }
    #[test]
    fn bounded_regions_only() {
        let mut anchor = json!({"view":"front","page":"","index":0,"drawing":"a".repeat(64),"box":[0,0,100,100]});
        assert!(valid_anchor(&anchor));
        for bad in [
            json!([-1, 0, 1, 1]),
            json!([0, 1, 1, 100]),
            json!([1, 1, 0, 1]),
            json!([1, 2, 3]),
        ] {
            anchor["box"] = bad;
            assert!(!valid_anchor(&anchor));
        }
    }
}
