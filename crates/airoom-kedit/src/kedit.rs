

mod graphics;
mod placement;

mod parts;
pub mod stackup;
mod reload;
use serde_json::{json, Map, Value};
use std::{future::Future, pin::Pin};
pub mod batch;

pub mod attrs;

const C: &str = "kiapi.common.commands.";
const B: &str = "kiapi.board.commands.";
const S: &str = "kiapi.schematic.commands.";
const BT: &str = "type.googleapis.com/kiapi.board.types.";
const ST: &str = "type.googleapis.com/kiapi.schematic.types.";

pub const FIELD_FIXES: &str = "api-field-fixes";

pub const OPTIMIZE_TRACKS: &str = "optimize-tracks";
const OPTIMIZE: &str = "OptimizeTracks";

#[derive(Debug, Default, PartialEq)]
struct OptimizeTargets { sels: Vec<Value>, ids: Vec<String>, names: Vec<String> }

fn is_kiid(s: &str) -> bool { let p: Vec<&str> = s.split('-').collect(); p.len() == 5 && p.iter().zip([8, 4, 4, 4, 12]).all(|(x, n)| x.len() == n && x.chars().all(|c| c.is_ascii_hexdigit())) }
fn optimize_targets(t: &Value) -> Result<OptimizeTargets, String> {
    const SAY: &str = "optimize takes nets, parts, pads or track ids (\"/LED*\", [\"R3\", \"U1.4\"]), a selector {kind: \"track\", net, layer, near: [x, y, r]}, or \"selection\"";
    let mut o = OptimizeTargets::default();
    let list = match t { Value::Array(a) => a.clone(), Value::Null => vec![], x => vec![x.clone()] };
    if list.is_empty() { return Err(SAY.into()) }
    for x in list { match x {
        Value::String(s) if s.trim().is_empty() || s == "selection" => return Err(SAY.into()),
        Value::String(s) if is_kiid(&s) => o.ids.push(s),
        Value::String(s) => o.names.push(s),
        Value::Object(_) => { let mut sel = x; let kind = sel["kind"].as_str().unwrap_or("track").to_string();
            if !matches!(kind.as_str(), "track" | "arc") { return Err(format!("optimize works on tracks and arcs, not `{kind}`")) }
            sel["kind"] = json!(kind); o.sels.push(sel) }
        _ => return Err(SAY.into()),
    } }
    Ok(o)
}

pub fn viewer_optimize_op(p: &Value) -> Result<Value, String> {

    if p["kind"].as_str().unwrap_or("track") != "track" { return Err("Pick a track to optimize".into()) }
    let net = p["net"].as_str().unwrap_or("").trim(); if net.is_empty() { return Err("This track is on no net".into()) }
    if p["scope"] == "net" { return Ok(json!({"optimize": {"kind": "track", "net": net}})) }
    let (Some(x), Some(y)) = (p["at"][0].as_f64().filter(|v| v.is_finite()), p["at"][1].as_f64().filter(|v| v.is_finite())) else { return Err("Pick a track to optimize".into()) };
    let mut sel = json!({"kind": "track", "net": net, "near": [x, y, 0.05]});
    if let Some(l) = p["layer"].as_str().filter(|l| !l.is_empty()) { sel["layer"] = json!(l) }
    Ok(json!({"optimize": sel}))
}

pub const ROWS: usize = 200;

pub const FIND_CHARS: usize = 24_000;

pub const RESPONSE_MAX_CHARS: usize = 32_000;

pub const CAP_ITEMS: usize = 24;

pub const CAP_PADS: usize = 48;

pub const RAW_ITEM_MAX_CHARS: usize = 4_000;

pub const IPC_RESULT_MAX_CHARS: usize = 8_000;

pub const NETS_MAX_CHARS: usize = 6_000;

#[derive(Clone, Debug)]
pub struct Timeouts {

    pub total: std::time::Duration,

    pub ipc: std::time::Duration,

    pub heavy: Option<std::time::Duration>,

    pub busy_wait: std::time::Duration,

    pub busy_step: std::time::Duration,

    pub lib_wait: std::time::Duration,

    pub route: std::time::Duration,

    pub check_before: std::time::Duration,

    pub save: std::time::Duration,

    pub nets: std::time::Duration,

    pub check_after: std::time::Duration,

    pub cleanup: std::time::Duration,
}
impl Default for Timeouts {
    fn default() -> Self {
        Self {
            total: std::time::Duration::from_secs(210),
            heavy: None,
            ipc: std::time::Duration::from_secs(45),
            busy_wait: std::time::Duration::from_secs(45),
            busy_step: BUSY_STEP,
            lib_wait: std::time::Duration::from_secs(45),
            route: std::time::Duration::from_secs(60),
            check_before: std::time::Duration::from_secs(45),
            save: std::time::Duration::from_secs(60),
            nets: std::time::Duration::from_secs(30),
            check_after: std::time::Duration::from_secs(45),
            cleanup: std::time::Duration::from_secs(5),
        }
    }
}
impl Timeouts {

    pub fn from_env() -> Self {
        Self::from_lookup(|k| std::env::var(k).ok())
    }
    pub fn from_lookup(mut get: impl FnMut(&str) -> Option<String>) -> Self {
        let mut t = Self::default();
        let mut secs = |name: &str, lo: u64, hi: u64| -> Option<std::time::Duration> {
            get(name).and_then(|v| v.trim().parse::<u64>().ok()).filter(|&n| n > 0).map(|n| std::time::Duration::from_secs(n.clamp(lo, hi)))
        };
        let wire = secs("BACKPLANE_KICAD_HEAVY_TIMEOUT_SECS", 5, 900)
            .or_else(|| secs("BACKPLANE_KICAD_IPC_TIMEOUT_SECS", 5, 900));
        t.heavy = wire.map(|d| d + std::time::Duration::from_secs(5));
        if let Some(d) = secs("BACKPLANE_KEDIT_TOTAL_TIMEOUT_SECS", 30, 1800) { t.total = d; }
        if let Some(d) = secs("BACKPLANE_KEDIT_IPC_TIMEOUT_SECS", 5, 600) { t.ipc = d; }
        if let Some(d) = secs("BACKPLANE_KEDIT_ROUTE_TIMEOUT_SECS", 5, 900) { t.route = d; }
        if let Some(d) = secs("BACKPLANE_KEDIT_SAVE_TIMEOUT_SECS", 5, 600) { t.save = d; }
        t
    }
}

fn timing_log_enabled(a: &Value) -> bool {
    a["timings"].as_bool() == Some(true)
        || std::env::var("BACKPLANE_KICAD_TIMING_LOG").ok().is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes" | "on"))
}

fn ipc_timed_out(e: &str) -> bool {
    e.contains("timed out") || e.contains("KiCad did not answer")
}

const DROPPED: &str = "It was dropped (EndCommit CMA_DROP)";

pub fn route_budget(asked: Option<f64>, default: std::time::Duration, left: std::time::Duration) -> std::time::Duration {
    let most = default.as_secs_f64().max(300.0);
    asked.map_or(default, |b| std::time::Duration::from_secs_f64(if b.is_finite() { b.clamp(0.0, most) } else { 0.0 })).min(left)
}

fn fmt_dur(d: std::time::Duration) -> String {
    let s = d.as_secs_f64();
    if s >= 1.0 && (s - s.round()).abs() < 0.05 { format!("{} s", s.round() as u64) } else { format!("{s:.2} s") }
}

pub type Fut<'a> = Pin<Box<dyn Future<Output = Result<Value, String>> + Send + 'a>>;
pub type BoardRead<'a> = Pin<Box<dyn Future<Output = std::io::Result<Vec<u8>>> + Send + 'a>>;

pub trait Call: Sync {
    fn call<'a>(&'a self, ty: &'a str, msg: Value) -> Fut<'a>;

    fn saved_board<'a>(&'a self, path: &'a str) -> BoardRead<'a> { Box::pin(tokio::fs::read(self.routed(path))) }

    fn sheet_texts(&self) -> Option<Vec<String>> { None }

    fn power_candidate(&self, _name:&str) -> bool { true }
    fn caps(&self) -> Vec<String> { vec![] }

    fn nets<'a>(&'a self) -> Fut<'a> { Box::pin(async { Ok(Value::Null) }) }

    fn export_netlist<'a>(&'a self, _sch_path: &'a str) -> Fut<'a> { Box::pin(async { Err("netlist export from schematic is not available here".into()) }) }

    fn check<'a>(&'a self) -> Fut<'a> { Box::pin(async { Ok(Value::Null) }) }

    fn check_before<'a>(&'a self) -> Fut<'a> { self.check() }

    fn served(&self) -> Option<&'static str> { None }

    fn exists(&self, _path: &str) -> Option<bool> { None }

    fn routed(&self, path: &str) -> String { path.to_string() }

    fn make_dir(&self, _dir: &str) {}

    fn kicad_runtime(&self) -> (String, String) { (String::new(), String::new()) }

    fn raw_commit_open(&self) -> bool { false }

    fn stackup_file<'a>(&'a self, _args: Vec<Value>) -> Fut<'a> { Box::pin(async { Err(format!("{} (and the board's file cannot be written from here)", stackup::NEEDS_FILE)) }) }
}

pub fn begin_unknown(e: &str) -> bool {
    const NOT_SENT: &[&str] = &["KiCad answered ", " before IPC call ", "dial ipc://", "was not sent", "no longer", "since been replaced", "exited and its stale session", "actor is not running", "actor stopped"];
    const UNKNOWN: &[&str] = &["timed out", "outcome unknown", "did not answer", "no reply", "closed the connection", "connection closed", "connection failed"];
    !NOT_SENT.iter().any(|w| e.contains(w)) && UNKNOWN.iter().any(|w| e.contains(w))
}

#[derive(Default)]
struct Users { count: usize, cleaning: bool }
fn live_commits() -> &'static std::sync::Mutex<std::collections::HashMap<String, Users>> {
    static L: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Users>>> = std::sync::OnceLock::new();
    L.get_or_init(Default::default)
}
pub(crate) struct Live(String);
impl Live {
    pub(crate) fn new(key: String) -> Result<Self, String> {
        let mut map = live_commits().lock().unwrap();
        let users = map.entry(key.clone()).or_default();
        if users.cleaning { return Err("An earlier KiCad commit is being cleaned up. Retry after that edit finishes.".into()) }
        users.count += 1;
        Ok(Self(key))
    }
    pub(crate) fn reserve_cleanup(&self) -> bool {
        let mut map = live_commits().lock().unwrap();
        let users = map.get_mut(&self.0).unwrap();
        if users.count != 1 { return false }
        users.cleaning = true;
        true
    }
}
impl Drop for Live {
    fn drop(&mut self) {
        let mut map = live_commits().lock().unwrap();
        let users = map.get_mut(&self.0).unwrap();
        users.count -= 1;
        if users.count == 0 { map.remove(&self.0); }
    }
}

pub const BUSY_STEP: std::time::Duration = std::time::Duration::from_millis(250);
pub const BUSY_WAIT: std::time::Duration = std::time::Duration::from_secs(60);
pub fn task_busy(e: &str) -> bool { e.contains("AS_BUSY") && (e.contains("a task is running") || e.contains("KiCad is busy with ")) }

pub fn busy_task(e: &str) -> &str {
    if let Some(r) = e.split("KiCad is busy with ").nth(1) { return r.split(" and answers").next().unwrap_or(r).trim() } // the hub's own words (embed::busy_words)
    e.split("a task is running: ").nth(1).map(|r| r.split(" (token ").next().unwrap_or(r).split(';').next().unwrap_or(r).trim()).filter(|s| !s.is_empty()).unwrap_or("a task") }
struct Patient<'a> {
    c: &'a dyn Call,
    step: std::time::Duration,
    wait: std::time::Duration,
    ipc: std::time::Duration,
    heavy: Option<std::time::Duration>,
    save: std::time::Duration,
    cleanup: std::time::Duration,
    total: std::time::Duration,
    deadline: std::time::Instant,

    post_commit: std::sync::atomic::AtomicBool,
}
impl Call for Patient<'_> {
    fn call<'b>(&'b self, ty: &'b str, msg: Value) -> Fut<'b> { Box::pin(async move {
        let short = ty.rsplit('.').next().unwrap_or(ty);
        let step_max = if short == "SaveDocument" { self.save } else { self.ipc };
        let step_max = match self.heavy {
            Some(heavy) if super::ipc::is_heavy_command(short) => step_max.max(heavy),
            _ => step_max,
        };
        let after_commit = self.post_commit.load(std::sync::atomic::Ordering::Relaxed)
            && matches!(short, "RefillZones" | "GetItems" | "SaveDocument");
        let grace = if after_commit { std::time::Duration::from_secs(60) }
            else if short == "EndCommit" && msg["action"] == "CMA_DROP" { self.cleanup } else { std::time::Duration::ZERO };
        let hard = self.deadline + grace;
        let busy_until = (std::time::Instant::now() + self.wait).min(hard);
        loop {
            let remaining = hard.saturating_duration_since(std::time::Instant::now());
            if remaining.is_zero() {
                return Err(format!("kicad_edit timed out after {} before IPC call {short} (BACKPLANE_KEDIT_TOTAL_TIMEOUT_SECS, request not sent)", fmt_dur(self.total + grace)));
            }
            let limit = step_max.min(remaining);
            let res = match tokio::time::timeout(limit, self.c.call(ty, msg.clone())).await {
                Ok(r) => r,
                Err(_) => {
                    let why = if remaining <= step_max { " (BACKPLANE_KEDIT_TOTAL_TIMEOUT_SECS budget reached)" } else { "" };
                    return Err(format!("IPC call {short} timed out after {}{why}", fmt_dur(limit)));
                }
            };
            match res {
                Err(e) if task_busy(&e) && std::time::Instant::now() < busy_until => {
                    let sleep_for = self.step.min(busy_until.saturating_duration_since(std::time::Instant::now()));
                    if !sleep_for.is_zero() { tokio::time::sleep(sleep_for).await; }
                }

                Err(e) if task_busy(&e) => return Err(e),
                r => return r,
            }
        }
    }) }
    fn saved_board<'b>(&'b self, path: &'b str) -> BoardRead<'b> { self.c.saved_board(path) }
    fn sheet_texts(&self) -> Option<Vec<String>> { self.c.sheet_texts() }
    fn check<'a>(&'a self) -> Fut<'a> { self.c.check() }
    fn check_before<'a>(&'a self) -> Fut<'a> { self.c.check_before() }
    fn nets<'a>(&'a self) -> Fut<'a> { self.c.nets() }
    fn export_netlist<'a>(&'a self, sch_path: &'a str) -> Fut<'a> { self.c.export_netlist(sch_path) }
    fn power_candidate(&self, name:&str) -> bool { self.c.power_candidate(name) }
    fn caps(&self) -> Vec<String> { self.c.caps() }
    fn served(&self) -> Option<&'static str> { self.c.served() }
    fn exists(&self, path: &str) -> Option<bool> { self.c.exists(path) }
    fn routed(&self, path: &str) -> String { self.c.routed(path) }
    fn make_dir(&self, dir: &str) { self.c.make_dir(dir) }
    fn kicad_runtime(&self) -> (String, String) { self.c.kicad_runtime() }
    fn raw_commit_open(&self) -> bool { self.c.raw_commit_open() }
    fn stackup_file<'a>(&'a self, args: Vec<Value>) -> Fut<'a> { self.c.stackup_file(args) }
}

pub fn net_match(p: &str, n: &str) -> bool { glob(p, n) || (!p.starts_with('/') && n.starts_with('/') && !n[1..].contains('/') && glob(p, &n[1..])) }

fn zone_keepout(settings: &mut Map<String, Value>) -> Result<Option<Value>, String> {
    const FLAGS: &[&str] = &["tracks", "vias", "copper", "pads", "footprints"];
    let keepout = settings.remove("keepout");
    let flat = FLAGS.iter().any(|k| settings.contains_key(&format!("keepout_{k}")));
    let mut result = json!({});
    match keepout {
        Some(Value::Object(flags)) => {
            if flat { return Err("use either zone.keepout as an object or flat keepout_* flags".into()) }
            for (key, val) in flags {
                if !FLAGS.contains(&key.as_str()) { return Err(format!("unknown zone.keepout.{key}. Choose from {}", FLAGS.join(", "))) }
                if !val.is_boolean() { return Err(format!("zone.keepout.{key} must be boolean")) }
                result[format!("keepout_{key}")] = val;
            }
        }
        Some(Value::Bool(false)) if flat => return Err("keepout flags conflict with keepout: false".into()),
        None if !flat => return Ok(None),
        Some(Value::Bool(false)) => return Ok(None),
        None | Some(Value::Bool(true)) => for flag in FLAGS {
            let key = format!("keepout_{flag}");
            let value = settings.remove(&key).unwrap_or_else(|| json!(matches!(*flag, "tracks" | "vias" | "copper")));
            if !value.is_boolean() { return Err(format!("zone.{key} must be boolean")) }
            result[key] = value;
        },
        _ => return Err("zone.keepout must be boolean or an object of boolean restrictions".into()),
    }
    Ok(Some(result))
}

fn validate_zone_objects(value: &Value, path: &str) -> Result<(), String> {
    if !value.is_object() { return Err(format!("{path} must be an object")) }
    let mut parent = value;
    let mut path = path.to_owned();
    for key in ["copper_settings", "connection", "thermal_spokes"] {
        let Some(child) = parent.get(key) else { break };
        path.push('.');
        path.push_str(key);
        if !child.is_object() { return Err(format!("{path} must be an object")) }
        parent = child;
    }
    Ok(())
}

fn zone_dimension(key: &str, value: &Value) -> Result<f64, String> {
    let n = value.as_f64().ok_or_else(|| format!("zone.{key} must be a number in mm"))?;
    let min = if key == "clearance" { 0.0 } else { 0.000001 };
    if n < min || n * 1e6 > i32::MAX as f64 { return Err(format!("zone.{key} is outside the supported range in mm")) }
    Ok(n)
}
fn zone_layers(v: &Value) -> Result<Vec<String>, String> {
    let ls = v.as_array().filter(|a| !a.is_empty()).ok_or("zone.layers needs at least one copper layer")?;
    ls.iter().map(|l| {
        let layer = layer_enum(l.as_str().ok_or("zone layer must be text")?);
        if matches!(layer.as_str(), "BL_F_Cu" | "BL_B_Cu") || (1..=30).any(|i| layer == format!("BL_In{i}_Cu")) { Ok(layer) }
        else { Err(format!("expected a copper layer, got {l}")) }
    }).collect()
}
fn zone_conn_enum(s: &str) -> Result<&'static str, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "thermal" | "zcs_thermal" => Ok("ZCS_THERMAL"),
        "full" | "solid" | "zcs_full" | "zcs_solid" => Ok("ZCS_FULL"),
        "none" | "zcs_none" => Ok("ZCS_NONE"),
        "pth" | "tht" | "pth_thermal" | "tht_thermal" | "zcs_pth_thermal" | "zcs_tht_thermal" => Ok("ZCS_PTH_THERMAL"),
        "inherited" | "zcs_inherited" => Ok("ZCS_INHERITED"),
        _ => Err(format!("invalid zone pad_connection `{s}`: expected thermal, full, pth_thermal, none, or inherited")),
    }
}
fn zone_conn_name(s: &str) -> &str {
    match s {
        "ZCS_THERMAL" => "thermal",
        "ZCS_FULL" => "full",
        "ZCS_NONE" => "none",
        "ZCS_PTH_THERMAL" => "pth_thermal",
        "ZCS_INHERITED" => "inherited",
        other => other,
    }
}

pub fn writes(ops: &Value) -> bool {
    ops.as_array().into_iter().flatten().any(|o| match verb(o) {
        "describe" | "find" | "corridor" | "check" | "reload_library" | "lib_inspect" | "lib_search" | "" => false,
        "lib_items" | "lib_item" => false,
        "stackup" => stackup::writes(&o["stackup"]),
        "lib_table" => true,
        "lib_import" => o["lib_import"]["dry_run"].as_bool() != Some(true),
        "import_netlist" => o["import_netlist"]["dry_run"].as_bool() != Some(true),
        "place_board" => o["dry_run"].as_bool() != Some(true),
        "ipc" => !super::ipc::is_read(&full_type(o["ipc"]["type"].as_str().unwrap_or(""))),
        _ => true,
    })
}

pub fn person_first(person: &Value) -> String {
    format!("The person is working in this KiCad right now: {person}. Nothing was changed. If your edit touches those items or their area, ask them first in one short question and carry on with other work; if it does not, send the same call again with person_seen: true.")
}

pub fn file_prop(texts: &[String], reference: &str, name: &str, value: &str) -> bool {
    let esc = value.replace('\\', "\\\\").replace('"', "\\\"");
    let (want_ref, want) = (format!("(reference \"{reference}\")"), format!("(property \"{name}\" \"{esc}\""));
    texts.iter().any(|t| { let mut from = 0;
        while let Some(k) = t[from..].find(&want_ref) { let at = from + k; from = at + want_ref.len();

            let start = t[..at].rfind("\n\t(symbol").unwrap_or(0); let end = t[at..].find("\n\t(symbol").map_or(t.len(), |e| at + e);
            if t[start..end].contains(&want) { return true } }
        false })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SchQualityStats {
    pub components: usize,
    pub power_symbols: usize,
    pub labels: usize,
    pub connecting_wires: usize,
    pub stub_wires: usize,
    pub boxes: usize,
}

fn sx_prop<'a>(x: &'a super::sexpr::Sx<'a>, name: &str) -> &'a str {
    x.all("property").find(|p| p.arg(0) == name).map(|p| p.arg(1)).unwrap_or("")
}

fn sx_xy(x: &super::sexpr::Sx<'_>) -> (f64, f64) {
    (x.f(0) as f64, x.f(1) as f64)
}

fn close_pt(a: (f64, f64), b: (f64, f64), tol: f64) -> bool {
    (a.0 - b.0).hypot(a.1 - b.1) <= tol
}

pub fn sch_quality_from_texts(texts: &[String]) -> SchQualityStats {
    use super::sexpr::{forms, parse};
    let mut stats = SchQualityStats::default();
    for t in texts {
        let Some(top_forms) = forms(t.as_bytes()) else { continue };
        let mut stub_anchors: Vec<(f64, f64)> = vec![];
        let mut sheet_wires: Vec<((f64, f64), (f64, f64))> = vec![];
        for raw in top_forms {
            let x = parse(raw);
            match x.name() {
                "symbol" => {
                    let rf = sx_prop(&x, "Reference");
                    if rf.starts_with('#') {
                        stats.power_symbols += 1;
                        stub_anchors.push(sx_xy(x.get("at")));
                    } else if !rf.is_empty() {
                        stats.components += 1;
                    }
                }
                "label" | "global_label" | "hierarchical_label" => {
                    stats.labels += 1;
                    stub_anchors.push(sx_xy(x.get("at")));
                }
                "rectangle" | "sheet" => stats.boxes += 1,
                "polyline" => {
                    let pts: Vec<(f64, f64)> = x.get("pts").all("xy").map(|p| sx_xy(p)).collect();
                    if pts.len() >= 5 || (pts.len() >= 4 && close_pt(pts[0], pts[pts.len() - 1], 0.05)) {
                        stats.boxes += 1;
                    }
                }
                "wire" => {
                    let pts: Vec<(f64, f64)> = x.get("pts").all("xy").map(|p| sx_xy(p)).collect();
                    for seg in pts.windows(2) {
                        sheet_wires.push((seg[0], seg[1]));
                    }
                }
                _ => {}
            }
        }
        for (a, b) in sheet_wires {
            let len = (b.0 - a.0).hypot(b.1 - a.1);
            let near_stub = stub_anchors.iter().any(|s| close_pt(a, *s, 0.05) || close_pt(b, *s, 0.05));
            if len <= 3.0 && near_stub {
                stats.stub_wires += 1;
            } else {
                stats.connecting_wires += 1;
            }
        }
    }
    stats
}

pub fn sch_quality_lint(stats: &SchQualityStats, symbols_added: usize, bulk_pin_stubs: usize, explicit_wires_added: usize) -> Option<Value> {
    let mut warnings = vec![];
    if stats.components >= 3
        && stats.labels >= 6
        && (stats.connecting_wires == 0
            || (stats.connecting_wires < stats.components && stats.labels > stats.connecting_wires * 2))
    {
        warnings.push(format!(
            "Wall-of-labels schematic detected: {} components and {} net labels, but only {} connecting wire(s) ({} short label/power stub wire(s)). Follow KiStack's kicad-schematic skill: wire passives directly to IC pins with `wire`, group decoupling capacitors onto shared rails, and use net labels only for inter-block buses or distant signals.",
            stats.components, stats.labels, stats.connecting_wires, stats.stub_wires
        ));
    } else if stats.components == 0 && symbols_added >= 3 && bulk_pin_stubs >= 6 && explicit_wires_added == 0 {
        warnings.push(format!(
            "Bulk pin-label dump detected: added {symbols_added} symbols with {bulk_pin_stubs} pin stubs via `pins: {{...}}` and 0 explicit `wire` entries. Follow KiStack's kicad-schematic skill: wire passives directly to IC pins with `wire`, group decoupling capacitors, and reserve `pins` / labels for power rails or inter-block connections."
        ));
    }
    if stats.components >= 4 && stats.boxes == 0 {
        warnings.push(format!(
            "No subcircuit boxes detected across {} components. Follow KiStack's kicad-schematic skill: group each subcircuit inside a colored KiCad rectangle with a brief, bold title.",
            stats.components
        ));
    }
    if warnings.is_empty() {
        return None;
    }
    Some(json!({
        "warnings": warnings,
        "stats": {
            "components": stats.components,
            "connecting_wires": stats.connecting_wires,
            "stub_wires": stats.stub_wires,
            "labels": stats.labels,
            "boxes": stats.boxes,
        },
        "next": "Follow KiStack's kicad-schematic skill before moving on: wire passives directly to IC pins, group decoupling caps, box and label subcircuits, color related nets, run ERC, and visually inspect rendered PNGs (call viewer_render to inspect rendered PNGs, and viewer_show for the user)."
    }))
}

pub fn findings(report: &Value) -> Vec<String> {
    let line = |kind: &str, v: &Value| { let items: Vec<String> = v["items"].as_array().into_iter().flatten().map(|i| i["description"].as_str().unwrap_or("").chars().take(70).collect()).collect();
        let at = &v["items"][0]["pos"]; let ty = if kind.is_empty() { v["type"].as_str().unwrap_or("") } else { kind };
        format!("{ty}: {}{}", items.join(" / "), if at.is_object() { format!(" @{},{}", at["x"], at["y"]) } else { String::new() }) };
    let mut out = vec![];
    for v in report["violations"].as_array().into_iter().flatten() { out.push(line("", v)) }
    for v in report["unconnected_items"].as_array().into_iter().flatten() { out.push(line("unconnected", v)) }
    for v in report["schematic_parity"].as_array().into_iter().flatten() { out.push(line("", v)) }
    for s in report["sheets"].as_array().into_iter().flatten() { for v in s["violations"].as_array().into_iter().flatten() { out.push(line("", v)) } }
    out
}

fn finding_key(f: &str) -> String {
    let mut k = f.split(" @").next().unwrap_or(f).to_string();
    while let Some(i) = k.find(", length ") { let e = k[i..].find(" mm").map_or(k.len(), |e| i + e + 3); k.replace_range(i..e, "") }

    match k.split_once(": ") { Some((ty, items)) => { let mut v: Vec<&str> = items.split(" / ").collect(); v.sort(); format!("{ty}: {}", v.join(" / ")) } None => k }
}

fn library_free(report: &mut Value, src: &str) {
    let keep = |v: &Value| !crate::library_rule(src, v["type"].as_str().unwrap_or(""));
    let arr = |a: &mut Vec<Value>| a.retain(keep);
    if let Some(a) = report["violations"].as_array_mut() { arr(a) }
    if let Some(a) = report["unconnected_items"].as_array_mut() { arr(a) }
    if let Some(a) = report["schematic_parity"].as_array_mut() { arr(a) }
    if let Some(ss) = report["sheets"].as_array_mut() { for s in ss { if let Some(a) = s["violations"].as_array_mut() { arr(a) } } }
}

pub fn check_delta(before: &Value, after: &Value, touched: &[String]) -> Value {

    let mut was: std::collections::HashMap<String, usize> = std::collections::HashMap::new(); let mut was_total = 0usize;
    for f in findings(before) { *was.entry(finding_key(&f)).or_insert(0) += 1; was_total += 1 }
    let now = findings(after); let left = now.len(); let (mut new, mut elsewhere) = (vec![], vec![]);
    let on = |f: &str| touched.is_empty() || touched.iter().any(|t| f.contains(&format!("[{t}]")) || f.split(|c: char| !(c.is_alphanumeric() || c == '#' || c == '_')).any(|w| w == t));
    for f in now { match was.get_mut(&finding_key(&f)).filter(|c| **c > 0) { Some(c) => { *c -= 1; was_total -= 1 } None if on(&f) => new.push(f), None => elsewhere.push(f) } }
    let by = if after["sheets"].is_array() { "KiCad's ERC of the saved schematic" } else { "KiCad's DRC of the saved board, schematic parity included" };
    let mut o = json!({"by": by, "new": new.iter().take(12).collect::<Vec<_>>(), "left": left});
    if new.len() > 12 { o["more"] = json!(new.len() - 12) }
    if !elsewhere.is_empty() { o["elsewhere"] = json!({"count": elsewhere.len(), "first": elsewhere.iter().take(3).collect::<Vec<_>>(), "note": "on items this edit did not work on: a refill or the file's first save moves such findings about; they are this edit's only if its copper cut a pour there"}) }
    if was_total > 0 { o["gone"] = json!(was_total) }
    o
}

fn nm_of(v: &Value) -> f64 { match v { Value::String(s) => s.parse().unwrap_or(0.0), Value::Number(n) => n.as_f64().unwrap_or(0.0), _ => 0.0 } }

pub fn mm(v: &Value) -> f64 { (nm_of(v) / 1e6 * 1e6).round() / 1e6 }
pub fn nm(mm: f64) -> Value { json!(((mm * 1e6).round() as i64).to_string()) }
fn xy(v: &Value) -> Value { json!([mm(&v["x_nm"]), mm(&v["y_nm"])]) }
fn to_xy(x: f64, y: f64) -> Value { json!({"x_nm": nm(x), "y_nm": nm(y)}) }
fn pair(v: &Value) -> Option<(f64, f64)> { let a = v.as_array()?; Some((a.first()?.as_f64()?, a.get(1)?.as_f64()?)) }
fn point(v: &Value, what: &str) -> Result<Value, String> { pair(v).map(|(x, y)| to_xy(x, y)).ok_or(format!("{what} is [x, y] in mm")) }

pub fn layer_name(l: &str) -> String { l.strip_prefix("BL_").unwrap_or(l).replace('_', ".") }
pub fn layer_enum(l: &str) -> String { if l.starts_with("BL_") { l.into() } else { format!("BL_{}", l.replace('.', "_")) } }
fn text3(v: &Value) -> &str { v["text"]["text"]["text"].as_str().unwrap_or("") } // a board Field
fn text2(v: &Value) -> &str { v["text"]["text"].as_str().unwrap_or("") } // a schematic field, a label
fn lib_id(v: &Value) -> String { format!("{}:{}", v["library_nickname"].as_str().unwrap_or(""), v["entry_name"].as_str().unwrap_or("")) }
fn sso(v: &Value) -> i64 { v.as_str().and_then(|s| s.strip_prefix("SSO_")).and_then(|s| s.parse().ok()).unwrap_or(0) }

pub fn glob(pat: &str, s: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.chars().collect(), s.chars().collect());
    let (mut i, mut j, mut star, mut mark) = (0, 0, usize::MAX, 0);
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) { i += 1; j += 1 }
        else if i < p.len() && p[i] == '*' { star = i; mark = j; i += 1 }
        else if star != usize::MAX { i = star + 1; mark += 1; j = mark }
        else { return false }
    }
    while i < p.len() && p[i] == '*' { i += 1 }
    i == p.len()
}

