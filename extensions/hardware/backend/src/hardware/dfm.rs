use super::*;
use sexpr::Node;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
enum Preset {
    Jlcpcb1oz,
    Pcbway1oz,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Selection {
    preset: Preset,
}

struct Track<'a> {
    start: [f64; 2],
    end: [f64; 2],
    width: f64,
    layer: &'a str,
    net: &'a str,
}

#[derive(Default)]
struct Audit {
    findings: usize,
    incomplete: usize,
    rows: Vec<Value>,
    minima: BTreeMap<&'static str, f64>,
}

impl Audit {
    fn add(&mut self, row: Value, incomplete: bool) {
        if incomplete {
            self.incomplete += 1;
        } else {
            self.findings += 1;
        }
        if self.rows.len() < 1000 {
            self.rows.push(row);
        }
    }
    fn unknown(&mut self, item: &str, reason: &str) {
        self.add(json!(["DFM", "unchecked", item, reason]), true);
    }
    fn check(&mut self, rule: &'static str, item: &str, actual: f64, limit: f64) {
        self.minima
            .entry(rule)
            .and_modify(|v| *v = v.min(actual))
            .or_insert(actual);
        if actual + 1e-9 < limit {
            self.add(
                json!(["DFM", rule, item, format!("{actual:.6} < {limit} mm")]),
                false,
            );
        }
    }
    fn gaps(&mut self, mut tracks: Vec<Track>, min: f64) {
        // Sweep by left copper edge. A bounded scan cannot report success on exhaustion.
        let left = |t: &Track| t.start[0].min(t.end[0]) - t.width / 2.;
        tracks.sort_unstable_by(|a, b| {
            a.layer
                .cmp(b.layer)
                .then_with(|| left(a).total_cmp(&left(b)))
        });
        let mut budget = 4_000_000;
        let mut closest = f64::INFINITY;
        for (i, a) in tracks.iter().enumerate() {
            let right = a.start[0].max(a.end[0]) + a.width / 2.;
            for b in &tracks[i + 1..] {
                if b.layer != a.layer || left(b) > right + min.max(closest) {
                    break;
                }
                if budget == 0 {
                    return self.unknown("spacing", "comparison budget exhausted");
                }
                budget -= 1;
                if a.net == b.net && !matches!(a.net, "" | "0") {
                    continue;
                }
                let gap =
                    routing::separation(a.start, a.end, b.start, b.end) - (a.width + b.width) / 2.;
                closest = closest.min(gap);
                if gap + 1e-9 < min {
                    self.add(
                        json!([
                            "DFM",
                            "track gap",
                            a.layer,
                            a.net,
                            b.net,
                            format!("{gap:.6} < {min} mm"),
                            format!("{:?} → {:?} / {:?} → {:?}", a.start, a.end, b.start, b.end)
                        ]),
                        false,
                    );
                }
            }
        }
        if closest.is_finite() {
            self.minima.insert("gap", closest);
        }
    }
}

fn positive(n: &Node, key: &str) -> Result<f64> {
    let v = n.get(key).ok_or_else(sexpr::bad)?.num(1)?;
    if v <= 0. {
        return Err(sexpr::bad());
    }
    Ok(v)
}

