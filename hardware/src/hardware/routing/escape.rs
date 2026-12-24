use super::*;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(in crate::hardware) struct Escape {
    #[serde(rename = "ref")]
    reference: String,
    balls: Vec<String>,
    layer: String,
    width: f64,
    clearance: f64,
    via: Hole,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hole {
    size: f64,
    drill: f64,
}

struct Pad<'a> {
    reference: &'a str,
    number: &'a str,
    net: &'a str,
    copper: Copper<'a>,
}

fn pitch(pads: &[&Pad]) -> Result<f64> {
    let mut step = f64::INFINITY;
    for k in 0..2 {
        let mut coords: Vec<_> = pads.iter().map(|p| p.copper.a[k]).collect();
        coords.sort_by(f64::total_cmp);
        let gap = coords
            .windows(2)
            .map(|w| w[1] - w[0])
            .filter(|&v| v > EPS)
            .fold(f64::INFINITY, f64::min);
        if !(0.1..=5.).contains(&gap)
            || (k == 1 && (step - gap).abs() > EPS)
            || coords.iter().any(|x| {
                let n = (x - coords[0]) / gap;
                (n - n.round()).abs() * gap > EPS
            })
        {
            return Err(invalid("Expected an axis-aligned square BGA grid"));
        }
        step = gap;
    }
    Ok(step)
}

type Choice<'a> = Vec<Copper<'a>>;

fn choose<'a>(
    sets: &[Vec<Choice<'a>>],
    selected: &mut Vec<usize>,
    clearance: f64,
    budget: &mut usize,
) -> bool {
    let index = selected.len();
    if index == sets.len() {
        return true;
    }
    for (j, route) in sets[index].iter().enumerate() {
        if *budget == 0 {
            return false;
        }
        *budget -= 1;
        if selected.iter().enumerate().any(|(i, &id)| {
            sets[i][id]
                .iter()
                .any(|c| route.iter().any(|other| c.conflicts(other, clearance)))
        }) {
            continue;
        }
        selected.push(j);
        if choose(sets, selected, clearance, budget) {
            return true;
        }
        selected.pop();
    }
    false
}

fn distance(a: Point, b: Point) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

impl Escape {
    pub fn example() -> Result<Value> {
        let balls = ["C5", "H6", "E3", "F8"];
        let targets = [[119, 103], [121, 127], [105, 114], [135, 116]];
        let mut pins = json!({});
        let mut expect = json!({});
        let mut board = vec![
            json!({"import_netlist":{"match_mode":"uuid"}}),
            json!({"move":"U1","to":[120,115],"rot":0}),
        ];
        let mut symbols = vec![];
        for (i, ball) in balls.iter().enumerate() {
            let net = format!("ESC{}", i + 1);
            let tp = format!("TP{}", i + 1);
            pins[*ball] = json!(net);
            expect[&net] = json!([format!("U1.{ball}"), format!("{tp}.1")]);
            symbols.push(json!({"symbol":{"ref":tp,"lib":"Connector:TestPoint","value":"TestPoint",
                "footprint":"TestPoint:TestPoint_THTPad_D1.5mm_Drill0.7mm","at":[203.2,([50.8,76.2,101.6,127.][i])],"pins":{"1":net}}}));
            board.push(json!({"move":tp,"to":targets[i],"rot":0}));
        }
        symbols.insert(0,json!({"symbol":{"ref":"U1","lib":"CPLD_Altera:EPM240F100","value":"EPM240F100",
            "footprint":"Package_BGA:BGA-100_11.0x11.0mm_Layout10x10_P1.0mm_Ball0.5mm_Pad0.4mm_NSMD",
            "at":[114.3,104.14],"pins":pins}}));
        let mut unused = vec![];
        for row in "ABCDEFGHJK".chars() {
            for col in 1..=10 {
                let ball = format!("{row}{col}");
                if !balls.contains(&ball.as_str()) {
                    unused.push(json!({"no_connect":format!("U1.{ball}")}));
                }
            }
        }
        Ok(
            json!({"create":{"name":"BgaEscapeCoupon","size":[40,30],"layers":4},
            "schematic":[{"add":symbols},{"add":unused}],"board":board,"expect":expect,
            "escapeBga":{"ref":"U1","balls":balls,"width":0.16,"clearance":0.2,
            "layer":"In1.Cu","via":{"size":0.55,"drill":0.3}}}),
        )
    }