pub fn kind_types(kind: &str) -> Option<(&'static [&'static str], bool)> {
    Some(match kind {
        "footprint" | "pad" => (&["KOT_PCB_FOOTPRINT"], true), "track" => (&["KOT_PCB_TRACE"], true), "arc" => (&["KOT_PCB_ARC"], true),
        "via" => (&["KOT_PCB_VIA"], true), "zone" => (&["KOT_PCB_ZONE"], true), "text" => (&["KOT_PCB_TEXT"], true), "shape" => (&["KOT_PCB_SHAPE"], true),
        "symbol" => (&["KOT_SCH_SYMBOL"], false), "wire" => (&["KOT_SCH_LINE"], false), "label" => (&["KOT_SCH_LABEL", "KOT_SCH_GLOBAL_LABEL", "KOT_SCH_HIER_LABEL"], false),
        "junction" => (&["KOT_SCH_JUNCTION"], false), "no_connect" => (&["KOT_SCH_NO_CONNECT"], false), "sheet" => (&["KOT_SCH_SHEET"], false),
        _ => return None,
    })
}
fn kind_types_for(kind: &str, board: bool) -> Option<(&'static [&'static str], bool)> {
    if kind == "text" && !board { Some((&["KOT_SCH_TEXT"], false)) } else { kind_types(kind) }
}
pub const KINDS: &str = "board: footprint, pad, track, arc, via, zone, text, shape, net; schematic: symbol, wire, label, text, junction, no_connect, sheet";

fn fields_of(kind: &str, raw: &Value) -> Value {
    let mut m = Map::new();
    if kind == "footprint" { for f in raw["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Field"))) { if !text3(f).is_empty() { m.insert(f["name"].as_str().unwrap_or("").into(), json!(text3(f))); } } }
    else { for f in raw["user_fields"].as_array().into_iter().flatten().chain([&raw["footprint_field"]]) { if !text2(f).is_empty() { m.insert(f["name"].as_str().unwrap_or("Footprint").into(), json!(text2(f))); } } }
    Value::Object(m)
}

pub fn row(kind: &str, raw: &Value, with_fields: bool) -> Value {
    let id = raw["id"]["value"].as_str().unwrap_or("");
    let mut r = match kind {
        "shape" | "text" => graphics::row(kind, raw),
        "footprint" => json!({"id": id, "ref": text3(&raw["reference_field"]), "value": text3(&raw["value_field"]), "at": xy(&raw["position"]), "rot": raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.0), "layer": layer_name(raw["layer"].as_str().unwrap_or(""))}),
        "track" | "arc" => json!({"id": id, "from": xy(&raw["start"]), "to": xy(&raw["end"]), "width": mm(&raw["width"]["value_nm"]), "layer": layer_name(raw["layer"].as_str().unwrap_or("")), "net": raw["net"]["name"].as_str().unwrap_or("")}),
        "via" => json!({"id": id, "at": xy(&raw["position"]), "size": mm(&raw["pad_stack"]["copper_layers"][0]["size"]["x_nm"]), "drill": mm(&raw["pad_stack"]["drill"]["diameter"]["x_nm"]), "net": raw["net"]["name"].as_str().unwrap_or("")}),
        "zone" => {
            let mut z = json!({"id": id, "name": raw["name"].as_str().unwrap_or(""), "net": raw["copper_settings"]["net"]["name"].as_str().unwrap_or(""), "layers": raw["layers"].as_array().into_iter().flatten().map(|l| layer_name(l.as_str().unwrap_or(""))).collect::<Vec<_>>(),
                "priority": raw["priority"].as_u64().unwrap_or(0), "clearance": mm(&raw["copper_settings"]["clearance"]["value_nm"]), "min_width": mm(&raw["copper_settings"]["min_thickness"]["value_nm"]),
                "corners": raw["outline"]["polygons"][0]["outline"]["nodes"].as_array().map_or(0, |n| n.len()), "type": raw["type"].as_str().unwrap_or("")});
            if raw["copper_settings"]["connection"].is_object() {
                let conn = &raw["copper_settings"]["connection"];
                z["pad_connection"] = json!(zone_conn_name(conn["zone_connection"].as_str().unwrap_or("")));
                z["thermal_gap"] = json!(mm(&conn["thermal_spokes"]["gap"]["value_nm"]));
                z["thermal_bridge_width"] = json!(mm(&conn["thermal_spokes"]["width"]["value_nm"]));
            }
            z
        }
        "symbol" => json!({"id": id, "ref": text2(&raw["reference_field"]), "value": text2(&raw["value_field"]), "at": xy(&raw["position"]), "rot": sso(&raw["transform"]["orientation"]), "lib": lib_id(if raw["lib_id"].is_object() { &raw["lib_id"] } else { &raw["definition"]["id"] }),
            "unit": raw["unit"]["unit"].as_u64().unwrap_or(1), "sheet": raw["path"]["path_human_readable"].as_str().unwrap_or("/")}),
        "wire" => json!({"id": id, "from": xy(&raw["start"]), "to": xy(&raw["end"]), "type": raw["type"].as_str().unwrap_or("")}),
        "label" => json!({"id": id, "text": text2(raw), "at": xy(&raw["position"]), "type": raw["@type"].as_str().unwrap_or("").rsplit('.').next().unwrap_or("")}),

        "sheet" => json!({"id": id, "name": text2(&raw["name_field"]), "file": text2(&raw["filename_field"]), "at": xy(&raw["position"]), "size": xy(&raw["size"]), "page": raw["page_number"].as_str().unwrap_or(""),
            "pins": raw["pins"].as_array().into_iter().flatten().map(|p| (text2(p).to_string(), xy(&p["position"]))).collect::<Map<String, Value>>(), "sheet": raw["path"]["path_human_readable"].as_str().unwrap_or("/")}),
        "junction" | "no_connect" => json!({"id": id, "at": xy(&raw["position"])}),
        _ => return raw.clone(),
    };
    if matches!(kind, "footprint" | "symbol") {
        attrs::enrich_item_attrs(kind, raw, &mut r);
        if with_fields {
            r["fields"] = fields_of(kind, raw);
            if kind == "footprint" && raw["definition"]["id"]["entry_name"].is_string() {
                r["lib"] = json!(lib_id(&raw["definition"]["id"]));
            }
        }
    }
    r
}

pub fn pad_rows(fp: &Value) -> Vec<Value> {
    let r = text3(&fp["reference_field"]);
    fp["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Pad")))
        .map(|p| { let st = &p["pad_stack"]; let c = &st["copper_layers"][0];
            let layer = if p["type"] == "PT_PTH" { "*.Cu".to_string() } else { st["layers"].as_array().into_iter().flatten().filter_map(|l| l.as_str()).find(|l| l.ends_with("_Cu")).map(layer_name).unwrap_or_default() };
            let mut row = json!({"id": p["id"]["value"].as_str().unwrap_or(""), "ref": r, "pad": p["number"].as_str().unwrap_or(""), "net": p["net"]["name"].as_str().unwrap_or(""), "at": xy(&p["position"]), "pin": p["symbol_pin"]["name"].as_str().unwrap_or("")});

            if c["size"].is_object() { row["size"] = json!([mm(&c["size"]["x_nm"]), mm(&c["size"]["y_nm"])]); row["rot"] = json!(st["angle"]["value_degrees"].as_f64().unwrap_or(0.0)); row["layer"] = json!(layer) }
            attrs::enrich_pad_row(p, &mut row);
            row }).collect()
}

fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-6 }

fn same(want: &Value, got: &Value) -> bool {
    match (want, got) {
        (Value::Array(w), Value::Array(g)) => w.len() == g.len() && w.iter().zip(g).all(|(x, y)| same(x, y)),
        (Value::Array(w), _) => w.iter().any(|x| same(x, got)),
        (_, Value::Array(g)) => g.iter().any(|y| same(want, y)),
        (Value::String(w), Value::String(g)) => glob(w, g),
        (Value::Number(w), Value::Number(g)) => close(w.as_f64().unwrap_or(0.0), g.as_f64().unwrap_or(1.0)),
        _ => want == got,
    }
}

pub fn matches(sel: &Value, row: &Value) -> bool {
    let Some(o) = sel.as_object() else { return true };
    o.iter().all(|(k, want)| match k.as_str() {
        "kind" | "fields" | "raw" | "limit" => true,
        "sheet" => row.get("sheet").map_or(true, |s| same(want, s) || want.as_str().is_some_and(|w| s.as_str().is_some_and(|s| s.trim_matches('/') == w.trim_matches('/')))),
        "near" => { let (Some((x, y)), r) = (pair(want), want[2].as_f64().unwrap_or(0.5)) else { return false };
            if row.get("shape_type").is_some() { return graphics::near(row, x, y, r) }

            match (pair(&row["from"]), pair(&row["to"])) {
                (Some((ax, ay)), Some((bx, by))) => { let (dx, dy) = (bx - ax, by - ay); let l2 = dx * dx + dy * dy; let t = if l2 == 0.0 { 0.0 } else { (((x - ax) * dx + (y - ay) * dy) / l2).clamp(0.0, 1.0) };
                    ((ax + t * dx - x).powi(2) + (ay + t * dy - y).powi(2)).sqrt() <= r + 1e-9 }
                _ => pair(&row["at"]).is_some_and(|(a, b)| ((a - x).powi(2) + (b - y).powi(2)).sqrt() <= r + 1e-9),
            } }
        "id" => same(want, &row["id"]),
        "layer" if want.as_str().is_some_and(|l| l.starts_with("BL_")) => same(&json!(layer_name(want.as_str().unwrap())), &row["layer"]),
        _ => match row.get(k) {
            Some(got) => same(want, got),
            None => attrs::default_attr_value(row, k).is_some_and(|d| same(want, &json!(d))),
        },
    })
}

fn board_field(name: &str, text: &str, fp: &Value) -> Value {
    let back = fp["layer"].as_str() == Some("BL_B_Cu");
    json!({"@type": format!("{BT}Field"), "name": name, "text": {"layer": if back { "BL_B_Fab" } else { "BL_F_Fab" }, "text": {"text": text, "position": fp["position"].clone(),
        "attributes": {"visible": false, "mirrored": back, "keep_upright": true, "size": {"x_nm": "1000000", "y_nm": "1000000"}, "stroke_width": {"value_nm": "150000"}}}}})
}
fn sch_field(name: &str, text: &str, sym: &Value) -> Value {
    json!({"name": name, "visible": false, "text": {"text": text, "position": sym["position"].clone(), "attributes": {"visible": false, "size": {"x_nm": "1270000", "y_nm": "1270000"}}}})
}

pub fn sym_field(raw: &mut Value, name: &str, t: &str) {
    let own = match name { "Footprint" => "footprint_field", "Datasheet" => "datasheet_field", "Description" => "description_field", _ => "" };
    if !own.is_empty() {
        if !raw[own].is_object() { raw[own] = json!({"name": name, "text": {"position": raw["position"].clone(), "attributes": {"visible": false, "size": {"x_nm": "1270000", "y_nm": "1270000"}}}}) }
        raw[own]["text"]["text"] = json!(t); return
    }
    let new = sch_field(name, t, raw);
    if !raw["user_fields"].is_array() { raw["user_fields"] = json!([]) }
    let fs = raw["user_fields"].as_array_mut().unwrap();
    match fs.iter_mut().find(|f| f["name"] == json!(name)) { Some(f) => f["text"]["text"] = json!(t), None => fs.push(new) }
}

pub fn sym_mirror(v: &Value) -> Result<(bool, bool), String> {
    match v["mirror"].as_str() { _ if v["mirror"].is_null() => Ok((false, false)), Some("") => Ok((false, false)), Some("x") => Ok((true, false)), Some("y") => Ok((false, true)), _ => Err(format!("symbol.mirror is \"x\" or \"y\", not {}", v["mirror"])) }
}

pub fn sym_pins(raw: &Value) -> Vec<(String, String, (f64, f64), (f64, f64))> {
    let (px, py) = (mm(&raw["position"]["x_nm"]), mm(&raw["position"]["y_nm"])); let (sn, cs) = (sso(&raw["transform"]["orientation"]) as f64).to_radians().sin_cos();
    let unit = raw["unit"]["unit"].as_u64().unwrap_or(1); let r3 = |v: f64| (v * 1e4).round() / 1e4;

    let (mx, my) = (raw["transform"]["mirror_x"].as_bool() == Some(true), raw["transform"]["mirror_y"].as_bool() == Some(true));
    let turn = |x: f64, y: f64| { let (x, y) = (if my { -x } else { x }, if mx { -y } else { y }); (x * cs + y * sn, -x * sn + y * cs) };
    raw["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["item"]["@type"].as_str().is_some_and(|t| t.ends_with(".SchematicPin")) && matches!(i["unit"]["unit"].as_u64(), None | Some(0)) | (i["unit"]["unit"].as_u64() == Some(unit))).map(|i| { let p = &i["item"];
        let (x, y) = turn(mm(&p["position"]["x_nm"]), mm(&p["position"]["y_nm"]));
        let o = match p["orientation"].as_str().unwrap_or("") { "SPO_UP" => (0.0, 1.0), "SPO_DOWN" => (0.0, -1.0), "SPO_LEFT" => (1.0, 0.0), _ => (-1.0, 0.0) }; let (ox, oy) = turn(o.0, o.1);
        (p["number"].as_str().unwrap_or("").to_string(), p["name"].as_str().unwrap_or("").to_string(), (r3(px + x), r3(py + y)), (ox.round(), oy.round())) }).collect()
}

pub fn hollow(raw: &Value) -> bool {
    let d = &raw["definition"]; if !d.is_object() { return false }
    !d["items"].as_array().into_iter().flatten().any(|i| { let it = if i["item"].is_object() { &i["item"] } else { i }; it["@type"].as_str().is_some_and(|t| !t.ends_with(".SchematicField")) })
}

fn fields_named(t: &Value) -> String {
    let d = &t["definition"]; let mut n: Vec<String> = d["items"].as_array().into_iter().flatten().filter_map(|i| { let it = if i["item"].is_object() { &i["item"] } else { i }; it["name"].as_str().map(str::to_string) }).collect();
    for k in ["reference_field", "value_field", "footprint_field", "datasheet_field", "description_field"] { if let Some(x) = d[k]["name"].as_str() { if !n.iter().any(|y| y == x) { n.push(x.into()) } } }
    if n.is_empty() { "none".into() } else { n.join(", ") }
}

pub const HOLLOW: &str = "Nothing was placed from it. KiCad gives a symbol of fields alone when its library could not give the symbol's body: for an HTTP library part that is a KiCad older than Backplane KiCad 10.99.0-bp.13.2, which built the part before its source symbol (its symbolIdStr, such as Device:R) had loaded and keeps it so for the rest of its session; bp.13.2 and later place the part whole. What works on such a KiCad: place the source symbol itself (add {symbol: {lib: \"Device:R\", ref, at, value, footprint, fields}}) with the part's fields. A symbol that is fields alone on purpose is placed with allow_empty: true.";

fn raw_by_lib(it: &Value) -> bool {
    it["@type"].as_str().is_some_and(|t| t.ends_with(".SchematicSymbolInstance")) && it["definition"]["id"]["entry_name"].is_string() && it["definition"]["items"].as_array().map_or(true, |a| a.is_empty())
}

pub fn carry_fields(raw: &mut Value, to: (f64, f64), rot: f64) {
    let (fx, fy) = (nm_of(&raw["position"]["x_nm"]), nm_of(&raw["position"]["y_nm"]));
    let (s, c) = (rot - raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.0)).to_radians().sin_cos();
    let (s, c) = (if s.abs() < 1e-12 { 0.0 } else { s }, if c.abs() < 1e-12 { 0.0 } else { c });
    let m = |f: &mut Value| { let p = &f["text"]["text"]["position"]; if !p.is_object() { return }
        let (x, y) = (nm_of(&p["x_nm"]) - fx, nm_of(&p["y_nm"]) - fy);
        f["text"]["text"]["position"] = json!({"x_nm": ((to.0 * 1e6 + x * c + y * s).round() as i64).to_string(), "y_nm": ((to.1 * 1e6 - x * s + y * c).round() as i64).to_string()}) };
    let own: Vec<String> = raw.as_object().into_iter().flat_map(|o| o.keys()).filter(|k| k.ends_with("_field")).cloned().collect();
    for k in own { m(&mut raw[k.as_str()]) }
    for f in raw["definition"]["items"].as_array_mut().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Field"))) { m(f) }
}

pub fn apply(kind: &str, raw: &mut Value, with: &Value) -> Result<bool, String> {
    if matches!(kind, "shape" | "text") { graphics::apply(kind, raw, with)?; return Ok(false) }
    let Some(o) = with.as_object() else { return Err("with is an object of row keys".into()) };
    if kind == "zone" {
        validate_zone_objects(raw, "zone")?;
        if let Some(patch) = o.get("raw") { validate_zone_objects(patch, "zone.raw")? }
        for group in [&["thermal_bridge_width", "thermal_spoke_width", "thermal_width"][..],
            &["pad_connection", "connection", "zone_connection"], &["min_width", "min_thickness"]] {
            if group.iter().filter(|k| o.contains_key(**k)).count() > 1 {
                return Err(format!("give only one zone setting from {}", group.join(", ")));
            }
        }
    }
    let mut body = false;

    if kind == "footprint" && (o.contains_key("at") || o.contains_key("rot")) {
        let to = match o.get("at") { Some(v) => pair(v).ok_or("at is [x, y] in mm")?, None => (mm(&raw["position"]["x_nm"]), mm(&raw["position"]["y_nm"])) };
        let rot = match o.get("rot") { Some(v) => v.as_f64().ok_or("rot is a number (mm or degrees)")?, None => raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.0) };
        carry_fields(raw, to, rot); raw["position"] = to_xy(to.0, to.1); raw["orientation"] = json!({"value_degrees": rot});
    }
    for (k, v) in o {
        let s = || v.as_str().map(str::to_string).ok_or(format!("{k} is text"));
        let n = || v.as_f64().ok_or(format!("{k} is a number (mm or degrees)"));
        match (kind, k.as_str()) {
            (_, "raw") => merge(raw, v),
            ("footprint", "ref") => raw["reference_field"]["text"]["text"]["text"] = json!(s()?),
            ("footprint", "value") => raw["value_field"]["text"]["text"]["text"] = json!(s()?),
            ("symbol", "at") => { let to = pair(v).ok_or("at is [x, y] in mm")?; let (dx, dy) = (to.0 - mm(&raw["position"]["x_nm"]), to.1 - mm(&raw["position"]["y_nm"]));

                let shift = |f: &mut Value| if f["text"]["position"].is_object() { let p = &f["text"]["position"]; f["text"]["position"] = to_xy(mm(&p["x_nm"]) + dx, mm(&p["y_nm"]) + dy) };
                for k in ["reference_field", "value_field", "footprint_field", "datasheet_field", "description_field"] { shift(&mut raw[k]) }
                for f in raw["user_fields"].as_array_mut().into_iter().flatten() { shift(f) }
                raw["position"] = to_xy(to.0, to.1) }
            ("footprint" | "via" | "label" | "junction" | "no_connect", "at") => raw["position"] = point(v, "at")?,
            ("footprint", "rot") => raw["orientation"] = json!({"value_degrees": n()?}),
            ("footprint", "locked") => raw["locked"] = json!(if v.as_bool().unwrap_or(false) { "LS_LOCKED" } else { "LS_UNLOCKED" }),
            ("footprint", "fields") => { body = true;
                for (name, t) in v.as_object().ok_or("fields is {name: text}")? {
                    let t = t.as_str().ok_or("a field's value is text")?; let new = board_field(name, t, raw);
                    let items = raw["definition"]["items"].as_array_mut().ok_or("the footprint has no body")?;
                    match items.iter_mut().find(|i| i["@type"].as_str().is_some_and(|x| x.ends_with(".Field")) && i["name"] == json!(name)) { Some(f) => f["text"]["text"]["text"] = json!(t), None => items.push(new) }
                } }
            ("track" | "arc" | "wire", "from") => raw["start"] = point(v, "from")?,
            ("track" | "arc" | "wire", "to") => raw["end"] = point(v, "to")?,
            ("track" | "arc", "width") => raw["width"] = json!({"value_nm": nm(n()?)}),
            ("track" | "arc", "layer") => raw["layer"] = json!(layer_enum(&s()?)),
            ("track" | "arc" | "via", "net") => raw["net"] = json!({"name": s()?}),
            ("via", "size") => { let d = to_xy(n()?, n()?); for l in raw["pad_stack"]["copper_layers"].as_array_mut().into_iter().flatten() { l["size"] = d.clone() } }
            ("via", "drill") => raw["pad_stack"]["drill"]["diameter"] = to_xy(n()?, n()?),
            ("zone", "name") => raw["name"] = json!(s()?),
            ("zone", key) if raw["type"] == "ZT_RULE_AREA" && !matches!(key, "layers" | "priority") => return Err(format!("a keepout cannot have {key}")),
            ("zone", "net") => raw["copper_settings"]["net"] = json!({"name": s()?}),
            ("zone", "priority") => raw["priority"] = json!(v.as_u64().filter(|p| *p <= u32::MAX as u64).ok_or("zone.priority must be an unsigned integer")?),
            ("zone", "clearance") => raw["copper_settings"]["clearance"] = json!({"value_nm": nm(zone_dimension(k, v)?)}),
            ("zone", "min_width" | "min_thickness") => raw["copper_settings"]["min_thickness"] = json!({"value_nm": nm(zone_dimension(k, v)?)}),
            ("zone", "pad_connection" | "connection" | "zone_connection") => raw["copper_settings"]["connection"]["zone_connection"] = json!(zone_conn_enum(&s()?)?),
            ("zone", "thermal_gap") => raw["copper_settings"]["connection"]["thermal_spokes"]["gap"] = json!({"value_nm": nm(zone_dimension(k, v)?)}),
            ("zone", "thermal_bridge_width" | "thermal_spoke_width" | "thermal_width") => raw["copper_settings"]["connection"]["thermal_spokes"]["width"] = json!({"value_nm": nm(zone_dimension(k, v)?)}),
            ("zone", "thermal_angle") => return Err("KiCad does not apply thermal_angle to zones".into()),
            ("zone", "layers") => raw["layers"] = json!(zone_layers(v)?),
            ("symbol", "ref") => raw["reference_field"]["text"]["text"] = json!(s()?),
            ("symbol", "value") => raw["value_field"]["text"]["text"] = json!(s()?),
            ("symbol", "rot") => raw["transform"]["orientation"] = json!(format!("SSO_{}", n()? as i64)),
            ("symbol", "fields") => for (name, t) in v.as_object().ok_or("fields is {name: text}")? { sym_field(raw, name, t.as_str().ok_or("a field's value is text")?) },
            ("symbol", "footprint") => sym_field(raw, "Footprint", &s()?),
            ("label", "text") => raw["text"]["text"] = json!(s()?),
            _ if attrs::apply_item_attr(kind, raw, k, v)? => {}
            _ => return Err(format!("{kind} has no settable `{k}` (its row's keys, or raw: {{...}} merged into KiCad's own item)")),
        }
    }
    Ok(body)
}

pub fn merge(into: &mut Value, from: &Value) {
    match (into.as_object_mut(), from.as_object()) {
        (Some(a), Some(b)) => for (k, v) in b { merge(a.entry(k.clone()).or_insert(Value::Null), v) },
        _ => *into = from.clone(),
    }
}

fn fillable(z: &Value) -> bool { matches!(z["type"].as_str().unwrap_or(""), "ZT_COPPER" | "ZT_TEARDROP") }

fn pour_layer(layer: &Value) -> bool {
    layer.as_str().is_some_and(|l| l.ends_with("_Cu") || matches!(l, "BL_Edge_Cuts" | "BL_Margin"))
}

fn affects_pours(kind: &str, raw: &Value) -> bool {
    match kind {
        "track" | "arc" | "via" | "footprint" | "zone" => true,

        _ => pour_layer(&raw["layer"]),
    }
}

fn slim(kind: &str, mut raw: Value, body: bool) -> Value {
    if let Some(o) = raw.as_object_mut() {
        if kind == "zone" {

            o.remove("filled");
            o.remove("filled_polygons");
        }
        if (kind == "footprint" && !body) || kind == "symbol" { o.remove("definition"); }
    }
    raw
}

pub fn build(item: &Value) -> Result<Vec<Value>, String> { build_for(item, true) }
fn build_for(item: &Value, board: bool) -> Result<Vec<Value>, String> {
    if item["@type"].is_string() { return Ok(vec![item.clone()]) }
    if item["sheet"].is_object() { return Ok(vec![build_sheet(&item["sheet"])?]) }
    let Some((k, v)) = item.as_object().and_then(|o| o.iter().find(|(k, _)| k.as_str() != "sheet")) else { return Err("an item to add is {track|via|zone|shape|text|wire|label|junction|no_connect|symbol|sheet: ...} or KiCad's own item with @type".into()) };
    let text = |key: &str| v[key].as_str().unwrap_or("").to_string();
    Ok(match k.as_str() {
        "shape" | "text" => vec![graphics::build(k, v, board)?],
        "track" => vec![json!({"@type": format!("{BT}Track"), "start": point(&v["from"], "from")?, "end": point(&v["to"], "to")?, "width": {"value_nm": nm(v["width"].as_f64().ok_or("track.width in mm")?)},
            "layer": layer_enum(v["layer"].as_str().ok_or("track.layer, e.g. F.Cu")?), "net": {"name": text("net")}})],
        "via" => { let (size, drill) = (v["size"].as_f64().ok_or("via.size in mm")?, v["drill"].as_f64().ok_or("via.drill in mm")?);
            let ls: Vec<String> = v["layers"].as_array().map(|a| a.iter().map(|l| layer_enum(l.as_str().unwrap_or(""))).collect()).unwrap_or_else(|| vec!["BL_F_Cu".into(), "BL_B_Cu".into()]);
            vec![json!({"@type": format!("{BT}Via"), "position": point(&v["at"], "at")?, "type": if v["layers"].is_array() { "VT_BLIND_BURIED" } else { "VT_THROUGH" }, "net": {"name": text("net")},
                "pad_stack": {"type": "PST_NORMAL", "layers": ls, "drill": {"start_layer": ls[0], "end_layer": ls[ls.len() - 1], "diameter": to_xy(drill, drill), "shape": "DS_CIRCLE"}, "copper_layers": [{"layer": "BL_F_Cu", "shape": "PSS_CIRCLE", "size": to_xy(size, size)}]}})] }
        "wire" => { let pts = v.as_array().ok_or("wire is [[x, y], [x, y], ...]")?; if pts.len() < 2 { return Err("a wire has two points or more".into()) }
            pts.windows(2).map(|w| Ok(json!({"@type": format!("{ST}SchematicLine"), "type": "SLT_WIRE", "start": point(&w[0], "a wire point")?, "end": point(&w[1], "a wire point")?}))).collect::<Result<Vec<_>, String>>()? }
        "label" => { let ty = match v["type"].as_str().unwrap_or("local") { "global" => "GlobalLabel", "hier" | "hierarchical" => "HierarchicalLabel", _ => "LocalLabel" }; let at = point(&v["at"], "at")?;
            let mut l = json!({"@type": format!("{ST}{ty}"), "position": at, "text": {"position": at, "text": text("text"), "attributes": {"size": {"x_nm": "1270000", "y_nm": "1270000"}}}});

            if let Some(d) = v["dir"].as_str() { l["spin_style"] = json!(match d { "left" => "SLSS_LEFT", "right" => "SLSS_RIGHT", "up" | "top" => "SLSS_UP", "down" | "bottom" => "SLSS_BOTTOM", o => return Err(format!("label.dir is left, right, up or down, not `{o}`")) }) }
            vec![l] }
        "junction" => vec![json!({"@type": format!("{ST}Junction"), "position": point(v, "junction")?})],
        "no_connect" => vec![json!({"@type": format!("{ST}NoConnectMarker"), "position": point(v, "no_connect")?})],
        "symbol" => { let lib = text("lib"); let (nick, entry) = lib.split_once(':').ok_or("symbol.lib is Library:Symbol")?; let id = json!({"library_nickname": nick, "entry_name": entry});
            let mut s = json!({"@type": format!("{ST}SchematicSymbolInstance"), "position": point(&v["at"], "at")?, "definition": {"id": id}, "lib_id": id, "unit": {"unit": v["unit"].as_u64().unwrap_or(1)},
                "transform": {"orientation": format!("SSO_{}", v["rot"].as_i64().unwrap_or(0))}, "reference_field": {"name": "Reference", "text": {"text": text("ref")}}});
            let (mx, my) = sym_mirror(v)?; if mx { s["transform"]["mirror_x"] = json!(true) } if my { s["transform"]["mirror_y"] = json!(true) }
            if v["value"].is_string() { s["value_field"] = json!({"name": "Value", "text": {"text": text("value")}}) }
            let mut fs: Vec<Value> = v["fields"].as_object().into_iter().flatten().map(|(n, t)| sch_field(n, t.as_str().unwrap_or(""), &s)).collect();
            if let Some(f) = v["footprint"].as_str() { fs.retain(|x| x["name"] != "Footprint"); fs.push(sch_field("Footprint", f, &s)) }
            if !fs.is_empty() { s["user_fields"] = json!(fs) }
            attrs::apply_symbol_attrs_from_spec(&mut s, v)?;
            vec![s] }
        "zone" => {
            if v.get("outline").is_some() && v.get("corners").is_some() { return Err("give either zone.outline or zone.corners".into()) }
            let pts = v.get("outline").or_else(|| v.get("corners")).and_then(Value::as_array)
                .ok_or("zone.outline (alias corners) is [[x, y], ...] in mm (at least 3 points)")?;
            if v.get("teardrop").is_some() { return Err("zone.teardrop is unsupported. Use set on a pad for teardrops".into()) }
            if pts.len() < 3 { return Err("zone.outline needs at least 3 points".into()) }
            let mut nodes = Vec::new();
            for pt in pts {
                let (x, y) = pair(pt).ok_or("zone.outline point is [x, y] in mm")?;
                if pt.as_array().unwrap().len() != 2 || x.abs().max(y.abs()) * 1e6 > i32::MAX as f64 { return Err("invalid zone.outline point".into()) }
                nodes.push(json!({"point": to_xy(x, y)}));
            }
            if nodes.first() == nodes.last() { nodes.pop(); }
            if nodes.len() < 3 || nodes.windows(2).any(|w| w[0] == w[1]) { return Err("zone.outline needs distinct corners".into()) }
            let ls = match (v.get("layer"), v.get("layers")) {
                (Some(_), Some(_)) => return Err("give either zone.layer or zone.layers".into()),
                (_, Some(ls)) => zone_layers(ls)?,
                (Some(l), _) => zone_layers(&json!([l]))?,
                _ => vec!["BL_F_Cu".to_string()],
            };
            let mut settings = v.as_object().unwrap().clone();
            settings.retain(|k, _| !matches!(k.as_str(), "layer" | "layers" | "outline" | "corners"));
            let keepout = zone_keepout(&mut settings)?;
            if settings.contains_key("raw") { return Err("use @type for raw zone creation".into()) }
            let mut z = json!({
                "@type": format!("{BT}Zone"),
                "layers": ls,
                "outline": {"polygons": [{"outline": {"nodes": nodes, "closed": true}}]},
            });
            if let Some(flags) = keepout {
                if settings.keys().any(|k| !matches!(k.as_str(), "name" | "priority")) { return Err("a keepout cannot have copper settings".into()) }
                z["type"] = json!("ZT_RULE_AREA");
                z["rule_area_settings"] = flags;
            } else {
                let clearance = v["clearance"].as_f64().unwrap_or(0.2);
                let min = v["min_thickness"].as_f64().or_else(|| v["min_width"].as_f64()).unwrap_or(0.2);
                z["type"] = json!("ZT_COPPER");
                z["copper_settings"] = json!({
                    "fill_mode": "ZFM_SOLID", "island_mode": "IRM_ALWAYS", "corner_smoothing": "ZCSM_NONE",
                    "clearance": {"value_nm": nm(clearance)}, "min_thickness": {"value_nm": nm(min)},
                    "connection": {"zone_connection": "ZCS_THERMAL", "thermal_spokes": {
                        "gap": {"value_nm": nm(clearance.max(0.25))}, "width": {"value_nm": nm(min.max(0.25))}
                    }}
                });
            }
            apply("zone", &mut z, &Value::Object(settings))?;
            vec![z]
        }
        other => return Err(format!("cannot add `{other}`: track, via, zone, shape, text, wire, label, junction, no_connect, symbol, sheet, or KiCad's own item with @type")),
    })
}

