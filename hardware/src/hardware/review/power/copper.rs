mod network;
mod plane;

use super::*;
use network::*;
use sexpr::Node;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(super) struct Profile {
    source_pad: String,
    extra_pad: Option<String>,
    copper_um: f64,
    plating_um: f64,
    temp_c: f64,
    max_drop_mv: f64,
    trace_a_mm2: f64,
    via_a_mm2: f64,
}

impl Profile {
    fn valid(&self) -> bool {
        (1..=97).contains(&self.source_pad.len())
            && self
                .extra_pad
                .as_ref()
                .is_none_or(|pad| (1..=97).contains(&pad.len()))
            && (1.0..=500.).contains(&self.copper_um)
            && (1.0..=200.).contains(&self.plating_um)
            && (-60.0..=200.).contains(&self.temp_c)
            && (0.001..=100000.).contains(&self.max_drop_mv)
            && [self.trace_a_mm2, self.via_a_mm2]
                .iter()
                .all(|d| (0.001..=10000.).contains(d))
    }
}

struct Board {
    graph: Network,
    pads: BTreeMap<String, Option<usize>>,
    layer: String,
    via_count: usize,
    cells: usize,
}

fn read(board: &Node, net: &str, cfg: &Profile) -> Result<Board> {
    let mut graph = Network::default();
    let rho = 0.00001724 * (1. + 0.00393 * (cfg.temp_c - 20.));
    let t = cfg.copper_um / 1000.;
    let names = board
        .all("net")
        .filter(|n| !n.val(2).is_empty())
        .map(|n| (n.val(1), n.val(2)))
        .collect::<BTreeMap<_, _>>();
    let matches = |n: &Node| {
        let raw = n.field("net");
        names.get(raw).copied().unwrap_or(raw) == net
    };
    let zones = board.all("zone").filter(|z| matches(z)).collect::<Vec<_>>();
    if zones.len() > 1 || board.all("arc").any(&matches) {
        return Err(invalid("Unsupported copper zones or track arcs"));
    }
    let mut layer = String::new();
    let plane = if let Some(z) = zones.first() {
        layer = z.field("layer").into();
        Some(plane::Plane::build(board, z, &mut graph, rho, t)?)
    } else {
        None
    };
    let cells = graph.nodes;
    let mut segments = BTreeSet::new();
    for s in board.all("segment").filter(|s| matches(s)) {
        let back = match s.field("layer") {
            "B.Cu" => true,
            "F.Cu" => false,
            _ => return Err(invalid("Only outer-layer straight tracks supported")),
        };
        let start = s.xy("start")?;
        let end = s.xy("end")?;
        let length = (end[0] - start[0]).hypot(end[1] - start[1]);
        let area = s.get("width").ok_or_else(sexpr::bad)?.num(1)? * t;
        let a = graph.terminal(back, start);
        let b = graph.terminal(back, end);
        if !segments.insert((a.min(b), a.max(b))) || segments.len() > 2048 {
            return Err(invalid("Duplicate or excessive tracks"));
        }
        graph.link(
            a,
            b,
            rho * length / area,
            area,
            if back { "B.Cu" } else { "F.Cu" },
            start,
        )?;
    }
    let mut vias = BTreeSet::new();
    for via in board.all("via").filter(|v| matches(v)) {
        let at = via.xy("at")?;
        let layers = via.get("layers").ok_or_else(sexpr::bad)?;
        let a = graph.terminal(false, at);
        let b = graph.terminal(true, at);
        if !vias.insert(a)
            || vias.len() > 256
            || !matches!(via.val(1), "" | "through")
            || (layers.val(1), layers.val(2)) != ("F.Cu", "B.Cu")
            || via.field("remove_unused_layers") == "yes"
        {
            return Err(invalid("Need distinct standard through vias (max 256)"));
        }
        let d = via.get("drill").ok_or_else(sexpr::bad)?.num(1)?;
        let plating = cfg.plating_um / 1000.;
        let area = std::f64::consts::PI * plating * (d + plating);
        if d <= 0. || via.get("size").ok_or_else(sexpr::bad)?.num(1)? <= d + 2. * plating {
            return Err(invalid("Check finished via bore and plating"));
        }
        if let Some(p) = &plane {
            let mid = p.contact(at)?;
            graph.link(a, mid, rho * p.front / area, area, "via", at)?;
            graph.link(mid, b, rho * p.back / area, area, "via", at)?;
        } else {
            let h = board
                .get("general")
                .and_then(|g| g.get("thickness"))
                .ok_or_else(sexpr::bad)?
                .num(1)?;
            graph.link(a, b, rho * h / area, area, "via", at)?;
        }
    }
    let mut pads = BTreeMap::new();
    for fp in board.all("footprint") {
        if fp.prop("Reference").len() > 64 {
            continue;
        }
        for pad in fp.all("pad").filter(|p| matches(p)) {
            if pad.val(1).len() > 32 {
                continue;
            }
            let key = format!("{}.{}", fp.prop("Reference"), pad.val(1));
            let node = if pad.val(2) == "smd"
                && !production::FootprintFlags::read(fp).dnp
                && matches!(pad.field("layers"), "F.Cu" | "B.Cu")
            {
                let [x, y] = fp.xy("at")?;
                let [u, v] = pad.xy("at")?;
                let (s, c) = fp.rotation()?.sin_cos();
                Some(graph.terminal(
                    pad.field("layers") == "B.Cu",
                    [x + u * c + v * s, y - u * s + v * c],
                ))
            } else {
                None
            };
            if pads.insert(key.clone(), node).is_some() {
                pads.insert(key, None);
            }
            if pads.len() > 2048 {
                return Err(invalid("Too many rail pads"));
            }
        }
    }
    Ok(Board {
        graph,
        pads,
        layer,
        via_count: vias.len(),
        cells,
    })
}