    pub fn plan(&self, d: &Design) -> Result<RoutePlan> {
        if d.schematic.is_none() {
            return Err(invalid("BGA escape needs a schematic"));
        }
        self.generate(&Node::parse(
            &d.files[d.board.as_ref().ok_or_else(sexpr::bad)?],
        )?)
    }

    fn generate(&self, pcb: &Node) -> Result<RoutePlan> {
        if self.reference.trim().is_empty()
            || !(1..=16).contains(&self.balls.len())
            || self
                .balls
                .iter()
                .any(|b| b.trim().is_empty() || b.len() > 32)
            || !(0.01..=5.).contains(&self.width)
            || !(0.01..=5.).contains(&self.clearance)
            || !(0.05..=5.).contains(&self.via.drill)
            || !(self.via.drill + 0.01..=10.).contains(&self.via.size)
            || !self.layer.ends_with(".Cu")
            || !pcb
                .get("layers")
                .is_some_and(|l| l.children.iter().any(|n| n.val(1) == self.layer))
        {
            return Err(invalid("Check BGA reference, 1–16 balls, width, clearance, copper layer and via size/drill"));
        }
        let names: BTreeMap<_, _> = pcb
            .all("net")
            .filter(|n| !n.val(2).is_empty())
            .map(|n| (n.val(1), n.val(2)))
            .collect();
        let resolve = |name| names.get(name).copied().unwrap_or(name);
        let mut pads = vec![];
        let mut found = false;
        for fp in pcb.all("footprint") {
            let reference = fp.prop("Reference");
            let source = reference == self.reference;
            if source {
                if found || fp.rotation()?.sin().abs().min(fp.rotation()?.cos().abs()) > EPS {
                    return Err(invalid(
                        "Use one uniquely referenced BGA at a multiple of 90 degrees",
                    ));
                }
                found = true;
            }
            for pad in fp.all("pad") {
                if source
                    && (pad.val(2) != "smd"
                        || pad.val(3) != "circle"
                        || pad.field("property") != "pad_prop_bga")
                {
                    return Err(invalid("Expected circular KiCad BGA pads"));
                }
                pads.push(Pad {
                    reference,
                    number: pad.val(1),
                    net: resolve(pad.field("net")),
                    copper: pad_copper(fp, pad)?,
                });
            }
        }
        let grid: Vec<_> = pads
            .iter()
            .filter(|p| p.reference == self.reference)
            .collect();
        if !found {
            return Err(invalid("BGA reference not found"));
        }
        let pitch = pitch(&grid)?;
        let face = grid[0].copper.layer;
        if !matches!(face, "F.Cu" | "B.Cu")
            || self.layer == face
            || grid.iter().any(|p| p.copper.layer != face)
        {
            return Err(invalid(
                "Route on an enabled copper layer different from the ball side",
            ));
        }
        let obstacles = board_copper(pcb)?;
        if pads.len() + obstacles.len() > 20000 {
            return Err(invalid("Too many objects for BGA escape search"));
        }
        let mut seen = BTreeSet::new();
        let mut nets = vec![];
        let mut ends = vec![];
        let mut layers = vec![face, self.layer.as_str()];
        let mut sets = vec![];
        for ball in &self.balls {
            let selected: Vec<_> = grid.iter().filter(|p| p.number == ball).collect();
            let [start] = selected.as_slice() else {
                return Err(invalid(&format!("Expected one {}.{ball}", self.reference)));
            };
            let net = start.net;
            let others: Vec<_> = pads
                .iter()
                .filter(|p| p.net == net && !std::ptr::eq(*p, **start))
                .collect();
            if net.is_empty()
                || !seen.insert(net)
                || others.len() != 1
                || others[0].reference == self.reference
                || pcb.children.iter().any(|c| {
                    matches!(c.tag(), "segment" | "via" | "arc" | "zone")
                        && resolve(c.field("net")) == net
                })
            {
                return Err(invalid(&format!(
                    "{}.{ball} needs a unique unrouted two-pad net without zones",
                    self.reference
                )));
            }
            let end = others[0];
            if !matches!(end.copper.layer, "*.Cu" | "F.Cu" | "B.Cu") {
                return Err(invalid(
                    "Escape target must be a through-hole or outer copper pad",
                ));
            }
            if end.copper.layer != "*.Cu" && !layers.contains(&end.copper.layer) {
                layers.push(end.copper.layer);
            }
            let routes = self.candidates(start.copper, end.copper, pitch, &pads, &obstacles);
            if routes.is_empty() {
                return Err(invalid(&format!("No clear escape for {}.{ball} ({net}). Check via size, pad spacing, layer and obstacles.",self.reference)));
            }
            sets.push(routes);
            nets.push(net);
            ends.push(format!("{}.{}", end.reference, end.number));
        }
        let mut selected = vec![];
        let mut budget = 8192;
        if !choose(&sets, &mut selected, self.clearance, &mut budget) {
            return Err(invalid(if budget == 0 {
                "BGA search limit reached. Try fewer balls."
            } else {
                "BGA escapes conflict. Change the destination layer or placement."
            }));
        }
        let mut tracks = vec![];
        for (i, j) in selected.into_iter().enumerate() {
            for c in &sets[i][j] {
                let net = nets[i];
                tracks.push(if c.layer=="*.Cu" {json!({"via":{"net":net,"at":c.a,"size":self.via.size,"drill":self.via.drill}})}
                    else {json!({"track":{"net":net,"from":c.a,"to":c.b,"layer":c.layer,"width":self.width}})});
            }
        }
        Ok(RoutePlan {
            tracks,
            report: json!({"ref":self.reference,"balls":self.balls,"nets":nets,"targets":ends,"pitchMm":pitch,
            "layers":layers,"width":self.width,"clearance":self.clearance,"viaSize":self.via.size,"drill":self.via.drill}),
        })
    }