pub fn missing(path: &str, pro: &str) -> String {
    let name = path.rsplit('/').next().unwrap_or(path);
    let root = pro.strip_suffix(".kicad_pro").map(|p| format!("{p}.kicad_sch"));
    match root.filter(|r| name.ends_with(".kicad_sch") && r != path) {
        Some(r) => format!("{name} does not exist. Its folder is the project {}: {}", pro.rsplit('/').next().unwrap_or(pro), super::knew::sheet_way(&r)),
        None => format!("{name} does not exist. To make it, send the call with create: true (or create: {{paper: \"A3\", title: \"...\"}}; a board also takes layers, thickness and size: [w, h]): the new file, and its project file when the folder has none, are written and the ops run on it in the same call. Nothing was changed"),
    }
}

pub const NEW_SHEETS: &str = "each new sheet's file is written at this call's save; draw in one with sheet: \"its name\" on an op, and give every sheet pin a hierarchical label of the same text inside it ({label: {text, at, type: \"hier\"}})";

pub const SHEET_KEYS: &[&str] = &["name", "file", "at", "size", "pins", "page", "parent", "paper", "portrait", "title", "date", "rev", "company", "comments"];

pub fn build_sheet(v: &Value) -> Result<Value, String> {
    let name = v["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("sheet.name is the new sheet's name")?;
    if name.contains('/') { return Err("sheet.name has no `/` (it is one step of the sheet's path)".into()) }
    let file = v["file"].as_str().unwrap_or("");
    let (x, y) = pair(&v["at"]).ok_or("sheet.at is the top left corner [x, y] in mm")?;
    let pins: &[Value] = match &v["pins"] { Value::Null => &[], Value::Array(a) => a, _ => return Err("sheet.pins is a list of {name, side, type}".into()) };
    let side_of = |p: &Value| -> Result<usize, String> { match p["side"].as_str().unwrap_or("left") { "left" => Ok(0), "right" => Ok(1), "top" => Ok(2), "bottom" => Ok(3), o => Err(format!("a sheet pin's side is left, right, top or bottom, not `{o}`")) } };
    let mut count = [0usize; 4]; for p in pins { count[side_of(p)?] += 1 }

    let fit = |n: usize| (n as f64 + 1.0) * 2.54;
    let (w, h) = match &v["size"] { Value::Null => (fit(count[2].max(count[3])).max(25.4), fit(count[0].max(count[1])).max(10.16)), s => pair(s).filter(|(w, h)| *w >= 2.54 && *h >= 2.54).ok_or("sheet.size is [width, height] in mm, each 2.54 or more")? };
    if fit(count[0].max(count[1])) > h + 1e-6 || fit(count[2].max(count[3])) > w + 1e-6 { return Err(format!("the sheet's box ({w} x {h} mm) is too small for its pins at 2.54 mm each: {} down a side need {} mm, {} along one {} mm (leave size out and it is made to fit)", count[0].max(count[1]), fit(count[0].max(count[1])), count[2].max(count[3]), fit(count[2].max(count[3])))) }
    let size = json!({"x_nm": "1270000", "y_nm": "1270000"});
    let field = |n: &str, t: &str, at: (f64, f64), va: &str| json!({"name": n, "visible": true, "text": {"text": t, "position": to_xy(at.0, at.1), "attributes": {"size": size, "horizontal_alignment": "HA_LEFT", "vertical_alignment": va}}});
    let mut next = [0usize; 4]; let mut ps = vec![]; let mut seen: Vec<&str> = vec![];
    for p in pins {
        let n = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty()).ok_or("a sheet pin has a name (its hierarchical label's text in the sheet)")?;
        if seen.contains(&n) { return Err(format!("two sheet pins are named `{n}`")) } seen.push(n);
        let s = side_of(p)?; next[s] += 1; let k = next[s] as f64 * 2.54;
        let at = match pair(&p["at"]) { Some(a) => a, None if !p["at"].is_null() => return Err("a sheet pin's at is [x, y] in mm".into()), None => match s { 0 => (x, y + k), 1 => (x + w, y + k), 2 => (x + k, y), _ => (x + k, y + h) } };
        let shape = match p["type"].as_str().unwrap_or("input") { "input" => "SLSH_INPUT", "output" => "SLSH_OUTPUT", "bidirectional" | "bidi" => "SLSH_BIDI", "tri_state" | "tristate" => "SLSH_TRISTATE", "passive" => "SLSH_PASSIVE", o => return Err(format!("a sheet pin's type is input, output, bidirectional, tri_state or passive, not `{o}`")) };

        ps.push(json!({"position": to_xy(at.0, at.1), "text": {"text": n, "position": to_xy(at.0, at.1), "attributes": {"size": size}}, "shape": shape,
            "side": (["SHS_LEFT", "SHS_RIGHT", "SHS_TOP", "SHS_BOTTOM"][s]), "spin_style": (["SLSS_RIGHT", "SLSS_LEFT", "SLSS_BOTTOM", "SLSS_UP"][s])}));
    }
    let mut s = json!({"@type": format!("{ST}SheetSymbol"), "position": to_xy(x, y), "size": to_xy(w, h), "name_field": field("Sheetname", name, (x, y - 0.7116), "VA_BOTTOM"), "filename_field": field("Sheetfile", file, (x, y + h + 0.5846), "VA_TOP"), "pins": ps});
    if let Some(p) = v["page"].as_str() { s["page_number"] = json!(p) } else if let Some(p) = v["page"].as_u64() { s["page_number"] = json!(p.to_string()) }
    Ok(s)
}

pub fn sheet_file(dir: &str, file: &str) -> Result<(String, String), String> {
    let f = file.trim().replace('\\', "/");
    if f.is_empty() { return Err("sheet.file is the new sheet's file, e.g. \"power.kicad_sch\"".into()) }
    if !f.ends_with(".kicad_sch") || f.ends_with("/.kicad_sch") || f == ".kicad_sch" { return Err(format!("sheet.file `{file}` must be a .kicad_sch file name")) }
    if f.starts_with('/') || f.as_bytes().get(1) == Some(&b':') || f.split('/').any(|c| c == ".." || c.is_empty() || c == ".") || f.contains(['$', '{']) { return Err(format!("sheet.file `{file}` is a plain path below the schematic's folder (power.kicad_sch, sheets/power.kicad_sch): no `..`, no absolute path, no variables")) }
    if f.contains([':', '%']) || f.chars().any(char::is_control) { return Err("Invalid sheet name".into()) }
    Ok((f.clone(), format!("{}/{f}", dir.trim_end_matches('/'))))
}

pub fn sheet_exists(file: &str) -> String {
    format!("{file} already exists, and a new sheet is never pointed at an existing file: KiCad would attach an empty sheet to that name and the save would overwrite the file. Nothing was changed. Give the new sheet a file name that is free; a sheet that is already in the schematic is edited with sheet: \"its name\" on an op; a second copy of an existing sheet is placed by the person in KiCad")
}

pub fn placed(template: &Value, v: &Value) -> Value {
    let mut s = template.clone();
    if let Some(o) = s.as_object_mut() { o.remove("id"); o.remove("path"); }

    if let Some(r) = v["ref"].as_str() { s["reference_field"]["text"]["text"] = json!(r) }
    if let Some(x) = v["value"].as_str() { s["value_field"]["text"]["text"] = json!(x) }
    for (n, t) in v["fields"].as_object().into_iter().flatten() { sym_field(&mut s, n, t.as_str().unwrap_or("")) }
    if let Some(f) = v["footprint"].as_str() { sym_field(&mut s, "Footprint", f) }
    let _ = attrs::apply_symbol_attrs_from_spec(&mut s, v);
    s
}

pub fn netclass_msgs(v: &Value, project: &Value) -> Result<Vec<(String, Value)>, String> {
    let name = v["name"].as_str().ok_or("netclass.name")?; let mut board = Map::new();
    for (k, raw) in [("clearance", "clearance"), ("track_width", "track_width"), ("diff_pair_width", "diff_pair_track_width"), ("diff_pair_gap", "diff_pair_gap"), ("diff_pair_via_gap", "diff_pair_via_gap")] {
        if let Some(x) = v[k].as_f64() { board.insert(raw.into(), json!({"value_nm": nm(x)})); }
    }
    if let (Some(d), Some(h)) = (v["via_diameter"].as_f64(), v["via_drill"].as_f64()) { board.insert("via_stack".into(), json!({"drill": {"diameter": to_xy(h, h)}, "copper_layers": [{"layer": "BL_F_Cu", "shape": "PSS_CIRCLE", "size": to_xy(d, d)}]})); }
    let mut out = vec![];
    if !board.is_empty() || v["patterns"].is_null() { out.push((format!("{C}SetNetClasses"), json!({"project": project, "merge_mode": "MMM_MERGE", "net_classes": [{"name": name, "type": "NCT_EXPLICIT", "board": board}]}))) }
    if let Some(ps) = v["patterns"].as_array() {
        out.push((format!("{C}SetNetClassAssignments"), json!({"project": project, "merge_mode": "MMM_MERGE", "pattern_assignments": ps.iter().map(|p| json!({"pattern": p, "netclass": name})).collect::<Vec<_>>()})));
    }
    Ok(out)
}

pub fn netclass_row(name: &Value, classes: &Value, assignments: &Value) -> Value {
    let mut r = json!({"name": name});
    if let Some(c) = classes["net_classes"].as_array().into_iter().flatten().find(|c| c["name"] == *name) {
        for (k, raw) in [("clearance", "clearance"), ("track_width", "track_width"), ("diff_pair_width", "diff_pair_track_width"), ("diff_pair_gap", "diff_pair_gap"), ("diff_pair_via_gap", "diff_pair_via_gap")] {
            if c["board"][raw].is_object() { r[k] = json!(mm(&c["board"][raw]["value_nm"])) }
        }
    }
    r["patterns"] = json!(assignments["pattern_assignments"].as_array().into_iter().flatten().filter(|a| a["netclass"] == *name).map(|a| a["pattern"].clone()).collect::<Vec<_>>());
    r
}

pub fn rule_msg(v: &Value) -> Result<Value, String> {
    let mut r = json!({"name": v["name"].as_str().ok_or("rule.name")?, "condition": v["condition"].as_str().unwrap_or("")});
    let mut cs = vec![];
    for c in v["constraints"].as_array().ok_or("rule.constraints is a list of {type, min|opt|max}")? {
        if c["type"].as_str().is_some_and(|t| t.starts_with("CRCT_")) { cs.push(c.clone()); continue }
        let ty = c["type"].as_str().ok_or("a constraint's type, e.g. clearance")?; let mut num = Map::new();

        let plain = matches!(ty, "via_count" | "min_resolved_spokes" | "solder_paste_rel_margin" | "hole_aspect_ratio" | "microvia_stack_depth" | "track_angle");
        for k in ["min", "opt", "max"] { if let Some(x) = c[k].as_f64() { num.insert(k.into(), json!(if plain { x.round() as i64 } else { (x * 1e6).round() as i64 })); } }
        cs.push(json!({"type": format!("CRCT_{}", ty.to_uppercase()), "numeric": num}));
    }
    r["constraints"] = json!(cs);
    if let Some(l) = v["layer"].as_str() { r["single_layer"] = json!(layer_enum(l)) }
    if let Some(s) = v["severity"].as_str() { r["severity"] = json!(format!("RS_{}", s.to_uppercase())) }
    Ok(r)
}

pub fn lib_type_enum(s: &str) -> Result<&'static str, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "symbol" | "symbols" | "sym" | "lt_symbol" => Ok("LT_SYMBOL"),
        "footprint" | "footprints" | "fp" | "lt_footprint" => Ok("LT_FOOTPRINT"),
        "design_block" | "design_blocks" | "designblock" | "lt_design_block" => Ok("LT_DESIGN_BLOCK"),
        _ => Err(format!("unknown library type `{s}` (use symbol, footprint, or design_block)")),
    }
}

pub fn lib_scope_enum(s: &str) -> Result<&'static str, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "project" | "lts_project" => Ok("LTS_PROJECT"),
        "global" | "lts_global" => Ok("LTS_GLOBAL"),
        _ => Err(format!("unknown library scope `{s}` (use project or global)")),
    }
}

fn kept_outside(ops: &[Value], applied: &[usize], path: &str) -> Vec<String> {
    let dru = format!("{}.kicad_dru", std::path::Path::new(path).file_stem().and_then(|s| s.to_str()).unwrap_or("the board's"));
    applied.iter().map(|&i| match verb(&ops[i]) {
        "ipc" => format!("ipc {} (op {})", ops[i]["ipc"]["type"].as_str().unwrap_or(""), i + 1),
        "rule" => format!("rule (written to {dru})"),
        "netclass" => "netclass (in the project's net classes)".to_string(),
        "lib_table" => "lib_table (in the library table)".to_string(),
        "stackup" => "stackup (in the open board)".to_string(),
        v @ ("lib_save" | "lib_import") => format!("{v} (in the project library)"),
        v @ ("refill" | "import_netlist" | "page_settings" | "title_block") => format!("{v} (in the open document)"),
        v => v.to_string(),
    }).collect()
}

pub fn reload_library_msg(v: &Value, board: bool) -> Result<(String, Value), String> {
    let default_lt = if board { "LT_FOOTPRINT" } else { "LT_SYMBOL" };
    match v {
        Value::Bool(true) => Ok((format!("{C}LoadAllLibraries"), json!({}))),
        Value::Bool(false) => Err("reload_library takes true, \"all\", a library nickname (or list), or {type?, scope?, nickname?, all?}".into()),
        Value::String(s) if s.eq_ignore_ascii_case("all") => Ok((format!("{C}LoadAllLibraries"), json!({}))),
        Value::String(s) if !s.trim().is_empty() => Ok((format!("{C}ReloadLibrary"), json!({"type": default_lt, "scope": "LTS_PROJECT", "nickname": [s.trim()] }))),
        Value::Array(a) => {
            let nicks: Vec<String> = a.iter().map(|x| x.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| "reload_library list entries must be non-empty library nicknames".to_string())).collect::<Result<_, _>>()?;
            if nicks.is_empty() { return Err("reload_library list cannot be empty".into()) }
            Ok((format!("{C}ReloadLibrary"), json!({"type": default_lt, "scope": "LTS_PROJECT", "nickname": nicks})))
        }
        Value::Object(o) => {
            if o.get("all").and_then(Value::as_bool) == Some(true) {
                let mut msg = Map::new();
                if let Some(t) = o.get("type").or_else(|| o.get("kind")) {
                    let types: Vec<&'static str> = match t {
                        Value::String(s) if s.eq_ignore_ascii_case("all") => vec!["LT_SYMBOL", "LT_FOOTPRINT"],
                        Value::String(s) => vec![lib_type_enum(s)?],
                        Value::Array(a) => a.iter().map(|x| lib_type_enum(x.as_str().unwrap_or(""))).collect::<Result<_, _>>()?,
                        _ => return Err("reload_library.type is symbol, footprint, design_block, all, or a list".into()),
                    };
                    msg.insert("type".into(), json!(types));
                }
                return Ok((format!("{C}LoadAllLibraries"), Value::Object(msg)));
            }
            let lt = match o.get("type").or_else(|| o.get("kind")) {
                Some(Value::String(s)) => lib_type_enum(s)?,
                Some(_) => return Err("reload_library.type is symbol, footprint, or design_block".into()),
                None => default_lt,
            };
            let scope = match o.get("scope") {
                Some(Value::String(s)) => lib_scope_enum(s)?,
                Some(_) => return Err("reload_library.scope is project or global".into()),
                None => "LTS_PROJECT",
            };
            let mut msg = json!({"type": lt, "scope": scope});
            if let Some(n) = o.get("nickname").or_else(|| o.get("nicknames")).or_else(|| o.get("name")) {
                let nicks: Vec<String> = match n {
                    Value::String(s) if !s.trim().is_empty() => vec![s.trim().to_string()],
                    Value::Array(a) => a.iter().map(|x| x.as_str().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or_else(|| "reload_library.nickname entries must be non-empty strings".to_string())).collect::<Result<_, _>>()?,
                    _ => return Err("reload_library.nickname is a string or list of strings".into()),
                };
                if !nicks.is_empty() { msg["nickname"] = json!(nicks); }
            }
            Ok((format!("{C}ReloadLibrary"), msg))
        }
        _ => Err("reload_library takes true, \"all\", a library nickname (or list), or {type?, scope?, nickname?, all?}".into()),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImportNetlistSpec {
    pub schematic: Option<String>,
    pub netlist: Option<String>,
    pub dry_run: bool,
    pub match_mode: Option<&'static str>,
    pub delete_extra_footprints: Option<bool>,
    pub update_footprints: Option<bool>,
    pub transfer_groups: Option<bool>,
    pub override_locks: Option<bool>,
}

pub fn import_netlist_spec(v: &Value, board_path: &str) -> Result<ImportNetlistSpec, String> {
    let default_sch = || -> Result<String, String> {
        board_path.strip_suffix(".kicad_pcb").map(|stem| format!("{stem}.kicad_sch"))
            .ok_or_else(|| "import_netlist is for a board (.kicad_pcb)".to_string())
    };
    let mut spec = ImportNetlistSpec {
        schematic: None, netlist: None, dry_run: false, match_mode: None,
        delete_extra_footprints: None, update_footprints: None, transfer_groups: None, override_locks: None,
    };
    match v {
        Value::Bool(true) => { spec.schematic = Some(default_sch()?); }
        Value::String(p) if !p.trim().is_empty() => {
            let p = p.trim().to_string();
            if p.ends_with(".kicad_sch") { spec.schematic = Some(p); } else { spec.netlist = Some(p); }
        }
        Value::Object(o) => {
            if let Some(p) = o.get("netlist").or_else(|| o.get("netlist_path")).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                spec.netlist = Some(p.trim().to_string());
            } else if let Some(p) = o.get("schematic").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                spec.schematic = Some(p.trim().to_string());
            } else if let Some(p) = o.get("path").and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                let p = p.trim().to_string();
                if p.ends_with(".kicad_sch") { spec.schematic = Some(p); } else { spec.netlist = Some(p); }
            } else {
                spec.schematic = Some(default_sch()?);
            }
            if let Some(b) = o.get("dry_run").and_then(Value::as_bool) { spec.dry_run = b; }
            if let Some(m) = o.get("match_mode").and_then(Value::as_str) {
                spec.match_mode = Some(match m.trim().to_ascii_lowercase().as_str() {
                    "uuid" | "nmm_uuid" => "NMM_UUID",
                    "reference" | "ref" | "nmm_reference" => "NMM_REFERENCE",
                    _ => return Err(format!("unknown match_mode `{m}` (use uuid or reference)")),
                });
            }
            if let Some(b) = o.get("delete_extra_footprints").and_then(Value::as_bool) { spec.delete_extra_footprints = Some(b); }
            if let Some(b) = o.get("update_footprints").and_then(Value::as_bool) { spec.update_footprints = Some(b); }
            if let Some(b) = o.get("transfer_groups").and_then(Value::as_bool) { spec.transfer_groups = Some(b); }
            if let Some(b) = o.get("override_locks").and_then(Value::as_bool) { spec.override_locks = Some(b); }
        }
        _ => return Err("import_netlist takes true, a .net/.kicad_sch path, or {path?, schematic?, netlist?, dry_run?, match_mode?, delete_extra_footprints?, update_footprints?, transfer_groups?, override_locks?}".into()),
    }
    Ok(spec)
}

pub fn import_netlist_msg(spec: &ImportNetlistSpec, doc: &Value, netlist_path: &str) -> Value {
    let mut msg = json!({"board": doc, "netlist_path": netlist_path});
    if spec.dry_run { msg["dry_run"] = json!(true); }
    if let Some(m) = spec.match_mode { msg["match_mode"] = json!(m); }
    if let Some(b) = spec.delete_extra_footprints { msg["delete_extra_footprints"] = json!(b); }
    if let Some(b) = spec.update_footprints { msg["update_footprints"] = json!(b); }
    if let Some(b) = spec.transfer_groups { msg["transfer_groups"] = json!(b); }
    if let Some(b) = spec.override_locks { msg["override_locks"] = json!(b); }
    msg
}

pub fn page_size_enum(s: &str) -> Result<&'static str, String> {
    let norm: String = s.chars().filter(|c| !matches!(c, ' ' | '-' | '_')).map(|c| c.to_ascii_lowercase()).collect();
    match norm.as_str() {
        "a5" | "psa5" => Ok("PS_A5"),
        "a4" | "psa4" => Ok("PS_A4"),
        "a3" | "psa3" => Ok("PS_A3"),
        "a2" | "psa2" => Ok("PS_A2"),
        "a1" | "psa1" => Ok("PS_A1"),
        "a0" | "psa0" => Ok("PS_A0"),
        "ansia" | "psansia" => Ok("PS_ANSI_A"),
        "ansib" | "psansib" => Ok("PS_ANSI_B"),
        "ansic" | "psansic" => Ok("PS_ANSI_C"),
        "ansid" | "psansid" => Ok("PS_ANSI_D"),
        "ansie" | "psansie" => Ok("PS_ANSI_E"),
        "gerber" | "psgerber" => Ok("PS_GERBER"),
        "usletter" | "letter" | "psusletter" => Ok("PS_US_LETTER"),
        "uslegal" | "legal" | "psuslegal" => Ok("PS_US_LEGAL"),
        "usledger" | "ledger" | "psusledger" => Ok("PS_US_LEDGER"),
        "user" | "custom" | "psuser" => Ok("PS_USER"),
        _ => Err(format!("unknown page size `{s}` (use A5..A0, ANSI_A..ANSI_E, USLetter, USLegal, USLedger, Gerber, or User)")),
    }
}

pub fn page_orientation_enum(s: &str) -> Result<&'static str, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "landscape" | "po_landscape" => Ok("PO_LANDSCAPE"),
        "portrait" | "po_portrait" => Ok("PO_PORTRAIT"),
        _ => Err(format!("unknown page orientation `{s}` (use landscape or portrait)")),
    }
}

pub fn page_settings_msg(v: &Value, cur: &Value) -> Result<Value, String> {
    let base = cur.get("page_settings").filter(|x| x.is_object()).unwrap_or(cur);
    let mut ps = base.as_object().cloned().unwrap_or_default();
    match v {
        Value::String(s) => { ps.insert("page_size".into(), json!(page_size_enum(s)?)); }
        Value::Object(o) => {
            if let Some(s) = o.get("size").or_else(|| o.get("page_size")) {
                let s = s.as_str().ok_or("page_settings.size is text (e.g. A4, A3, USLetter)")?;
                ps.insert("page_size".into(), json!(page_size_enum(s)?));
            }
            if let Some(us) = o.get("user_size").or_else(|| o.get("user_page_size")) {
                ps.insert("user_page_size".into(), point(us, "user_size")?);
                if o.get("size").is_none() && o.get("page_size").is_none() {
                    ps.insert("page_size".into(), json!("PS_USER"));
                }
            }
            if let Some(ori) = o.get("orientation") {
                let ori = ori.as_str().ok_or("page_settings.orientation is landscape or portrait")?;
                ps.insert("orientation".into(), json!(page_orientation_enum(ori)?));
            } else if let Some(p) = o.get("portrait") {
                let p = p.as_bool().ok_or("page_settings.portrait is boolean")?;
                ps.insert("orientation".into(), json!(if p { "PO_PORTRAIT" } else { "PO_LANDSCAPE" }));
            }
            if let Some(ds) = o.get("drawing_sheet") {
                let ds = ds.as_str().ok_or("page_settings.drawing_sheet is text")?;
                ps.insert("drawing_sheet".into(), json!(ds));
            }
            if o.keys().all(|k| k == "sheet") {
                return Err("page_settings needs at least one of size, user_size, orientation, portrait, or drawing_sheet".into());
            }
        }
        _ => return Err("page_settings is a size string (e.g. \"A3\") or {size?, user_size?, orientation?, portrait?, drawing_sheet?}".into()),
    }
    Ok(Value::Object(ps))
}

pub fn title_block_msg(v: &Value, cur: &Value) -> Result<Value, String> {
    let Some(o) = v.as_object() else { return Err("title_block is {title?, rev?, date?, company?, comments?, comment1..comment9?}".into()) };
    let base = cur.get("title_block").filter(|x| x.is_object()).unwrap_or(cur);
    let mut tb = base.as_object().cloned().unwrap_or_default();
    let mut any = false;
    for (k, val) in o {
        match k.as_str() {
            "sheet" => {}
            "title" | "date" | "company" | "revision" => {
                tb.insert(k.clone(), json!(val.as_str().ok_or_else(|| format!("title_block.{k} is text"))?));
                any = true;
            }
            "rev" => {
                tb.insert("revision".into(), json!(val.as_str().ok_or("title_block.rev is text")?));
                any = true;
            }
            "comments" => {
                match val {
                    Value::Array(a) => {
                        if a.len() > 9 { return Err("title_block.comments has at most 9 entries".into()) }
                        for (idx, c) in a.iter().enumerate() {
                            tb.insert(format!("comment{}", idx + 1), json!(c.as_str().ok_or("title_block.comments entries are text")?));
                        }
                    }
                    Value::Object(m) => {
                        for (ck, cv) in m {
                            let n: usize = ck.strip_prefix("comment").unwrap_or(ck).parse().map_err(|_| format!("invalid comment index `{ck}` (use 1..9)"))?;
                            if !(1..=9).contains(&n) { return Err(format!("comment index `{n}` out of range (1..9)")) }
                            tb.insert(format!("comment{n}"), json!(cv.as_str().ok_or("title_block.comments values are text")?));
                        }
                    }
                    _ => return Err("title_block.comments is a list of strings or {\"1\": \"...\", ...}".into()),
                }
                any = true;
            }
            k if k.starts_with("comment") && matches!(k[7..].parse::<usize>(), Ok(1..=9)) => {
                tb.insert(k.to_string(), json!(val.as_str().ok_or_else(|| format!("title_block.{k} is text"))?));
                any = true;
            }
            other => return Err(format!("unknown title_block key `{other}` (use title, rev, date, company, comments, or comment1..comment9)")),
        }
    }
    if !any { return Err("title_block needs at least one of title, rev, date, company, or comments".into()) }
    Ok(Value::Object(tb))
}

pub fn place_footprint_msg(v: &Value, header: Value) -> Result<(Value, Map<String, Value>), String> {
    let Some(o) = v.as_object() else { return Err("place_footprint is {lib: \"Lib:Footprint\", at: [x, y], rot?, layer?, ref?, value?, fields?}".into()) };
    let lib = o.get("lib").or_else(|| o.get("footprint")).and_then(Value::as_str).ok_or("place_footprint.lib is \"Library:Footprint\"")?;
    let (nick, entry) = lib.split_once(':').filter(|(a, b)| !a.is_empty() && !b.is_empty()).ok_or("place_footprint.lib is \"Library:Footprint\"")?;
    let pos = if let Some(at) = o.get("at") {
        point(at, "at")?
    } else if let (Some(x), Some(y)) = (o.get("x").and_then(Value::as_f64), o.get("y").and_then(Value::as_f64)) {
        to_xy(x, y)
    } else {
        return Err("place_footprint needs at: [x, y] (or x and y) in mm".into());
    };
    let layer = layer_enum(o.get("layer").and_then(Value::as_str).unwrap_or("F.Cu"));
    let mut msg = json!({
        "header": header,
        "lib_id": {"library_nickname": nick, "entry_name": entry},
        "position": pos,
        "layer": layer,
    });
    if let Some(rot) = o.get("rot").or_else(|| o.get("rotation")) {
        let deg = rot.as_f64().ok_or("place_footprint.rot is a number (degrees)")?;
        msg["orientation"] = json!({"value_degrees": deg});
    }
    let mut post = Map::new();
    if let Some(r) = o.get("ref").or_else(|| o.get("reference")) {
        post.insert("ref".into(), json!(r.as_str().ok_or("place_footprint.ref is text")?));
    }
    if let Some(val) = o.get("value") {
        post.insert("value".into(), json!(val.as_str().ok_or("place_footprint.value is text")?));
    }
    if let Some(fs) = o.get("fields") {
        if !fs.is_object() { return Err("place_footprint.fields is {name: text}".into()) }
        post.insert("fields".into(), fs.clone());
    }
    Ok((msg, post))
}

