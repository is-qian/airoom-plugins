use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct Group {
    nets: Vec<String>,
    target_mm: Option<f64>,
    bends: u8,
    #[serde(default)]
    reverse: Vec<String>,
    #[serde(default)]
    segments: BTreeMap<String, String>,
}

pub(super) struct Batch {
    changes: Vec<Value>,
    nets: Vec<String>,
    lengths: Vec<f64>,
    target: f64,
}

fn measure(board: &Node, name: &str, selected: Option<&String>) -> Result<(f64, Option<Value>)> {
    let id = board
        .all("net")
        .find(|n| n.val(2) == name)
        .map(|n| n.val(1));
    let matches = |n: &Node| n.field("net") == name || Some(n.field("net")) == id;
    if board
        .all("footprint")
        .flat_map(|f| f.all("pad"))
        .filter(|n| matches(n))
        .count()
        != 2
        || board
            .children
            .iter()
            .any(|n| matches!(n.tag(), "arc" | "zone") && matches(n))
    {
        return Err(invalid("Tune two-pad nets without arcs or signal pours"));
    }
    let mut mm = 0.;
    let mut max = 0.;
    let mut candidate = None;
    let mut graph = BTreeMap::<_, Vec<_>>::new();
    let mut traces = Vec::new();
    let key = |p: [f64; 2]| p.map(|x| (x * 1e6).round() as i64);
    let mut vias = BTreeSet::new();
    for via in board.all("via").filter(|v| matches(v)) {
        if !via
            .get("layers")
            .is_some_and(|l| l.val(1) == "F.Cu" && l.val(2) == "B.Cu")
        {
            return Err(invalid("Only through vias are supported when tuning"));
        }
        vias.insert(key(via.xy("at")?));
    }
    for s in board.all("segment").filter(|s| matches(s)) {
        let a = s.xy("start")?;
        let b = s.xy("end")?;
        let layer = s.field("layer");
        if traces.len() >= 512 || key(a) == key(b) {
            return Err(invalid(
                "Expected at most 512 nonzero segments per tuned net",
            ));
        }
        for &(c, d, other) in &traces {
            if layer == other
                && a != c
                && a != d
                && b != c
                && b != d
                && routing::separation(a, b, c, d) < 1e-6
            {
                return Err(invalid("A trace crosses or branches inside a segment"));
            }
        }
        traces.push((a, b, layer));
        let endpoint = |p| (key(p), if vias.contains(&key(p)) { "" } else { layer });
        for (p, q) in [(a, b), (b, a)] {
            let neighbours = graph.entry(endpoint(p)).or_default();
            neighbours.push(endpoint(q));
            if neighbours.len() > 2 {
                return Err(invalid("Branched traces cannot be length tuned"));
            }
        }
        let length = (a[0] - b[0]).hypot(a[1] - b[1]);
        mm += length;
        let uuid = s.field("uuid");
        if (a[0] == b[0] || a[1] == b[1])
            && length > max
            && selected.is_none_or(|v| v == uuid)
            && s.get("locked").is_none_or(|l| l.val(1) == "no")
            && !s.values.contains(&"locked")
            && !board
                .all("group")
                .any(|g| g.get("members").is_some_and(|m| m.values.contains(&uuid)))
        {
            max = length;
            candidate =
                Some(json!({"uuid":uuid,"width":s.get("width").ok_or_else(sexpr::bad)?.num(1)?}));
        }
    }
    let mut pending = graph
        .iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(k, _)| *k)
        .collect::<Vec<_>>();
    if pending.len() != 2 || mm <= 0. {
        return Err(invalid("Tune continuous point-to-point traces only"));
    }
    pending.pop();
    while let Some(endpoint) = pending.pop() {
        if let Some(neighbours) = graph.remove(&endpoint) {
            pending.extend(neighbours);
        }
    }
    if !graph.is_empty() {
        return Err(invalid("Disconnected traces or closed loops on tuned net"));
    }
    Ok((mm, candidate))
}

