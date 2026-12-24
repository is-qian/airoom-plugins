

use super::super::kroute as kr;
use super::*;

#[derive(Default)]
pub(super) struct Ripup {
    pub ids: Vec<Value>,
    counts: std::collections::HashMap<String, usize>,
}

impl Run<'_> {

    pub(super) async fn routing_footprints<'a>(
        &self,
        fps: &'a [Value],
    ) -> Result<Vec<(&'a Value, kr::P)>, String> {
        let mut placed: Vec<_> = fps.iter().map(|fp| (fp, kr::P(1., 1.))).collect();
        let mut wanted = std::collections::HashMap::new();
        for (index, fp) in fps.iter().enumerate() {
            if !fp["definition"]["items"]
                .as_array()
                .into_iter()
                .flatten()
                .any(|z| {
                    z["@type"].as_str().is_some_and(|t| t.ends_with(".Zone"))
                        && (z["rule_area_settings"]["keepout_tracks"] == true
                            || z["rule_area_settings"]["keepout_vias"] == true)
                        && z["layers"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .any(|l| l.as_str().is_some_and(|l| layer_name(l).ends_with(".Cu")))
                })
            {
                continue;
            }
            let id = fp["id"]["value"]
                .as_str()
                .filter(|id| !id.is_empty())
                .ok_or("footprint keepout has no instance UUID")?;
            if wanted.insert(id, index).is_some() {
                return Err(format!("duplicate footprint keepout UUID {id}"));
            }
        }
        if wanted.is_empty() {
            return Ok(placed);
        }
        let snapshot = self
            .c
            .call(
                &format!("{C}SaveDocumentToString"),
                json!({"document":self.doc}),
            )
            .await
            .map_err(|e| {
                format!(
                    "could not read live footprint keepout scales via SaveDocumentToString: {e}"
                )
            })?;
        let text = snapshot["contents"]
            .as_str()
            .ok_or("missing live board text for footprint keepout scales")?;
        let forms = super::super::sexpr::forms(text.as_bytes())
            .ok_or("incomplete live board text for footprint keepout scales")?;
        for raw in forms.into_iter().filter(|f| f.starts_with(b"(footprint")) {
            let fp = super::super::sexpr::parse(raw);
            let id = fp.attr("uuid");
            let Some(index) = wanted.remove(id) else {
                continue;
            };
            let transform = fp.get("transform");
            if transform.name().is_empty() && fp.get("at").name() == "at" {

                continue;
            }
            let scale = transform.get("scale");
            let axis = |i| {
                scale
                    .arg(i)
                    .parse::<f64>()
                    .ok()
                    .filter(|n| n.is_finite() && *n > 0.)
                    .ok_or_else(|| format!("invalid live footprint keepout scale for {id}"))
            };
            placed[index].1 = kr::P(axis(0)?, axis(1)?);
        }
        if let Some(id) = wanted.keys().next() {
            return Err(format!(
                "cannot match footprint keepout {id} to its live transform"
            ));
        }
        Ok(placed)
    }

    pub(super) async fn stage_ripup(
        &mut self,
        b: &mut kr::Board,
        nets: &[String],
    ) -> Result<Ripup, String> {
        let mut plan = Ripup::default();
        if !nets.is_empty() {
            for kind in ["track", "arc", "via"] {
                for (raw, _) in self.items(kind).await? {
                    if let Some(net) = raw["net"]["name"]
                        .as_str()
                        .filter(|n| nets.iter().any(|x| x == n))
                    {
                        *plan.counts.entry(net.into()).or_default() += 1;
                        plan.ids.push(raw["id"].clone());
                    }
                }
            }
            b.stage_ripup(
                &plan
                    .ids
                    .iter()
                    .filter_map(|v| v["value"].as_str())
                    .collect(),
            );
        }
        Ok(plan)
    }

    pub(super) async fn route_delete(&mut self, ids: &[Value]) -> Result<(), String> {
        if ids.is_empty() {
            return Ok(());
        }
        self.begin().await?;
        self.staged_refill.all = true;
        let response = self
            .c
            .call(
                &format!("{C}DeleteItems"),
                json!({"header":self.header(&Value::Null),"item_ids":ids}),
            )
            .await?;
        let deleted = response["deleted_items"]
            .as_array()
            .ok_or("missing route deletion results")?;
        if deleted.len() != ids.len() {
            return Err(format!(
                "KiCad returned {} deletion results for {} route items",
                deleted.len(),
                ids.len()
            ));
        }
        for d in deleted {
            match d["status"].as_str().unwrap_or("missing delete status") {
                "IDS_OK" => (),
                "IDS_DEFERRED" => self.deferred += 1,
                status => return Err(format!("route delete: {status} {}", d["id"]["value"])),
            }
        }
        Ok(())
    }
}

pub(super) fn check_items(response: &Value, key: &str, count: usize) -> Result<(), String> {
    if let Some(status) = response["status"].as_str().filter(|s| *s != "IRS_OK") {
        return Err(format!("route {key}: {status}"));
    }
    if let Some(bad) = status_bad(response, key) {
        return Err(bad);
    }
    let n = response[key].as_array().map_or(0, Vec::len);
    if n != count {
        return Err(format!(
            "route {key}: expected {count} results, received {n}"
        ));
    }
    Ok(())
}

impl Ripup {
    pub(super) fn skipped(
        &self,
        routed: &[Value],
        failed: &[Value],
        unrouted: &[String],
        crossing: &[String],
        budgeted: bool,
    ) -> Value {
        let mut changes = vec![];
        for (rows, status) in [(routed, "routed"), (failed, "failed")] {
            for row in rows {
                changes.push(json!({"net":row["net"],"status":status,"tracks":row["tracks"],"vias":row["vias"],"length":row["length"]}));
            }
        }
        for n in unrouted {
            changes.push(json!({"net":n,"status":"unrouted","tracks":0,"vias":0,"length":0}));
        }
        for change in &mut changes {
            let net = change["net"].as_str().unwrap_or("");
            let count = self.counts.get(net).copied().unwrap_or(0);
            let auto = crossing.iter().any(|x| x == net);
            change["ripup"] = json!(count);
            change["crossing"] = json!(auto);
        }
        json!({"atomic":true,"applied":false,"routed":[],"ripped_up":0,"failed":failed,"unrouted":unrouted,
            "budgeted":budgeted,"would_change":changes,"note":"Atomic route skipped. No copper changed."})
    }
}

pub(super) fn partial_ids(failed: &mut [Value], items: &[Value], response: &Value) {
    for (item, created) in items
        .iter()
        .zip(response["created_items"].as_array().into_iter().flatten())
    {
        let Some(row) = failed.iter_mut().find(|r| r["net"] == item["net"]["name"]) else {
            continue;
        };
        let Some(id) = created["item"]["id"]["value"].as_str() else {
            continue;
        };
        let length = if item["start"].is_object() {
            let dx = mm(&item["end"]["x_nm"]) - mm(&item["start"]["x_nm"]);
            let dy = mm(&item["end"]["y_nm"]) - mm(&item["start"]["y_nm"]);
            dx.hypot(dy)
        } else {
            0.
        };
        if row["partial"].is_null() {
            row["partial"] = json!([])
        }
        row["partial"].as_array_mut().unwrap().push(json!({"id":id,"length_mm":length,"kind":if item["start"].is_object(){"track"}else{"via"}}));
    }
}