pub fn fill(msg: &mut Value, doc: &Value) {
    match msg {
        Value::String(s) if s == "$doc" => *msg = doc.clone(),
        Value::String(s) if s == "$project" => *msg = doc["project"].clone(),
        Value::Array(a) => a.iter_mut().for_each(|x| fill(x, doc)),
        Value::Object(o) => o.values_mut().for_each(|x| fill(x, doc)),
        _ => {}
    }
}

pub fn compact_raw_item(raw: &Value, max_chars: usize) -> Value {
    let len = serde_json::to_string(raw).map(|s| s.len()).unwrap_or(0);
    if len <= max_chars { return raw.clone() }
    let k = kind_of(raw);
    if !k.is_empty() {
        let mut r = row(k, raw, false);
        if let Some(o) = r.as_object_mut() {
            o.insert("truncated_raw_bytes".into(), json!(len));
        }
        return r;
    }
    let mut out = Map::new();
    if let Some(t) = raw.get("@type").and_then(Value::as_str) { out.insert("@type".into(), json!(t)); }
    if let Some(id) = raw.get("id").and_then(|v| v.get("value")).and_then(Value::as_str) { out.insert("id".into(), json!(id)); }
    if let Some(n) = raw.get("name").and_then(Value::as_str) { out.insert("name".into(), json!(n)); }
    out.insert("truncated_raw_bytes".into(), json!(len));
    out.insert("note".into(), json!("raw item exceeded size limit"));
    Value::Object(out)
}

fn clip_str(s: &str, max_chars: usize) -> String {
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(max_chars).collect();
    let rest = chars.count();
    if rest == 0 { head } else { format!("{head}... (+{rest} chars)") }
}

fn cap_array_in_place(a: &mut Vec<Value>, max_items: usize, max_chars: usize, item_max: usize) -> usize {
    let total = a.len();
    let mut kept = Vec::with_capacity(total.min(max_items));
    let mut size = 2usize;
    for item in a.drain(..).take(max_items) {
        let item = if item_max > 0 { compact_raw_item(&item, item_max) } else { item };
        let ilen = serde_json::to_string(&item).map(|s| s.len()).unwrap_or(0) + 1;
        if size + ilen > max_chars && !kept.is_empty() { break }
        size += ilen;
        kept.push(item);
    }
    let omitted = total.saturating_sub(kept.len());
    *a = kept;
    omitted
}

pub fn brief(mut msg: Value) -> Value {
    for k in ["created_items", "updated_items"] {
        if let Some(a) = msg.get_mut(k).and_then(Value::as_array_mut) {
            for i in a.iter_mut() { let (id, st) = (i["item"]["id"]["value"].clone(), i["status"].clone()); *i = if st["code"] == "ISC_OK" { id } else { json!({"id": id, "status": st}) } }
        }
    }
    if msg["@type"] == "google.protobuf.Empty" { return json!({}) }
    if let Some(o) = msg.as_object_mut() { o.remove("header"); }

    let total_len = serde_json::to_string(&msg).map(|s| s.len()).unwrap_or(0);
    if total_len > IPC_RESULT_MAX_CHARS {
        if let Some(o) = msg.as_object_mut() {
            let keys: Vec<String> = o.keys().cloned().collect();
            let mut extra: Vec<(String, Value)> = vec![];
            for k in keys {
                if let Some(v) = o.get_mut(&k) {
                    match v {
                        Value::Array(a) => {
                            let orig = a.len();
                            let omitted = cap_array_in_place(a, CAP_ITEMS, IPC_RESULT_MAX_CHARS / 2, RAW_ITEM_MAX_CHARS);
                            if omitted > 0 {
                                extra.push((format!("{k}_total"), json!(orig)));
                                extra.push((format!("{k}_truncated"), json!(omitted)));
                            }
                        }
                        Value::String(s) if s.len() > 2048 => {
                            *s = clip_str(s, 1024);
                        }
                        Value::Object(_) => {
                            let vlen = serde_json::to_string(v).map(|s| s.len()).unwrap_or(0);
                            if vlen > RAW_ITEM_MAX_CHARS {
                                *v = compact_raw_item(v, RAW_ITEM_MAX_CHARS);
                            }
                        }
                        _ => {}
                    }
                }
            }
            for (k, v) in extra { o.insert(k, v); }
        }
    }
    msg
}

fn shrink_value(v: &mut Value, max_arr: usize, max_str: usize, max_obj_chars: usize) {
    match v {
        Value::Array(a) => {
            if a.len() > max_arr {
                let omitted = a.len() - max_arr;
                a.truncate(max_arr);
                for x in a.iter_mut() { shrink_value(x, max_arr, max_str, max_obj_chars); }
                a.push(json!({"truncated": omitted}));
            } else {
                for x in a.iter_mut() { shrink_value(x, max_arr, max_str, max_obj_chars); }
            }
        }
        Value::Object(o) => {
            let keys: Vec<String> = o.keys().cloned().collect();
            let mut extra: Vec<(String, Value)> = vec![];
            for k in keys {
                if let Some(val) = o.get_mut(&k) {
                    match val {
                        Value::Array(a) if a.len() > max_arr => {
                            let orig = a.len();
                            a.truncate(max_arr);
                            for x in a.iter_mut() { shrink_value(x, max_arr, max_str, max_obj_chars); }
                            extra.push((format!("{k}_total"), json!(orig)));
                            extra.push((format!("{k}_truncated"), json!(orig - max_arr)));
                        }
                        Value::String(s) if s.chars().count() > max_str => {
                            *s = clip_str(s, max_str);
                        }
                        Value::Object(sub) => {
                            let slen = serde_json::to_string(sub).map(|s| s.len()).unwrap_or(0);
                            if max_obj_chars > 0 && slen > max_obj_chars && sub.len() > max_arr {
                                let orig = sub.len();
                                let keep: Vec<String> = sub.keys().take(max_arr).cloned().collect();
                                sub.retain(|sk, _| keep.contains(sk));
                                for x in sub.values_mut() { shrink_value(x, max_arr, max_str, max_obj_chars); }
                                extra.push((format!("{k}_total"), json!(orig)));
                                extra.push((format!("{k}_truncated"), json!(orig - sub.len())));
                            } else {
                                shrink_value(val, max_arr, max_str, max_obj_chars);
                            }
                        }
                        _ => shrink_value(val, max_arr, max_str, max_obj_chars),
                    }
                }
            }
            for (k, val) in extra { o.entry(k).or_insert(val); }
        }
        Value::String(s) if s.chars().count() > max_str => *s = clip_str(s, max_str),
        _ => {}
    }
}

pub fn cap_response(out: &mut Value, max_chars: usize, spill_dir: Option<&std::path::Path>) {
    let raw_json = match serde_json::to_string(out) { Ok(s) => s, Err(_) => return };
    if raw_json.len() <= max_chars { return }

    let spilled = spill_dir.and_then(|dir| {
        let _ = std::fs::create_dir_all(dir);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let p = dir.join(format!("kicad-edit-{}-{nanos}.json", std::process::id()));
        std::fs::write(&p, &raw_json).ok()?;
        Some(p.to_string_lossy().into_owned())
    });
    if let Some(o) = out.as_object_mut() {
        o.insert("truncated".into(), json!(true));
        if let Some(p) = spilled { o.insert("full_report_path".into(), json!(p)); }
    }

    if let Some(o) = out.as_object_mut() {
        if let Some(res) = o.get_mut("results").and_then(Value::as_array_mut) {
            for r in res.iter_mut() { shrink_value(r, 8, 512, 2048); }
        }
        if let Some(nets) = o.get_mut("nets") { shrink_value(nets, 8, 128, 1024); }
    }
    if serde_json::to_string(out).map(|s| s.len()).unwrap_or(0) <= max_chars { return }

    if let Some(o) = out.as_object_mut() {
        if let Some(res) = o.get_mut("results").and_then(Value::as_array_mut) {
            for r in res.iter_mut() { shrink_value(r, 2, 160, 512); }
        }
        if let Some(nets) = o.get_mut("nets") {
            let count = nets.as_object().map(|m| m.len()).unwrap_or(0);
            *nets = json!({"truncated": count});
        }
    }
    if serde_json::to_string(out).map(|s| s.len()).unwrap_or(0) <= max_chars { return }

    if let Some(res) = out.get("results").and_then(Value::as_array).cloned() {
        let orig_len = res.len();
        let mut keep = orig_len.min(16);
        loop {
            let mut trimmed = Vec::new();
            if keep >= 2 && orig_len > keep {
                let head = keep / 2;
                let tail = keep - head;
                trimmed.extend(res[..head].iter().cloned());
                trimmed.extend(res[orig_len - tail..].iter().cloned());
            } else {
                trimmed.extend(res.iter().take(keep).cloned());
            }
            let omitted = orig_len.saturating_sub(trimmed.len());
            let mut candidate = out.clone();
            if let Some(co) = candidate.as_object_mut() {
                co.insert("results".into(), Value::Array(trimmed));
                if omitted > 0 {
                    co.insert("results_total".into(), json!(orig_len));
                    co.insert("results_truncated".into(), json!(omitted));
                }
            }
            if serde_json::to_string(&candidate).map(|s| s.len()).unwrap_or(0) <= max_chars || keep == 0 {
                *out = candidate;
                break;
            }
            keep /= 2;
        }
    }
    if serde_json::to_string(out).map(|s| s.len()).unwrap_or(0) <= max_chars { return }

    if let Some(o) = out.as_object_mut() {
        for k in ["person", "schematic_lint", "check", "results"] {
            if let Some(v) = o.get_mut(k) { shrink_value(v, 2, 120, 256); }
            if serde_json::to_string(o).map(|s| s.len()).unwrap_or(0) <= max_chars { break }
        }
    }
}

pub fn full_type(ty: &str) -> String {
    let short = ty.rsplit('.').next().unwrap_or(ty);
    let pkg = match short {
        "GetNets" | "GetItemsByNet" | "GetItemsByNetClass" | "GetConnectedItems" | "GetNetClassForNets" | "RefillZones" | "GetBoardStackup" | "UpdateBoardStackup" | "GetBoardEnabledLayers" | "SetBoardEnabledLayers" | "GetBoardDesignRules" | "SetBoardDesignRules"
            | "GetCustomDesignRules" | "SetCustomDesignRules" | "GetBoardOrigin" | "SetBoardOrigin" | "GetPadShapeAsPolygon" | "FlipItems" | "PlaceFootprintFromLibrary" | "GetBoardBoundingBox" | "ImportNetlist" | "GetGraphicsDefaults" => B,
        "GetSchematicHierarchy" | "GetSchematicNetlist" | "PlaceSymbolFromLibrary" => S,
        "EditCustomRules" | "GetNotices" | "GetAgentChanges" | "UndoAgentChange" => "kiapi.backplane.coedit.",
        "SketchRoute" | "GetCapabilities" | "OptimizeTracks" => "kiapi.backplane.",
        "GetItems" | "GetItemsById" | "CreateItems" | "UpdateItems" | "DeleteItems" | "BeginCommit" | "EndCommit" | "OpenDocument" | "CloseDocument" | "RevertDocument" | "SaveDocument" | "GetOpenDocuments" | "GetNetClasses" | "SetNetClasses"
            | "GetNetClassAssignments" | "SetNetClassAssignments" | "GetBoundingBox" | "GetTitleBlockInfo" | "SetTitleBlockInfo" | "GetPageSettings" | "SetPageSettings" | "GetTextVariables" | "SetTextVariables" | "ReloadLibrary" | "LoadAllLibraries" | "GetLibraryStatuses" | "GetVersion" | "Ping" => C,
        _ => return ty.to_string(),
    };
    format!("{pkg}{short}")
}

#[derive(Clone, Default)]
struct Refills {
    all: bool,
    zones: Vec<Value>,
}

impl Refills {
    fn merge(&mut self, staged: Self) {
        self.all |= staged.all;
        if self.all {
            self.zones.clear();
        } else if self.zones.is_empty() {
            self.zones = staged.zones;
        } else {
            for id in staged.zones {
                if !self.zones.contains(&id) { self.zones.push(id); }
            }
        }
    }
}

struct Run<'a> { c: &'a dyn Call, path: String, doc: Value, board: bool, closed: bool, commit: Option<Value>, sheets: Option<Vec<(String, Value)>>, wrote: bool, cache: std::collections::HashMap<String, Vec<(Value, Value)>>,

    message: String, split_state: batch::SplitState, ambiguous_retained: Vec<String>, templates: std::collections::HashMap<String, Value>,

    dir: String, new_sheets: Vec<String>,

    stackup_file: Result<(), &'static str>,

    stackup_unconfirmed: bool,

    commit_unconfirmed: bool,

    planned: std::collections::HashMap<String, Value>, added: Vec<String>, lib_kicked: bool, lib_step: std::time::Duration,

    pwr: Option<u64>,

    touched: Vec<String>, touch_all: bool,

    field_fixes: bool, only: Vec<&'static str>,

    vacated: Vec<(String, f64, f64)>,

    expect: Vec<(String, String, String)>, deferred: usize,

    refill: Refills,

    staged_refill: Refills,

    refill_failed: bool,

    sch_added: bool, symbols_added: usize, pin_stubs_added: usize, explicit_wires_added: usize,

    timeouts: Timeouts, deadline: std::time::Instant,

    live: Option<Live>,

    staged: bool, replaced: std::collections::HashSet<String> }

fn footprint_pads(fp: &Value) -> Vec<&Value> { fp["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Pad"))).collect() }

fn swap_anchor(old: &Value, new: &Value) -> Option<String> {
    let once = |fp: &Value| { let mut m: std::collections::HashMap<String, usize> = Default::default(); for p in footprint_pads(fp) { *m.entry(p["number"].as_str().unwrap_or("").to_string()).or_default() += 1 } m };
    let (a, b) = (once(old), once(new));
    let mut both: Vec<&String> = a.iter().filter(|(n, c)| !n.is_empty() && **c == 1 && b.get(*n) == Some(&1)).map(|(n, _)| n).collect();
    if both.iter().any(|n| *n == "1") { return Some("1".into()) }
    both.sort_by(|x, y| natural(x, y)); both.first().map(|n| n.to_string())
}

fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    fn runs(s: &str) -> Vec<(bool, &str)> { let mut v = vec![]; let mut st = 0; let bs = s.as_bytes();
        for i in 1..=bs.len() { if i == bs.len() || bs[i].is_ascii_digit() != bs[st].is_ascii_digit() { v.push((bs[st].is_ascii_digit(), &s[st..i])); st = i } } v }
    let (x, y) = (runs(a), runs(b));
    for (p, q) in x.iter().zip(&y) {
        let o = if p.0 && q.0 { let (p, q) = (p.1.trim_start_matches('0'), q.1.trim_start_matches('0')); p.len().cmp(&q.len()).then(p.cmp(q)) } else { p.1.cmp(q.1) };
        if o != std::cmp::Ordering::Equal { return o }
    }
    x.len().cmp(&y.len()).then(a.cmp(b))
}

#[derive(Debug, PartialEq)] enum LibStep { Wait, Retry, Fail(String) }

const LIB_POLLS: u32 = 120;
const LIB_IDLE: u32 = 6;
const LIB_LEGACY: u32 = 21;

#[derive(Default)] struct LibWait { polls: u32, idle: u32, loaded: bool }
impl LibWait {

    fn next(&mut self, nick: &str, seen: Option<(Option<(String, String)>, bool)>) -> LibStep {
        self.polls += 1;
        let Some((mine, loading)) = seen else { return if self.polls < LIB_LEGACY { LibStep::Wait } else { LibStep::Fail("the library did not load".into()) } };
        let Some((status, error)) = mine else { return LibStep::Fail(format!("KiCad's library tables have no library `{nick}`")) };
        let late = || LibStep::Fail(format!("the library `{nick}` did not finish loading within 60 s (it is {status})"));
        match status.as_str() {

            "LLS_LOADED" => if std::mem::replace(&mut self.loaded, true) { LibStep::Fail(String::new()) } else { LibStep::Retry },
            "LLS_ERROR" => LibStep::Fail(format!("the library `{nick}` failed to load{}", if error.is_empty() { String::new() } else { format!(": {error}") })),
            "LLS_LOADING" => { self.idle = 0; if self.polls >= LIB_POLLS { late() } else { LibStep::Wait } }

            _ => {
                if loading { self.idle = 0 } else { self.idle += 1 }
                if self.idle >= LIB_IDLE { LibStep::Fail(format!("the library `{nick}` is not loaded ({status}) and KiCad is loading no library")) }
                else if self.polls >= LIB_POLLS { late() } else { LibStep::Wait }
            }
        }
    }
}

fn lib_seen(r: &Value, nick: &str, lt: &str) -> (Option<(String, String)>, bool) {
    const NAMES: [&str; 5] = ["LLS_UNKNOWN", "LLS_INVALID", "LLS_LOADING", "LLS_LOADED", "LLS_ERROR"];
    let st = |e: &Value| -> String { match &e["status"] { Value::String(s) => s.clone(), Value::Number(n) => NAMES.get(n.as_u64().unwrap_or(0) as usize).unwrap_or(&NAMES[0]).to_string(), _ => NAMES[0].into() } };
    let all: Vec<&Value> = r["libraries"].as_array().into_iter().flatten().collect();
    let loading = all.iter().any(|e| st(e) == "LLS_LOADING");
    const KINDS: [&str; 4] = ["LT_UNKNOWN", "LT_SYMBOL", "LT_FOOTPRINT", "LT_DESIGN_BLOCK"];
    let kind = |e: &Value| -> String { match &e["entry"]["type"] { Value::String(s) => s.clone(), Value::Number(n) => KINDS.get(n.as_u64().unwrap_or(0) as usize).unwrap_or(&KINDS[0]).to_string(), _ => KINDS[0].into() } };
    let mine: Vec<&&Value> = all.iter().filter(|e| e["entry"]["nickname"] == nick && kind(e) == lt).collect();
    let pick = mine.iter().find(|e| e["entry"]["scope"] == "LTS_PROJECT").or(mine.first());
    (pick.map(|e| (st(e), e["error_message"].as_str().unwrap_or("").to_string())), loading)
}

const SHOWN: usize = 24;

fn kind_of(raw: &Value) -> &'static str {
    match raw["@type"].as_str().unwrap_or("").rsplit('.').next().unwrap_or("") {
        "BoardGraphicShape" => "shape", "BoardText" | "SchematicText" => "text",
        "Track" => "track", "Arc" => "arc", "Via" => "via", "Zone" => "zone", "FootprintInstance" => "footprint", "SchematicSymbolInstance" => "symbol", "SchematicLine" => "wire",
        "LocalLabel" | "GlobalLabel" | "HierarchicalLabel" => "label", "Junction" => "junction", "NoConnectMarker" | "NoConnect" => "no_connect", "SheetSymbol" => "sheet", _ => "",
    }
}

pub mod describe;

pub const EXTRA: &[&[describe::OpDoc]] = &[describe::STACKUP, describe::LIBRARY];

fn verbs() -> impl Iterator<Item = &'static str> { std::iter::once(describe::DESCRIBE.name).chain(describe::OPS.iter().map(|d| d.name)).chain(EXTRA.iter().flat_map(|s| s.iter().map(|d| d.name))) }

fn all_ops() -> String { verbs().collect::<Vec<_>>().join(", ") }

const STACKUP_FILE_WRITTEN: &str = "the stackup was written to the saved board file";

fn op_doc(v: &str) -> Option<&'static describe::OpDoc> { describe::all(EXTRA).find(|d| d.name == v) }

fn unknown_op(op: &Value) -> String { let keys: Vec<&str> = op.as_object().into_iter().flat_map(|o| o.keys().map(String::as_str)).collect(); describe::unknown_op(&keys, &verbs().collect::<Vec<_>>()) }
mod route;

pub(crate) fn verb(op: &Value) -> &'static str { op.as_object().and_then(|o| verbs().find(|v| o.contains_key(*v))).unwrap_or("") }

fn selector(target: &Value, board: bool) -> Value {
    if target.is_object() { let mut t = target.clone(); if t["kind"].is_null() { t["kind"] = json!(if board { "footprint" } else { "symbol" }) } t }
    else { json!({"kind": if board { "footprint" } else { "symbol" }, "ref": target}) }
}
fn status_bad(r: &Value, key: &str) -> Option<String> {
    r[key].as_array().into_iter().flatten().find_map(|i| { let c = i["status"]["code"].as_str().unwrap_or(""); (!matches!(c, "ISC_OK" | "ISC_DEFERRED" | "")).then(|| format!("{c} {}", i["status"]["error_message"].as_str().unwrap_or(""))) })
}