impl Batch {
    pub fn prepare(d: &Design, input: Value) -> Result<Self> {
        let g: Group = serde_json::from_value(input)?;
        let unique = g.nets.iter().collect::<BTreeSet<_>>();
        if !(2..=8).contains(&g.nets.len())
            || unique.len() != g.nets.len()
            || g.nets.iter().any(|n| n.trim().is_empty() || n.len() > 128)
            || g.reverse
                .iter()
                .chain(g.segments.keys())
                .any(|n| !unique.contains(n))
            || !(1..=8).contains(&g.bends)
            || d.schematic.is_none()
        {
            return Err(invalid(
                "Supply 2–8 distinct net names, 1–8 bends and a complete design",
            ));
        }
        let board = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
        let mut lengths = vec![];
        let mut traces = vec![];
        for n in &g.nets {
            let (mm, trace) = measure(&board, n, g.segments.get(n))?;
            lengths.push(mm);
            traces.push(trace);
        }
        let longest = lengths.iter().copied().fold(0., f64::max);
        let target = g.target_mm.unwrap_or(longest);
        if target < longest - 1e-6 || target > 10000. {
            return Err(invalid(
                "Target must be at least the longest net and within 10000 mm",
            ));
        }
        let mut changes = vec![];
        for (i, trace) in traces.into_iter().enumerate() {
            let extra = target - lengths[i];
            if extra <= 1e-6 {
                continue;
            }
            let mut v = trace
                .ok_or_else(|| invalid("No matching unlocked horizontal or vertical segment"))?;
            v["extra"] = json!(if g.reverse.contains(&g.nets[i]) {
                -extra
            } else {
                extra
            });
            v["bends"] = json!(g.bends);
            changes.push(reroute::plan(d, Some(v))?.1.ok_or_else(sexpr::bad)?);
        }
        if changes.is_empty() {
            return Err(invalid("Group already matches target"));
        }
        Ok(Self {
            changes,
            nets: g.nets,
            lengths,
            target,
        })
    }

    pub fn operations(&self) -> Value {
        Value::Array(
            self.changes
                .iter()
                .flat_map(|c| c["board"].as_array().unwrap().iter().cloned())
                .collect(),
        )
    }

    pub fn verify(self, d: &Design) -> Result<Value> {
        for c in &self.changes {
            reroute::verify(d, c)?;
        }
        let board = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
        let mut rows = vec![];
        for (i, n) in self.nets.iter().enumerate() {
            let (actual, _) = measure(&board, n, None)?;
            if (actual - self.target).abs() > 0.00005 {
                return Err(invalid("Saved length differs from target"));
            }
            rows.push(json!({"net":n,"beforeMm":self.lengths[i],"afterMm":actual}));
        }
        Ok(json!({"targetMm":self.target,"members":rows}))
    }
}

#[test]
fn reject_branches_crossings_and_disconnected_loops() {
    let check = |edges: &[[i32; 4]]| {
        let mut text = String::from("(kicad_pcb(footprint(pad(net N))(pad(net N)))");
        for [a, b, c, d] in edges {
            text.push_str(&format!(
                "(segment(net N)(layer F.Cu)(width 0.2)(start {a} {b})(end {c} {d}))"
            ));
        }
        text.push(')');
        measure(&Node::parse(&text).unwrap(), "N", None)
    };
    assert!(check(&[[0, 0, 1, 0], [1, 0, 2, 0]]).is_ok());
    assert!(check(&[[0, 0, 1, 0], [1, 0, 2, 0], [1, 0, 1, 1]]).is_err());
    assert!(check(&[[0, 0, 2, 2], [2, 2, 0, 2], [0, 2, 2, 0]]).is_err());
    assert!(check(&[[0, 0, 1, 0], [2, 0, 3, 0], [3, 0, 2, 1], [2, 1, 2, 0]]).is_err());
}