    fn candidates<'a>(
        &'a self,
        start: Copper<'a>,
        end: Copper<'a>,
        pitch: f64,
        pads: &[Pad],
        obstacles: &[Copper],
    ) -> Vec<Choice<'a>> {
        let mut choices = vec![];
        let line = |a, b, layer| Copper {
            a,
            b,
            layer,
            radius: self.width / 2.,
        };
        let via = |a| Copper {
            a,
            b: a,
            layer: "*.Cu",
            radius: self.via.size / 2.,
        };
        let off = |p: Point, dx, dy| [p[0] + dx, p[1] + dy];
        let mut exits = vec![end.a];
        let back = end.layer != "*.Cu" && end.layer != self.layer;
        if back {
            let r = end.radius + self.clearance + self.via.size / 2. + 0.01;
            exits = vec![
                off(end.a, r, 0.),
                off(end.a, -r, 0.),
                off(end.a, 0., r),
                off(end.a, 0., -r),
            ];
        }
        for dx in [-pitch / 2., pitch / 2.] {
            for dy in [-pitch / 2., pitch / 2.] {
                let a = off(start.a, dx, dy);
                for &b in &exits {
                    let (x, y) = (b[0] - a[0], b[1] - a[1]);
                    let diag = x.abs().min(y.abs());
                    if distance(a, b) < self.via.size + self.clearance {
                        continue;
                    }
                    let mut straight = false;
                    for corner in [
                        off(a, x.signum() * diag, y.signum() * diag),
                        off(b, -x.signum() * diag, -y.signum() * diag),
                    ] {
                        let mut path = vec![line(start.a, a, start.layer), via(a)];
                        if distance(corner, a) > EPS && distance(corner, b) > EPS {
                            path.push(line(a, corner, &self.layer));
                            path.push(line(corner, b, &self.layer));
                        } else {
                            if straight {
                                continue;
                            }
                            straight = true;
                            path.push(line(a, b, &self.layer));
                        }
                        if back {
                            path.extend([via(b), line(b, end.a, end.layer)]);
                        }
                        let clear = path.iter().enumerate().all(|(i, c)| {
                            !obstacles.iter().any(|o| c.conflicts(o, self.clearance))
                                && !pads.iter().any(|p| {
                                    let own = (i == 0 && p.copper.a == start.a)
                                        || (i + 1 == path.len() && p.copper.a == end.a);
                                    !own && c.conflicts(&p.copper, self.clearance)
                                })
                        });
                        if clear {
                            choices.push(path);
                        }
                    }
                }
            }
        }
        let cost = |route: &Choice| route.iter().map(|c| distance(c.a, c.b)).sum::<f64>();
        choices.sort_by(|a, b| cost(a).total_cmp(&cost(b)));
        choices
    }
}