impl Run<'_> {
    async fn open(c: &dyn Call, path: &str) -> Result<Value, String> {
        let ty = if path.ends_with(".kicad_pcb") { "DOCTYPE_PCB" } else if path.ends_with(".kicad_sch") { "DOCTYPE_SCHEMATIC" } else { return Err("path is the board (.kicad_pcb) or the schematic (.kicad_sch) to edit".into()) };
        if let Ok(r) = c.call(&format!("{C}GetOpenDocuments"), json!({"type": ty})).await {
            if let Some(d) = r["documents"].as_array().and_then(|docs| crate::match_document(docs, path, ty)) {
                return Ok(d);
            }
        }
        let doc = c.call(&format!("{C}OpenDocument"), json!({"type": ty, "path": path})).await?["document"].clone();
        crate::match_document(std::slice::from_ref(&doc), path, ty)
            .ok_or_else(|| format!("OpenDocument for {path} returned a different document ({})", doc["board_filename"].as_str().unwrap_or("unnamed")))
    }
    fn header(&self, sheet: &Value) -> Value { let mut d = self.doc.clone(); if !sheet.is_null() { d["sheet_path"] = sheet.clone() } json!({"document": d}) }
    async fn sheets(&mut self) -> Result<Vec<(String, Value)>, String> {
        if self.sheets.is_none() {
            fn walk(n: &Value, out: &mut Vec<(String, Value)>) { out.push((n["path"]["path_human_readable"].as_str().unwrap_or("/").into(), json!({"path": n["path"]["path"].clone()}))); for k in n["children"].as_array().into_iter().flatten() { walk(k, out) } }
            let h = self.c.call(&format!("{S}GetSchematicHierarchy"), json!({"document": self.doc})).await?; let mut v = vec![];
            for t in h["top_level_sheets"].as_array().into_iter().flatten() { walk(t, &mut v) }
            self.sheets = Some(v);
        }
        Ok(self.sheets.clone().unwrap_or_default())
    }

    async fn sheet(&mut self, name: &Value) -> Result<Value, String> {
        let Some(n) = name.as_str().filter(|_| !self.board) else { return Ok(Value::Null) };
        let all = self.sheets().await?;
        let mut found = all.iter().filter(|(h, _)| h.trim_matches('/') == n.trim_matches('/')
            || (!n.contains('/') && h.trim_matches('/').rsplit('/').next() == Some(n)));
        let Some((_, p)) = found.next() else { return Err(format!("no sheet `{n}`: {}", all.iter().map(|(h, _)| h.as_str()).collect::<Vec<_>>().join(", "))) };
        if found.next().is_some() { return Err(format!("ambiguous sheet `{n}`. Give its full path")) }
        if p["path"].as_array().is_none_or(Vec::is_empty) { return Err(format!("KiCad returned no sheet path for `{n}`")) }
        Ok(p.clone())
    }

    async fn items(&mut self, kind: &str) -> Result<Vec<(Value, Value)>, String> {
        if let Some(v) = self.cache.get(kind) { return Ok(v.clone()) }
        let (types, board) = kind_types_for(kind, self.board).ok_or(format!("unknown kind `{kind}` ({KINDS})"))?;
        if board != self.board { return Err(format!("`{kind}` is a {} kind; this document is the {}", if board { "board" } else { "schematic" }, if self.board { "board" } else { "schematic" })) }
        let mut out = vec![];
        if self.board || kind == "symbol" {
            let r = self.c.call(&format!("{C}GetItems"), json!({"header": self.header(&Value::Null), "types": types})).await?;
            for i in r["items"].as_array().into_iter().flatten() { let sheet = if kind == "symbol" { json!({"path": i["path"]["path"].clone()}) } else { Value::Null }; out.push((i.clone(), sheet)) }
        } else {
            for (_, p) in self.sheets().await? {
                let r = self.c.call(&format!("{C}GetItems"), json!({"header": self.header(&p), "types": types})).await?;
                for i in r["items"].as_array().into_iter().flatten() { out.push((i.clone(), p.clone())) }
            }
        }
        self.cache.insert(kind.into(), out.clone());
        Ok(out)
    }

    async fn refill_pending(&mut self) -> Result<(), String> {
        if self.refill.all {
            self.refill.zones.clear();
            self.refill_every_zone().await?;

            self.refill.all = false;
        } else if !self.refill.zones.is_empty() {
            let ids = std::mem::take(&mut self.refill.zones);
            self.refill_zones(ids).await?;
        }
        Ok(())
    }

    async fn refill_every_zone(&mut self) -> Result<(), String> {
        if self.c.served() != Some(super::ipc::EMBEDDED) { return self.refill_zones(vec![]).await }
        self.cache.remove("zone");
        let ids: Vec<Value> = self.items("zone").await?.iter().map(|(z, _)| z).filter(|z| fillable(z))
            .map(|z| json!({"value": z["id"]["value"].clone()})).collect();
        if ids.is_empty() { return Ok(()) }
        self.refill_zones(ids).await
    }

    async fn refill_zones(&mut self, ids: Vec<Value>) -> Result<(), String> {
        self.c.call(&format!("{B}RefillZones"), json!({"board": self.doc, "zones": ids})).await?;
        self.refilled(&ids);
        Ok(())
    }

    fn refilled(&mut self, ids: &[Value]) {
        self.cache.clear();
        if ids.is_empty() {
            self.refill = self.staged_refill.clone();
        } else if !self.refill.all {
            self.refill.zones.retain(|id| !ids.contains(id));
            for id in ids {
                if self.staged_refill.all || self.staged_refill.zones.contains(id) {
                    self.refill.zones.push(id.clone());
                }
            }
        }
    }

    async fn pick(&mut self, sel: &Value) -> Result<Vec<(Value, Value)>, String> {
        let kind = sel["kind"].as_str().unwrap_or("").to_string();

        let mut filter = sel.clone();
        let target = if !self.board && !sel["sheet"].is_null() {
            if !sel["sheet"].is_string() { return Err("sheet must name one sheet".into()) }
            filter.as_object_mut().unwrap().remove("sheet");
            Some(self.sheet(&sel["sheet"]).await?)
        } else { None };
        Ok(self.items(&kind).await?.into_iter().filter(|(raw, sheet)| {
            target.as_ref().is_none_or(|p| p == sheet) && matches(&filter, &row(&kind, raw, true))
        }).collect())
    }
    async fn begin(&mut self) -> Result<(), String> {
        self.begin_update().await?;
        self.staged = true;
        Ok(())
    }
    async fn begin_update(&mut self) -> Result<(), String> {
        if self.commit.is_none() { self.commit = Some(self.begin_commit().await?) }
        self.wrote = true; self.cache.clear(); Ok(())
    }

    async fn begin_commit(&mut self) -> Result<Value, String> {
        if self.live.is_none() {
            let key = { let routed = self.c.routed(&self.path); let pro = super::ipc::pro_of(&routed);
            format!("{}|{}", if pro.is_empty() { std::path::Path::new(&routed).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or(routed.clone()) } else { pro }, if self.board { "pcb" } else { "sch" }) };
            self.live = Some(Live::new(key)?);
        }
        let msg = json!({"header": self.header(&Value::Null)});
        let e = match self.c.call(&format!("{C}BeginCommit"), msg.clone()).await { Ok(r) => return Ok(r["id"].clone()), Err(e) => e };
        if begin_unknown(&e) { return Err(format!("{e}. {}", self.drop_stale(false).await)) }
        if !e.contains("already has a commit in progress") || self.commit.is_some() { return Err(e) }
        let dropped = self.drop_stale(true).await;
        if !dropped.starts_with(DROPPED) { return Err(format!("{e}. {dropped}")) }
        match self.c.call(&format!("{C}BeginCommit"), msg).await {
            Ok(r) => Ok(r["id"].clone()),
            Err(e2) if begin_unknown(&e2) => Err(format!("{e}. {dropped}, but BeginCommit again: {e2}. {}", self.drop_stale(false).await)),
            Err(e2) => Err(format!("{e}. {dropped}, but BeginCommit again: {e2}")),
        }
    }

    async fn drop_stale(&mut self, stale: bool) -> String {
        let what = if stale { "the commit KiCad has open under this hub's client" } else { "any commit this BeginCommit opens late" };
        if !self.live.as_ref().is_some_and(Live::reserve_cleanup) || self.c.raw_commit_open() {
            return format!("{what} was not dropped: another edit of this hub has a commit open on this document's KiCad and could own it; send this edit again once that one has ended")
        }
        let ty = format!("{C}EndCommit"); let end = self.c.call(&ty, json!({"header": self.header(&Value::Null), "action": "CMA_DROP"}));
        match tokio::time::timeout(self.timeouts.cleanup, end).await {
            Ok(Ok(_)) if stale => format!("{DROPPED}: an earlier edit that failed had left it open, and its changes were never saved"),
            Ok(Ok(_)) => "The commit it opened was dropped (EndCommit CMA_DROP): nothing of this edit is left open in KiCad".into(),
            Ok(Err(d)) if d.contains("does not has a commit") || d.contains("does not have a commit") => if stale { format!("{what} had ended meanwhile") } else { "No commit was left open in KiCad (a CMA_DROP found none)".into() },
            Ok(Err(d)) => format!("A CMA_DROP of {what} failed ({d}); if the next edit says a commit is in progress, it is dropped then"),
            Err(_) => format!("CMA_DROP of {what} timed out after {}. Cleanup is unconfirmed", fmt_dur(self.timeouts.cleanup)),
        }
    }
    async fn end(&mut self, action: &str, message: &str) -> Result<(), String> {
        let staged = std::mem::take(&mut self.staged_refill);
        let Some(id) = self.commit.take() else { return Ok(()) };
        self.staged = false; self.replaced.clear();
        self.c.call(&format!("{C}EndCommit"), json!({"header": self.header(&Value::Null), "id": id, "action": action, "message": message})).await
            .inspect_err(|_| self.commit_unconfirmed = true)?;
        if action == "CMA_COMMIT" { self.refill.merge(staged); }
        Ok(())
    }

    async fn from_library(&mut self, ty: &str, msg: Value) -> Result<Value, String> {
        let nick = msg["lib_id"]["library_nickname"].as_str().unwrap_or("").to_string();
        let lt = if ty.ends_with("PlaceSymbolFromLibrary") { "LT_SYMBOL" } else { "LT_FOOTPRINT" };
        let lib_deadline = (std::time::Instant::now() + self.timeouts.lib_wait).min(self.deadline);
        let mut wait = LibWait::default();
        loop {
            if std::time::Instant::now() >= lib_deadline {
                return Err(format!("library load for `{nick}` timed out after {}", fmt_dur(self.timeouts.lib_wait)));
            }
            let id = self.begin_commit().await?;
            let made = self.c.call(ty, msg.clone()).await;
            self.c.call(&format!("{C}EndCommit"), json!({"header": self.header(&Value::Null), "id": id, "action": "CMA_DROP"})).await
                .inspect_err(|_| self.commit_unconfirmed = true)?;
            let e = match made { Ok(v) => return Ok(v["item"].clone()), Err(e) if e.contains("not found") => e, Err(e) => return Err(e) };
            if !self.lib_kicked { self.lib_kicked = true; let _ = self.c.call(&format!("{C}LoadAllLibraries"), json!({})).await; }

            let seen = self.c.call(&format!("{C}GetLibraryStatuses"), json!({"types": ["LT_SYMBOL", "LT_FOOTPRINT"], "scope": "LTS_BOTH"})).await.ok().map(|r| lib_seen(&r, &nick, lt));
            match wait.next(&nick, seen) {
                LibStep::Wait => {
                    let rem = lib_deadline.saturating_duration_since(std::time::Instant::now());
                    if rem.is_zero() { return Err(format!("{e}; library load for `{nick}` timed out after {}", fmt_dur(self.timeouts.lib_wait))); }
                    tokio::time::sleep(self.lib_step.min(rem)).await;
                }
                LibStep::Retry => {}
                LibStep::Fail(why) => return Err(if why.is_empty() { e } else { format!("{e}; {why}") }),
            }
        }
    }

    async fn place_from_library(&mut self, ty: &str, msg: Value) -> Result<Value, String> {
        let nick = msg["lib_id"]["library_nickname"].as_str().unwrap_or("").to_string();
        let lt = if ty.ends_with("PlaceSymbolFromLibrary") { "LT_SYMBOL" } else { "LT_FOOTPRINT" };
        let lib_deadline = (std::time::Instant::now() + self.timeouts.lib_wait).min(self.deadline);
        let mut wait = LibWait::default();
        loop {
            if std::time::Instant::now() >= lib_deadline {
                return Err(format!("library load for `{nick}` timed out after {}", fmt_dur(self.timeouts.lib_wait)));
            }
            let made = self.c.call(ty, msg.clone()).await;
            let e = match made { Ok(v) => return Ok(v["item"].clone()), Err(e) if e.contains("not found") => e, Err(e) => return Err(e) };
            if !self.lib_kicked { self.lib_kicked = true; let _ = self.c.call(&format!("{C}LoadAllLibraries"), json!({})).await; }
            let seen = self.c.call(&format!("{C}GetLibraryStatuses"), json!({"types": ["LT_SYMBOL", "LT_FOOTPRINT"], "scope": "LTS_BOTH"})).await.ok().map(|r| lib_seen(&r, &nick, lt));
            match wait.next(&nick, seen) {
                LibStep::Wait => {
                    let rem = lib_deadline.saturating_duration_since(std::time::Instant::now());
                    if rem.is_zero() { return Err(format!("{e}; library load for `{nick}` timed out after {}", fmt_dur(self.timeouts.lib_wait))); }
                    tokio::time::sleep(self.lib_step.min(rem)).await;
                }
                LibStep::Retry => {}
                LibStep::Fail(why) => return Err(if why.is_empty() { e } else { format!("{e}; {why}") }),
            }
        }
    }
    async fn symbol_template(&mut self, it: &Value, sheet: &Value) -> Result<Value, String> {
        let v = &it["symbol"]; let lib = v["lib"].as_str().unwrap_or(""); let (nick, entry) = lib.split_once(':').ok_or("symbol.lib is Library:Symbol")?; let (mx, my) = sym_mirror(v)?;
        let mut msg = json!({"header": self.header(sheet), "lib_id": {"library_nickname": nick, "entry_name": entry}, "position": point(&v["at"], "at")?, "orientation": format!("SSO_{}", v["rot"].as_i64().unwrap_or(0)), "unit": {"unit": v["unit"].as_u64().unwrap_or(1)}});
        if let Some(r) = v["ref"].as_str() { msg["reference"] = json!(r) }
        let mut t = self.from_library(&format!("{S}PlaceSymbolFromLibrary"), msg).await.map_err(|e| format!("symbol {lib}: {e}"))?;

        if mx { t["transform"]["mirror_x"] = json!(true) } if my { t["transform"]["mirror_y"] = json!(true) }
        if hollow(&t) && v["allow_empty"].as_bool() != Some(true) { return Err(format!("symbol {lib}: the template KiCad placed is empty: its definition has no pins and nothing drawn, only fields ({}). {HOLLOW}", fields_named(&t))) }
        Ok(t)
    }

    async fn pin(&mut self, name: &str) -> Result<(String, String, (f64, f64), (f64, f64)), String> {
        let (r, p) = name.rsplit_once('.').ok_or(format!("`{name}` is not a point [x, y] or a pin REF.PIN"))?;
        if !self.added.iter().any(|a| a == r) { self.added.push(r.to_string()) }
        let mut pins: Vec<(String, String, (f64, f64), (f64, f64))> = self.planned.get(r).map(sym_pins).unwrap_or_default();
        if pins.is_empty() { pins = self.items("symbol").await?.iter().filter(|(s, _)| text2(&s["reference_field"]) == r).flat_map(|(s, _)| sym_pins(s)).collect(); if pins.is_empty() { return Err(format!("no symbol `{r}` (for the pin `{name}`)")) } }
        pins.iter().find(|x| x.0 == p).or_else(|| pins.iter().find(|x| x.1 == p)).cloned().ok_or(format!("{r} has no pin `{p}`: {}", pins.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ")))
    }

    async fn expand(&mut self, op: &Value, list: Vec<Value>) -> Result<Vec<Value>, String> {
        let mut out = vec![];
        for mut it in list {
            let sheet = self.sheet(if it["sheet"].is_null() { &op["sheet"] } else { &it["sheet"] }).await?;

            if it["wire"].is_array() { let mut pts: Vec<Value> = vec![]; let named = it["wire"].as_array().unwrap().iter().any(Value::is_string);
                for w in it["wire"].as_array().unwrap().clone() { let q = match w.as_str() { Some(n) => { let p = self.pin(n).await?.2; json!([p.0, p.1]) } None => w };

                    if named { if let (Some((ax, ay)), Some((bx, by))) = (pts.last().and_then(pair), pair(&q)) { if (ax - bx).abs() > 1e-6 && (ay - by).abs() > 1e-6 { pts.push(json!([bx, ay])) } } }
                    pts.push(q) }
                it["wire"] = json!(pts) }
            for k in ["label", "symbol"] { if let Some(n) = it[k]["at"].as_str().map(str::to_string) { let p = self.pin(&n).await?.2; it[k]["at"] = json!([p.0, p.1]) } }
            for k in ["junction", "no_connect"] { if let Some(n) = it[k].as_str().map(str::to_string) { let p = self.pin(&n).await?.2; it[k] = json!([p.0, p.1]) } }
            if raw_by_lib(&it) {

                let id = &it["definition"]["id"]; let at = [mm(&it["position"]["x_nm"]), mm(&it["position"]["y_nm"])];
                let mut entry = json!({"symbol": {"lib": format!("{}:{}", id["library_nickname"].as_str().unwrap_or(""), id["entry_name"].as_str().unwrap_or("")), "at": at,
                    "rot": sso(&it["transform"]["orientation"]), "unit": it["unit"]["unit"].as_u64().unwrap_or(1), "allow_empty": it["allow_empty"].as_bool().unwrap_or(false)}});
                let rf = it["reference_field"]["text"]["text"].as_str().filter(|r| !r.is_empty()).map(str::to_string);
                if let Some(r) = &rf { entry["symbol"]["ref"] = json!(r) }
                match (it["transform"]["mirror_x"].as_bool() == Some(true), it["transform"]["mirror_y"].as_bool() == Some(true)) { (true, false) => entry["symbol"]["mirror"] = json!("x"), (false, true) => entry["symbol"]["mirror"] = json!("y"), _ => {} }
                let t = self.symbol_template(&entry, &sheet).await?;
                if let Some(r) = rf { self.planned.insert(r, t.clone()); }

                let mut s = t; if let Some(o) = s.as_object_mut() { o.remove("id"); o.remove("path"); }
                let mut over = it.clone(); if let Some(o) = over.as_object_mut() { o.remove("definition"); o.remove("allow_empty"); }
                merge(&mut s, &over); out.push(s); continue
            }
            if !it["symbol"].is_object() { out.push(it); continue }
            let t = self.symbol_template(&it, &sheet).await?;
            if let Some(r) = it["symbol"]["ref"].as_str() { self.planned.insert(r.to_string(), t.clone()); }
            self.templates.insert(it.to_string(), t.clone()); let pins = it["symbol"]["pins"].clone(); out.push(it.clone());
            for (pin, net) in pins.as_object().into_iter().flatten() {
                let net = net.as_str().ok_or("pins is {pin: net name}")?; let all = sym_pins(&t);
                let Some(p) = all.iter().find(|x| x.0 == *pin).or_else(|| all.iter().find(|x| x.1 == *pin)) else { return Err(format!("{} has no pin `{pin}`: {}", it["symbol"]["lib"].as_str().unwrap_or(""), all.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "))) };
                let (a, q) = (p.2, ((p.2 .0 + p.3 .0 * 2.54) * 1e4_f64, (p.2 .1 + p.3 .1 * 2.54) * 1e4_f64)); let q = (q.0.round() / 1e4, q.1.round() / 1e4);
                let mut wire = json!({"wire": [[a.0, a.1], [q.0, q.1]]}); if !it["sheet"].is_null() { wire["sheet"] = it["sheet"].clone() } out.push(wire);

                if !self.c.power_candidate(net) {
                    let mut label=json!({"label":{"text":net,"at":[q.0,q.1]}});
                    if !it["sheet"].is_null(){label["sheet"]=it["sheet"].clone()}
                    out.push(label);
                    continue;
                }
                if self.pwr.is_none() { self.pwr = Some(self.items("symbol").await?.iter().filter_map(|(s, _)| text2(&s["reference_field"]).strip_prefix("#PWR").and_then(|n| n.parse::<u64>().ok())).max().unwrap_or(0)) }
                let n = self.pwr.unwrap() + 1;
                let mut sym = json!({"symbol": {"lib": format!("power:{net}"), "at": [q.0, q.1], "ref": format!("#PWR{n:03}")}}); if !it["sheet"].is_null() { sym["sheet"] = it["sheet"].clone() }
                match self.symbol_template(&sym, &sheet).await {
                    Ok(pt) => { self.pwr = Some(n); self.templates.insert(sym.to_string(), pt); out.push(sym) }
                    Err(e) if e.contains("not found") => { let mut l = json!({"label": {"text": net, "at": [q.0, q.1]}}); if !it["sheet"].is_null() { l["sheet"] = it["sheet"].clone() } out.push(l) }
                    Err(e) => return Err(e) }
            }
        }
        Ok(out)
    }

    fn entry_box(&self, it: &Value) -> Option<(f64, f64, f64, f64)> {
        let around = |pts: &[(f64, f64)], pad: f64| pts.iter().fold(None, |m: Option<(f64, f64, f64, f64)>, p| Some(match m { None => (p.0 - pad, p.1 - pad, p.0 + pad, p.1 + pad), Some(b) => (b.0.min(p.0 - pad), b.1.min(p.1 - pad), b.2.max(p.0 + pad), b.3.max(p.1 + pad)) }));
        if it["symbol"].is_object() { let mut pts: Vec<(f64, f64)> = pair(&it["symbol"]["at"]).into_iter().collect(); if let Some(t) = self.templates.get(&it.to_string()) { pts.extend(sym_pins(t).iter().map(|p| p.2)) } return around(&pts, 2.0) }
        if let Some(w) = it["wire"].as_array() { return around(&w.iter().filter_map(pair).collect::<Vec<_>>(), 0.3) }
        if it["label"].is_object() { let (x, y) = pair(&it["label"]["at"])?; let l = it["label"]["text"].as_str().unwrap_or("").len() as f64 * 1.1;
            return Some(match it["label"]["dir"].as_str() { Some("right") => (x - 0.5, y - 1.5, x + l, y + 0.5), Some("up" | "top") => (x - 1.5, y - l, x + 0.5, y + 0.5), Some("down" | "bottom") => (x - 1.5, y - 0.5, x + 0.5, y + l), _ => (x - l, y - 1.5, x + 0.5, y + 0.5) }) }
        for k in ["junction", "no_connect"] { if let Some(p) = pair(&it[k]) { return around(&[p], 0.3) } }
        None
    }

    async fn sheet_boxes(&mut self, sheet: &Value) -> Result<Vec<((f64, f64, f64, f64), String)>, String> {
        let want = if sheet.is_null() { self.sheets().await?.first().map(|s| s.1["path"].clone()).unwrap_or(Value::Null) } else { sheet["path"].clone() };
        let mut out = vec![]; let r2 = |v: f64| (v * 100.0).round() / 100.0;
        for kind in ["symbol", "wire", "label", "junction", "sheet"] { for (raw, sh) in self.items(kind).await? {
            if !want.is_null() && sh["path"] != want { continue }
            let rw = row(kind, &raw, false); let at = pair(&rw["at"]);
            match kind {
                "symbol" => { let mut pts: Vec<(f64, f64)> = at.into_iter().collect(); pts.extend(sym_pins(&raw).iter().map(|p| p.2)); if pts.is_empty() { continue }
                    let b = pts.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |m, p| (m.0.min(p.0), m.1.min(p.1), m.2.max(p.0), m.3.max(p.1))); out.push(((b.0 - 2.0, b.1 - 2.0, b.2 + 2.0, b.3 + 2.0), format!("{}", rw["ref"].as_str().unwrap_or("a symbol")))) }
                "wire" => if let (Some(a), Some(z)) = (pair(&rw["from"]), pair(&rw["to"])) { out.push(((a.0.min(z.0) - 0.3, a.1.min(z.1) - 0.3, a.0.max(z.0) + 0.3, a.1.max(z.1) + 0.3), format!("the wire {},{} to {},{}", r2(a.0), r2(a.1), r2(z.0), r2(z.1)))) },
                "label" => if let Some((x, y)) = at { let t = rw["text"].as_str().unwrap_or(""); out.push(((x - 0.5, y - 1.5, x + t.len() as f64 * 1.1, y + 0.5), format!("the label {t}"))) },
                "junction" => if let Some((x, y)) = at { out.push(((x - 0.3, y - 0.3, x + 0.3, y + 0.3), format!("the junction {},{}", r2(x), r2(y)))) },

                _ => { let (x, y, w, h) = (mm(&raw["position"]["x_nm"]), mm(&raw["position"]["y_nm"]), mm(&raw["size"]["x_nm"]), mm(&raw["size"]["y_nm"])); out.push(((x + 0.35, y + 0.35, x + w - 0.35, y + h - 0.35), "a sheet symbol".into())) }
            }
        } }
        Ok(out)
    }

    async fn swap(&mut self, old: &Value, lib: &str) -> Result<Value, String> {
        let (nick, entry) = lib.split_once(':').ok_or("footprint is Library:Footprint")?;
        let pad_at = |fp: &Value, n: &str| footprint_pads(fp).into_iter().find(|p| p["number"] == n).map(|p| (mm(&p["position"]["x_nm"]), mm(&p["position"]["y_nm"])));
        let (ox, oy) = (mm(&old["position"]["x_nm"]), mm(&old["position"]["y_nm"]));
        let hdr = self.header(&Value::Null); let msg = |x: f64, y: f64| { let mut m = json!({"header": hdr, "lib_id": {"library_nickname": nick, "entry_name": entry}, "position": to_xy(x, y), "layer": old["layer"]}); if old["orientation"]["value_degrees"].is_number() { m["orientation"] = old["orientation"].clone() } m };
        let ty = format!("{B}PlaceFootprintFromLibrary"); let first = msg(ox, oy);
        let mut t = self.from_library(&ty, first).await.map_err(|e| format!("footprint {lib}: {e}"))?;
        let numbered = |fp: &Value| footprint_pads(fp).into_iter().filter_map(|p| p["number"].as_str()).filter(|n| !n.is_empty()).map(str::to_owned).collect::<std::collections::BTreeSet<_>>();
        if numbered(old) != numbered(&t) {
            return Err(format!("Incompatible numbered pads on {} and {lib}. Review the schematic and sync the PCB instead.", text3(&old["reference_field"])));
        }
        let anchor = swap_anchor(old, &t).and_then(|n| Some((pad_at(old, &n)?, pad_at(&t, &n)?)));
        if let Some((a, b)) = anchor { let (dx, dy) = (a.0 - b.0, a.1 - b.1); if dx.abs() > 1e-6 || dy.abs() > 1e-6 { let again = msg(ox + dx, oy + dy); t = self.from_library(&ty, again).await? } }
        let nets: std::collections::HashMap<String, Value> = old["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Pad"))).map(|p| (p["number"].as_str().unwrap_or("").to_string(), p["net"].clone())).collect();
        let field = |i: &&Value| i["@type"].as_str().is_some_and(|t| t.ends_with(".Field"));
        let mut items: Vec<Value> = t["definition"]["items"].as_array().into_iter().flatten().filter(|i| !field(i)).cloned().collect();
        for p in items.iter_mut().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Pad"))) { if let Some(n) = nets.get(p["number"].as_str().unwrap_or("")) { p["net"] = n.clone() } }
        items.extend(old["definition"]["items"].as_array().into_iter().flatten().filter(field).cloned());
        let mut new = old.clone(); new["position"] = t["position"].clone(); if t["attributes"].is_object() { new["attributes"] = t["attributes"].clone() }
        let places = |fp: &Value| -> Vec<(String, f64, f64)> { fp["definition"]["items"].as_array().into_iter().flatten().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Pad"))).map(|p| (p["number"].as_str().unwrap_or("").to_string(), mm(&p["position"]["x_nm"]), mm(&p["position"]["y_nm"]))).collect() };
        let now = places(&t); for (num, x, y) in places(old) { if !now.iter().any(|n| n.0 == num && (n.1 - x).abs() < 1e-4 && (n.2 - y).abs() < 1e-4) { if let Some(net) = nets.get(&num).and_then(|n| n["name"].as_str()).filter(|n| !n.is_empty()) { self.vacated.push((net.to_string(), x, y)) } } }
        new["definition"] = t["definition"].clone(); new["definition"]["items"] = json!(items);
        Ok(new)
    }

    async fn settle(&mut self, i: usize) -> Result<(), String> {
        if self.commit.is_some() { let m = self.message.clone(); self.end("CMA_COMMIT", &m).await?; self.split_state = batch::SplitState::BeforeOp(i + 1); self.cache.clear() }
        Ok(())
    }

    async fn sheet_dir(&mut self, sheet: &Value) -> Result<String, String> {
        let mut dir = self.dir.clone();
        let ids: Vec<String> = sheet["path"].as_array().into_iter().flatten().skip(1).filter_map(|k| k["value"].as_str().map(str::to_string)).collect();
        if ids.is_empty() { return Ok(dir) }
        let all = self.items("sheet").await?;
        for id in ids {
            let Some((raw, _)) = all.iter().find(|(r, _)| r["id"]["value"].as_str() == Some(id.as_str())) else { return Err("the sheet above the new one was not found among the schematic's sheet symbols".into()) };
            let f = text2(&raw["filename_field"]).replace('\\', "/"); let full = if f.starts_with('/') { f } else { format!("{dir}/{f}") };
            dir = std::path::Path::new(&full).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or(dir);
        }
        Ok(dir)
    }

    async fn add_sheets(&mut self, i: usize, op: &Value, items: &[Value]) -> Result<Vec<Value>, String> {
        if self.board { return Err("a sheet is added to a schematic, not a board".into()) }
        struct New { parent: Value, raw: Value, file: String, full: String, below: String, paper: Option<super::knew::Paper>, title: Option<[String; 13]> }
        let mut plan: Vec<New> = vec![];
        for it in items {
            let v = &it["sheet"];
            if let Some(bad) = v.as_object().into_iter().flatten().map(|(k, _)| k.as_str()).find(|k| !SHEET_KEYS.contains(k)) { return Err(format!("a new sheet has no `{bad}`: {}", SHEET_KEYS.join(", "))) }
            let parent = self.sheet(if v["parent"].is_null() { &op["sheet"] } else { &v["parent"] }).await?;
            let dir = self.sheet_dir(&parent).await?;
            let (file, full) = sheet_file(&dir, v["file"].as_str().unwrap_or(""))?; let full = self.c.routed(&full);
            if self.new_sheets.contains(&full) { return Err(format!("two new sheets name the file {file}: each new sheet has a file of its own")) }
            if self.c.exists(&full) == Some(true) { return Err(sheet_exists(&file)) }

            let mut raw = build_sheet(v)?; raw["filename_field"]["text"]["text"] = json!(full);
            let name = v["name"].as_str().unwrap_or("").trim();
            let all = self.sheets().await?;
            let above = if parent.is_null() { all.first().map(|(h, _)| h.clone()).unwrap_or_else(|| "/".into()) } else { all.iter().find(|(_, p)| *p == parent).map(|(h, _)| h.clone()).unwrap_or_else(|| "/".into()) };
            let below = format!("{}/{name}", above.trim_end_matches('/'));
            if all.iter().any(|(h, _)| h.trim_end_matches('/') == below) || plan.iter().any(|n| n.below == below) { return Err(format!("the sheet {below} is already there: a new sheet has a name no other sheet beside it has")) }
            let (paper, title) = (super::knew::paper(v)?, super::knew::title(v)?);
            self.new_sheets.push(full.clone()); plan.push(New { parent, raw, file, full, below, paper, title });
        }
        self.begin().await?; let mut out = vec![]; let mut made: Vec<(Value, Value)> = vec![];
        for n in &plan {
            if let Some(d) = std::path::Path::new(&n.full).parent() { self.c.make_dir(&d.to_string_lossy()) }
            let r = self.c.call(&format!("{C}CreateItems"), json!({"header": self.header(&n.parent), "items": [n.raw]})).await?;
            if let Some(bad) = status_bad(&r, "created_items") { return Err(bad) }
            for c in r["created_items"].as_array().into_iter().flatten() { let mut it = c["item"].clone(); it["filename_field"]["text"]["text"] = json!(n.file);
                let mut rw = row("sheet", &it, false); if let Some(o) = rw.as_object_mut() { o.remove("id"); if o.get("page").is_some_and(|p| p == "") { o.remove("page"); } } out.push(rw); made.push((n.parent.clone(), it)) }
        }

        let m = self.message.clone(); self.end("CMA_COMMIT", &m).await?; self.split_state = batch::SplitState::SheetsInOp { op: i + 1, only_sheets: false }; self.cache.clear(); self.sheets = None;

        self.begin().await?;
        let mut named = Ok(());
        for (parent, it) in &made {
            named = match self.c.call(&format!("{C}UpdateItems"), json!({"header": self.header(parent), "items": [slim("sheet", it.clone(), true)]})).await { Ok(r) => status_bad(&r, "updated_items").map_or(Ok(()), Err), Err(e) => Err(e) };
            if named.is_err() { break }
        }
        if let Err(e) = named {

            let _ = self.end("CMA_DROP", "").await; self.begin().await?;
            for (parent, it) in &made { let _ = self.c.call(&format!("{C}DeleteItems"), json!({"header": self.header(parent), "item_ids": [it["id"]]})).await; }
            let m = self.message.clone(); self.end("CMA_COMMIT", &m).await?; self.new_sheets.clear(); self.sheets = None; self.cache.clear();
            return Err(format!("the new sheets were made, but KiCad did not take their file names ({e}), so they were removed again"));
        }
        self.end("CMA_COMMIT", &m).await?; self.cache.clear();
        for (k, n) in plan.iter().enumerate() {
            if n.paper.is_none() && n.title.is_none() { continue }
            let Some((_, at)) = self.sheets().await?.into_iter().find(|(h, _)| h.trim_end_matches('/') == n.below) else { return Err(format!("the new sheet {} was made, but KiCad's hierarchy does not show it yet, so its paper and title block were not set", n.below)) };
            let mut doc = self.doc.clone(); doc["sheet_path"] = at;
            if let Some(p) = &n.paper { self.c.call(&format!("{C}SetPageSettings"), json!({"document": doc, "page_settings": p.settings()})).await.map_err(|e| format!("the new sheet {}'s paper: {e}", n.below))?; if let Some(o) = out.get_mut(k) { o["paper"] = json!(p.sexpr().replace('"', "")) } }
            if let Some(t) = &n.title { self.c.call(&format!("{C}SetTitleBlockInfo"), json!({"document": doc, "title_block": super::knew::title_info(t)})).await.map_err(|e| format!("the new sheet {}'s title block: {e}", n.below))?; }
        }
        Ok(out)
    }

    async fn model(&mut self) -> Result<(super::kroute::Board, Value), String> {
        let en = self.c.call(&format!("{B}GetBoardEnabledLayers"), json!({"board": self.doc})).await?;
        let enabled: Vec<String> = en["layers"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect();
        let mut raw: Vec<Vec<Value>> = vec![];
        for k in ["footprint", "track", "arc", "via", "zone", "shape"] { raw.push(self.items(k).await?.into_iter().map(|(v, _)| v).collect()) }
        let rules = self.c.call(&format!("{B}GetBoardDesignRules"), json!({"board": self.doc})).await?;
        let nets = self.c.call(&format!("{B}GetNets"), json!({"board": self.doc})).await?;
        let names: Vec<Value> = nets["nets"].as_array().into_iter().flatten().filter(|n| n["name"].as_str().is_some_and(|s| !s.is_empty())).map(|n| json!({"name": n["name"]})).collect();
        let classes = self.c.call(&format!("{B}GetNetClassForNets"), json!({"net": names})).await?["classes"].clone();
        let fps = self.routing_footprints(&raw[0]).await?;
        Ok((super::kroute::Board::from_raw(&enabled, fps, &raw[1], &raw[2], &raw[3], &raw[4], &raw[5], &rules["rules"]["constraints"], &classes), classes))
    }

    async fn update(&mut self, kind: &str, items: Vec<(Value, Value, bool)>) -> Result<Value, String> {

        if kind == "zone" && self.cache.get("zone").is_none_or(|zones| zones.len() != items.len()) {
            self.staged_refill.all = true;
        }
        self.begin_update().await?;
        if kind == "footprint" {

            self.staged_refill.all = true;
            for (raw, _, _) in &items { self.replaced.insert(text3(&raw["reference_field"]).to_string()); }
        }
        let n = items.len(); let mut by: Vec<(Value, Vec<Value>)> = vec![];
        let fields = items.iter().any(|(_, _, body)| *body) || kind == "symbol";
        let rows: Vec<Value> = items.iter().take(SHOWN).map(|(raw, _, _)| { let mut r = row(kind, raw, fields); if let Some(o) = r.as_object_mut() { o.remove("id"); } r }).collect();
        let only = std::mem::take(&mut self.only);
        for (raw, sheet, body) in items {
            if kind == "zone" && !self.staged_refill.all {
                if matches!(raw["type"].as_str(), Some("ZT_RULE_AREA" | "ZT_GRAPHICAL")) { self.staged_refill.all = true }
                else { self.staged_refill.zones.push(raw["id"].clone()) }
            }

            let it = if !only.is_empty() { let mut p = json!({"@type": raw["@type"], "id": raw["id"]}); for k in &only { p[*k] = json!({"text": {"text": {"text": raw[*k]["text"]["text"]["text"]}}}) } p } else { slim(kind, raw, body) };
            match by.iter_mut().find(|(s, _)| *s == sheet) { Some((_, v)) => v.push(it), None => by.push((sheet, vec![it])) }
        }
        for (sheet, its) in by {
            let r = self.c.call(&format!("{C}UpdateItems"), json!({"header": self.header(&sheet), "items": its})).await?;
            if let Some(bad) = status_bad(&r, "updated_items") { return Err(bad) }
            self.deferred += r["updated_items"].as_array().into_iter().flatten().filter(|i| i["status"]["code"] == "ISC_DEFERRED").count();
        }
        Ok(if n <= SHOWN { json!(rows) } else { json!(n) })
    }
    async fn update_body(&mut self, kind: &str, items: Vec<(Value, Value)>) -> Result<Value, String> { self.update(kind, items.into_iter().map(|(r, s)| (r, s, true)).collect()).await }

    async fn flip(&mut self, picked: Vec<(Value, Value)>, target: Option<&str>) -> Result<Value, String> {
        let mut ids = vec![];
        for (fp, _) in &picked {
            let layer = fp["layer"].as_str().ok_or("missing footprint layer")?;
            if !matches!(layer, "BL_F_Cu" | "BL_B_Cu") { return Err(format!("unexpected footprint layer {layer}")) }
            if target == Some(layer) { continue }
            if fp["id"]["value"].as_str().unwrap_or("").is_empty() { return Err("missing footprint id".into()) }
            ids.push(fp["id"].clone());
        }
        let mut rows = vec![];
        if !ids.is_empty() {
            self.begin_update().await?;
            self.replaced.extend(picked.iter().map(|(raw, _)| text3(&raw["reference_field"]).to_string()));
            let r = self.c.call(&format!("{B}FlipItems"), json!({"header": self.header(&Value::Null), "items": ids, "direction": "BFD_LEFT_RIGHT"})).await?;
            if let Some(bad) = status_bad(&r, "flipped_items") { return Err(bad) }
            let results = r["flipped_items"].as_array().ok_or("FlipItems returned no results")?;
            if r["status"] != "IRS_OK" || results.len() != ids.len() {
                return Err(format!("FlipItems returned {} for {} of {} footprints", r["status"], results.len(), ids.len()))
            }
            for (result, id) in results.iter().zip(&ids) {
                let item = &result["item"];
                if result["status"]["code"] != "ISC_OK" || item["id"] != *id || target.is_some_and(|t| item["layer"] != t) {
                    return Err(format!("KiCad did not confirm the flip of {id}"))
                }
                if rows.len() < SHOWN { rows.push(row("footprint", item, false)) }
            }
            self.staged_refill.all = true;
        }
        let changed = if ids.len() <= SHOWN { json!(rows) } else { json!(ids.len()) };
        Ok(if target.is_some() { json!({"updated": changed}) } else { json!({"flipped": changed}) })
    }

    async fn stackup_by_file(&mut self, arg: &Value) -> Result<Value, String> {
        const NO: &str = "this change requires a guarded file edit (removing layers or missing live support), and the stackup was not written to the saved board instead";
        if let Err(why) = self.stackup_file { return Err(format!("{NO}: {why}. The stackup was not changed")) }
        match self.c.call(&format!("{C}GetDocumentModifiedState"), json!({"document": self.doc})).await {
            Ok(r) if r["state"] == "DMS_UNMODIFIED" => {}
            Ok(r) if r["state"] == "DMS_MODIFIED" => return Err(format!("{NO}: the board has unsaved changes in KiCad, which reading the file again would lose. Save them first (any kicad_edit call without save: false), then send the stackup op again. The stackup was not changed")),
            Ok(r) => return Err(format!("{NO}: KiCad did not say whether the board has unsaved changes ({}). The stackup was not changed", r["state"])),
            Err(e) => return Err(format!("{NO}: whether the board has unsaved changes in KiCad could not be asked ({e}). The stackup was not changed")),
        }
        let done = self.c.stackup_file(vec![arg.clone()]).await?;
        let mut v = done["results"][0].clone();
        if done["changed"] == json!(true) {
            if let Err(e) = self.reload_from_file().await { return Err(format!("{} ({}), but KiCad did not read the board again: {e}. The file has the new stackup; do not send the op again: {{revert: true}} makes KiCad read it", STACKUP_FILE_WRITTEN, self.path)) }
            v["written"] = json!("to the saved board file, which KiCad read again");
        }
        Ok(v)
    }

    async fn reload_from_file(&mut self) -> Result<(), String> {
        self.end("CMA_DROP", "").await?;
        let ty = if self.board { "DOCTYPE_PCB" } else { "DOCTYPE_SCHEMATIC" };
        if self.c.served() == Some(super::ipc::HEADLESS) {
            self.c.call(&format!("{C}CloseDocument"), json!({"document": self.doc})).await?;
            self.doc = self.c.call(&format!("{C}OpenDocument"), json!({"type": ty, "path": self.path})).await?["document"].clone();
        } else {
            match self.c.call(&format!("{C}RevertDocument"), json!({"document": self.doc})).await {
                Ok(_) => {}
                Err(e) if self.c.served() != Some(super::ipc::EMBEDDED) && (e.contains("not available in headless KiCad") || e.contains("AS_UNIMPLEMENTED")) => {
                    self.c.call(&format!("{C}CloseDocument"), json!({"document": self.doc})).await?;
                    self.doc = self.c.call(&format!("{C}OpenDocument"), json!({"type": ty, "path": self.path})).await?["document"].clone();
                }
                Err(e) => return Err(e),
            }
        }
        self.cache.clear();
        self.sheets = None;
        self.refill = Refills::default();
        self.stackup_unconfirmed = false;
        self.expect.clear();
        self.wrote = false;
        Ok(())
    }
    async fn op(&mut self, i: usize, op: &Value) -> Result<Value, String> {
        if self.closed { return Err("the document was closed by an earlier op".into()) }

        match verb(op) { "describe" | "find" | "corridor" | "route" | "optimize" | "place" | "check" | "reload_library" | "revert" | "close" | "lib_inspect" | "lib_search" | "lib_table" | "lib_items" | "lib_item" | "lib_save" | "lib_import" => {}
            "stackup" if !stackup::writes(&op["stackup"]) => {}
            "import_netlist" => if op["import_netlist"]["dry_run"].as_bool() != Some(true) { self.touch_all = true },
            "place_footprint" => for it in match &op["place_footprint"] { Value::Array(a) => a.clone(), o => vec![o.clone()] } {
                match it["ref"].as_str().or(it["reference"].as_str()) { Some(r) if !r.is_empty() => self.touched.push(r.to_string()), _ => self.touch_all = true }
            },
            v @ ("move" | "set" | "flip") => {
                if v == "set" {
                    if let Ok(Some(psel)) = attrs::pad_selector(&op[v], self.board) {
                        match attrs::pad_touched_refs(&psel) { Some(rs) => self.touched.extend(rs), None => self.touch_all = true }
                    } else if let Ok(Some(fop)) = attrs::extract_field_op(v, op, self.board) {
                        match &fop.parent_sel["ref"] { Value::String(r) if !r.contains(['*', '?']) => self.touched.push(r.clone()), Value::Array(a) => self.touched.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => self.touch_all = true }
                    } else {
                        match &op[v] { Value::String(r) => self.touched.push(r.clone()), Value::Array(a) => self.touched.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => self.touch_all = true }
                    }
                } else if v == "move" {
                    if let Ok(Some(fop)) = attrs::extract_field_op(v, op, self.board) {
                        match &fop.parent_sel["ref"] { Value::String(r) if !r.contains(['*', '?']) => self.touched.push(r.clone()), Value::Array(a) => self.touched.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => self.touch_all = true }
                    } else {
                        match &op[v] { Value::String(r) => self.touched.push(r.clone()), Value::Array(a) => self.touched.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => self.touch_all = true }
                    }
                } else {
                    match &op[v] { Value::String(r) => self.touched.push(r.clone()), Value::Array(a) => self.touched.extend(a.iter().filter_map(|x| x.as_str().map(str::to_string))), _ => self.touch_all = true }
                }
            }
            "add" => for it in match &op["add"] { Value::Array(a) => a.clone(), o => vec![o.clone()] } { match it["track"]["net"].as_str().or(it["via"]["net"].as_str()).or(it["symbol"]["ref"].as_str()) { Some(n) if !n.is_empty() => self.touched.push(n.to_string()), _ => self.touch_all = true } },
            _ => self.touch_all = true }
        match verb(op) {

            "stackup" => {
                let arg = &op["stackup"];
                if stackup::writes(arg) { self.settle(i).await?; }
                let mut write_started = false;
                let result = stackup::run(self.c, &self.doc, arg, &mut write_started).await;
                if write_started {
                    self.stackup_unconfirmed = result.is_err();
                    self.wrote = true;
                    self.refill.all = true;
                    self.cache.clear();
                } else if matches!(&result, Err(e) if e == stackup::NEEDS_FILE) {
                    return self.stackup_by_file(arg).await;
                }
                result
            }

            v @ ("lib_items" | "lib_item" | "lib_save" | "lib_import") => parts::run(self.c, &self.doc, self.board, v, &op[v]).await,
            "find" => {
                let sel = if let Ok(Some(psel)) = attrs::pad_selector(&op["find"], self.board) { psel }
                    else if let Some(k) = op["find"].as_str() { json!({"kind": k}) }
                    else { selector(&op["find"], self.board) };
                let kind = sel["kind"].as_str().unwrap_or("").to_string(); let limit = sel["limit"].as_u64().map_or(ROWS, |n| n as usize);
                if kind == "net" { let r = self.c.call(&format!("{B}GetNets"), json!({"board": self.doc})).await?;
                    let names: Vec<&str> = r["nets"].as_array().into_iter().flatten().filter_map(|n| n["name"].as_str()).filter(|n| !n.is_empty() && sel["name"].as_str().map_or(true, |p| glob(p, n))).collect();
                    let total = names.len();
                    let (mut kept, mut size) = (vec![], 0usize);
                    for name in names.into_iter().take(limit) { size += name.len() + 3; if size > FIND_CHARS && !kept.is_empty() { break } kept.push(name) }
                    let mut out = json!({"nets": kept});
                    if total > kept.len() { out["total"] = json!(total); out["truncated"] = json!(total - kept.len()); out["more"] = json!(format!("{} more: narrow the selector (name glob) or give limit", total - kept.len())) }
                    return Ok(out) }

                self.settle(i).await?;
                let wf = sel["fields"].as_bool().unwrap_or(false);
                let rows: Vec<Value> = if kind == "pad" { let fsel = json!({"kind": "footprint", "ref": sel["ref"].clone()}); let fps = if sel["ref"].is_null() { self.items("footprint").await? } else { self.pick(&fsel).await? };
                        fps.iter().flat_map(|(f, _)| pad_rows(f)).filter(|r| attrs::pad_matches(&sel, r)).collect() }
                    else if sel["raw"].as_bool().unwrap_or(false) { self.pick(&sel).await?.into_iter().map(|(raw, _)| raw).collect() }
                    else { self.pick(&sel).await?.iter().map(|(raw, _)| row(&kind, raw, wf)).collect() };
                let n = rows.len(); let (mut kept, mut size) = (vec![], 0usize);
                for r in rows.into_iter().take(limit) {
                    let r = if r.to_string().len() > FIND_CHARS { compact_raw_item(&r, FIND_CHARS) } else { r };
                    size += r.to_string().len(); if size > FIND_CHARS && !kept.is_empty() { break } kept.push(r)
                }
                let shown = kept.len(); let mut out = json!({"rows": kept});
                if n > shown { out["total"] = json!(n); out["truncated"] = json!(n - shown); out["more"] = json!(format!("{} more: narrow the selector (ref, net, layer, a smaller near){}", n - shown, if shown < limit.min(n) { "" } else { " or give limit" })) }
                Ok(out)
            }
            v @ ("move" | "set" | "flip") => {

                if let Some(fop) = attrs::extract_field_op(v, op, self.board)? {
                    if self.commit.is_some() { self.settle(i).await?; }
                    let kind = fop.parent_sel["kind"].as_str().unwrap_or(if self.board { "footprint" } else { "symbol" }).to_string();
                    let picked = self.pick(&fop.parent_sel).await?;
                    if picked.is_empty() { return Err(format!("nothing matches {}", fop.parent_sel)) }
                    if let Some(want) = fop.parent_sel["ref"].as_array() {
                        for w in want.iter().filter_map(Value::as_str).filter(|w| !w.contains(['*', '?'])) {
                            if !picked.iter().any(|(r, _)| row(&kind, r, false)["ref"] == json!(w)) { return Err(format!("no {kind} `{w}`")) }
                        }
                    }
                    let mut ups = vec![];
                    let mut field_rows = vec![];
                    for (mut raw, sheet) in picked {
                        let res = attrs::apply_field_op(&kind, &mut raw, &fop)?;
                        if kind == "symbol" {
                            let r = text2(&raw["reference_field"]).to_string();
                            self.planned.remove(&r);
                            self.expect.extend(res.expect);
                        }
                        field_rows.extend(res.rows);
                        ups.push((raw, sheet, res.body));
                    }
                    let before = self.deferred;
                    let _ = self.update(&kind, ups).await?;
                    let n = field_rows.len();
                    let shown = if n <= SHOWN { json!(field_rows) } else { json!(n) };
                    return Ok(if self.deferred > before { json!({"updated": shown, "deferred": self.deferred - before}) } else { json!({"updated": shown}) });
                }

                if v == "set" {
                    if let Some(psel) = attrs::pad_selector(&op[v], self.board)? {
                        let with: Map<String, Value> = op.as_object().map(|o| o.iter().filter(|(k, _)| k.as_str() != "set").map(|(k, v)| (k.clone(), v.clone())).collect()).unwrap_or_default();
                        if with.is_empty() { return Err("set pad takes size, shape, teardrop, mask_margin, paste_margin, net, ...".into()) }
                        let with_val = Value::Object(with);
                        if self.commit.is_some() { self.settle(i).await?; }
                        let fps = if psel.get("ref").is_some_and(|r| !r.is_null()) {
                            let fsel = json!({"kind": "footprint", "ref": psel["ref"].clone()});
                            self.pick(&fsel).await?
                        } else {
                            self.items("footprint").await?
                        };
                        let (mod_fps, expected_pads) = attrs::apply_pads_on_footprints(fps, &psel, &with_val)?;
                        self.staged_refill.all = true;
                        let before = self.deferred;
                        self.begin().await?;
                        let mut by: Vec<(Value, Vec<Value>)> = vec![];
                        for (raw, sheet) in mod_fps {
                            let it = slim("footprint", raw, true);
                            match by.iter_mut().find(|(s, _)| *s == sheet) { Some((_, v)) => v.push(it), None => by.push((sheet, vec![it])) }
                        }
                        let mut returned_items = vec![];
                        for (sheet, its) in by {
                            let r = self.c.call(&format!("{C}UpdateItems"), json!({"header": self.header(&sheet), "items": its})).await?;
                            if let Some(bad) = status_bad(&r, "updated_items") { return Err(bad) }
                            for entry in r["updated_items"].as_array().into_iter().flatten() {
                                if entry["status"]["code"] == "ISC_DEFERRED" { self.deferred += 1; }
                                returned_items.push(entry.clone());
                            }
                        }
                        let (actual_pads, warnings) = attrs::extract_pad_readback(&returned_items, &expected_pads, &with_val);
                        let n = actual_pads.len();
                        let shown = if n <= SHOWN { json!(actual_pads) } else { json!(n) };
                        let mut out = json!({"updated": shown});
                        if self.deferred > before { out["deferred"] = json!(self.deferred - before); }
                        if !warnings.is_empty() { out["warnings"] = json!(warnings); }
                        return Ok(out);
                    }
                }
                let sel = selector(&op[v], self.board); let kind = sel["kind"].as_str().unwrap_or("").to_string();
                let side = v == "set" && kind == "footprint" && (op.get("layer").is_some() || op.get("side").is_some());
                let target = if v == "flip" || side {
                    if !self.board || kind != "footprint" { return Err("flip applies only to PCB footprints".into()) }
                    if op.as_object().unwrap().len() != (if side { 2 } else { 1 }) { return Err("flip or set the side in its own op".into()) }
                    let target = if side {
                        Some(match op.get("side").unwrap_or(&op["layer"]).as_str().unwrap_or("").trim().to_ascii_lowercase().as_str() {
                            "front" | "top" | "f.cu" | "bl_f_cu" => "BL_F_Cu",
                            "back" | "bottom" | "b.cu" | "bl_b_cu" => "BL_B_Cu",
                            _ => return Err("footprint side must be front (F.Cu) or back (B.Cu)".into()),
                        })
                    } else { None };

                    self.settle(i).await?;
                    target
                } else { None };

                let mine = match &sel["ref"] { Value::String(r) => self.planned.contains_key(r), Value::Array(a) => a.iter().filter_map(Value::as_str).any(|r| self.planned.contains_key(r)), _ => false };

                let changed = kind == "footprint" && self.replaced.iter().any(|r| sel["ref"].is_null() || same(&sel["ref"], &json!(r)));

                if changed && !self.staged {
                    if let Some(refs) = sel["ref"].as_array() {
                        let unchanged: Vec<_> = refs.iter().filter_map(Value::as_str)
                            .filter(|r| !r.contains(['*', '?']) && !self.replaced.contains(*r)).collect();
                        if !unchanged.is_empty() {
                            let items = self.items("footprint").await?;
                            for name in unchanged {
                                if !items.iter().any(|(raw, _)| text3(&raw["reference_field"]) == name) {
                                    return Err(format!("no footprint `{name}`"))
                                }
                            }
                        }
                    }
                }
                if self.commit.is_some() && (mine || self.staged || changed) { self.settle(i).await? }
                let picked = self.pick(&sel).await?;
                if picked.is_empty() { return Err(format!("nothing matches {sel}")) }

                if let Some(want) = sel["ref"].as_array() { for w in want.iter().filter_map(Value::as_str).filter(|w| !w.contains(['*', '?'])) { if !picked.iter().any(|(r, _)| row(&kind, r, false)["ref"] == json!(w)) { return Err(format!("no {kind} `{w}`")) } } }
                if v == "flip" || side { return self.flip(picked, target).await }
                let mut with = op.as_object().map(|o| o.iter().filter(|(k, _)| if v == "move" { !matches!(k.as_str(), "move" | "by" | "to") } else { k.as_str() != "set" }).map(|(k, v)| (k.clone(), v.clone())).collect::<Map<_, _>>()).unwrap_or_default();
                if v == "move" { if let Some(to) = op.get("to") { with.insert("at".into(), to.clone()); } if op.get("by").is_none() && with.is_empty() { return Err("move takes by: [dx, dy], to: [x, y] and/or rot".into()) } }
                else if with.is_empty() { return Err("set takes the row keys to change (value, fields, at, rot, name, clearance, ...)".into()) }

                if kind == "symbol" && with.get("raw").is_some_and(|r| !r["definition"].is_null()) {
                    return Err("a symbol's library symbol (raw definition, its library id) is not changed by set: KiCad's update of a placed symbol keeps it. Delete the symbol and add the other one (add {symbol: {lib, ref, at}}), then join its pins again".into()) }
                let mut ups = vec![];
                let swap = if kind == "footprint" { with.remove("footprint") } else { None };
                if let Some(lib) = &swap { let lib = lib.as_str().ok_or("footprint is Library:Footprint")?.to_string(); self.settle(i).await?;
                    let mut done = vec![]; for (raw, sheet) in &picked { self.added.push(text3(&raw["reference_field"]).to_string()); done.push((self.swap(raw, &lib).await?, sheet.clone())) }
                    if with.is_empty() { let mut pads: Vec<Value> = done.iter().flat_map(|(f, _)| pad_rows(f)).map(|mut p| { if let Some(o) = p.as_object_mut() { o.remove("id"); o.remove("pin"); } p }).collect();
                        let n = done.len(); self.update_body("footprint", done).await?;
                        let pads_total = pads.len();
                        let mut out = json!({"swapped": n, "footprint": lib});
                        if pads_total > CAP_PADS { pads.truncate(CAP_PADS); out["pads"] = json!(pads); out["pads_total"] = json!(pads_total); out["pads_truncated"] = json!(pads_total - CAP_PADS); } else { out["pads"] = json!(pads); }
                        return Ok(out) }
                    return Err("footprint goes in a set of its own (then set the other keys)".into()) }
                if kind == "footprint" && (with.contains_key("ref") || with.contains_key("raw")) {
                    self.replaced.extend(picked.iter().map(|(raw, _)| text3(&raw["reference_field"]).to_string()));
                }
                for (mut raw, sheet) in picked {
                    let mut w = with.clone();
                    if let Some((dx, dy)) = op.get("by").map(|b| pair(b).ok_or("by is [dx, dy] in mm")).transpose()? { let at = row(&kind, &raw, false); let k = if at.get("at").is_some() { "at" } else { return Err(format!("a {kind} moves with set: from/to")) };
                        let (x, y) = pair(&at[k]).unwrap_or((0.0, 0.0)); w.insert("at".into(), json!([x + dx, y + dy])); }

                    let geometry = self.board && !matches!(kind.as_str(), "zone" | "footprint");
                    let affected_before = geometry && affects_pours(&kind, &raw);
                    let body = apply(&kind, &mut raw, &Value::Object(w))?;
                    if affected_before || (geometry && affects_pours(&kind, &raw)) { self.staged_refill.all = true }
                    if kind == "symbol" { let r = text2(&raw["reference_field"]).to_string(); self.planned.remove(&r); if (v == "move" || with.contains_key("at") || with.contains_key("rot")) && !self.added.contains(&r) { self.added.push(r.clone()) }
                        if let Some(x) = with.get("value").and_then(Value::as_str) { self.expect.push((r.clone(), "Value".into(), x.into())) }
                        if let Some(x) = with.get("footprint").and_then(Value::as_str) { self.expect.push((r.clone(), "Footprint".into(), x.into())) }
                        for (n, t) in with.get("fields").and_then(Value::as_object).into_iter().flatten() { self.expect.push((r.clone(), n.clone(), t.as_str().unwrap_or("").into())) } }
                    ups.push((raw, sheet, body));
                }
                if self.field_fixes && kind == "footprint" && v == "set" && !with.is_empty() && with.keys().all(|k| matches!(k.as_str(), "value" | "ref")) {
                    self.only = with.keys().map(|k| if k == "value" { "value_field" } else { "reference_field" }).collect() }
                let before = self.deferred; let rows = self.update(&kind, ups).await?;

                Ok(if self.deferred > before { json!({"updated": rows, "deferred": self.deferred - before}) } else { json!({"updated": rows}) })
            }
            "add" => {
                let mut list = match &op["add"] { Value::Array(a) => a.clone(), o => vec![o.clone()] }; let mut note = Map::new();
                if !self.board && list.iter().any(|it| it.get("zone").is_some()) { return Err("zones require a PCB".into()) }

                let mut sheets_made = vec![];
                if list.iter().any(|it| it["sheet"].is_object()) {
                    let (sh, rest): (Vec<Value>, Vec<Value>) = list.into_iter().partition(|it| it["sheet"].is_object());
                    sheets_made = self.add_sheets(i, op, &sh).await?; self.sch_added = true; list = rest;
                    if list.is_empty() {
                        self.split_state = batch::SplitState::SheetsInOp { op: i + 1, only_sheets: true };
                        return Ok(json!({"created": sheets_made, "new_sheets": NEW_SHEETS}));
                    }
                }
                if !self.board {
                    self.sch_added = true;
                    self.explicit_wires_added += list.iter().filter(|it| it["wire"].is_array()).count();
                    self.symbols_added += list.iter().filter(|it| it["symbol"].is_object() && !it["symbol"]["ref"].as_str().unwrap_or("").starts_with('#')).count();
                    self.pin_stubs_added += list.iter().filter_map(|it| it["symbol"]["pins"].as_object()).map(|m| m.len()).sum::<usize>();

                    if list.iter().any(|it| it["symbol"].is_object() || it.to_string().contains('.')) { self.settle(i).await? }
                    let (asked, pwr0) = (list.clone(), self.pwr); list = self.expand(op, asked.clone()).await?;
                    if list.iter().any(|it| it["symbol"].is_object()) {

                        let sheet = self.sheet(&op["sheet"]).await?; let there = self.sheet_boxes(&sheet).await?;
                        let boxes: Vec<(f64, f64, f64, f64)> = list.iter().filter_map(|it| self.entry_box(it)).collect();
                        let hit = |b: &(f64, f64, f64, f64), o: &(f64, f64, f64, f64), dx: f64, dy: f64| b.0 + dx < o.2 && b.2 + dx > o.0 && b.1 + dy < o.3 && b.3 + dy > o.1;
                        let over = |dx: f64, dy: f64| -> Vec<&str> { let mut v: Vec<&str> = there.iter().filter(|(o, _)| boxes.iter().any(|b| hit(b, o, dx, dy))).map(|(_, w)| w.as_str()).collect(); v.dedup(); v };
                        let g = boxes.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |m, b| (m.0.min(b.0), m.1.min(b.1), m.2.max(b.2), m.3.max(b.3)));

                        let given = op["fit"].as_array().filter(|a| a.len() == 4).map(|a| a.iter().map(|v| v.as_f64().unwrap_or(0.0)).collect::<Vec<_>>());
                        let area = given.clone().unwrap_or_else(|| { let e = there.iter().fold(g, |m, (b, _)| (m.0.min(b.0), m.1.min(b.1), m.2.max(b.2), m.3.max(b.3))); vec![e.0, e.1, e.2, e.3] });
                        let inside = |dx: f64, dy: f64| g.0 + dx >= area[0] && g.1 + dy >= area[1] && g.2 + dx <= area[2] && g.3 + dy <= area[3];
                        let was = over(0.0, 0.0);
                        if op["fit"] != json!(false) && (!was.is_empty() || (given.is_some() && !inside(0.0, 0.0))) {
                            let n = (((area[2] - area[0]).max(area[3] - area[1]) / 1.27).ceil() as i64).clamp(1, 300); let mut best: Option<(f64, f64)> = None;
                            for ix in -n..=n { for iy in -n..=n { let (dx, dy) = (ix as f64 * 1.27, iy as f64 * 1.27); if best.map_or(false, |b| dx.abs() + dy.abs() >= b.0.abs() + b.1.abs()) || !inside(dx, dy) || !over(dx, dy).is_empty() { continue } best = Some((dx, dy)) } }
                            match best {
                                Some((dx, dy)) => { let r4 = |v: f64| (v * 1e4).round() / 1e4;
                                    let mv = |v: &mut Value| if let Some((x, y)) = pair(v) { *v = json!([r4(x + dx), r4(y + dy)]) };
                                    let mut moved = asked; for it in moved.iter_mut() { for k in ["symbol", "label"] { if it[k]["at"].is_array() { mv(&mut it[k]["at"]) } } for k in ["junction", "no_connect"] { if it[k].is_array() { mv(&mut it[k]) } }
                                        if let Some(w) = it["wire"].as_array_mut() { for q in w.iter_mut().filter(|q| q.is_array()) { mv(q) } } }
                                    note.insert("moved_to_free_room".into(), json!({"by": [r4(dx), r4(dy)], "it_lay_over": was.iter().take(4).collect::<Vec<_>>(), "now": "lies over nothing on the sheet"}));
                                    self.pwr = pwr0; list = self.expand(op, moved).await?; }
                                None if given.is_some() => return Err(format!("no free room for this group inside {area:?} (it is {:.1} x {:.1} mm): give a larger area or a smaller group", g.2 - g.0, g.3 - g.1)),
                                None => { note.insert("lies_over".into(), json!(was.iter().take(8).collect::<Vec<_>>())); } }
                        } else if was.is_empty() { note.insert("room".into(), json!("lies over nothing on the sheet")); } else { note.insert("lies_over".into(), json!(was.iter().take(8).collect::<Vec<_>>())); }
                    }
                }
                self.begin().await?; let mut ids = std::mem::take(&mut sheets_made); let mut by: Vec<(Value, Vec<Value>)> = vec![]; let mut quiet = 0usize;
                for it in &list { let sheet = self.sheet(if it["sheet"].is_null() { &op["sheet"] } else { &it["sheet"] }).await?;
                    let raws = match self.templates.get(&it.to_string()) { Some(t) if !self.field_fixes => vec![placed(t, &it["symbol"])], _ => build_for(it, self.board)? }; match by.iter_mut().find(|(s, _)| *s == sheet) { Some((_, v)) => v.extend(raws), None => by.push((sheet, raws)) } }
                for (sheet, raws) in by {
                    if self.board && raws.iter().any(|r| affects_pours(kind_of(r), r)) { self.staged_refill.all = true }
                    let r = self.c.call(&format!("{C}CreateItems"), json!({"header": self.header(&sheet), "items": raws})).await?;
                    if let Some(bad) = status_bad(&r, "created_items") { return Err(bad) }
                    for i in r["created_items"].as_array().into_iter().flatten() { let k = kind_of(&i["item"]); if k.is_empty() { ids.push(json!({"id": i["item"]["id"]["value"]})); continue }
                        let mut rw = row(k, &i["item"], k == "symbol");

                        if k == "symbol" { let rf = rw["ref"].as_str().unwrap_or("").to_string(); if rf.starts_with('#') { quiet += 1; continue }
                            let t = self.planned.get(&rf).cloned().unwrap_or(Value::Null); let ps = sym_pins(&t); if !ps.is_empty() && ps.len() <= 24 { rw["pins"] = Value::Object(ps.into_iter().map(|p| (p.0, json!([p.2 .0, p.2 .1]))).collect()) }
                            if let Some(o) = rw.as_object_mut() { o.remove("id"); o.remove("unit"); } self.added.push(rf) }
                        else if list.len() > 6 && matches!(k, "wire" | "junction" | "label") { quiet += 1; continue }
                        ids.push(rw) }
                }
                let total_ids = ids.len();
                let mut out = if total_ids > CAP_ITEMS {
                    ids.truncate(CAP_ITEMS);
                    json!({"created": ids, "total": total_ids, "truncated": total_ids - CAP_ITEMS})
                } else {
                    json!({"created": ids})
                };
                if quiet > 0 { out["and"] = json!(format!("{quiet} wires, labels and power symbols")) }
                for (k, v) in note { out[k.as_str()] = v }
                Ok(out)
            }
            "delete" => {
                let spec = batch::parse_delete(op, self.board)?;

                let mut refill = self.board;
                let ids: Vec<(Value, Value)> = match spec.target {
                    batch::DeleteTarget::Selector(sel) => {

                        self.settle(i).await?;
                        let picked = self.pick(&sel).await?;
                        let kind = sel["kind"].as_str().unwrap_or("");
                        refill = self.board && picked.iter().any(|(raw, _)| affects_pours(kind, raw));
                        picked.into_iter().map(|(raw, sheet)| (raw["id"].clone(), sheet)).collect()
                    }
                    batch::DeleteTarget::Ids(list) => {
                        let sheet = self.sheet(&op["sheet"]).await?;
                        list.into_iter().map(|id| (json!({"value": id}), sheet.clone())).collect()
                    }
                };
                if ids.is_empty() {
                    if spec.optional { return Ok(json!({"deleted": 0})) }
                    return Err(format!("nothing matches {}", &op["delete"]))
                }
                self.begin_update().await?; let mut by: Vec<(Value, Vec<Value>)> = vec![];
                for (id, sheet) in ids { match by.iter_mut().find(|(s, _)| *s == sheet) { Some((_, v)) => v.push(id), None => by.push((sheet, vec![id])) } }
                let mut n = 0usize;
                for (sheet, ids) in by {
                    let sent_n = ids.len();
                    let r = self.c.call(&format!("{C}DeleteItems"), json!({"header": self.header(&sheet), "item_ids": ids})).await?;
                    n += batch::check_delete_response(&r, sent_n, spec.optional)?;
                }
                if n > 0 && refill { self.staged_refill.all = true }
                Ok(json!({"deleted": n}))
            }
            "corridor" => {
                if !self.board { return Err("corridor needs a board".into()) }
                self.settle(i).await?;
                let (board, classes) = self.model().await?;
                super::kroute::corridor::measure(&board, &classes, &op["corridor"])
            }
            "route" => {
                use super::kroute as kr;
                let pats: Vec<String> = match &op["route"] { Value::String(s) => vec![s.clone()], Value::Array(a) => a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect(), _ => vec![] };
                if pats.is_empty() || !self.board { return Err("route takes a board's net names: \"/LED*\" or [\"/SDA\", \"/SCL\"]".into()) }
                self.settle(i).await?;

                self.refill_pending().await.map_err(|e| {
                    self.refill_failed = true;
                    format!("zone refill before routing failed: {e}")
                })?;
                let (mut board, classes) = self.model().await?;
                let mut nets: Vec<String> = classes.as_object().into_iter().flatten().map(|(n, _)| n.clone()).filter(|n| pats.iter().any(|p| net_match(p, n))).collect();
                let mut of_parts: Vec<String> = vec![];

                let known = nets.clone(); for p in pats.iter().filter(|p| !known.iter().any(|n| net_match(p, n))) { let (r, pad) = p.rsplit_once('.').map_or((p.as_str(), None), |(r, n)| (r, Some(n)));
                    let of: Vec<String> = board.items.iter().filter(|i| i.kind == kr::Kind::Pad && !i.net.is_empty() && ((i.of.0 == *p) || (i.of.0 == r && pad == Some(i.of.1.as_str())))).map(|i| i.net.clone()).collect();
                    if of.is_empty() { return Err(format!("no net or part matches `{p}`")) } for n in of { if !of_parts.contains(&n) { of_parts.push(n.clone()) } if !nets.contains(&n) { nets.push(n) } } }

                let mut crossing = board.crossing_nets(&pats);
                for n in &crossing { if !nets.contains(n) { nets.push(n.clone()) } }
                let atomic = op.get("atomic").map(|v| v.as_bool().ok_or("route atomic must be boolean")).transpose()?.unwrap_or(false);
                let rip = if op["ripup"].as_bool().unwrap_or(false) { nets.clone() } else { crossing.clone() };
                let plan = self.stage_ripup(&mut board, &rip).await?;
                let ripped = plan.ids.len();
                let layers = op["layers"].as_array().into_iter().flatten().map(|l| { let l = l.as_str().unwrap_or(""); board.layer(l).ok_or(format!("no copper layer `{l}`: {}", board.layers.join(", "))) }).collect::<Result<Vec<_>, _>>()?;
                let via = op["via"]["size"].as_f64().zip(op["via"]["drill"].as_f64()); let vias = op["vias"].as_bool().unwrap_or(true);
                let width = |n: &str| op["width"].as_f64().unwrap_or_else(|| mm(&classes[n]["board"]["track_width"]["value_nm"]));

                let span = |n: &String| { let bb = board.items.iter().filter(|i| i.net == *n).map(|i| i.shape.bbox()).fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |m, x| (m.0.min(x.0), m.1.min(x.1), m.2.max(x.2), m.3.max(x.3))); (bb.2 - bb.0).hypot(bb.3 - bb.1) };
                nets.sort_by(|a, z| span(a).partial_cmp(&span(z)).unwrap_or(std::cmp::Ordering::Equal));
                let ws: Vec<f64> = nets.iter().map(|n| width(n)).collect(); if let Some(k) = ws.iter().position(|w| *w <= 0.0) { return Err(format!("{} has no track width: give width", nets[k])) }
                let wof: std::collections::HashMap<String, f64> = nets.iter().cloned().zip(ws).collect(); let copper = board.layers.clone();
                let mut stands: Vec<kr::Item> = board.items.iter().filter(|i| matches!(i.kind, kr::Kind::Pad | kr::Kind::Via) && self.vacated.iter().any(|v| v.0 == i.net)).cloned().collect();
                let left = self.deadline.saturating_duration_since(std::time::Instant::now());
                if left.is_zero() { return Err(format!("kicad_edit timed out after {} before board routing", fmt_dur(self.timeouts.total))) }
                let route_limit = route_budget(op["budget"].as_f64(), self.timeouts.route, left);
                let deadline = std::time::Instant::now() + route_limit;
                type Res = Vec<(String, Result<kr::Routed, (kr::Routed, String)>)>;
                let (res, wof, budgeted, unrouted, board) = tokio::time::timeout(route_limit + std::time::Duration::from_secs(5), tokio::task::spawn_blocking(move || { let mut order = nets; let all = order.clone();
                    let mut best: Option<Res> = None; let mut budgeted = false;
                    let out_of = |d: Option<std::time::Instant>| d.map_or(false, |d| std::time::Instant::now() >= d);

                    let score = |r: &Res| (r.iter().filter(|x| x.1.is_ok()).count(), std::cmp::Reverse(r.iter().filter(|x| x.1.is_err()).count()));
                    'passes: for _ in 0..4 { let mut b = board.clone();
                        let mut res: Res = vec![]; let mut cut = false;

                        for n in &order {
                            if out_of(Some(deadline)) { cut = true; break }
                            let snap = b.clone(); let o = kr::Opts { width: wof[n], layers: layers.clone(), vias, via, planes: false, deadline: Some(deadline), steps: None };
                            let r = match kr::route_net(&mut b, n, &o) { Err(_) if layers.is_empty() && b.planes != 0 && !out_of(Some(deadline)) => { b = snap; kr::route_net(&mut b, n, &kr::Opts { planes: true, ..o }) } r => r };
                            res.push((n.clone(), r));
                            if out_of(Some(deadline)) { cut = true; break }
                        }
                        let n = res.iter().filter(|x| x.1.is_err()).count();
                        let took = best.as_ref().map_or(true, |x| score(&res) > score(x));
                        let mut next: Vec<String> = res.iter().filter(|x| x.1.is_err()).map(|x| x.0.clone()).collect(); next.extend(res.iter().filter(|x| x.1.is_ok()).map(|x| x.0.clone()));
                        if took { best = Some(res) }
                        if cut { budgeted = true; break 'passes } // (the pass's routed nets went into best above)
                        if order.len() < 2 { break }
                        if n == 0 || next == order { break } order = next }
                    let best = best.unwrap_or_default();
                    let unrouted: Vec<String> = all.into_iter().filter(|n| !best.iter().any(|(net, _)| net == n)).collect();
                    (best, wof, budgeted, unrouted, board) })).await
                    .map_err(|_| format!("board routing timed out after {} (try routing fewer nets per kicad_edit call)", fmt_dur(route_limit)))?
                    .map_err(|e| format!("the router stopped: {e}"))?;
                let (mut items, mut routed, mut failed) = (vec![], vec![], vec![]);
                for (net, r) in res { let (r, why) = match r { Ok(r) => (r, None), Err((r, e)) => (r, Some(e)) };
                    for (a, z, l) in &r.tracks { items.push(json!({"@type": format!("{BT}Track"), "start": to_xy(a.0, a.1), "end": to_xy(z.0, z.1), "width": {"value_nm": nm(wof[&net])}, "layer": layer_enum(&copper[*l]), "net": {"name": net}})) }
                    for (p, s) in &r.vias { let (a, z) = (layer_enum(&copper[s.from]), layer_enum(&copper[s.to]));
                        if !self.vacated.is_empty() { stands.push(s.item_at(*p, &net, &copper)); }

                        let mut v = if s.like.is_object() && via.is_none() { let mut v = s.like.clone(); if let Some(o) = v.as_object_mut() { o.remove("id"); o.remove("parent"); } v }
                            else { json!({"@type": format!("{BT}Via"), "type": s.ty, "pad_stack": {"type": "PST_NORMAL", "layers": [a, z], "drill": {"start_layer": a, "end_layer": z, "diameter": to_xy(s.drill, s.drill), "shape": "DS_CIRCLE"}, "copper_layers": [{"layer": "BL_F_Cu", "shape": "PSS_CIRCLE", "size": to_xy(s.size, s.size)}]}}) };
                        v["position"] = to_xy(p.0, p.1); v["net"] = json!({"name": net}); items.push(v) }
                    let mut ls: Vec<&str> = r.tracks.iter().map(|t| copper[t.2].as_str()).collect(); ls.sort(); ls.dedup();
                    let mut row = json!({"net": net, "width": wof[&net], "length": (r.length * 1000.0).round() / 1000.0, "vias": r.vias.len(), "layers": ls});

                    { let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN]; for (a, z, _) in &r.tracks { for p in [a, z] { b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)] } } for (p, _) in &r.vias { b = [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)] }
                      if b[0] <= b[2] { row["box"] = json!([b[0], b[1], b[2], b[3]]) } }
                    row["tracks"] = json!(r.tracks.len());
                    match why {
                        None => routed.push(row),
                        Some(e) => {
                            if e.contains("time budget ran out") { row["budgeted"] = json!(true) }
                            row["why"] = json!(e);
                            if let Some(fields) = r.diagnostics.as_object() { row.as_object_mut().unwrap().extend(fields.clone()) }
                            failed.push(row)
                        }
                    }
                }
                if atomic && (budgeted || !failed.is_empty() || !unrouted.is_empty()) {
                    let mut skipped = plan.skipped(&routed, &failed, &unrouted, &crossing, budgeted);
                    if budgeted { skipped["budget_s"] = json!(route_limit.as_secs_f64()) }
                    return Ok(skipped)
                }
                self.touched.extend(wof.keys().cloned());

                let (mut gone, mut cut): (Vec<Value>, Vec<Value>) = (vec![], vec![]);
                if !self.vacated.is_empty() {
                    let mut open: Vec<(String, kr::P)> = self.vacated.iter().map(|v| (v.0.clone(), kr::P(v.1, v.2))).collect();
                    let pt = |v: &Value| kr::P(mm(&v["x_nm"]), mm(&v["y_nm"]));
                    let mut old: Vec<(Value, kr::P, kr::P, f64, String, bool)> = self.items("track").await?.into_iter().map(|(r, _)| r).filter(|r| r["net"]["name"].as_str().is_some_and(|n| self.vacated.iter().any(|x| x.0 == n) && !rip.iter().any(|x| x == n)))
                        .map(|r| { let (a, z, w, l) = (pt(&r["start"]), pt(&r["end"]), mm(&r["width"]["value_nm"]), format!("{}|{}", r["net"]["name"].as_str().unwrap_or(""), r["layer"].as_str().unwrap_or(""))); (r, a, z, w, l, true) }).collect();
                    let new: Vec<(kr::P, kr::P, f64, String)> = items.iter().filter(|i| i["@type"].as_str().is_some_and(|t| t.ends_with(".Track"))).map(|i| (pt(&i["start"]), pt(&i["end"]), mm(&i["width"]["value_nm"]), format!("{}|{}", i["net"]["name"].as_str().unwrap_or(""), i["layer"].as_str().unwrap_or("")))).collect();
                    for _ in 0..40 { let mut changed = false;
                        for k in 0..old.len() { if !old[k].5 { continue } let (a, z, w, key) = (old[k].1, old[k].2, old[k].3, old[k].4.clone());
                            let Some((net, layer)) = key.rsplit_once('|') else { continue };

                            let ends: Vec<bool> = [a, z].iter().map(|e| open.iter().any(|o| o.0 == net && o.1.dist(*e) < 0.02)).collect(); if !ends[0] && !ends[1] { continue }
                            let Some(li) = copper.iter().position(|c| layer_enum(c) == layer) else { continue };

                            let mut at: Vec<f64> = vec![]; let len = a.dist(z).max(1e-9); let along = |q: kr::P| (((q.0 - a.0) * (z.0 - a.0) + (q.1 - a.1) * (z.1 - a.1)) / (len * len)).clamp(0.0, 1.0);
                            for (j, o) in old.iter().enumerate() { if j != k && o.5 && o.4 == key { for q in [o.1, o.2] { if kr::seg_dist(q, a, z) <= w / 2.0 + 1e-3 { at.push(along(q)) } } for (q, t) in [(a, 0.0), (z, 1.0)] { if kr::seg_dist(q, o.1, o.2) <= o.3 / 2.0 + 1e-3 { at.push(t) } } } }
                            for o in new.iter().filter(|o| o.3 == key) { for q in [o.0, o.1] { if kr::seg_dist(q, a, z) <= w / 2.0 + 1e-3 { at.push(along(q)) } } for (q, t) in [(a, 0.0), (z, 1.0)] { if kr::seg_dist(q, o.0, o.1) <= o.2 / 2.0 + 1e-3 { at.push(t) } } }
                            for s in stands.iter().filter(|s| s.net == net) {
                                let mask = s.layers & (1 << li);
                                for (_, shape, copper) in s.shape.pieces(mask) {
                                    if !copper { continue }
                                    let t = along(shape.anchor(a));
                                    let n = kr::P(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
                                    if shape.dist(n) <= 1e-3 { at.push(t) }
                                    for (q, end) in [(a, 0.0), (z, 1.0)] {
                                        if shape.dist(q) <= 1e-3 { at.push(end) }
                                    }
                                }
                            }
                            let (lo, hi) = at.iter().fold((f64::MAX, f64::MIN), |m, t| (m.0.min(*t), m.1.max(*t)));

                            let (lo, hi) = (if ends[0] { lo } else { 0.0 }, if ends[1] { hi } else { 1.0 });
                            let remove = at.is_empty() || (hi - lo) * len < 0.01;
                            if !remove && lo * len <= 0.01 && (1.0 - hi) * len <= 0.01 { continue }

                            let point = |t: f64| to_xy(a.0 + (z.0 - a.0) * t, a.1 + (z.1 - a.1) * t);
                            let replacement = (!remove).then(|| (point(lo), point(hi)));
                            let kept = replacement.as_ref().map(|(u, v)| kr::Shape::Capsule(pt(u), pt(v), w / 2.0));
                            if board.loses_pour_contact(net, li, &kr::Shape::Capsule(a, z, w / 2.0), kept.as_ref()) { continue }
                            changed = true;
                            if let Some((na, nz)) = replacement {
                                old[k].1 = pt(&na); old[k].2 = pt(&nz); old[k].0["start"] = na; old[k].0["end"] = nz;
                                cut.retain(|c: &Value| c["id"] != old[k].0["id"]); cut.push(old[k].0.clone());
                            } else {
                                old[k].5 = false; gone.push(old[k].0["id"].clone());
                                for (e, was) in [(a, ends[0]), (z, ends[1])] { if !was { open.push((net.to_string(), e)) } }
                            }
                        }
                        if !changed { break } }
                    cut.retain(|c| !gone.contains(&c["id"]));
                }
                let trimmed = gone.len() + cut.len();
                self.vacated.clear();

                let mut broken: Vec<Value> = vec![];
                if !items.is_empty() {
                    let pt = |v: &Value| kr::P(mm(&v["x_nm"]), mm(&v["y_nm"])); let is_track = |i: &Value| i["@type"].as_str().is_some_and(|t| t.ends_with(".Track"));
                    let ends: Vec<(kr::P, String, String)> = items.iter().filter(|i| is_track(i)).flat_map(|i| [(pt(&i["start"]), i["net"]["name"].as_str().unwrap_or("").to_string(), i["layer"].as_str().unwrap_or("").to_string()), (pt(&i["end"]), i["net"]["name"].as_str().unwrap_or("").to_string(), i["layer"].as_str().unwrap_or("").to_string())]).collect();
                    let mut lines: Vec<(Value, bool)> = self.items("track").await?.into_iter().map(|(r, _)| (r, true)).filter(|(r, _)| !rip.iter().any(|n| r["net"]["name"] == n.as_str()) && !gone.contains(&r["id"]) && ends.iter().any(|e| r["net"]["name"] == e.1.as_str()))
                        .map(|(r, old)| (cut.iter().find(|v| v["id"] == r["id"]).cloned().unwrap_or(r), old)).collect();
                    lines.extend(items.iter().filter(|i| is_track(i)).cloned().map(|i| (i, false)));
                    let mut k = 0; let mut extra: Vec<Value> = vec![]; let mut changed: Vec<usize> = vec![];
                    while k < lines.len() { let (a, z) = (pt(&lines[k].0["start"]), pt(&lines[k].0["end"]));
                        let hit = ends.iter().find(|e| lines[k].0["net"]["name"] == e.1.as_str() && lines[k].0["layer"] == e.2.as_str() && kr::seg_dist(e.0, a, z) < 1e-3 && e.0.dist(a) > 0.01 && e.0.dist(z) > 0.01).map(|e| e.0);
                        match hit { Some(m) => { let mut rest = lines[k].0.clone(); if let Some(o) = rest.as_object_mut() { o.remove("id"); } rest["start"] = to_xy(m.0, m.1); lines[k].0["end"] = to_xy(m.0, m.1);
                                if lines[k].1 && !changed.contains(&k) { changed.push(k) } lines.push((rest.clone(), false)); extra.push(rest) }
                            None => k += 1 } }
                    broken = changed.iter().map(|k| lines[*k].0.clone()).collect();

                    let n_new = items.iter().filter(|i| is_track(i)).count(); let old_n = lines.len() - n_new - extra.len();
                    let mut fresh: Vec<Value> = lines[old_n..old_n + n_new].iter().map(|l| l.0.clone()).collect(); fresh.extend(extra); fresh.extend(items.iter().filter(|i| !is_track(i)).cloned()); items = fresh;
                }

                let deferred = self.deferred;
                self.route_delete(&plan.ids).await?;
                self.route_delete(&gone).await?;
                cut.retain(|v| !broken.iter().any(|t| t["id"] == v["id"]));
                broken.extend(cut);
                if !broken.is_empty() {
                    self.begin().await?; self.staged_refill.all = true;
                    let r = self.c.call(&format!("{C}UpdateItems"), json!({"header": self.header(&Value::Null), "items": broken})).await?;
                    route::check_items(&r, "updated_items", broken.len())?;
                    self.deferred += r["updated_items"].as_array().into_iter().flatten().filter(|i| i["status"]["code"] == "ISC_DEFERRED").count();
                }
                if !items.is_empty() {
                    self.begin().await?; self.staged_refill.all = true;
                    let r = self.c.call(&format!("{C}CreateItems"), json!({"header": self.header(&Value::Null), "items": items})).await?;
                    route::check_items(&r, "created_items", items.len())?;
                    if !failed.is_empty() { route::partial_ids(&mut failed, &items, &r) }
                }

                let whole = routed.iter().filter(|r| r["length"] == 0.0).count(); routed.retain(|r| r["length"] != 0.0);
                let routed_total = routed.len();
                let mut out = if routed_total > CAP_ITEMS { routed.truncate(CAP_ITEMS); json!({"routed": routed, "routed_total": routed_total, "routed_truncated": routed_total - CAP_ITEMS}) } else { json!({"routed": routed}) };
                if atomic { out["atomic"] = json!(true); out["applied"] = json!(true); }
                if self.deferred > deferred { out["deferred"] = json!(self.deferred - deferred); }
                if ripped > 0 { out["ripped_up"] = json!(ripped) }
                if !crossing.is_empty() {
                    let ct = crossing.len();
                    if ct > CAP_ITEMS { crossing.truncate(CAP_ITEMS); out["rerouted_off_the_pads"] = json!(crossing); out["rerouted_off_the_pads_truncated"] = json!(ct - CAP_ITEMS); } else { out["rerouted_off_the_pads"] = json!(crossing) }
                }
                if trimmed > 0 { out["old_stubs_trimmed"] = json!(trimmed) }
                if whole > 0 { out["already_connected"] = json!(whole) }
                if !failed.is_empty() {
                    let ft = failed.len();
                    if ft > CAP_ITEMS { failed.truncate(CAP_ITEMS); out["failed"] = json!(failed); out["failed_total"] = json!(ft); out["failed_truncated"] = json!(ft - CAP_ITEMS); } else { out["failed"] = json!(failed) }
                }
                if budgeted {
                    out["budgeted"] = json!(true);
                    out["budget_s"] = json!(route_limit.as_secs_f64());
                    if !unrouted.is_empty() { out["unrouted"] = json!(unrouted) }
                    out["note"] = json!("The time budget ran out. Retry unattempted nets in `unrouted` and interrupted nets marked `budgeted` in `failed` with a larger budget. Use ripup: false to keep existing copper.");
                }
                Ok(out)
            }

            "check" => {
                if !self.board { return Err("check checks a board's clearances: give a .kicad_pcb".into()) }
                use super::kroute as kr;
                let c = &op["check"];
                let (board, classes) = self.model().await?;
                let tracks = c["tracks"].as_array().cloned().unwrap_or_default();
                let vias = c["vias"].as_array().cloned().unwrap_or_default();
                if tracks.is_empty() && vias.is_empty() { return Err("check takes tracks: [{a: [x, y], b: [x, y], width, net, layer}] and/or vias: [{at: [x, y], size, drill, net}] in millimetres".into()) }
                let num = |v: f64| (v * 1000.0).round() / 1000.0;
                let viol = |vs: &[kr::Viol]| json!(vs.iter().map(|v| json!({"against": v.against, "need": num(v.need), "actual": num(v.actual), "at": [num(v.at.0), num(v.at.1)]})).collect::<Vec<_>>());
                let mut rows = vec![];
                for (i, t) in tracks.iter().enumerate() {
                    let (ax, ay) = pair(&t["a"]).ok_or(format!("check's track {}: a is [x, y] in mm", i + 1))?;
                    let (bx, by) = pair(&t["b"]).ok_or(format!("check's track {}: b is [x, y] in mm", i + 1))?;
                    let net = t["net"].as_str().unwrap_or("").to_string();
                    let lname = t["layer"].as_str().unwrap_or("");
                    let li = board.layer(lname).ok_or(format!("check's track {}: layer `{}` is none of this board's copper layers ({})", i + 1, lname, board.layers.join(", ")))?;
                    let width = t["width"].as_f64().filter(|w| *w > 0.0).unwrap_or_else(|| mm(&classes[&net]["board"]["track_width"]["value_nm"]));
                    if width <= 0.0 { return Err(format!("check's track {}: no track width for `{net}` (its net class says none): give width", i + 1)) }
                    let shape = kr::Shape::Capsule(kr::P(ax, ay), kr::P(bx, by), width / 2.0);
                    let vs = kr::check_item(&board, &shape, 1 << li, &net, kr::Kind::Track, 0.0);
                    let mut o = json!({"check": i + 1, "what": "track", "net": net, "layer": lname, "width": num(width), "clearance": num(board.net_clearance(&net)), "ok": vs.is_empty()});
                    if net.is_empty() { o["note"] = json!("no net: the board's minimum clearance kept") }
                    if !vs.is_empty() { o["violations"] = viol(&vs) }
                    rows.push(o);
                }
                for (i, v) in vias.iter().enumerate() {
                    let (x, y) = pair(&v["at"]).ok_or(format!("check's via {}: at is [x, y] in mm", i + 1))?;
                    let size = v["size"].as_f64().filter(|s| *s > 0.0).ok_or(format!("check's via {}: size is its pad's diameter in mm", i + 1))?;
                    let drill = v["drill"].as_f64().unwrap_or(0.0);
                    let net = v["net"].as_str().unwrap_or("").to_string();
                    let layers = match v["layers"].as_array() { Some(ls) => ls.iter().filter_map(|l| l.as_str().and_then(|l| board.layer(l))).fold(0u64, |m, i| m | 1 << i), None => (1u64 << board.layers.len()) - 1 };
                    let shape = kr::Shape::Circle(kr::P(x, y), size / 2.0);
                    let vs = kr::check_item(&board, &shape, layers, &net, kr::Kind::Via, drill);
                    let mut o = json!({"check": i + 1, "what": "via", "net": net, "at": [num(x), num(y)], "size": num(size), "clearance": num(board.net_clearance(&net)), "ok": vs.is_empty()});
                    if net.is_empty() { o["note"] = json!("no net: the board's minimum clearance kept") }
                    if !vs.is_empty() { o["violations"] = viol(&vs) }
                    rows.push(o);
                }
                Ok(json!({"checks": rows}))
            }

            "place_board" => self.place_board(op).await,
            "place" => {
                use super::kroute as kr;
                let pairs: Vec<(String, String)> = match &op["place"] { Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), v.as_str().unwrap_or("").to_string())).collect(), Value::String(s) => vec![(s.clone(), op["near"].as_str().unwrap_or("").to_string())], _ => vec![] };
                if pairs.is_empty() || !self.board { return Err("place takes a board's parts and the pin each goes next to: {place: {\"C5\": \"U1.26\"}, within: 2}".into()) }
                let within = op["within"].as_f64().unwrap_or(2.0); self.settle(i).await?; let (mut board, _) = self.model().await?;
                let fps = self.items("footprint").await?; let fp = |r: &str| fps.iter().find(|(f, _)| text3(&f["reference_field"]) == r).map(|(f, _)| f.clone()).ok_or(format!("no footprint `{r}`"));
                let norm = |d: f64| { let x = d.rem_euclid(360.0); if x > 180.0 { x - 360.0 } else { x } };
                let (mut ups, mut rows) = (vec![], vec![]);
                for (r, target) in pairs {
                    let (tref, tpad) = target.rsplit_once('.').ok_or(format!("{r}: the pin it goes next to is REF.PAD, e.g. U1.26"))?; self.touched.push(r.clone());
                    let t = board.items.iter().find(|i| i.kind == kr::Kind::Pad && i.of.0 == tref && i.of.1 == tpad).ok_or(format!("no pad `{target}`"))?.clone();
                    let mut raw = fp(&r)?; let at = kr::P(mm(&raw["position"]["x_nm"]), mm(&raw["position"]["y_nm"])); let rot = raw["orientation"]["value_degrees"].as_f64().unwrap_or(0.0);
                    let trot = fp(tref)?["orientation"]["value_degrees"].as_f64().unwrap_or(0.0);
                    let mine: Vec<&kr::Item> = board.items.iter().filter(|i| i.kind == kr::Kind::Pad && i.of.0 == r).collect();
                    let pad = match op["pad"].as_str() { Some(p) => p.to_string(), None => mine.iter().find(|i| !t.net.is_empty() && i.net == t.net).map(|i| i.of.1.clone()).ok_or(format!("{r} has no pad on {target}'s net `{}`: say which with pad", t.net))? };
                    if mine.iter().any(|i| i.layers & t.layers == 0) { return Err(format!("{r} is not on {target}'s side of the board: flip it first with the flip op")) }
                    let turns: Vec<f64> = (0..4).map(|k| norm(trot + 90.0 * k as f64 - rot)).collect();
                    let (by, turn, d) = kr::place(&board, &r, &pad, at, t.shape.pad_center(), within, &turns)?;
                    board.move_pads(&r, at, turn, by);
                    for c in board.courtyards.iter_mut().filter(|c| c.0 == r) { if let kr::Shape::Poly(v) = kr::Shape::Poly(c.2.clone()).moved(at, turn, by) { c.2 = v } }
                    let (x, y, nr) = (((at.0 + by.0) * 1e4).round() / 1e4, ((at.1 + by.1) * 1e4).round() / 1e4, norm(rot + turn));
                    apply("footprint", &mut raw, &json!({"at": [x, y], "rot": nr}))?;
                    rows.push(json!({"ref": r, "at": [x, y], "rot": nr, "layer": layer_name(raw["layer"].as_str().unwrap_or("")), "pad": pad, "near": target, "distance": (d * 1000.0).round() / 1000.0})); ups.push((raw, Value::Null, false));
                }
                self.update("footprint", ups).await?;
                let placed_total = rows.len();
                if placed_total > CAP_ITEMS { rows.truncate(CAP_ITEMS); Ok(json!({"placed": rows, "placed_total": placed_total, "placed_truncated": placed_total - CAP_ITEMS})) } else { Ok(json!({"placed": rows})) }
            }
            "netclass" => { self.wrote = true;
                for (ty, msg) in netclass_msgs(&op["netclass"], &self.doc["project"])? {
                    self.c.call(&ty, msg).await?;
                    self.refill.all |= self.board;
                }

                let name = op["netclass"]["name"].clone(); let p = json!({"project": self.doc["project"]});
                let (cs, asg) = (self.c.call(&format!("{C}GetNetClasses"), p.clone()).await.unwrap_or_default(), self.c.call(&format!("{C}GetNetClassAssignments"), p).await.unwrap_or_default());
                Ok(json!({"netclass": netclass_row(&name, &cs, &asg)})) }
            "rule" => { self.wrote = true;
                let list = match &op["rule"] { Value::Array(a) => a.clone(), o => vec![o.clone()] };
                let (rm, up): (Vec<&Value>, Vec<&Value>) = list.iter().partition(|r| r["remove"].is_string());
                let r = self.c.call("kiapi.backplane.coedit.EditCustomRules", json!({"board": self.doc, "upsert": up.into_iter().map(rule_msg).collect::<Result<Vec<_>, _>>()?, "remove": rm.iter().map(|r| r["remove"].clone()).collect::<Vec<_>>()})).await?;
                if r["status"] == "CRS_INVALID" { return Err(format!("the rules do not parse: {}", r["error_text"].as_str().unwrap_or(""))) }
                self.refill.all |= self.board;
                Ok(json!({"rules": r["rules"].as_array().into_iter().flatten().filter_map(|x| x["name"].as_str()).collect::<Vec<_>>()})) }

            "optimize" => {
                if !self.board { return Err("optimize works on a board's tracks".into()) }
                if !self.c.caps().iter().any(|c| c == OPTIMIZE_TRACKS) { return Err(format!("this KiCad runtime cannot optimize tracks (it lacks the `{OPTIMIZE_TRACKS}` capability): update KiCad's runtime")) }
                let target = &op["optimize"];
                let obtuse = op.get("obtuse").map(|v| v.as_bool().ok_or("optimize obtuse is true or false")).transpose()?.unwrap_or(false);
                self.settle(i).await?;
                let (ids, nets) = if target.as_str() == Some("selection") { (vec![], vec![]) } else {
                    let picked = optimize_targets(target)?;

                    let mut raws: Vec<Value> = vec![];
                    for sel in &picked.sels { for (raw, _) in self.pick(sel).await? { raws.push(raw) } }
                    if !picked.ids.is_empty() || !picked.names.is_empty() {
                        let mut all: Vec<Value> = vec![]; for kind in ["track", "arc"] { for (raw, _) in self.items(kind).await? { all.push(raw) } }
                        if let Some(id) = picked.ids.iter().find(|x| !all.iter().any(|r| r["id"]["value"].as_str() == Some(x.as_str()))) { return Err(format!("no track or arc has the id {id}")) }
                        let mut want: Vec<String> = vec![];
                        for p in &picked.names {
                            let mut of: Vec<String> = all.iter().filter_map(|r| r["net"]["name"].as_str()).filter(|n| !n.is_empty() && net_match(p, n)).map(str::to_string).collect();
                            if of.is_empty() { let (r, pad) = p.rsplit_once('.').map_or((p.as_str(), None), |(r, n)| (r, Some(n)));
                                for (fp, _) in self.items("footprint").await? { for row in pad_rows(&fp) { let (pr, net) = (row["ref"].as_str().unwrap_or(""), row["net"].as_str().unwrap_or(""));
                                    if !net.is_empty() && !of.iter().any(|x| x == net) && (pr == p || (pr == r && pad == row["pad"].as_str())) { of.push(net.to_string()) } } } }
                            if of.is_empty() { return Err(format!("no net, part or track matches `{p}`")) }
                            want.extend(of);
                        }
                        raws.extend(all.into_iter().filter(|r| picked.ids.iter().any(|x| r["id"]["value"].as_str() == Some(x.as_str())) || r["net"]["name"].as_str().is_some_and(|n| want.iter().any(|w| w == n))));
                    }
                    let (mut ids, mut nets): (Vec<Value>, Vec<String>) = (vec![], vec![]);
                    for raw in raws { let id = raw["id"].clone(); if id["value"].as_str().is_none_or(str::is_empty) || ids.contains(&id) { continue } ids.push(id);
                        if let Some(n) = raw["net"]["name"].as_str().filter(|n| !n.is_empty() && !nets.iter().any(|x| x == n)) { nets.push(n.to_string()) } }
                    if ids.is_empty() { return Err(format!("no track matches {target}")) }
                    (ids, nets)
                };
                self.begin_update().await?;
                let r = self.c.call(&format!("kiapi.backplane.{OPTIMIZE}"), json!({"board": self.doc, "items": ids, "require_obtuse_angles": obtuse})).await?;
                self.cache.clear();
                let n = |k: &str| r[k].as_i64().unwrap_or(0);

                if n("optimized") > 0 { self.staged_refill.all = true; if nets.is_empty() { self.touch_all = true } else { self.touched.extend(nets) } }
                Ok(json!({"considered": n("considered"), "optimized": n("optimized"), "skipped": n("skipped"), "skipped_diff_pair": n("skipped_diff_pair"), "skipped_arcs": n("skipped_arcs"),
                    "skipped_locked": n("skipped_locked"), "tracks_removed": r["removed"].as_array().map_or(0, Vec::len), "tracks_added": r["changed"].as_array().map_or(0, Vec::len)}))
            }
            "refill" => { self.wrote = true; self.settle(i).await?; let zs = match &op["refill"] { Value::Array(a) => a.iter().map(|i| json!({"value": i})).collect(), _ => vec![] };
                self.refill_zones(zs).await.inspect_err(|_| self.refill_failed = true)?;
                Ok(json!({"refilled": true})) }
            "reload_library" => {
                self.lib_kicked = false;
                self.templates.clear();
                reload::execute(self.c, &op["reload_library"], self.board).await
            }
            "import_netlist" => {
                if !self.board { return Err("import_netlist is for a board (.kicad_pcb)".into()) }
                let spec = import_netlist_spec(&op["import_netlist"], &self.path)?;
                self.settle(i).await?;
                let (net_path, temp_file, source) = if let Some(ref np) = spec.netlist {
                    (np.clone(), None, np.clone())
                } else {
                    let sch = spec.schematic.as_deref().unwrap_or("");
                    let exported = self.c.export_netlist(sch).await?;
                    let p = exported.as_str().ok_or("netlist export did not return a path")?.to_string();
                    (p.clone(), Some(p), sch.to_string())
                };
                let msg = import_netlist_msg(&spec, &self.doc, &net_path);
                let res = self.c.call(&format!("{B}ImportNetlist"), msg).await;
                if let Some(tf) = temp_file { let _ = std::fs::remove_file(tf); }
                let r = brief(res?);
                if !spec.dry_run {
                    self.wrote = true;
                    self.refill.all = true;
                    self.cache.clear();
                }
                let mut out = json!({"imported": source});
                if spec.dry_run { out["dry_run"] = json!(true); }
                if let Some(m) = r.as_object() { for (k, v) in m { out[k.as_str()] = v.clone(); } }
                Ok(out)
            }
            "page_settings" => {
                let sheet = self.sheet(if op["page_settings"]["sheet"].is_null() { &op["sheet"] } else { &op["page_settings"]["sheet"] }).await?;
                let mut doc = self.doc.clone();
                if !sheet.is_null() { doc["sheet_path"] = sheet; }
                let cur = self.c.call(&format!("{C}GetPageSettings"), json!({"document": doc})).await.unwrap_or_else(|_| json!({}));
                let ps = page_settings_msg(&op["page_settings"], &cur)?;
                self.c.call(&format!("{C}SetPageSettings"), json!({"document": doc, "page_settings": ps})).await?;
                self.wrote = true;
                Ok(json!({"page_settings": ps}))
            }
            "title_block" => {
                let sheet = self.sheet(if op["title_block"]["sheet"].is_null() { &op["sheet"] } else { &op["title_block"]["sheet"] }).await?;
                let mut doc = self.doc.clone();
                if !sheet.is_null() { doc["sheet_path"] = sheet; }
                let cur = self.c.call(&format!("{C}GetTitleBlockInfo"), json!({"document": doc})).await.unwrap_or_else(|_| json!({}));
                let tb = title_block_msg(&op["title_block"], &cur)?;
                self.c.call(&format!("{C}SetTitleBlockInfo"), json!({"document": doc, "title_block": tb})).await?;
                self.wrote = true;

                self.refill.all |= self.board;
                Ok(json!({"title_block": tb}))
            }
            "place_footprint" => {
                if !self.board { return Err("place_footprint is for a board (.kicad_pcb)".into()) }
                let (entries, any_post) = batch::prepare_place_footprint_batch(&op["place_footprint"], self.header(&Value::Null))?;

                if any_post { self.settle(i).await?; }
                self.begin().await?;
                let mut staged: Vec<(Value, Map<String, Value>, bool)> = Vec::with_capacity(entries.len());
                for entry in entries {
                    let mut item = self.place_from_library(&format!("{B}PlaceFootprintFromLibrary"), entry.msg).await.map_err(|e| format!("footprint {}: {e}", entry.lib))?;
                    let body = if !entry.post.is_empty() {
                        apply("footprint", &mut item, &Value::Object(entry.post.clone()))?
                    } else {
                        false
                    };
                    staged.push((item, entry.post, body));
                }

                if any_post {
                    let m = self.message.clone();
                    let placed_ids: Vec<Value> = staged.iter().map(|(it, _, _)| it["id"].clone()).collect();
                    let placed_id_strs: Vec<String> = placed_ids
                        .iter()
                        .filter_map(|id| id["value"].as_str().filter(|s| !s.is_empty()).map(str::to_string))
                        .collect();
                    if let Err(ce) = self.end("CMA_COMMIT", &m).await {
                        self.ambiguous_retained = placed_id_strs;
                        return Err(format!(
                            "commit of staged footprint placement failed ({ce}); placed footprint(s) [{}] may remain on the board — inspect the board before retrying",
                            self.ambiguous_retained.join(", ")
                        ));
                    }
                    self.cache.clear();
                    let mut updated = Ok(());
                    for (item, post, body) in &staged {
                        if post.is_empty() { continue }
                        if self.field_fixes && post.keys().all(|k| matches!(k.as_str(), "value" | "ref")) {
                            self.only = post.keys().map(|k| if k == "value" { "value_field" } else { "reference_field" }).collect();
                        }
                        if let Err(e) = self.update("footprint", vec![(item.clone(), Value::Null, *body)]).await {
                            updated = Err(e);
                            break;
                        }
                    }
                    if let Err(e) = updated {
                        let mut rb_errors: Vec<String> = vec![];
                        let mut retained: Vec<String> = placed_id_strs.clone();
                        if let Err(de) = self.end("CMA_DROP", "").await {
                            rb_errors.push(format!("drop failed: {de}"));
                        }
                        if !placed_ids.is_empty() {
                            match self.begin().await {
                                Err(be) => rb_errors.push(format!("rollback BeginCommit failed: {be}")),
                                Ok(()) => match self.c.call(&format!("{C}DeleteItems"), json!({"header": self.header(&Value::Null), "item_ids": placed_ids})).await {
                                    Err(de) => {
                                        rb_errors.push(format!("rollback DeleteItems failed: {de}"));
                                        let _ = self.end("CMA_DROP", "").await;
                                    }
                                    Ok(dr) => {
                                        let rep = batch::check_rollback_delete(&dr, &placed_id_strs);
                                        rb_errors.extend(rep.errors);
                                        if let Err(ce) = self.end("CMA_COMMIT", &m).await {
                                            rb_errors.push(format!("rollback EndCommit failed: {ce}"));
                                        } else {
                                            retained = rep.retained_or_uncertain;
                                        }
                                        self.cache.clear();
                                    }
                                }
                            }
                        }
                        if !rb_errors.is_empty() || !retained.is_empty() {
                            self.ambiguous_retained = if retained.is_empty() { placed_id_strs } else { retained };
                            return Err(format!(
                                "{e}; rollback of placed footprint(s) [{}] was incomplete ({}) — inspect the board before retrying",
                                self.ambiguous_retained.join(", "),
                                rb_errors.join("; ")
                            ));
                        }
                        return Err(e);
                    }
                    if let Err(ce) = self.end("CMA_COMMIT", &m).await {
                        self.ambiguous_retained = placed_id_strs;
                        return Err(format!(
                            "commit of footprint field updates failed ({ce}); placed footprint(s) [{}] remain on the board — inspect the board before retrying",
                            self.ambiguous_retained.join(", ")
                        ));
                    }
                    self.split_state = batch::SplitState::ThroughOp(i + 1);
                    self.cache.clear();
                }
                let mut placed_rows = Vec::with_capacity(staged.len());
                for (item, post, _) in staged {
                    let mut r = row("footprint", &item, post.contains_key("fields"));
                    if let Some(rf) = r["ref"].as_str().filter(|s| !s.is_empty()) { self.added.push(rf.to_string()); }
                    let pads: Vec<Value> = pad_rows(&item).into_iter().map(|mut p| { if let Some(o) = p.as_object_mut() { o.remove("id"); o.remove("pin"); } p }).collect();
                    if !pads.is_empty() { r["pads"] = json!(pads); }
                    placed_rows.push(r);
                }
                if any_post { self.refill.all = true } else { self.staged_refill.all = true }
                Ok(json!({"placed": placed_rows}))
            }
            "revert" => {
                if op["revert"].as_bool() == Some(false) { return Err("revert takes true".into()) }
                self.reload_from_file().await?;
                Ok(json!({"reverted": self.path}))
            }
            "close" => {
                if op["close"].as_bool() == Some(false) { return Err("close takes true".into()) }
                if self.c.served() == Some(super::ipc::EMBEDDED) {
                    return Err("close is not allowed in the person's open KiCad: use revert to reload from disk, or ask the person to close it".into());
                }
                self.settle(i).await?;
                self.c.call(&format!("{C}CloseDocument"), json!({"document": self.doc})).await?;
                self.closed = true;
                self.wrote = false;
                self.cache.clear();
                self.refill = Refills::default();
                Ok(json!({"closed": self.path}))
            }
            "ipc" => { let ty = full_type(op["ipc"]["type"].as_str().ok_or("ipc is {type, message}")?); let mut msg = op["ipc"]["message"].clone(); if msg.is_null() { msg = json!({}) } fill(&mut msg, &self.doc);
                let command = ty.rsplit('.').next().unwrap_or("");
                let mut refill_now = false;
                if !super::ipc::is_read(&ty) {
                    self.wrote = true;
                    if batch::staged_ipc(command, self.commit.is_some()) {
                        self.begin().await?;

                        if self.board && msg["dry_run"] != true && !matches!(command, "SetFootprint3DModels" | "EmbedBoard3DModels")
                            && (command != "CreateItems" || msg["items"].as_array().into_iter().flatten().any(|r| affects_pours(kind_of(r), r))) {
                            self.staged_refill.all = true;
                        }
                    } else if self.board && msg["dry_run"] != true && matches!(command,
                        "SetBoardDesignRules" | "SetBoardEnabledLayers" | "UpdateBoardStackup" | "SetCustomDesignRules"
                        | "EditCustomRules" | "SetNetClasses" | "SetNetClassAssignments" | "SetTextVariables" | "SetTitleBlockInfo"
                        | "SetCurrentVariant" | "SetVariantDescription" | "RenameVariant" | "DeleteVariant"
                        | "FlipItems" | "PlaceFootprintFromLibrary" | "ImportNetlist" | "UpdateBoardFromSchematic" | "OptimizeTracks"
                        | "SketchRoute" | "ReplicateLayout" | "UpdateFootprintsFromLibrary" | "ImportSpecctraSession") {
                        refill_now = true;
                    }
                }
                let reply = self.c.call(&ty, msg).await;
                if refill_now && reply.is_ok() {
                    self.refill.all = true;
                    self.cache.clear();
                }
                match command {

                    "SetBoardEnabledLayers" | "UpdateBoardStackup" => {
                        self.stackup_unconfirmed = command == "SetBoardEnabledLayers" || reply.is_err();
                        self.cache.clear();
                    }
                    "EndCommit" if reply.is_err() => self.commit_unconfirmed = true,
                    "RefillZones" => {
                        self.refill_failed = reply.is_err();
                        if reply.is_ok() {

                            let ids = op["ipc"]["message"]["zones"].as_array().map(Vec::as_slice).unwrap_or_default();
                            self.refilled(ids);
                        }
                    }
                    _ => {}
                }
                Ok(brief(reply?)) }
            "describe" => describe::describe(&op["describe"], Some(self.board), Some(&self.c.caps()), EXTRA),
            _ => Err(unknown_op(op)),
        }
    }
}

