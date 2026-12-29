use super::*;
use std::{collections::BTreeSet, fs, process::Stdio, time::Duration};

pub(super) fn example(index: usize) -> Result<Value> {
    let mut plan: Value = serde_json::from_str(match index {
        0 | 2 => include_str!("native-example.json"),
        1 => include_str!("native-planning.json"),
        3 | 4 | 6..=8 => include_str!("native-pair.json"),
        5 => return routing::Escape::example(),
        _ => return Err(invalid("Unknown native example")),
    })?;
    if index == 7 {
        plan["create"]["name"] = json!("LocalCoupon");
        plan.as_object_mut().unwrap().remove("routePair");
        plan.as_object_mut().unwrap().remove("constraints");
        plan["plan_apply"]["title"] = json!("Independent routing coupon");
        plan["board"].as_array_mut().unwrap().push(json!({"route":["/DATA1","/DATA2"],"atomic":true,"layers":["F.Cu"],"width":0.2,"vias":false}));
        for block in plan["plan_apply"]["blocks"].as_array_mut().unwrap() {
            for (i, label) in block["labels"]
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .enumerate()
            {
                label["net"] = json!(format!("DATA{}", i + 1));
            }
        }
        plan["expect"] = json!({"DATA1":["R1.1","R2.1"],"DATA2":["R1.2","R2.2"]});
    }
    if index == 8 {
        plan["create"]["name"] = json!("LayerCoupon");
        for (reference, y) in [("TP1", 115), ("TP2", 122)] {
            plan["plan_apply"]["blocks"].as_array_mut().unwrap().push(json!({
                "title":reference,
                "parts":[{"at":[0,0],"fp":"TestPoint:TestPoint_Pad_D3.0mm","lib":"Connector:TestPoint",
                    "ref":reference,"value":"TestPoint","mpn":"DEMO-TP"}],
                "labels":[{"net":"TEST","pin":format!("{reference}.1"),"stub":4}]
            }));
            plan["board"]
                .as_array_mut()
                .unwrap()
                .push(json!({"move":reference,"to":[122,y]}));
        }
        plan["board"].as_array_mut().unwrap().push(
            json!({"route":["/TEST"],"layers":["F.Cu"],"width":0.2,"vias":false,"atomic":true}),
        );
        plan["expect"]["TEST"] = json!(["TP1.1", "TP2.1"]);
        plan["constraints"]["matchGroups"][0]["timing"] =
            json!({"psPerMm":{"F.Cu":6,"In1.Cu":7},"viaPs":5,"maxSkewPs":1});
        plan["routePair"]["detour"] = json!({"step":0.5,"maxOffset":1,"clearance":0.3,"via":{"to":"In1.Cu","size":0.6,"drill":0.3}});
    }
    if index == 6 {
        plan["create"]["name"] = json!("ObstacleCoupon");
        plan["board"].as_array_mut().unwrap().extend([
            json!({"place_footprint":{"lib":"MountingHole:MountingHole_3.2mm_M3","ref":"H1","at":[122,115]}}),
            json!({"set":"H1","board_only":true,"in_bom":false,"in_pos":false})
        ]);
        plan["routePair"]["detour"] = json!({"step":0.5,"maxOffset":4,"clearance":0.3});
    }
    if index == 4 {
        plan["create"]["name"] = json!("PairViaCoupon");
        plan["board"][2]["to"] = json!([137, 120]);
        plan["routePair"]["guide"] = json!([
            {"at":[113,115],"via":{"to":"In1.Cu","size":0.6,"drill":0.3}},
            {"at":[119,115]}, {"at":[124,120]},
            {"at":[132,120],"via":{"to":"F.Cu","size":0.6,"drill":0.3}}
        ]);
        plan["routePair"]["tune"] = json!({"extra":1.2,"bends":2});
        plan["constraints"]["matchGroups"][0]["timing"] =
            json!({"psPerMm":{"F.Cu":6,"In1.Cu":7},"viaPs":5,"maxSkewPs":1});
    }
    if index == 2 {
        plan["create"]["name"] = json!("AssemblyDemo");
        plan["schematic"]
            .as_array_mut()
            .ok_or_else(sexpr::bad)?
            .push(json!({"sheet":"Power","set":"R1","dnp":true}));
        let board = plan["board"].as_array_mut().ok_or_else(sexpr::bad)?;
        for (reference, at) in [
            ("H1", [107, 108]),
            ("H2", [138, 108]),
            ("H3", [107, 122]),
            ("H4", [138, 122]),
        ] {
            board.push(json!({"place_footprint":{"lib":"MountingHole:MountingHole_3.2mm_M3","ref":reference,"at":at}}));
        }
        board.push(
            json!({"set":["H1","H2","H3","H4"],"board_only":true,"in_bom":false,"in_pos":false}),
        );
        board.push(json!({"set":"R1","dnp":true}));
    }
    Ok(plan)
}