fn analyse(
    net: &str,
    rail: &Rail,
    cfg: &Profile,
    board: &Node,
    budget: &mut usize,
    rows: &mut Vec<Value>,
) -> Result<Value> {
    if !cfg.valid() {
        return Err(invalid("Invalid copper profile"));
    }
    if !rail.complete {
        return Err(invalid("Incomplete loads or ambiguous driver"));
    }
    if !rail.drivers.is_empty()
        && rail.driver_pads.as_slice() != std::slice::from_ref(&cfg.source_pad)
    {
        return Err(invalid("Confirm a single matching output pad"));
    }
    let data = read(board, net, cfg)?;
    let id = |pad: &str| {
        data.pads
            .get(pad)
            .copied()
            .flatten()
            .ok_or_else(|| invalid(&format!("Check unique fitted SMD pad {pad} on this net")))
    };
    let source = id(&cfg.source_pad)?;
    let mut sinks = BTreeMap::<String, Currents>::new();
    for (&r, pins) in &rail.loads {
        if pins.is_empty() || sinks.len() + pins.len() > 64 {
            return Err(invalid("Need 1–64 sink pads"));
        }
        let mut ma = rail.input.loads_ma.get(r).copied().unwrap_or_default();
        if let Some(extra) = rail.downstream.get(r) {
            add(&mut ma, *extra)
        }
        for pin in pins {
            if sinks
                .insert(format!("{r}.{pin}"), ma.map(|m| m / pins.len() as f64))
                .is_some()
            {
                return Err(invalid("Duplicate load pad"));
            }
        }
    }
    let extra = rail.input.extra_ma.unwrap_or_default();
    if extra != [0.; 3] {
        let key = cfg
            .extra_pad
            .as_ref()
            .ok_or_else(|| invalid("Assign other current to a pad"))?;
        add(sinks.entry(key.clone()).or_default(), extra);
    }
    if sinks.is_empty() || sinks.len() > 64 || sinks.contains_key(&cfg.source_pad) {
        return Err(invalid("Need 1–64 distinct sink pads separate from source"));
    }
    let loads = sinks
        .iter()
        .map(|(key, &ma)| Ok((id(key)?, ma)))
        .collect::<Result<Vec<_>>>()?;
    if loads.iter().any(|&(n, _)| n == source) {
        return Err(invalid("Supply and sink coincide"));
    }
    let graph = &data.graph;
    for i in 0..3 {
        let total = loads.iter().map(|(_, ma)| ma[i]).sum::<f64>();
        if (total - rail.worst[i]).abs() > 1e-8 * total.max(1.) {
            return Err(invalid("Pad currents do not match rail budget"));
        }
    }
    let drop = graph.solve(source, &loads, budget)?;
    let mut peak = [0_f64; 3];
    let mut loss = [0.; 3];
    let mut pads = vec![];
    let mut critical = [""; 3];
    for ((key, ma), &(n, _)) in sinks.iter().zip(&loads) {
        for i in 0..3 {
            if drop[n][i] > peak[i] {
                peak[i] = drop[n][i];
                critical[i] = key;
            }
            loss[i] += drop[n][i] * ma[i] / 1000.;
        }
        let pad_v = voltage(rail).map(|(lo, _)| drop[n].map(|mv| lo - mv / 1000.));
        if let (Some(values), Some(&(required, doc, page))) = (pad_v, rail.requirements.get(key)) {
            for (mode, v) in MODES.iter().zip(values) {
                if v < required - 1e-9 {
                    rows.push(json!([
                        "error",
                        "power.padLow",
                        key.rsplit_once('.').map(|v| v.0),
                        net,
                        mode,
                        key,
                        format!("{v:.6} V < {required} V"),
                        doc,
                        format!("p.{page}")
                    ]));
                }
            }
        }
        pads.push(json!({"pad":key,"ma":ma,"dropMv":drop[n],"minV":pad_v}));
    }
    for (i, mode) in MODES.iter().enumerate() {
        if peak[i] > cfg.max_drop_mv + 1e-8 {
            rows.push(json!([
                "error",
                "power.drop",
                critical[i].rsplit_once('.').map(|v| v.0),
                net,
                mode,
                critical[i],
                format!("{:.5} mV > {} mV", peak[i], cfg.max_drop_mv)
            ]));
        }
    }
    let mut hotspots = vec![];
    for (kind, limit) in [
        ("track", cfg.trace_a_mm2),
        ("via", cfg.via_a_mm2),
        ("plane", cfg.trace_a_mm2),
    ] {
        for (i, mode) in MODES.iter().enumerate() {
            let current = |e: &Edge| (drop[e.a][i] - drop[e.b][i]).abs() * e.conductance;
            let density = |e: &Edge| current(e) / 1000. / e.area;
            let Some(e) = graph
                .edges
                .iter()
                .filter(|e| match kind {
                    "track" => matches!(e.kind, "F.Cu" | "B.Cu"),
                    _ => kind == e.kind,
                })
                .max_by(|a, b| density(a).total_cmp(&density(b)))
            else {
                continue;
            };
            let capacity = e.area * limit * 1000.;
            let location = if kind == "plane" { &data.layer } else { e.kind };
            hotspots.push(json!({"mode":mode,"kind":kind,"location":location,"at":e.at,"currentMa":current(e),"limitMa":capacity,"density":density(e),"areaMm2":e.area}));
            if density(e) > limit + 1e-6 {
                rows.push(json!([
                    "error",
                    "power.density",
                    rail.drivers.first().unwrap_or(&""),
                    net,
                    mode,
                    location,
                    format!("({:.4}, {:.4}) mm", e.at[0], e.at[1]),
                    format!("{:.4} A/mm² > {limit} A/mm²", density(e))
                ]));
            }
        }
    }
    let min = voltage(rail).map(|(lo, _)| peak.map(|mv| lo - mv / 1000.));
    Ok(
        json!({"sourcePad":cfg.source_pad,"limitMv":cfg.max_drop_mv,"maxDropMv":peak,"minPadV":min,"lossMw":loss,"pads":pads,"hotspots":hotspots,
        "planeLayer":data.layer,"viaCount":data.via_count,"cells":data.cells,"pitchMm":plane::STEP}),
    )
}

pub(super) fn screen(
    net: &str,
    rail: &Rail,
    board: Option<&Node>,
    budget: &mut usize,
    rows: &mut Vec<Value>,
) -> Option<Value> {
    let cfg = rail.input.copper.as_ref()?;
    let result = board
        .ok_or_else(|| invalid("Missing or unreadable PCB"))
        .and_then(|pcb| analyse(net, rail, cfg, pcb, budget, rows));
    match result {
        Ok(value) => Some(value),
        Err(err) => {
            rows.push(json!([
                "unverified",
                "power.copper",
                rail.drivers.first().unwrap_or(&""),
                net,
                err.to_string()
            ]));
            None
        }
    }
}

#[cfg(test)]
mod tests;
