use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};

type Nets = BTreeMap<String, BTreeSet<String>>;

fn canonical(name: &str) -> &str {
    name.strip_prefix('/').unwrap_or(name)
}

pub(super) fn expected(value: &Value) -> Result<Nets> {
    let mut nets = Nets::new();
    let mut pins = BTreeSet::new();
    let obj = value
        .as_object()
        .filter(|o| !o.is_empty())
        .ok_or_else(|| invalid("expect requires a nonempty map of net names to REF.PIN arrays"))?;
    for (net, v) in obj {
        let name = canonical(net);
        if name.trim().is_empty() || name.trim() != name || nets.contains_key(name) {
            return Err(invalid("Empty or ambiguous expected net name"));
        }
        let mut row = BTreeSet::new();
        for pin in v
            .as_array()
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid("Missing expected pins"))?
        {
            let p = pin
                .as_str()
                .filter(|s| {
                    s.split_once('.')
                        .is_some_and(|(a, b)| !a.is_empty() && !b.is_empty())
                        && !s.contains(" · ")
                })
                .ok_or_else(|| invalid("Use REF.PIN for each pin"))?;
            if !pins.insert(p) {
                return Err(invalid("An expected pin occurs more than once"));
            }
            row.insert(p.to_owned());
        }
        nets.insert(name.to_owned(), row);
    }
    Ok(nets)
}

pub(super) fn compare(nets: &Value, want: &Nets) -> Result<Value> {
    let mut actual = Nets::new();
    for row in nets["rows"]
        .as_array()
        .ok_or_else(sexpr::bad)?
        .iter()
        .filter(|r| r[0] == "net")
    {
        let name = canonical(row[1].as_str().ok_or_else(sexpr::bad)?);
        let pins: BTreeSet<_> = row[2]
            .as_str()
            .ok_or_else(sexpr::bad)?
            .split(" · ")
            .map(str::to_owned)
            .collect();
        if actual.insert(name.to_owned(), pins).is_some() {
            return Err(invalid("Ambiguous actual network names"));
        }
    }
    let mut issues = vec![];
    let empty = BTreeSet::new();
    for (net, pins) in want {
        let got = actual.get(net).unwrap_or(&empty);
        for p in pins.difference(got) {
            issues.push(json!(["missing", net, p]))
        }
        for p in got.difference(pins) {
            issues.push(json!(["extra", net, p]))
        }
    }
    for (net, pins) in &actual {
        if pins.len() > 1 && !want.contains_key(net) {
            issues.push(json!(["unexpected", net, pins.len()]))
        }
    }
    let total = issues.len();
    issues.truncate(60);
    Ok(json!({"matched":total==0,"expected":want.len(),"total":total,"issues":issues}))
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields, rename_all = "camelCase")]
struct Constraints {
    min_width: BTreeMap<String, f64>,
    max_length: BTreeMap<String, f64>,
    max_vias: BTreeMap<String, usize>,
    match_length: Vec<(String, String, f64)>,
    fixed: Vec<String>,
    match_groups: Vec<signals::MatchGroup>,
    return_paths: Vec<signals::ReturnPath>,
}
#[derive(Default)]
struct Trace {
    mm: f64,
    width: Option<f64>,
    vias: usize,
    arcs: usize,
}
fn assembly_flags(board: &Node) -> BTreeMap<String, Vec<&'static str>> {
    let mut result = BTreeMap::new();
    for fp in board.all("footprint") {
        let f = production::FootprintFlags::read(fp);
        let flags: Vec<_> = [
            (f.board_only, "boardOnly"),
            (f.dnp, "dnp"),
            (f.exclude_bom, "excludedFromBom"),
            (f.exclude_pos, "excludedFromPlacement"),
        ]
        .into_iter()
        .filter_map(|(enabled, key)| enabled.then_some(key))
        .collect();
        if !flags.is_empty() {
            result.insert(fp.prop("Reference").to_owned(), flags);
        }
    }
    result
}

fn poses(board: &Node) -> Result<BTreeMap<String, Value>> {
    let mut result = BTreeMap::new();
    for fp in board.all("footprint") {
        let name = fp.prop("Reference");
        if name.is_empty() || name.ends_with('?') {
            continue;
        }
        let pose = json!([
            fp.xy("at")?,
            fp.rotation()?.to_degrees().rem_euclid(360.),
            fp.field("layer")
        ]);
        if result.insert(name.to_owned(), pose).is_some() {
            result.insert(name.to_owned(), Value::Null);
        }
    }
    Ok(result)
}