pub(super) fn available() -> bool {
    cfg!(unix)
        && fabrication::sibling("airoom-kedit").is_some()
        && cli::runtime("bp-17.3/bin/kicad-cli").is_some()
}

async fn execute(dir: &Path, path: &str, plan: &Value) -> Result<Value> {
    let exe = fabrication::sibling("airoom-kedit")
        .ok_or_else(|| invalid("Reinstall the hardware extension to restore airoom-kedit"))?;
    let bp = cli::runtime("bp-17.3").ok_or_else(|| invalid("Backplane KiCad unavailable"))?;
    fs::write(
        dir.join("request.json"),
        serde_json::to_vec(&json!({"file":path,"plan":plan}))?,
    )?;
    let mut cmd = tokio::process::Command::new(exe);
    cmd.current_dir(dir)
        .env("MALLOC_ARENA_MAX", "2")
        .env("KICAD_CONFIG_HOME", dir.join("config"))
        .arg(bp)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    unsafe {
        cmd.pre_exec(|| {
            for (key, max) in [
                #[cfg(target_os = "linux")]
                (libc::RLIMIT_AS, 6u64 << 30),
                (libc::RLIMIT_FSIZE, 64 << 20),
                (libc::RLIMIT_CPU, 90),
            ] {
                let limit = libc::rlimit {
                    rlim_cur: max as _,
                    rlim_max: max as _,
                };
                if libc::setrlimit(key, &limit) != 0 {
                    return Err(std::io::Error::last_os_error());
                }
            }
            Ok(())
        });
    }
    let exit = tokio::time::timeout(Duration::from_secs(150), cmd.status())
        .await
        .map_err(|_| invalid("Native edit timed out. Copy discarded"))??;
    if !exit.success() {
        return Err(invalid("Native edit failed. Copy discarded"));
    }
    let result: Value = serde_json::from_str(&project::read(&dir.join("result.json"))?)?;
    if let Some(message) = result["failure"].as_str() {
        return Err(invalid(&format!(
            "Isolated edit discarded. Source unchanged. KiCad reported {}",
            message.chars().take(1800).collect::<String>()
        )));
    }
    for key in ["schematic", "board"] {
        if result[key]["saved"] == false || !result[key]["not_saved"].is_null() {
            return Err(invalid("KiCad did not confirm save. Copy discarded"));
        }
    }
    Ok(result)
}

fn delta(old: &Value, new: &Value) -> Value {
    fn rows(v: &Value) -> BTreeSet<String> {
        v["rows"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|row| {
                let mut r = row.clone();
                if r[0] == "net" {
                    let mut pins = r[2].as_str().unwrap_or("").split(" · ").collect::<Vec<_>>();
                    pins.sort_unstable();
                    r[2] = json!(pins.join(" · "));
                }
                r.to_string()
            })
            .collect()
    }
    let (a, b) = (rows(old), rows(new));
    let changes = |a: &BTreeSet<String>, b: &BTreeSet<String>| {
        let list = a.difference(b).collect::<Vec<_>>();
        json!({"count":list.len(),"rows":list.iter().take(100).filter_map(|row|serde_json::from_str::<Value>(row).ok()).collect::<Vec<_>>()})
    };
    json!({"removed":changes(&a,&b),"added":changes(&b,&a)})
}

async fn report(d: &Design, action: Action) -> Result<Value> {
    let mut v = cli::run(d, action, 0).await?;
    if let Some(rows) = v["rows"].as_array_mut() {
        let n = rows.len();
        rows.truncate(50);
        v["total"] = json!(n);
    }
    Ok(v)
}

