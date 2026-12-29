#[allow(dead_code)]
mod bp_placement;
mod capture;
#[allow(dead_code)]
mod fl;
#[allow(dead_code)]
mod kedit;
#[allow(dead_code)]
mod knew;
#[allow(dead_code)]
mod kroute;
#[allow(dead_code)]
mod nng;
#[allow(dead_code)]
mod proto;
#[allow(dead_code)]
mod sch_audit;
#[allow(dead_code)]
mod sch_plan;
#[allow(dead_code)]
mod sch_sym;
#[allow(dead_code)]
mod sexpr;
use serde_json::Value;
fn match_document(docs: &[Value], _: &str, _: &str) -> Option<Value> {
    (docs.len() == 1).then(|| docs[0].clone())
}
mod ipc {
    pub const EMBEDDED: &str = "embedded";
    pub const HEADLESS: &str = "headless";
    pub fn pro_of(path: &str) -> String {
        std::path::Path::new(path)
            .with_extension("kicad_pro")
            .display()
            .to_string()
    }
    pub fn is_heavy_command(ty: &str) -> bool {
        matches!(
            ty.rsplit('.').next().unwrap_or(ty),
            "RefillZones"
                | "SaveDocument"
                | "EndCommit"
                | "ImportNetlist"
                | "RunDrc"
                | "RunErc"
                | "CreateItems"
                | "UpdateItems"
                | "DeleteItems"
                | "PlaceFootprints"
                | "OpenDocument"
        )
    }
    pub fn is_read(type_: &str) -> bool {
        let name = type_.rsplit('.').next().unwrap_or(type_);
        name.starts_with("Get")
            || name == "Ping"
            || type_ == "kiapi.common.commands.SaveDocumentToString"
    }
}
pub fn library_rule(source: &str, rule: &str) -> bool {
    match source {
        "drc" => matches!(rule, "lib_footprint_issues" | "lib_footprint_mismatch"),
        "erc" => matches!(
            rule,
            "lib_symbol_issues" | "lib_symbol_mismatch" | "footprint_link_issues"
        ),
        _ => false,
    }
}

use kedit::{Call, Fut};
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Stdio,
    time::Duration,
};
use tokio::{process::Command, sync::Mutex, time::sleep};

struct Session {
    schema: proto::Schema,
    conn: Mutex<(nng::Req, String)>,
    cli: PathBuf,
    file: PathBuf,
    capabilities: Vec<String>,
}
impl Call for Session {
    // A missing power symbol would trigger KiCad's full library loader for ordinary signal labels.
    fn power_candidate(&self, name: &str) -> bool {
        if fs::read_to_string(self.file.with_file_name("sym-lib-table"))
            .is_ok_and(|s| s.contains(r#"(name "power")"#))
        {
            return true;
        }
        let power = self
            .cli
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join("share/kicad/symbols/power.kicad_symdir");
        !power.is_dir()
            || (!name.contains('/') && power.join(format!("{name}.kicad_sym")).is_file())
    }
    fn sheet_texts(&self) -> Option<Vec<String>> {
        let mut dirs = vec![self.file.parent()?.to_owned()];
        let mut texts = vec![];
        while let Some(dir) = dirs.pop() {
            for entry in fs::read_dir(dir).ok()? {
                let entry = entry.ok()?;
                let path = entry.path();
                if entry.file_type().ok()?.is_dir() {
                    dirs.push(path)
                } else if path.extension().is_some_and(|s| s == "kicad_sch") {
                    texts.push(fs::read_to_string(path).ok()?)
                }
            }
        }
        Some(texts)
    }
    fn stackup_file<'a>(&'a self, args: Vec<Value>) -> Fut<'a> {
        Box::pin(async move {
            let (rows, changed) = kedit::stackup::run_file(
                self.file.to_str().ok_or("Invalid board")?,
                &args.iter().collect::<Vec<_>>(),
            )?;
            Ok(json!({"results":rows,"changed":changed}))
        })
    }
    fn served(&self) -> Option<&'static str> {
        Some(ipc::HEADLESS)
    }
    fn caps(&self) -> Vec<String> {
        self.capabilities.clone()
    }
    fn exists(&self, path: &str) -> Option<bool> {
        Some(Path::new(path).exists())
    }
    fn make_dir(&self, path: &str) {
        let _ = fs::create_dir_all(path);
    }
    fn export_netlist<'a>(&'a self, sch: &'a str) -> Fut<'a> {
        Box::pin(async move {
            if Path::new(sch) != self.file.with_extension("kicad_sch") {
                return Err("Expected sibling schematic".into());
            }
            let out = std::env::current_dir().map_err(err)?.join("sync.net");
            let status = Command::new(&self.cli)
                .args(["sch", "export", "netlist", "--format", "kicadsexpr", "-o"])
                .arg(&out)
                .arg(sch)
                .kill_on_drop(true)
                .stdout(Stdio::null())
                .status()
                .await
                .map_err(err)?;
            if !status.success() {
                return Err("Netlist export failed".into());
            }
            Ok(json!(out))
        })
    }
    fn call<'a>(&'a self, ty: &'a str, msg: Value) -> Fut<'a> {
        Box::pin(async move {
            let mut lock = self.conn.lock().await;
            let (socket, token) = &mut *lock;
            for _ in 0..100 {
                let bytes = proto::encode_request(&self.schema, ty, &msg, token, "airoom")?;
                let reply = socket.request(&bytes).await?;
                match proto::decode_response(&self.schema, &reply)? {
                    proto::Reply::Ok {
                        message, token: t, ..
                    } => {
                        if !t.is_empty() {
                            *token = t
                        }
                        return Ok(message);
                    }
                    proto::Reply::Err {
                        status,
                        error,
                        token: t,
                    } => {
                        if !t.is_empty() {
                            *token = t
                        }
                        if status != "AS_NOT_READY" {
                            return Err(format!("{ty}: {status} {error}"));
                        }
                        sleep(Duration::from_millis(60)).await;
                    }
                }
            }
            Err("KiCad did not become ready".into())
        })
    }
}
fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