fn audit(pcb: &Node, preset: Preset) -> Result<(Value, Vec<Value>)> {
    let mut a = Audit::default();
    let layers = pcb
        .get("layers")
        .ok_or_else(sexpr::bad)?
        .children
        .iter()
        .map(|n| n.val(1))
        .filter(|s| s.ends_with(".Cu"))
        .collect::<BTreeSet<_>>();
    let count = layers.len();
    let jlc = preset == Preset::Jlcpcb1oz;
    let multi = count > 2;
    let (name, url, max_layers, trace, via_ring, pth_ring, max_drill) = if jlc {
        (
            "JLCPCB",
            "https://jlcpcb.com/capabilities/pcb-capabilities",
            32,
            if multi { 0.09 } else { 0.10 },
            0.05,
            if multi { 0.15 } else { 0.18 },
            6.3,
        )
    } else {
        (
            "PCBWay",
            "https://www.pcbway.com/capabilities.html",
            14,
            0.10,
            0.15,
            0.15,
            6.0,
        )
    };
    if !layers.contains("F.Cu") || !layers.contains("B.Cu") || count % 2 != 0 || count > max_layers
    {
        a.unknown("layers", "outside even-layer FR4 preset");
    }
    let thickness = positive(pcb.get("general").ok_or_else(sexpr::bad)?, "thickness")?;
    let supported: &[f64] = if jlc {
        &[0.4, 0.6, 0.8, 1., 1.2, 1.6, 2.]
    } else {
        &[0.2, 0.4, 0.6, 0.8, 1., 1.2, 1.6, 2., 2.4, 2.6, 2.8, 3., 3.2]
    };
    if !supported.contains(&thickness) {
        a.unknown("thickness", "outside preset thickness list");
    }
    let mut copper = BTreeSet::new();
    let mut dielectric = false;
    if let Some(stack) = pcb.get("setup").and_then(|s| s.get("stackup")) {
        for layer in stack.all("layer") {
            if layer.field("type") == "copper" {
                if !copper.insert(layer.val(1))
                    || !positive(layer, "thickness").is_ok_and(|v| (v - 0.035).abs() <= 1e-6)
                {
                    a.unknown(layer.val(1), "expected nominal 0.035 mm copper");
                }
            } else if matches!(layer.field("type"), "core" | "prepreg") {
                dielectric = true;
                if !layer
                    .field("material")
                    .replace('-', "")
                    .eq_ignore_ascii_case("FR4")
                {
                    a.unknown(layer.val(1), "check dielectric material");
                }
            }
        }
    }
    if !dielectric {
        a.unknown("stackup", "missing FR4 dielectric");
    }
    if copper != layers {
        a.unknown("stackup", "missing or inconsistent copper layers");
    }
    let nets = pcb
        .all("net")
        .map(|n| (n.val(1), n.val(2)))
        .collect::<BTreeMap<_, _>>();
    let mut tracks = Vec::new();
    for s in pcb.all("segment").chain(pcb.all("arc")) {
        let width = positive(s, "width")?;
        let start = s.xy("start")?;
        let layer = s.field("layer");
        if !layers.contains(layer) {
            a.unknown(layer, "unknown track layer");
        }
        let raw = s.field("net");
        let net = nets.get(raw).copied().unwrap_or(raw);
        let item = format!("{net} · {layer} {start:?}");
        a.check("trace", &item, width, trace);
        if s.tag() == "arc" {
            a.unknown(&item, "arc spacing");
        } else {
            tracks.push(Track {
                start,
                end: s.xy("end")?,
                layer,
                net,
                width,
            });
        }
    }
    let segments = tracks.len();
    a.gaps(tracks, trace);
    let pth_slot = if jlc && multi { 0.35 } else { 0.5 };
    let npth_slot = if jlc { 1.0 } else { 0.8 };
    let mut holes = 0;
    for via in pcb.all("via") {
        let item = format!("{} {:?}", via.field("net"), via.xy("at")?);
        if !via.val(1).is_empty()
            || via.get("type").is_some_and(|k| k.val(1) != "through")
            || via.get("padstack").is_some()
            || !via
                .get("layers")
                .is_some_and(|l| l.val(1) == "F.Cu" && l.val(2) == "B.Cu")
        {
            a.unknown(&item, "special via");
            continue;
        }
        let size = positive(via, "size")?;
        let drill = positive(via, "drill")?;
        holes += 1;
        a.check("drill", &item, drill, 0.15);
        if drill > max_drill {
            a.unknown(&item, "outside CNC drill range");
        }
        if jlc {
            a.check("via diameter", &item, size, 0.25);
        }
        a.check("via ring", &item, (size - drill) / 2., via_ring);
    }
    for f in pcb.all("footprint") {
        for (index, p) in f.all("pad").enumerate() {
            let npth = p.val(2) == "np_thru_hole";
            let item = format!("{}.{} (pad #{})", f.prop("Reference"), p.val(1), index + 1);
            if !npth && p.val(2) != "thru_hole" {
                if p.get("drill").is_some() {
                    a.unknown(&item, "special pad drill");
                }
                continue;
            }
            let hole = p.get("drill").ok_or_else(sexpr::bad)?;
            let slot = hole.val(1) == "oval";
            let [dx, dy] = if slot {
                [hole.num(2)?, hole.num(3)?]
            } else {
                [hole.num(1)?; 2]
            };
            let width = dx.min(dy);
            if width <= 0. {
                return Err(sexpr::bad());
            }
            holes += 1;
            if slot {
                if npth {
                    a.check("NPTH slot", &item, width, npth_slot);
                } else {
                    a.check("PTH slot", &item, width, pth_slot);
                }
                if !npth || !jlc {
                    a.check("slot length", &item, dx.max(dy), 2. * width);
                }
            } else {
                if width > max_drill {
                    a.unknown(&item, "outside CNC drill range");
                }
                if npth && jlc {
                    a.check("NPTH", &item, width, 0.5);
                } else {
                    a.check("drill", &item, width, 0.15);
                }
            }
            if npth {
                continue;
            }
            let [w, h] = p.xy("size")?;
            if !matches!(p.val(3), "rect" | "circle" | "oval")
                || hole.get("offset").is_some()
                || p.get("padstack").is_some()
                || p.get("offset").is_some()
                || (p.val(3) == "oval" && slot && (w - h) * (dx - dy) < 0.)
            {
                a.unknown(&item, "special annular ring geometry");
            } else {
                a.check("PTH ring", &item, (w - dx).min(h - dy) / 2., pth_ring);
            }
        }
    }
    if segments == 0 && holes == 0 {
        a.unknown("board", "no straight tracks or drilled features");
    }
    let status = if a.incomplete > 0 {
        "incomplete"
    } else if a.findings > 0 {
        "findings"
    } else {
        "clear"
    };
    let mut report = json!({"name":name,"source":url,"asOf":"2026-12-24","layers":count,"thickness":thickness,
        "status":status,"findings":a.findings,"incomplete":a.incomplete,"omitted":a.findings+a.incomplete-a.rows.len(),
        "limits":{"trace":trace,"gap":trace,"drill":0.15,"maxDrill":max_drill,"viaRing":via_ring,"pthRing":pth_ring,"maxLayers":max_layers,"pthSlot":pth_slot,"npthSlot":npth_slot},
        "observed":a.minima,"segments":segments,"holes":holes,
        "scope":"FR4, nominal 35 um copper. Straight different-net track spacing only. Check pads, zones, edges, hole spacing, mask, stack and order options separately."});
    if !jlc {
        report["slotSource"] =
            json!("https://www.pcbway.com/pcb_prototype/Plated_through_slots.html");
    }
    Ok((report, a.rows))
}