mod search;
pub(super) async fn run(
    root: PathBuf,
    room: Option<&str>,
    req: Request,
    agent: bool,
) -> Result<Value> {
    if matches!(req.action, Action::Native)
        && req.plan.as_ref().is_some_and(|p| p.get("search").is_some())
    {
        return search::run(root, room, req, agent).await;
    }
    one(root, room, req, agent, None).await
}

async fn one(
    root: PathBuf,
    room: Option<&str>,
    mut req: Request,
    agent: bool,
    search: Option<Value>,
) -> Result<Value> {
    let mut route = None;
    let mut edits = vec![];
    let note = revision::note(req.note.take())?;
    let mut batch = None;
    let prepared = if matches!(req.action, Action::Revise | Action::Route | Action::BomEdit) {
        let d = snapshot(root.clone(), req.path.clone()).await?;
        if req.revision.as_ref() != Some(&d.revision) || !d.issues.is_empty() {
            return Err(invalid("Refresh the complete design first"));
        }
        if matches!(req.action, Action::BomEdit) {
            let input = req.plan.take().ok_or_else(sexpr::bad)?;
            req.plan = Some(bom_edit::plan(&d, &input, false)?);
            batch = Some(input);
        } else if matches!(req.action, Action::Revise) {
            if req.edit.is_some() && req.edits.is_some() {
                return Err(invalid("Supply one edit or a batch"));
            }
            edits = req
                .edits
                .take()
                .unwrap_or_else(|| req.edit.take().into_iter().collect());
            req.plan = Some(revision::plan(&d, &edits, false)?);
        } else {
            let (summary, ops) = reroute::plan(&d, req.plan.take())?;
            route = Some(summary);
            req.plan = ops;
        }
        Some(d)
    } else {
        None
    };
    let plan = req
        .plan
        .as_ref()
        .ok_or_else(|| invalid("Missing native plan"))?;
    if !plan.is_object() || plan.to_string().len() > 98304 {
        return Err(invalid("Expected a plan up to 96 KiB"));
    }
    if let Some(config) = plan.get("priorityPlacement") {
        let d = snapshot(root, req.path.clone()).await?;
        if plan.as_object().unwrap().len() != 1
            || req.revision.as_ref() != Some(&d.revision)
            || !d.issues.is_empty()
        {
            return Err(invalid(
                "Use priorityPlacement alone on a complete, current design",
            ));
        }
        let mut report = routing::priority::plan(&d, config.clone())?;
        report["revision"] = json!(d.revision);
        return Ok(report);
    }
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    if plan.get("stitch").is_some()
        && plan
            .as_object()
            .unwrap()
            .keys()
            .any(|k| !matches!(k.as_str(), "stitch" | "constraints" | "expect"))
    {
        return Err(invalid(
            "Use stitch alone with optional constraints and expect",
        ));
    }
    if plan.get("optimizeLocal").is_some()
        && plan
            .as_object()
            .unwrap()
            .keys()
            .any(|k| !matches!(k.as_str(), "optimizeLocal" | "constraints" | "expect"))
    {
        return Err(invalid(
            "Use optimizeLocal alone on a saved board with optional constraints and expect",
        ));
    }
    if plan.get("tuneGroup").is_some()
        && plan
            .as_object()
            .unwrap()
            .keys()
            .any(|k| !matches!(k.as_str(), "tuneGroup" | "constraints" | "expect"))
    {
        return Err(invalid(
            "Use tuneGroup alone on a saved board, optionally with constraints and expect",
        ));
    }
    if plan.get("routePair").is_some() && plan.get("escapeBga").is_some() {
        return Err(invalid(
            "Use only one of escapeBga or routePair per preview",
        ));
    }
    if (plan.get("routePair").is_some() || plan.get("escapeBga").is_some())
        && (["describe", "audit", "pins", "plan_check"]
            .iter()
            .any(|k| plan.get(*k).is_some())
            || plan["board"].as_array().is_some_and(|ops| {
                ops.iter()
                    .any(|op| op["dry_run"] == true || op["import_netlist"]["dry_run"] == true)
            }))
    {
        return Err(invalid("Do not mix routing with read-only previews"));
    }
    if plan.get("describe").is_some() {
        if plan["describe"] == "priorityPlacement" {
            return Ok(
                json!({"priorityPlacement":{"fixed":["C1"]},"scope":"Read-only, uses saved same-net pads. Check placementGuide.links. Inspect its plan before running the dry run on an unrouted board."}),
            );
        }
        if plan["describe"] == "stitch" {
            return Ok(
                json!({"stitch":{"nets":["/SWDIO"],"reference":"GND","planes":["In1.Cu","B.Cu"],"size":0.6,"drill":0.3,"clearance":0.25,"radius":2},"scope":"Illustrative mm. Saved board with 2–8 filled reference layers. Confirm fabrication rules, return path and plane connectivity separately."}),
            );
        }
        if plan["describe"] == "search" {
            return Ok(
                json!({"search":{"viaCostMm":2},"board":[{"route":["/D1","/D2"],"atomic":true,"layers":["F.Cu"]}],"scope":"Add search to optimizeLocal, routePair.detour or one atomic route. Inspect trials and winner. Only straight board geometry, clean checks and unchanged netlist/BOM qualify."}),
            );
        }
        if plan["describe"] == "optimizeLocal" {
            return Ok(
                json!({"optimizeLocal":{"ref":"R2","nets":["/DATA1","/DATA2"],"radius":4,"step":0.5,"clearance":0.25},"scope":"One unlocked SMD part or an array of 2–16 such objects, up to 32 distinct nets total. List each part’s independent two-pad nets at one layer and width. Input order reserves moving pads. No differential pairs or tuned buses. Grid search up to 16 steps, radius ≤ 10 mm. Clearance screens moving pads. Native routing uses board rules. Each part must reduce total length. Requires clean DRC."}),
            );
        }
        if plan["describe"] == "escapeBga" {
            return Ok(
                json!({"escapeBga":example(5)?["escapeBga"],"scope":"Select 1–16 distinct circular BGA pads on a square grid. Two unrouted pads per net. Through via at a half-pitch diagonal, then route on a different copper layer to the other pad. Dimensions in mm. Review the whole board DRC."}),
            );
        }
        if plan["describe"] == "tuneGroup" {
            return Ok(
                json!({"tuneGroup":{"nets":["/D0","/D1","/D2"],"bends":2,"reverse":["/D1"]},"scope":"Saved board only. Lengthen 2–8 two-pad nets to longest or targetMm, 1–8 bends. Optional segments maps net name to segment UUID. reverse flips the first bend. No differential coupling control."}),
            );
        }
        if plan["describe"] == "routePair" {
            return Ok(
                json!({"routePair":example(4)?["routePair"],"alternative":example(6)?["routePair"],"layerSearch":example(8)?["routePair"],"scope":"Two unrouted pads per net. For aligned rows use detour instead of guide and tune. Use step >= width + gap, maxOffset 1–32 steps, clearance from fab rules. Optional detour.via allows an alternate copper layer and paired through vias. Prefer fewer transitions. Omit guide for parallel or perpendicular rows. Up to 32 guide points in board mm, turns up to 45 degrees. Paired through vias on straight runs only. Optional tune adds signed extra mm to both traces. Width and edge gap in mm. Requires clean board DRC and parity."}),
            );
        }
        let mut help = execute(dir, "", plan).await?;
        if plan["describe"] == "constraints" {
            help["constraints"]["matchGroups"] = example(3)?["constraints"]["matchGroups"].clone();
            help["constraints"]["matchGroups"][0]["coupling"] =
                json!({"gapMm":0.25,"toleranceMm":0.02,"maxUncoupledMm":3});
            help["constraints"]["returnPaths"] = json!([{"net":"/CLK","reference":"GND","planes":{"F.Cu":"In1.Cu","B.Cu":"In2.Cu"},"stitchMm":2.0,"corridorMm":0.5}]);
            help["signalScope"]=json!("Illustrative values only. Two-pad net delay totals need user psPerMm for all layers and viaPs when vias are present. Coupling measures parallel edge spacing on the same layer. Return paths use saved fill, optional full corridor width and nearby through vias. Optional anchorVia:[x,y] requires saved fill directly containing that reference through via. No field solver.");
        }
        if plan["describe"] == true {
            help["routePair"] = example(3)?["routePair"].clone();
            help["escapeBga"] = example(5)?["escapeBga"].clone()
        }
        return Ok(help);
    }
    let expected = plan.get("expect").map(intent::expected).transpose()?;
    if plan.get("pins").is_some() || plan.get("plan_check").is_some() {
        let result = execute(dir, "", plan).await?;
        return Ok(json!({"status":"inspection","operations":result}));
    }
    let input = dir.join("input");
    fs::create_dir(&input)?;
    let (file, original) = if let Some(create) = plan.get("create") {
        let name = create["name"].as_str().unwrap_or("");
        if !req.path.is_empty()
            || req.revision.is_some()
            || name.is_empty()
            || name.len() > 64
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
        {
            return Err(invalid(
                "New project needs create.name (letters, digits, _ or -) and no path or revision",
            ));
        }
        (format!("{name}.kicad_pro"), None)
    } else {
        let d = match prepared {
            Some(d) => d,
            None => snapshot(root.clone(), req.path.clone()).await?,
        };
        if req.revision.as_ref() != Some(&d.revision) || !d.issues.is_empty() {
            return Err(invalid(
                "Inspect the complete project and provide its current revision",
            ));
        }
        if cli::stage(&d, &input)? != 0 {
            return Err(invalid(
                "Unsupported external libraries. Use local KiCad library tables",
            ));
        }
        (req.path.clone(), Some(d))
    };
    let mut resolved;
    let plan = if let Some(d) = original.as_ref().filter(|_| plan["schematic"].is_array()) {
        resolved = plan.clone();
        components::project_lib::inherit(d, &mut resolved)?;
        if resolved.to_string().len() > 98304 {
            return Err(invalid("Expanded plan exceeds 96 KiB"));
        }
        &resolved
    } else {
        plan
    };
    let mut first = plan.clone();
    let stitch = if let Some(spec) = first.as_object_mut().unwrap().remove("stitch") {
        let old = original.as_ref().ok_or_else(sexpr::bad)?;
        let batch = routing::stitch::Batch::prepare(old, spec)?;
        if !batch.complete() || batch.ops.is_empty() {
            return Ok(
                json!({"status":if batch.complete(){"inspection"}else{"blocked"},"revision":old.revision,"stitch":{"rows":batch.rows,"added":0,"verified":false}}),
            );
        }
        first["board"] = json!([{"add":batch.ops}]);
        Some(batch)
    } else {
        None
    };
    let local = if let Some(spec) = first.as_object_mut().unwrap().remove("optimizeLocal") {
        let old = original.as_ref().ok_or_else(sexpr::bad)?;
        let candidate = routing::Local::prepare(old, spec)?;
        let pre = report(old, Action::Drc).await?;
        if pre["total"] != 0
            || pre["schematic_parity_checked"] != true
            || pre["skippedLibraries"] != 0
        {
            return Err(invalid(
                "Local optimization requires a clean source DRC with schematic parity",
            ));
        }
        first["board"] = candidate.operations.clone();
        Some(candidate)
    } else {
        None
    };
    let tuning = if let Some(spec) = first.as_object_mut().unwrap().remove("tuneGroup") {
        let batch = tuning::Batch::prepare(original.as_ref().ok_or_else(sexpr::bad)?, spec)?;
        first["board"] = batch.operations();
        Some(batch)
    } else {
        None
    };
    let pair = first
        .as_object_mut()
        .unwrap()
        .remove("routePair")
        .map(serde_json::from_value::<routing::Pair>)
        .transpose()?;
    let escape = first
        .as_object_mut()
        .unwrap()
        .remove("escapeBga")
        .map(serde_json::from_value::<routing::Escape>)
        .transpose()?;
    let route_key = if escape.is_some() { "escape" } else { "pair" };
    let mut engine = execute(dir, &file, &first).await?;
    let failures = routing::failures(&engine);
    let mut routed = None;
    if (pair.is_some() || escape.is_some()) && engine["blocked"] != true && failures.is_none() {
        let board = Design::open(&input, &file)?;
        let generated = match escape {
            Some(spec) => spec.plan(&board)?,
            None => pair.ok_or_else(sexpr::bad)?.plan(&board)?,
        };
        // The previous worker leaves its socket behind in this private tempdir.
        let socket = dir.join("board.sock");
        if socket.exists() {
            fs::remove_file(socket)?;
        }
        let pass = execute(dir, &file, &generated.operations()).await?;
        if !pass["board"]["saved"].is_string() {
            return Err(invalid("KiCad did not save the route"));
        }
        engine[route_key] = pass["board"].clone();
        routed = Some(generated);
    }
    let mut result = json!({"operations":engine,"status":"preview","revision":req.revision});
    if let Some(old) = &original {
        if snapshot(root.clone(), file.clone()).await?.revision != old.revision {
            return Err(invalid("Design changed during editing. Refresh first"));
        }
    }
    if let Some(reason) = failures {
        result["routing"] = reason;
        result["status"] = json!("blocked");
        if agent && result.to_string().len() > 32000 {
            result["operations"] = json!({"truncated":true})
        }
        return Ok(result);
    }
    if engine["blocked"] == true {
        result["status"] = json!("blocked");
        return Ok(result);
    }
    let inspection = original.is_some()
        && stitch.is_none()
        && routed.is_none()
        && local.is_none()
        && tuning.is_none()
        && engine["board"]["stackupEdit"]["changed"] != true
        && !["board", "schematic"].iter().any(|k| {
            engine[*k]["saved"].is_string()
                || engine[*k]["results"]
                    .as_array()
                    .is_some_and(|rows| rows.iter().any(|r| r["written"].is_string()))
        });
    if inspection
        && plan.get("audit").is_none()
        && expected.is_none()
        && plan.get("constraints").is_none()
    {
        result["status"] = json!("inspection");
        return Ok(result);
    }
    let path = Path::new(&file);
    let base = path.parent().unwrap();
    // Generated blueprints and placement exports no longer describe native edits.
    if !inspection {
        for key in [
            path.with_extension("airoom.json"),
            path.with_file_name("placement.csv"),
        ] {
            if input.join(&key).is_file() {
                fs::remove_file(input.join(key))?
            }
        }
    }
    if let Some(d) = &original {
        for table in ["sym-lib-table", "fp-lib-table"] {
            let key = base.join(table);
            if let Some(text) = d.files.get(&key) {
                fs::write(input.join(key), text)?
            }
        }
    }
    let mut d = Design::open(&input, &file)?;
    if !d.issues.is_empty() {
        return Err(invalid("Saved sheet hierarchy is incomplete"));
    }
    if req.regenerate_placement && !inspection {
        use sha2::{Digest, Sha256};
        let csv = export::placement(&d, dir).await?;
        let digest = format!("{:x}", Sha256::digest(csv.as_bytes()));
        fs::write(input.join(base).join("placement.csv"), csv)?;
        d = Design::open(&input, &file)?;
        let report = production::run(&d)?;
        if report["checks"][0][1] != "clear" || report["placementRotation"] != true {
            return Err(invalid(
                "Generated placement missing or inconsistent with edited PCB",
            ));
        }
        result["placement"] = json!({"regenerated":true,"sha256":digest});
    }
    if let Some(input) = batch {
        bom_edit::plan(&d, &input, true)?;
        result["batch"] = input;
    }
    if !edits.is_empty() {
        revision::plan(&d, &edits, true)?;
    }
    let mut changed = Vec::new();
    for (key, text) in &d.files {
        if original.as_ref().and_then(|o| o.files.get(key)) != Some(text) {
            changed.push(key)
        }
    }
    result["changed"] = json!(changed);
    result["omitted"] = json!(original
        .iter()
        .flat_map(|o| o.files.keys())
        .filter(|key| !d.files.contains_key(*key))
        .collect::<Vec<_>>());
    if expected.is_some() && d.schematic.is_none() {
        return Err(invalid("expect requires a schematic"));
    }
    if plan.get("constraints").is_some() && d.board.is_none() {
        return Err(invalid("constraints require a PCB"));
    }
    if d.schematic.is_some() {
        let (nets, bom, erc) = tokio::try_join!(
            cli::run(&d, Action::Netlist, 0),
            cli::run(&d, Action::Bom, 0),
            report(&d, Action::Erc)
        )?;
        if let Some(want) = &expected {
            result["intent"] = intent::compare(&nets, want)?;
        }
        let (old_net, old_bom) = if inspection {
            (nets.clone(), bom.clone())
        } else if let Some(base) = &original {
            tokio::try_join!(
                cli::run(base, Action::Netlist, 0),
                cli::run(base, Action::Bom, 0)
            )?
        } else {
            (Value::Null, Value::Null)
        };
        result["netlist"] = delta(&old_net, &nets);
        result["bom"] = delta(&old_bom, &bom);
        result["components"] = nets["components"].clone();
        result["nets"] = nets["nets"].clone();
        result["erc"] = erc;
    }
    if d.board.is_none()
        && (stitch.is_some() || routed.is_some() || local.is_some() || tuning.is_some())
    {
        return Err(invalid("Missing saved board for routing verification"));
    }
    if d.board.is_some() {
        result["pcb"] = intent::board(&d, original.as_ref(), plan.get("constraints"))?;
        result["drc"] = report(&d, Action::Drc).await?;
        let clean = result["drc"]["total"] == 0
            && result["drc"]["schematic_parity_checked"] == true
            && result["drc"]["skippedLibraries"] == 0;
        if let Some(batch) = stitch {
            batch.verify(&d)?;
            result["stitch"] = json!({"rows":batch.rows,"added":batch.ops.len(),"verified":clean && result["erc"]["total"]==0 && result["erc"]["skippedLibraries"]==0});
        }
        if let Some(candidate) = local {
            result["local"] =
                candidate.verify(original.as_ref().ok_or_else(sexpr::bad)?, &d, clean)?;
        }
        if let Some(batch) = tuning {
            result["tuning"] = batch.verify(&d)?;
            result["tuning"]["verified"] = json!(clean);
        }
        if let Some(mut generated) = routed {
            generated.verify(&d)?;
            if agent {
                generated.report.as_object_mut().unwrap().remove("geometry");
            }
            result[route_key] = generated.report;
            result[route_key]["verified"] = json!(clean);
        }
    }
    if plan["board"]
        .as_array()
        .is_some_and(|ops| ops.iter().any(|op| op.get("import_netlist").is_some()))
    {
        if let Some(pcb) = &d.board {
            let board = sexpr::Node::parse(&d.files[pcb])?;
            let mut seen = BTreeSet::new();
            for fp in board.all("footprint") {
                let reference = fp.prop("Reference");
                if !reference.is_empty() && !reference.ends_with('?') && !seen.insert(reference) {
                    return Err(invalid("PCB sync left duplicate references. Check UUIDs and preview reference matching on a uniquely annotated board"));
                }
            }
        }
    }
    if let Some(o) = &original {
        if snapshot(root.clone(), file.clone()).await?.revision != o.revision {
            return Err(invalid("Source changed. Preview again"));
        }
    }
    if let Some(mut summary) = route {
        reroute::verify(&d, plan)?;
        let drc = &result["drc"];
        let ready = drc["total"] == 0
            && drc["schematic_parity_checked"] == true
            && drc["skippedLibraries"] == 0;
        summary["rows"].as_array_mut().unwrap().extend(
            drc["rows"]
                .as_array()
                .ok_or_else(sexpr::bad)?
                .iter()
                .cloned(),
        );
        result["ready"] = json!(ready);
        result["rows"] = summary["rows"].take();
        if agent || !ready {
            return Ok(json!({"rows":result["rows"],"ready":ready}));
        }
    }
    let signal_errors = result["pcb"]["signals"]
        .as_array()
        .is_some_and(|rows| !rows.is_empty())
        && result["drc"]["errors"] != 0;
    let placement_blocked = plan["board"][0]["place_board"].is_object()
        && plan["board"][0]["dry_run"] != true
        && result["operations"]["board"]["results"][0]["strict_geometry_pass"] == false;
    let blocked = signal_errors
        || placement_blocked
        || result["stitch"]["verified"] == false
        || result[route_key]["verified"] == false
        || result["local"]["verified"] == false
        || result["tuning"]["verified"] == false
        || result["intent"]["matched"] == false
        || result["pcb"]["total"].as_u64().unwrap_or_default() > 0;
    if blocked {
        result["status"] = json!("blocked")
    } else if inspection {
        result["status"] = json!("inspection")
    }
    if let Some(report) = search {
        if !search::confirmed(&result, &report) {
            result["status"] = json!("blocked");
            result["search"] = report;
            return Ok(result);
        }
        result["search"] = report;
    }
    if agent {
        if result.to_string().len() > 32000 {
            for key in ["erc", "drc"] {
                if let Some(rows) = result[key]["rows"].as_array_mut() {
                    rows.truncate(4)
                }
            }
            for key in ["netlist", "bom"] {
                for side in ["added", "removed"] {
                    if let Some(rows) = result[key][side]["rows"].as_array_mut() {
                        rows.truncate(6)
                    }
                }
            }
            result["truncated"] = json!(true);
            if result.to_string().len() > 32000 {
                let ops = &mut result["operations"];
                let mut concise = json!({"truncated":true});
                for key in ["planning", "audit"] {
                    if ops[key].is_object() {
                        let mut v = ops[key].take();
                        if let Some(groups) = v["findings"].as_array_mut() {
                            groups.truncate(4);
                            for group in groups {
                                if let Some(items) = group["items"].as_array_mut() {
                                    items.truncate(3)
                                }
                            }
                        }
                        v.as_object_mut().unwrap().remove("nets");
                        concise[key] = v;
                    }
                }
                *ops = concise;
            }
        }
        return Ok(result);
    }
    if inspection || blocked {
        return Ok(result);
    }
    let mut views = vec![];
    let mut bytes = 0;
    for (design, before) in std::iter::once((&d, false)).chain(original.iter().map(|s| (s, true))) {
        for (action, i) in design
            .pages
            .iter()
            .enumerate()
            .map(|(i, _)| (Action::Schematic, i))
            .chain(
                design
                    .board
                    .iter()
                    .flat_map(|_| [(Action::Front, 0), (Action::Back, 0)]),
            )
        {
            if views.len() >= 24 || bytes > 12 * 1024 * 1024 {
                result["partialViews"] = json!(true);
                break;
            }
            let picture = cli::run(design, action, i).await?;
            bytes += picture["svg"].as_str().map_or(0, str::len);
            let name = match action {
                Action::Front => "PCB F.Cu",
                Action::Back => "PCB B.Cu",
                _ => picture["names"][i].as_str().unwrap_or("Sheet"),
            };
            views.push(json!({"before":before,"name":name,"board":!matches!(action,Action::Schematic),"svg":picture["svg"]}));
        }
    }
    let folder = format!(
        "hw-v-{}-{}",
        chrono::Utc::now().format("%Y%m%d-%H%M%S"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let project = format!("{folder}/{}", path.file_name().unwrap().to_string_lossy());
    let mut files = std::collections::BTreeMap::new();
    for (key, text) in &d.files {
        files.insert(
            key.strip_prefix(base)
                .map_err(|_| invalid("External dependency"))?
                .to_owned(),
            text.as_bytes().to_vec(),
        );
    }
    for (key, bytes) in &d.steps {
        let rel = key
            .strip_prefix(base)
            .map_err(|_| invalid("External model"))?;
        files.insert(rel.to_owned(), bytes.clone());
    }
    let parent = original.map(|o| (file.clone(), o.revision));
    let revision = d.relocated_fingerprint(base, Path::new(&folder));
    result["copyRevision"] = json!(revision);
    let record = json!({"project":project,"parent":if parent.is_some(){&file}else{&project},"baseRevision":req.revision.as_deref().unwrap_or(""),"revision":revision,"created":chrono::Utc::now().to_rfc3339(),"note":if note.is_empty(){"Backplane · KiCad 10.99"}else{&note},"edit":null,"edits":edits});
    files.insert(
        "airoom-version.json".into(),
        serde_json::to_vec_pretty(&record)?,
    );
    files.insert(
        "airoom-native.json".into(),
        serde_json::to_vec_pretty(&json!({"plan":plan,"report":result}))?,
    );
    result["proposal"] = json!(proposal::stage(root, room, parent, folder, files)?);
    result["views"] = json!(views);
    result["project"] = json!(project);
    Ok(result)
}