pub(super) fn measure(
    report: &mut Value,
    pcb: &Node,
    lines: &[&Node],
    holes: &[&Node],
) -> Result<()> {
    let nets = report["nets"].as_array().ok_or_else(sexpr::bad)?;
    let mut segments = vec![];
    let mut vias = vec![];
    let mut lengths = vec![0.; nets.len()];
    for s in lines.iter().chain(holes) {
        let i = nets
            .iter()
            .position(|n| n == s.field("net"))
            .ok_or_else(sexpr::bad)?;
        if s.tag() == "segment" {
            let (a, b) = (s.xy("start")?, s.xy("end")?);
            lengths[i] += distance(a, b);
            segments.push(json!([i, s.field("layer"), a, b]));
        } else {
            vias.push(json!([
                i,
                s.xy("at")?,
                diameter(s, "size")?,
                diameter(s, "drill")?
            ]));
        }
    }
    report["lengthsMm"] = json!(lengths);
    report["viaCount"] = json!(vias.len());
    let fp = pcb
        .all("footprint")
        .find(|fp| report["ref"] == fp.prop("Reference"))
        .ok_or_else(sexpr::bad)?;
    let mut balls = vec![];
    if fp.all("pad").count() <= 2048 {
        for pad in fp.all("pad") {
            let c = pad_copper(fp, pad)?;
            balls.push(json!([pad.val(1), c.a, c.radius]));
        }
    }
    report["geometry"] = json!({"segments":segments,"vias":vias,"pads":balls});
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn generate(change: Value, board: &str) -> Result<RoutePlan> {
        let mut e = Escape::example()?["escapeBga"].clone();
        e["balls"] = json!(["A1"]);
        e.as_object_mut()
            .unwrap()
            .extend(change.as_object().unwrap().clone());
        let spec: Escape = serde_json::from_value(e)?;
        spec.generate(&Node::parse(board)?)
    }
    const BOARD: &str = "(kicad_pcb(layers(0 F.Cu)(4 In1.Cu)(2 B.Cu))
        (footprint BGA(property Reference U1)(at 0 0 90)
            (pad A1 smd circle(at 0 0)(size 0.4 0.4)(property pad_prop_bga)(layers F.Cu)(net D))
            (pad B2 smd circle(at 1 1)(size 0.4 0.4)(property pad_prop_bga)(layers F.Cu)))
        (footprint TP(property Reference TP1)(at 9 1)
            (pad 1 smd circle(at 0 0)(size 1 1)(layers F.Cu)(net D))))";
    #[test]
    fn return_via_and_blocked_or_invalid_escape() {
        let r = generate(json!({}), BOARD).unwrap();
        assert_eq!(
            r.tracks.iter().filter(|i| i.get("via").is_some()).count(),
            2
        );
        assert_eq!(r.tracks.last().unwrap()["track"]["to"], json!([9., 1.]));
        for change in [
            json!({"balls":[]}),
            json!({"balls":["A1","A1"]}),
            json!({"ref":"U2"}),
            json!({"balls":["A2"]}),
            json!({"layer":"F.Cu"}),
            json!({"layer":"In2.Cu"}),
            json!({"via":{"size":0.9,"drill":0.3}}),
            json!({"via":{"size":0.3,"drill":0.3}}),
        ] {
            assert!(generate(change, BOARD).is_err());
        }
        for edit in [
            BOARD.replace("1 1)(size 0.4", "1 2)(size 0.4"),
            BOARD.replace("(at 0 0 90)", "(at 0 0 45)"),
            BOARD.replace("(kicad_pcb", "(kicad_pcb(via(at 6 6)(net D)(size 0.6))"),
            BOARD.replace(
                "(kicad_pcb",
                "(kicad_pcb(segment(start 3 -5)(end 3 5)(width 0.3)(layer In1.Cu))",
            ),
        ] {
            assert!(generate(json!({}), &edit).is_err());
        }
    }
    #[test]
    fn alternate_via_when_another_ball_needs_the_first_site() {
        let via = |x| {
            vec![Copper {
                a: [x, 0.],
                b: [x, 0.],
                layer: "*.Cu",
                radius: 0.3,
            }]
        };
        let sets = vec![vec![via(0.), via(1.)], vec![via(0.)]];
        let mut out = vec![];
        assert!(!choose(&sets, &mut out, 0.2, &mut 2));
        assert!(choose(&sets, &mut out, 0.2, &mut 10));
        assert_eq!(out, [1, 0]);
    }
}