pub(super) fn run(d: &Design, plan: Option<&Value>) -> Result<Value> {
    let mut result = production::run(d)?;
    let Some(plan) = plan else { return Ok(result) };
    let selection: Selection = serde_json::from_value(plan.clone())?;
    let pcb = Node::parse(&d.files[d.board.as_ref().ok_or_else(sexpr::bad)?])?;
    let (mut report, rows) = audit(&pcb, selection.preset)?;
    report["preset"] = plan["preset"].clone();
    let checks = result["checks"].as_array_mut().ok_or_else(sexpr::bad)?;
    let project_ok = !checks
        .iter()
        .any(|r| r[0] == "DFM" && r[1] != "clear" && r[1] != "skipped");
    report["exportBlocked"] = json!(!project_ok || report["status"] != "clear");
    checks.push(json!([
        report["name"],
        report["status"],
        rows.len() + report["omitted"].as_u64().unwrap_or_default() as usize
    ]));
    result["rows"]
        .as_array_mut()
        .ok_or_else(sexpr::bad)?
        .extend(rows);
    result["factory"] = report;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    const BOARD: &str =
        "(kicad_pcb (general (thickness 1.6))(layers (0 F.Cu signal)(31 B.Cu signal))
    (setup (stackup (layer F.Cu (type copper)(thickness 0.035))
    (layer d1 (type core)(material FR4))(layer B.Cu (type copper)(thickness 0.035))))";
    const VIA: &str = "(via(at 1 2)(size 0.55)(drill 0.3)(layers F.Cu B.Cu))";
    fn check(data: &str, preset: Preset) -> Value {
        audit(&Node::parse(&format!("{BOARD}{data})")).unwrap(), preset)
            .unwrap()
            .0
    }
    #[test]
    fn spacing_measures_edges_only_between_distinct_nets_on_same_layer() {
        let lines = "(net 1 A)(net 2 B)
        (segment(start 0 0)(end 2 0)(width 0.1)(layer F.Cu)(net 1))
        (segment(start 1 0)(end 2 0)(width 0.1)(layer F.Cu)(net 1))
        (segment(start 1 0)(end 2 0)(width 0.1)(layer B.Cu)(net 2))
        (segment(start 1 0.2)(end 3 0.2)(width 0.1)(layer F.Cu)(net 2))";
        let clear = check(lines, Preset::Jlcpcb1oz);
        assert_eq!(clear["status"], "clear");
        assert_eq!(clear["observed"]["gap"], 0.1);
        let below = check(&lines.replace("0.2)", "0.199999)"), Preset::Jlcpcb1oz);
        assert_eq!(below["findings"], 2);
        let cross = check(&lines.replace("3 0.2", "1 -1"), Preset::Pcbway1oz);
        assert_eq!(cross["findings"], 2);
    }
    #[test]
    fn drill_ring_slot_and_stack_limits() {
        assert_eq!(check(VIA, Preset::Pcbway1oz)["findings"], 1);
        assert_eq!(check(VIA, Preset::Jlcpcb1oz)["status"], "clear");
        assert_eq!(
            check(&VIA.replace("0.55", "0.6"), Preset::Pcbway1oz)["status"],
            "clear"
        );
        let pads = "(footprint (property Reference J1)
        (pad 1 thru_hole oval(size 1.5 1)(drill oval 0.8 0.4))
        (pad 2 np_thru_hole circle(drill 0.49))
        (pad 3 thru_hole rect(size 0.8 1)(drill 0.5)))";
        assert_eq!(check(pads, Preset::Jlcpcb1oz)["findings"], 3);
        assert_eq!(check(pads, Preset::Pcbway1oz)["findings"], 1);
        let stack = format!("{BOARD}{VIA})").replace("0.035", "0.070");
        assert_eq!(
            audit(&Node::parse(&stack).unwrap(), Preset::Jlcpcb1oz)
                .unwrap()
                .0["incomplete"],
            2
        );
        assert_eq!(
            check("(arc(start 0 1)(width 0.1)(layer F.Cu))", Preset::Jlcpcb1oz)["status"],
            "incomplete"
        );
        assert_eq!(
            check(&VIA.replace("via", "via blind"), Preset::Pcbway1oz)["status"],
            "incomplete"
        );
    }
    #[test]
    fn selected_profile_preserves_project_constraints() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(tmp.path().join("board.kicad_pcb"), format!("{BOARD}{VIA})")).unwrap();
        std::fs::write(
            tmp.path().join("board.factory.json"),
            r#"{"date":"2026-01-02","source":"fixture","minTrace":0.1,"minDrill":0.35}"#,
        )
        .unwrap();
        let design = Design::open(tmp.path(), "board.kicad_pcb").unwrap();
        let legacy = run(&design, None).unwrap();
        assert!(legacy.get("factory").is_none());
        let r = run(&design, Some(&json!({"preset":"jlcpcb1oz"}))).unwrap();
        assert_eq!(r["factory"]["status"], "clear");
        assert_eq!(r["factory"]["exportBlocked"], true);
        assert_eq!(legacy["rows"], r["rows"]);
        for plan in [
            json!({"preset":"unknown"}),
            json!({"preset":"jlcpcb1oz","minDrill":0.1}),
        ] {
            assert!(run(&design, Some(&plan)).is_err());
        }
    }
}