pub async fn run(c: &dyn Call, path: &str, a: &Value) -> Result<Value, String> {
    run_with_timeouts(c, path, a, Timeouts::default(), None).await
}

pub async fn run_with_timeouts(
    c: &dyn Call,
    path: &str,
    a: &Value,
    timeouts: Timeouts,
    spill_dir: Option<&std::path::Path>,
) -> Result<Value, String> {
    run_with_timeouts_err(c, path, a, timeouts, spill_dir)
        .await
        .map_err(|e| e.message)
}

pub async fn run_with_timeouts_err(
    c: &dyn Call,
    path: &str,
    a: &Value,
    timeouts: Timeouts,
    spill_dir: Option<&std::path::Path>,
) -> Result<Value, batch::RunError> {
    let ops = match &a["ops"] {
        Value::Array(o) if !o.is_empty() => o.clone(),
        _ => return Err(batch::RunError::plain(format!("ops is a list of edits: {}. {{\"describe\": true}} lists what each does", all_ops()))),
    };
    let board = if path.ends_with(".kicad_pcb") {
        true
    } else if path.ends_with(".kicad_sch") {
        false
    } else {
        return Err(batch::RunError::plain(
            "path is the board (.kicad_pcb) or the schematic (.kicad_sch) to edit".into(),
        ));
    };
    batch::validate_ops(&ops, board, path).map_err(batch::RunError::plain)?;
    let started = std::time::Instant::now();
    let deadline = started + timeouts.total;
    let want_timings = timing_log_enabled(a);
    let mut route_ms: u64 = 0;
    let patient = Patient {
        c,
        step: timeouts.busy_step,
        wait: timeouts.busy_wait,
        ipc: timeouts.ipc,
        heavy: timeouts.heavy,
        save: timeouts.save,
        cleanup: timeouts.cleanup,
        total: timeouts.total,
        deadline,
        post_commit: std::sync::atomic::AtomicBool::new(false),
    };
    let c: &dyn Call = &patient;

    let doc = if ops.iter().all(|o| verb(o) == "close") {
        let ty = if board { "DOCTYPE_PCB" } else { "DOCTYPE_SCHEMATIC" };
        match c.call(&format!("{C}GetOpenDocuments"), json!({"type": ty})).await.ok().and_then(|r| r["documents"].as_array().and_then(|docs| crate::match_document(docs, path, ty))) {
            Some(d) => d,
            None => return Ok(json!({"results": ops.iter().map(|_| json!({"closed": path, "already_closed": true})).collect::<Vec<_>>()})),
        }
    } else {
        Run::open(c, path)
            .await
            .map_err(|e| batch::RunError::plain(if ipc_timed_out(&e) { format!("document open: {e}") } else { e }))?
    };
    let mut r = Run { c, path: path.to_string(), expect: vec![], deferred: 0, staged_refill: Refills::default(), refill_failed: false, sch_added: false, symbols_added: 0, pin_stubs_added: 0, explicit_wires_added: 0, planned: Default::default(), added: vec![], lib_kicked: false, pwr: None, touched: vec![], touch_all: false, vacated: vec![], field_fixes: c.caps().iter().any(|x| x == FIELD_FIXES), only: vec![], lib_step: std::time::Duration::from_millis(if cfg!(test) { 1 } else { 500 }), board, closed: false, doc, commit: None, sheets: None, refill: Refills::default(), wrote: false, cache: Default::default(),
        stackup_unconfirmed: false, commit_unconfirmed: false,
        message: a["message"].as_str().unwrap_or("kicad_edit").to_string(), split_state: batch::SplitState::None, ambiguous_retained: vec![], templates: Default::default(), timeouts: timeouts.clone(), deadline, live: None, staged: false, replaced: Default::default(),
        dir: std::path::Path::new(path).parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default(), new_sheets: vec![], stackup_file: if ops.len() != 1 { Err("send the one stackup op in a kicad_edit call of its own (no other ops)") } else if a["save"].as_bool() == Some(false) { Err("that way always saves: send the call without save: false") } else { Ok(()) } };

    let will_save = writes(&a["ops"]) && ops.iter().any(|o| !matches!(verb(o), "describe" | "find" | "reload_library" | "lib_inspect" | "lib_search" | "lib_table" | "lib_items" | "lib_item" | "lib_save" | "lib_import" | "revert" | "close" | ""));
    let checking = will_save && a["save"].as_bool().unwrap_or(true) && a["check"].as_bool().unwrap_or(true);
    let mut check_before_note: Option<String> = None;
    let before = if checking {
        let rem = deadline.saturating_duration_since(std::time::Instant::now());
        let lim = timeouts.check_before.min(rem);
        if lim.is_zero() {
            check_before_note = Some(format!("pre-edit DRC/ERC skipped (kicad_edit {} budget exhausted)", fmt_dur(timeouts.total)));
            Value::Null
        } else {
            match tokio::time::timeout(lim, c.check_before()).await {
                Ok(Ok(v)) => v,
                Ok(Err(_)) => Value::Null,
                Err(_) => {
                    check_before_note = Some(format!("pre-edit DRC/ERC timed out after {}; check delta skipped", fmt_dur(lim)));
                    Value::Null
                }
            }
        }
    } else {
        Value::Null
    };

    let ops_started = std::time::Instant::now();
    let mut results = vec![];
    let mut applied = vec![];
    for (i, op) in ops.iter().enumerate() {
        let is_route = verb(op) == "route";
        let op_t0 = std::time::Instant::now();
        let step_res = if std::time::Instant::now() >= deadline {
            Err(format!("kicad_edit timed out after {}", fmt_dur(timeouts.total)))
        } else {
            r.op(i, op).await
        };
        if is_route { route_ms += op_t0.elapsed().as_millis() as u64; }
        match step_res {
            Ok(v) => {
                if batch::applied_outside_commit(op, r.commit.is_some()) { applied.push(i); }
                results.push(v);
            }
            Err(e) => {
                let rollback = tokio::time::timeout(timeouts.cleanup, r.end("CMA_DROP", "")).await;
                let kept = kept_outside(&ops, &applied, path);
                let ran = if kept.is_empty() { String::new() } else { format!(" (already applied, not undone: {})", kept.join(", ")) };
                let retained_ids = std::mem::take(&mut r.ambiguous_retained);

                let mut uncertain = Vec::new();
                match rollback {
                    Ok(Ok(())) if r.commit_unconfirmed => uncertain.push("KiCad did not confirm EndCommit".to_string()),
                    Ok(Ok(())) => {}
                    Ok(Err(why)) => uncertain.push(format!("Rollback is unconfirmed ({why})")),
                    Err(_) => uncertain.push(format!("CMA_DROP timed out after {}", fmt_dur(timeouts.cleanup))),
                }
                if r.stackup_unconfirmed {
                    uncertain.push("KiCad may have changed the enabled layers or physical stackup".to_string());
                }
                if !retained_ids.is_empty() {
                    uncertain.push(format!("Items may remain in the document (retained_ids: [{}])", retained_ids.join(", ")));
                }
                let replay_unsafe = !uncertain.is_empty();
                let e = if replay_unsafe {
                    let document = if r.board { "board" } else { "schematic" };
                    format!("{e}. {}. The {document} was not saved. Inspect the open {document} before saving or retrying", uncertain.join(". "))
                } else { e };

                if r.split_state != batch::SplitState::None && !r.closed {

                    patient.post_commit.store(true, std::sync::atomic::Ordering::Relaxed);
                    let want_save = a["save"].as_bool().unwrap_or(true);
                    let (saved_text, saved_ok) = if !want_save || replay_unsafe {
                        (String::new(), Some(false))
                    } else if r.refill_failed {
                        ("committed in KiCad but not saved because the zone refill failed. Refill before saving".to_string(), Some(false))
                    } else if let Err(fill_error) = r.refill_pending().await {
                        (format!("committed in KiCad but not saved because the zone refill failed ({fill_error}). Refill before saving"), Some(false))
                    } else {
                        match tokio::time::timeout(timeouts.save, r.c.call(&format!("{C}SaveDocument"), json!({"document": r.doc}))).await {
                            Ok(Ok(s)) if s["not_saved"].is_string() => (format!("committed, and KiCad had nothing to save ({})", s["not_saved"].as_str().unwrap_or("")), Some(true)),
                            Ok(Ok(_)) => ("committed and are saved".to_string(), Some(true)),
                            Ok(Err(se)) => (format!("committed in KiCad but the save failed ({se}): they are not on disk"), Some(false)),
                            Err(_) => (format!("committed in KiCad but the save timed out after {}: they may not be on disk", fmt_dur(timeouts.save)), Some(false)),
                        }
                    };
                    let mut report = batch::build_split_report(&ops, i, r.split_state, saved_ok, &applied);
                    if let Some(ref mut rep) = report {
                        if replay_unsafe {
                            rep.replay_unsafe = true;
                            rep.retained_ids = retained_ids.clone();
                        }
                    }
                    let ct = report.as_ref().map(|rep| rep.committed_through).unwrap_or(0);
                    let message = if replay_unsafe {
                        format!("op {} ({}): {e}. Earlier changes through op {ct} remain committed in KiCad{ran}. [committed_through: {ct}]", i + 1, verb(op))
                    } else {
                        match r.split_state {
                            batch::SplitState::SheetsInOp { op: split, .. } => {
                                let at = format!("op {split} ({})", verb(&ops[split - 1]));
                                let kept = format!("The new sheets of {at} and the changes before them");
                                if !want_save {
                                    format!("op {} ({}): {e}. {kept} were already committed in KiCad (not saved: save is false); the rest were dropped{ran}. Do not add those sheets again. [committed_through: {ct}]", i + 1, verb(op))
                                } else {
                                    format!("op {} ({}): {e}. {kept} were already {saved_text}; what else {at} adds and the later ops were dropped{ran}. Do not add those sheets again: send the rest, with sheet: \"name\" for what goes in one. [committed_through: {ct}]", i + 1, verb(op))
                                }
                            }
                            batch::SplitState::ThroughOp(split) => {
                                let at = format!("op {split} ({})", verb(&ops[split - 1]));
                                if !want_save {
                                    format!("op {} ({}): {e}. The changes through {at} were already committed in KiCad (not saved: save is false); the later ops were dropped{ran}. [committed_through: {ct}]", i + 1, verb(op))
                                } else {
                                    format!("op {} ({}): {e}. The changes through {at} were already {saved_text}; the later ops were dropped{ran}. [committed_through: {ct}]", i + 1, verb(op))
                                }
                            }
                            batch::SplitState::BeforeOp(split) => {
                                let at = format!("op {split} ({})", verb(&ops[split - 1]));
                                if applied.last().is_some_and(|&index| index >= ct) {
                                    let prior = if want_save { &saved_text[..] } else { "committed in KiCad (not saved: save is false)" };
                                    format!("op {} ({}): {e}. The changes before {at} were already {prior}. Later staged item changes were dropped{ran}. [committed_through: {ct}]", i + 1, verb(op))
                                } else if !want_save {
                                    format!("op {} ({}): {e}. The changes before {at} were already committed in KiCad (not saved: save is false); the rest were dropped{ran}. [committed_through: {ct}]", i + 1, verb(op))
                                } else {
                                    format!("op {} ({}): {e}. The changes before {at} were already {saved_text}; {at}'s own and the later ones were dropped{ran}. [committed_through: {ct}]", i + 1, verb(op))
                                }
                            }
                            batch::SplitState::None => unreachable!(),
                        }
                    };
                    let kept_results = results.into_iter().take(ct).collect();
                    return Err(batch::RunError {
                        message,
                        split: report,
                        partial_results: kept_results,
                        retained_ids,
                        replay_unsafe,
                    });
                }
                if replay_unsafe {
                    return Err(batch::RunError::ambiguous(
                        format!("op {} ({}): {e}{ran}.", i + 1, verb(op)),
                        retained_ids,
                    ));
                }

                if !kept.is_empty() {
                    return Err(batch::RunError::plain(format!("op {} ({}): {e}. Already applied, not undone: {}. This call's item changes were dropped and the document was not saved.", i + 1, verb(op), kept.join(", "))));
                }

                if e.ends_with("The stackup was not changed") || e.contains(STACKUP_FILE_WRITTEN) { return Err(batch::RunError::plain(format!("op {} ({}): {e}.", i + 1, verb(op)))) }
                return Err(batch::RunError::plain(format!("op {} ({}): {e}. Nothing was saved; this call's item changes were dropped.", i + 1, verb(op))));
            }
        }
    }
    if r.closed {
        return Ok(json!({"results": results}));
    }
    let ops_ms = ops_started.elapsed().as_millis() as u64;
    let commit_t0 = std::time::Instant::now();
    let message = r.message.clone();
    r.end("CMA_COMMIT", &message).await.map_err(|e| {
        batch::RunError::ambiguous(if ipc_timed_out(&e) && !e.contains("request not sent") {
            format!("commit timed out ({e}): KiCad may have already applied these edits in the open editor, and saving has not been confirmed — inspect the document before retrying")
        } else {
            e
        }, vec![])
    })?;
    patient.post_commit.store(true, std::sync::atomic::Ordering::Relaxed);
    let commit_ms = commit_t0.elapsed().as_millis() as u64;
    let refill_t0 = std::time::Instant::now();
    let refill = r.refill_pending().await;
    let refill_ms = refill_t0.elapsed().as_millis() as u64;
    let mut out = json!({"results": results});
    if let Err(e) = refill {
        let refill_err = format!("zone refill: {e}");
        if want_timings {
            out["timings_ms"] = json!({"ops": ops_ms, "route": route_ms, "commit": commit_ms, "refill": refill_ms, "save": 0, "total": started.elapsed().as_millis() as u64});
        }
        out["committed"] = json!(true);
        if ipc_timed_out(&e) { out["refill_timed_out"] = json!(true); }
        out["refill_error"] = json!(refill_err.clone());
        out["saved"] = json!(false);
        out["not_saved"] = json!(format!("{refill_err}. The edit is already committed in the open editor, but saving has not been confirmed — do not send this call again. Send {{refill: []}} alone to refill and save."));
        cap_response(&mut out, RESPONSE_MAX_CHARS, spill_dir);
        return Ok(out);
    }
    let mut save_ms: u64 = 0;
    let mut saved_texts: Option<Vec<String>> = None;
    if r.wrote && a["save"].as_bool().unwrap_or(true) {
        let save_t0 = std::time::Instant::now();

        let s = match r.c.call(&format!("{C}SaveDocument"), json!({"document": r.doc})).await {
            Ok(s) => { save_ms = save_t0.elapsed().as_millis() as u64; s },
            Err(e) => {
                save_ms = save_t0.elapsed().as_millis() as u64;
                out["saved"] = json!(false);
                out["not_saved"] = json!(format!("{e} The edit itself is made in the open editor: do not send this call again."));
                if want_timings {
                    out["timings_ms"] = json!({"ops": ops_ms, "route": route_ms, "commit": commit_ms, "refill": refill_ms, "save": save_ms, "total": started.elapsed().as_millis() as u64});
                }
                cap_response(&mut out, RESPONSE_MAX_CHARS, spill_dir);
                return Ok(out)
            }
        };

        if s["not_saved"].is_string() { out["saved"] = json!(false); out["not_saved"] = s["not_saved"].clone() } else { out["saved"] = json!(path) }
        for k in ["format_upgrade", "kicad_load_changes", "detached_kicad"] { if s[k].is_string() { out[k] = s[k].clone() } }
        if out["saved"].is_string() && !r.board { saved_texts = r.c.sheet_texts(); }

        if r.deferred == 0 { if let Some(ref texts) = saved_texts {
            let wrong: Vec<String> = r.expect.iter().filter(|(rf, n, v)| !file_prop(texts, rf, n, v)).map(|(rf, n, _)| format!("{rf} {n}")).collect();
            if !wrong.is_empty() { return Err(batch::RunError::plain(format!("saved, but the schematic's files do not show: {}. KiCad did not take those; read them with find and set them again.", wrong.join(", ")))) }
        } }

        if out["saved"].is_string() && !r.board && !r.added.is_empty() {
            let rem = deadline.saturating_duration_since(std::time::Instant::now());
            let lim = timeouts.nets.min(rem);
            if lim.is_zero() {
                out["nets_note"] = json!(format!("schematic netlist export skipped (kicad_edit {} budget exhausted; edit was saved)", fmt_dur(timeouts.total)));
            } else {
                match tokio::time::timeout(lim, r.c.nets()).await {
                    Ok(Ok(all)) => {
                        let mut m = Map::new();
                        let mut size = 2usize;
                        let mut omitted = 0usize;
                        for a_ref in &r.added {
                            if let Some(pins) = all.get(a_ref.as_str()).filter(|v| v.is_object()) {
                                let plen = serde_json::to_string(pins).map(|s| s.len()).unwrap_or(0) + a_ref.len() + 6;
                                if m.len() >= CAP_ITEMS || (size + plen > NETS_MAX_CHARS && !m.is_empty()) {
                                    omitted += 1;
                                    continue;
                                }
                                size += plen;
                                m.insert(a_ref.clone(), pins.clone());
                            }
                        }
                        if !m.is_empty() { out["nets"] = Value::Object(m); }
                        if omitted > 0 { out["nets_truncated"] = json!(omitted); }
                    }
                    Ok(Err(_)) => {}
                    Err(_) => {
                        out["nets_note"] = json!(format!("schematic netlist export timed out after {} (edit was saved)", fmt_dur(lim)));
                    }
                }
            }
        }
        if out["saved"].is_string() {
            if let Some(note) = check_before_note {
                out["check_note"] = json!(note);
            } else if !before.is_null() {
                let rem = deadline.saturating_duration_since(std::time::Instant::now());
                let lim = timeouts.check_after.min(rem);
                if lim.is_zero() {
                    out["check"] = json!({"error": format!("post-edit DRC/ERC skipped (kicad_edit {} budget exhausted; edit was saved)", fmt_dur(timeouts.total))});
                } else {
                    match tokio::time::timeout(lim, r.c.check()).await {
                        Ok(Ok(mut now)) if !now.is_null() => {

                            if before["lib"] == false { let src = if r.board { "drc" } else { "erc" }; library_free(&mut now, src); }
                            out["check"] = check_delta(&before, &now, if r.touch_all || !r.board { &[] } else { &r.touched });
                        }
                        Ok(_) => {}
                        Err(_) => {
                            out["check"] = json!({"error": format!("post-edit DRC/ERC timed out after {} (edit was saved)", fmt_dur(lim))});
                        }
                    }
                }
            }
        }
    }
    if r.wrote && !r.board {
        let stats = saved_texts.as_deref().map(sch_quality_from_texts);
        let quality = if r.sch_added {
            let s = stats.clone().unwrap_or_default();
            sch_quality_lint(&s, r.symbols_added, r.pin_stubs_added, r.explicit_wires_added)
        } else {
            None
        };
        if let Some(lint) = quality {
            out["schematic_lint"] = lint;
        }
    }
    if want_timings {
        let total_ms = started.elapsed().as_millis() as u64;
        out["timings_ms"] = json!({"ops": ops_ms, "route": route_ms, "commit": commit_ms, "refill": refill_ms, "save": save_ms, "total": total_ms});
        let _ = std::io::Write::write_fmt(
            &mut std::io::stderr(),
            format_args!("kicad_edit timings ({path}): ops={ops_ms}ms route={route_ms}ms commit={commit_ms}ms refill={refill_ms}ms save={save_ms}ms total={total_ms}ms\n"),
        );
    }
    cap_response(&mut out, RESPONSE_MAX_CHARS, spill_dir);
    Ok(out)
}