const OPS: &[&str] = &[
    "find",
    "set",
    "move",
    "flip",
    "add",
    "delete",
    "netclass",
    "rule",
    "refill",
    "route",
    "optimize",
    "corridor",
    "place",
    "place_board",
    "place_footprint",
    "check",
    "import_netlist",
    "page_settings",
    "title_block",
    "stackup",
    "lib_items",
    "lib_item",
];
fn guard(v: &Value) -> Result<(), String> {
    match v {
        Value::Array(a) => {
            for item in a {
                guard(item)?
            }
        }
        Value::Object(obj) => {
            for (key, value) in obj {
                if matches!(key.as_str(), "raw" | "@type" | "ipc") {
                    return Err("Raw edits are disabled".into());
                }
                guard(value)?
            }
        }
        Value::String(s) if s.contains('\0') => return Err("Invalid text".into()),
        _ => (),
    }
    Ok(())
}
fn validate(ops: &[Value]) -> Result<(), String> {
    if ops.is_empty() || ops.len() > 256 {
        return Err("Expected 1–256 operations".into());
    }
    for op in ops {
        guard(op)?;
        let verb = kedit::verb(op);
        if !OPS.contains(&verb) {
            return Err(format!(
                "Unsupported operation. Choose from {}",
                OPS.join(", ")
            ));
        }
        if verb == "import_netlist" {
            let v = &op[verb];
            if v != true
                && !v.as_object().is_some_and(|o| {
                    o.keys().all(|key| {
                        matches!(
                            key.as_str(),
                            "match_mode"
                                | "dry_run"
                                | "delete_extra_footprints"
                                | "update_footprints"
                                | "transfer_groups"
                        )
                    })
                })
            {
                return Err("Only the staged schematic may supply the netlist".into());
            }
        }
    }
    Ok(())
}
async fn run() -> Result<Value, String> {
    let cwd = std::env::current_dir().map_err(err)?;
    let runtime = PathBuf::from(std::env::args_os().nth(1).ok_or("Runtime missing")?);
    let cli = runtime.join("bin/kicad-cli");
    let manifest: Value =
        serde_json::from_slice(&fs::read(runtime.join("manifest.json")).map_err(err)?)
            .map_err(err)?;
    if manifest["apiVersion"] != 2 || manifest["version"] != "10.99.0-bp.17.3" {
        return Err("Unsupported Backplane runtime".into());
    }
    let request: Value =
        serde_json::from_slice(&fs::read("request.json").map_err(err)?).map_err(err)?;
    let plan = &request["plan"];
    let caps: Vec<String> =
        serde_json::from_value(manifest["capabilities"].clone()).map_err(err)?;
    if let Some(help) = plan.get("describe") {
        if help == true {
            return Ok(json!({"operations":OPS,"planKeys":capture::COMMANDS}));
        }
        if capture::COMMANDS.contains(&help.as_str().unwrap_or("")) {
            return Ok(capture::describe(help.as_str().unwrap()));
        }
        if !OPS.contains(&help.as_str().unwrap_or("")) {
            return Err("Unknown operation".into());
        }
        return kedit::describe::describe(help, None, Some(&caps), kedit::EXTRA);
    }
    let mut out = json!({"engine":manifest["version"]});
    let mut plan = plan.clone();
    if let Some(pins) = plan.get("pins") {
        if plan.as_object().unwrap().len() != 1 {
            return Err("Send pins alone".into());
        }
        return sch_sym::pins_op(&capture::libraries(&runtime), pins);
    }
    let mut generated = None;
    if plan.get("plan_check").is_some() || plan.get("plan_apply").is_some() {
        let draw = plan.get("plan_apply").is_some();
        let key = if draw { "plan_apply" } else { "plan_check" };
        if plan.as_object().unwrap().keys().any(|k| {
            k != key
                && k != "expect"
                && !(draw && matches!(k.as_str(), "board" | "create" | "constraints"))
        }) || draw && !plan["create"].is_object()
        {
            return Err("plan_check runs alone. plan_apply requires create and replaces schematic. Optional expect and board".into());
        }
        let (check, ops) = capture::check(
            &capture::libraries(&runtime),
            &plan[key],
            plan.get("expect"),
            draw,
        )?;
        out["planning"] = check;
        if !draw || ops.is_empty() {
            out["blocked"] = json!(draw);
            return Ok(out);
        }
        let spec = plan.as_object_mut().unwrap().remove(key).unwrap();
        plan["create"]["paper"] = out["planning"]["paper"].clone();
        for field in ["title", "rev", "company", "date", "comments"] {
            if let Some(v) = spec.get(field) {
                plan["create"][field] = v.clone()
            }
        }
        generated = Some(ops);
    }
    if !plan.as_object().is_some_and(|p| {
        p.keys().all(|k| {
            matches!(
                k.as_str(),
                "create" | "schematic" | "board" | "expect" | "audit" | "constraints"
            )
        })
    }) {
        return Err("Use create, schematic and board".into());
    }
    let file = request["file"].as_str().ok_or("Missing document")?;
    if file.is_empty()
        || !Path::new(file)
            .components()
            .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Err("Expected staged file".into());
    }
    let base = cwd.join("input").join(file);
    let inspect = plan.get("audit").is_some();
    if inspect
        && (plan["audit"] != true
            || ["create", "schematic", "board"]
                .iter()
                .any(|k| plan.get(*k).is_some()))
    {
        return Err("Use audit:true on a saved project".into());
    }
    for (key, ext) in [("schematic", "kicad_sch"), ("board", "kicad_pcb")] {
        let file = base.with_extension(ext);
        let path = file.to_str().ok_or("Invalid filename")?;
        if let Some(create) = plan.get("create") {
            let mut opts = create.clone();
            let obj = opts.as_object_mut().ok_or("Expected create object")?;
            obj.remove("name");
            if key == "schematic" {
                for k in ["size", "at", "layers", "thickness"] {
                    obj.remove(k);
                }
            }
            let existing = if key == "board" {
                vec![base.file_stem().unwrap().to_string_lossy().into_owned()]
            } else {
                vec![]
            };
            for (dest, text) in knew::plan(path, &opts, file.exists(), &existing)? {
                fs::write(dest, text).map_err(err)?
            }
        }
        let mut ops = if key == "schematic" && generated.is_some() {
            generated.take().unwrap()
        } else {
            let Some(list) = plan.get(key) else { continue };
            let ops = list
                .as_array()
                .ok_or("Expected array of operations")?
                .clone();
            validate(&ops)?;
            ops
        };
        // bp.17.3 lacks the upstream stackup write schema. Edit before KiCad opens the copy.
        let mut stack = None;
        if key == "board" && ops.iter().any(|o| kedit::stackup::writes(&o["stackup"])) {
            if kedit::verb(&ops[0]) != "stackup"
                || !kedit::stackup::writes(&ops[0]["stackup"])
                || ops
                    .iter()
                    .skip(1)
                    .any(|o| kedit::stackup::writes(&o["stackup"]))
            {
                return Err("Put one stackup change first in board operations".into());
            }
            kedit::batch::validate_ops(&ops, true, path)?;
            let update = ops.remove(0);
            let (rows, changed) = kedit::stackup::run_file(path, &[&update["stackup"]])?;
            stack = Some((rows, changed));
            if ops.is_empty() {
                ops.push(json!({"stackup":"get"}))
            }
        }
        if key == "schematic" {
            for op in &mut ops {
                let verb = kedit::verb(op);
                if matches!(verb, "set" | "move" | "find")
                    || (verb == "delete" && op[verb].is_object())
                {
                    if let Some(sheet) = op.as_object_mut().and_then(|o| o.remove("sheet")) {
                        if !op[verb].is_object() {
                            op[verb] = if verb == "find" {
                                json!({"kind":op[verb]})
                            } else {
                                json!({"ref":op[verb]})
                            }
                        }
                        if op[verb].get("sheet").is_some() {
                            return Err("Specify sheet only once".into());
                        }
                        op[verb]["sheet"] = sheet;
                    }
                }
            }
        }
        if !file.is_file() {
            return Err(format!("Missing {key}"));
        }
        let socket = cwd.join(format!("{key}.sock"));
        let mut server = Command::new(&cli)
            .args(["api-server", "--socket"])
            .arg(&socket)
            .arg("--parent-pid")
            .arg(std::process::id().to_string())
            .args(["--idle-exit", "60"])
            .arg(&file)
            .kill_on_drop(true)
            .stdout(Stdio::null())
            .spawn()
            .map_err(err)?;
        for _ in 0..240 {
            if socket.exists() {
                break;
            }
            if server.try_wait().map_err(err)?.is_some() {
                return Err("KiCad failed to start".into());
            }
            sleep(Duration::from_millis(50)).await
        }
        let conn = nng::Req::dial(socket.to_str().ok_or("Invalid socket")?).await?;
        let session = Session {
            schema: proto::from_bytes(
                &fs::read(runtime.join("share/backplane/api.desc")).map_err(err)?,
            )?,
            conn: Mutex::new((conn, String::new())),
            file: file.clone(),
            cli: cli.clone(),
            capabilities: caps.clone(),
        };
        session
            .call("kiapi.common.commands.GetVersion", json!({}))
            .await?;
        let result = kedit::run(&session, path, &json!({"ops":ops,"check":false})).await;
        drop(session);
        let _ = server.kill().await;
        out[key] = result.map_err(|e| format!("{key}: {e}"))?;
        if let Some((rows, changed)) = stack {
            let actual =
                kedit::stackup::Stackup::from_file(&fs::read_to_string(path).map_err(err)?)?
                    .to_json();
            let wanted = &rows[0]["stackup"];
            for k in [
                "finish",
                "impedance_controlled",
                "copper_layers",
                "thickness",
            ] {
                if wanted[k] != actual[k] {
                    return Err(format!("Saved stackup differs at {k}"));
                }
            }
            out[key]["stackupEdit"] = json!({"changed":changed,"actual":actual});
        }
    }
    if inspect
        || plan.get("create").is_some()
        || plan.get("schematic").is_some()
        || plan.get("board").is_some()
    {
        out["audit"] = capture::sheets(&cwd.join("input"))?;
    }
    Ok(out)
}
fn main() {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let result = rt.block_on(run()).unwrap_or_else(|e| json!({"failure":e}));
    let text = result.to_string().replace(
        &std::env::current_dir()
            .unwrap()
            .to_string_lossy()
            .to_string(),
        ".",
    );
    fs::write("result.json", text).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_staged_operations() {
        for op in [
            json!({"ipc":{"type":"OpenDocument"}}),
            json!({"import_netlist":"external.net"}),
            json!({"import_netlist":{"schematic":"other.kicad_sch"}}),
            json!({"set":"R1","raw":{}}),
            json!({"lib_save":{}}),
            json!({"add":[{"@type":"arbitrary"}]}),
        ] {
            assert!(validate(&[op]).is_err())
        }
        assert!(kedit::sheet_file("dir", "../outside.kicad_sch").is_err());
        assert!(validate(&[json!({"import_netlist":{"dry_run":true}})]).is_ok());
    }
}