pub(super) fn board(d: &Design, old: Option<&Design>, rules: Option<&Value>) -> Result<Value> {
    let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
    let cfg: Constraints = match rules {
        Some(v) if v.is_object() => serde_json::from_value(v.clone())?,
        Some(_) => return Err(invalid("constraints must be an object")),
        None => Constraints::default(),
    };
    let names = pcb
        .all("net")
        .filter(|n| !n.val(2).is_empty())
        .map(|n| (n.val(1), n.val(2)))
        .collect::<BTreeMap<_, _>>();
    let mut traces = BTreeMap::<&str, Trace>::new();
    let mut layers = BTreeMap::<&str, f64>::new();
    let mut vias = 0;
    let mut arcs = 0;
    for n in &pcb.children {
        if !matches!(n.tag(), "via" | "arc" | "segment") {
            continue;
        }
        let id = n.field("net");
        let trace = traces
            .entry(names.get(id).copied().unwrap_or(id))
            .or_default();
        if n.tag() == "via" {
            vias += 1;
            trace.vias += 1;
            continue;
        }
        let width = n.get("width").ok_or_else(sexpr::bad)?.num(1)?;
        trace.width = Some(width.min(trace.width.unwrap_or(width)));
        if n.tag() == "arc" {
            arcs += 1;
            trace.arcs += 1;
            continue;
        }
        let [x, y] = n.xy("start")?;
        let [u, v] = n.xy("end")?;
        let length = (x - u).hypot(y - v);
        *layers.entry(n.field("layer")).or_default() += length;
        trace.mm += length;
    }
    let mut issues = vec![];
    let mut checks = 0;
    let mut check =
        |kind: &str, name: &str, actual: Option<f64>, limit: f64, minimum: bool| -> Result<()> {
            if !limit.is_finite() || limit < 0.0 || name.is_empty() {
                return Err(invalid("Invalid PCB constraint"));
            }
            checks += 1;
            if !actual.is_some_and(|a| {
                if minimum {
                    a + 1e-6 >= limit
                } else {
                    a <= limit + 1e-6
                }
            }) {
                issues.push(json!([kind, name, actual, limit]));
            }
            Ok(())
        };
    let length = |net: &str| {
        traces
            .get(net)
            .filter(|t| t.arcs == 0 && t.width.is_some())
            .map(|t| t.mm)
    };
    for (net, v) in cfg.min_width {
        check(
            "minWidth",
            &net,
            traces.get(net.as_str()).and_then(|t| t.width),
            v,
            true,
        )?
    }
    for (net, v) in cfg.max_length {
        check("maxLength", &net, length(&net), v, false)?
    }
    for (net, v) in cfg.max_vias {
        check(
            "maxVias",
            &net,
            traces.get(net.as_str()).map(|t| t.vias as f64),
            v as f64,
            false,
        )?
    }
    for (a, b, v) in cfg.match_length {
        if a == b {
            return Err(invalid("Choose two different nets"));
        }
        let diff = length(&a).zip(length(&b)).map(|(a, b)| (a - b).abs());
        check("matchLength", &format!("{a} / {b}"), diff, v, false)?
    }
    let signals = signals::check(&pcb, &cfg.match_groups, &cfg.return_paths)?;
    checks += signals.checks;
    issues.extend(signals.issues);
    let new = poses(&pcb)?;
    let mut moves = vec![];
    let flags = assembly_flags(&pcb);
    let mut prior_flags = BTreeMap::new();
    if let Some(o) = old.filter(|o| o.board.is_some()) {
        let before = Node::parse(&o.files[o.board.as_ref().unwrap()])?;
        let prior = poses(&before)?;
        prior_flags = assembly_flags(&before);
        for r in cfg.fixed {
            checks += 1;
            if prior.get(&r).is_none_or(Value::is_null) || prior.get(&r) != new.get(&r) {
                issues.push(json!(["fixed", r]))
            }
        }
        for (name, p) in prior {
            if new.get(&name) != Some(&p) {
                moves.push(json!([name, p, new.get(&name)]))
            }
        }
    } else if !cfg.fixed.is_empty() {
        return Err(invalid("fixed needs an existing PCB"));
    }
    let copper = pcb
        .get("layers")
        .into_iter()
        .flat_map(|t| t.children.iter())
        .filter(|t| t.val(1).ends_with(".Cu"))
        .count();
    let zones = pcb
        .all("zone")
        .filter(|z| z.get("keepout").is_none())
        .collect::<Vec<_>>();
    let mut changes = Vec::new();
    for r in flags
        .keys()
        .chain(prior_flags.keys())
        .collect::<BTreeSet<_>>()
    {
        if prior_flags.get(r) != flags.get(r) {
            changes.push(json!([r, prior_flags.get(r), flags.get(r)]));
        }
    }
    let flag_count = changes.len();
    changes.truncate(40);
    let total = issues.len();
    let moved = moves.len();
    issues.truncate(40);
    moves.truncate(32);
    Ok(
        json!({"signals":signals.rows,"assemblyChanges":changes,"assemblyChanged":flag_count,"checks":checks,"issues":issues,"total":total,"moves":moves,"moved":moved,"layers":copper,"segments":pcb.all("segment").count(),"arcs":arcs,"vias":vias,"zones":zones.len(),"filled":zones.iter().filter(|z|z.get("filled_polygon").is_some()).count(),"lengthMm":layers,"footprints":pcb.all("footprint").count()}),
    )
}
