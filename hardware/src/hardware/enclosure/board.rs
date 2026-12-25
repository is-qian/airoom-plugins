use super::*;

#[derive(Serialize)]
pub struct Board {
    pub outline: Vec<[f64; 2]>,
    pub origin: [f64; 2],
    pub size: [f64; 3],
    pub holes: Vec<[f64; 3]>,
    #[serde(rename = "holeRefs")]
    pub hole_refs: Vec<Option<String>>,
    #[serde(skip)]
    pub references: std::collections::BTreeMap<String, usize>,
    pub parts: Vec<Part>,
    #[serde(skip)]
    pub underside: Vec<[f64; 4]>,
}

#[derive(Serialize)]
pub struct Part {
    pub reference: String,
    pub footprint: String,
    pub back: bool,
    pub rect: [f64; 4],
    pub height: f64,
    pub through: bool,
}

use crate::hardware::sexpr::{bad, Node};

fn rounded(n: f64) -> f64 {
    (n * 10000.).round() / 10000.
}

impl Board {
    fn footprint(&mut self, f: &Node) -> Result<()> {
        if self.parts.len() >= 512 || self.holes.len() > 64 || self.underside.len() > 4096 {
            return Err(bad());
        }
        let [x, y] = f.xy("at")?;
        let (s, c) = f.rotation()?.sin_cos();
        let transform = |[a, b]: [f64; 2]| [x + a * c + b * s, y - a * s + b * c];
        let back = f.field("layer") == "B.Cu";
        let mut fab = Vec::new();
        let mut pads = Vec::new();
        let mut through = false;
        let mut reference = "";
        let first = self.holes.len();
        for item in &f.children {
            match (item.tag(), item.val(1)) {
                ("property", "Reference") | ("fp_text", "reference") => reference = item.val(2),
                ("fp_line" | "fp_rect", _) if item.field("layer").ends_with(".Fab") => {
                    let [a, b] = item.xy("start")?;
                    let [u, v] = item.xy("end")?;
                    fab.extend([[a, b], [u, v]]);
                    if item.tag() == "fp_rect" {
                        fab.extend([[a, v], [u, b]])
                    }
                }
                ("pad", _) => {
                    let [a, b] = item.xy("at")?;
                    let [px, py] = transform([a, b]);
                    if item.val(2) == "np_thru_hole" {
                        if let Some(d) = item
                            .get("drill")
                            .filter(|d| d.val(1) != "oval" && d.get("offset").is_none())
                        {
                            let diameter = d.num(1)?;
                            if (1.5..=10.).contains(&diameter) {
                                self.holes.push([px, py, diameter]);
                            }
                        }
                        continue;
                    }
                    let [w, h] = item.xy("size")?;
                    if w <= 0. || h <= 0. {
                        return Err(bad());
                    }
                    let (sn, cs) = item.rotation()?.sin_cos();
                    let (u, v) = (w * cs.abs() + h * sn.abs(), h * cs.abs() + w * sn.abs());
                    pads.extend([[px - u / 2., py - v / 2.], [px + u / 2., py + v / 2.]]);
                    let drilled = item.val(2) == "thru_hole";
                    through |= drilled;
                    if drilled
                        || back
                        || item
                            .get("layers")
                            .is_some_and(|n| n.values.contains(&"B.Cu"))
                    {
                        self.underside.push([px, py, u, v]);
                    }
                }
                _ => {}
            }
            if item.field("layer") == "Edge.Cuts" {
                return Err(bad());
            }
        }
        let named =
            !reference.trim().is_empty() && !reference.contains('?') && reference.len() <= 64;
        if named {
            *self.references.entry(reference.into()).or_default() += 1;
        }
        // A footprint reference alone cannot identify one of several locating holes.
        let single = named && self.holes.len() == first + 1;
        self.hole_refs
            .resize_with(self.holes.len(), || single.then(|| reference.to_owned()));
        if pads.is_empty()
            || f.field("dnp") == "yes"
            || f.get("attr").is_some_and(|n| n.values.contains(&"dnp"))
        {
            return Ok(());
        }
        let pts = if fab.len() >= 3 {
            fab.into_iter().map(transform).collect()
        } else {
            pads
        };
        let [a, b, u, v] = bounds(&pts);
        let height = match reference.chars().next() {
            Some('J') => 5.,
            Some('U' | 'D' | 'Q') => 1.6,
            _ => 0.9,
        };
        self.parts.push(Part {
            reference: reference.into(),
            footprint: f.val(1).into(),
            back,
            through,
            height,
            rect: [
                (a + u) / 2.,
                (b + v) / 2.,
                (u - a).max(0.3),
                (v - b).max(0.3),
            ],
        });
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Self> {
        let mut board = Board {
            size: [0.; 3],
            origin: [0.; 2],
            outline: vec![],
            holes: vec![],
            hole_refs: vec![],
            references: Default::default(),
            parts: vec![],
            underside: vec![],
        };
        let mut lines = vec![];
        let mut stack: Vec<Node> = vec![];
        let mut end = 0;
        let mut done = false;
        let mut nodes = 0;
        // Drop each top-level form after processing, including large filled zones.
        for m in project::TOKEN.find_iter(text) {
            if done || !text[end..m.start()].trim().is_empty() {
                return Err(bad());
            }
            end = m.end();
            match m.as_str() {
                "(" if stack.len() < 96 && nodes < 250000 => {
                    stack.push(Node::default());
                    nodes += 1;
                }
                "(" => return Err(bad()),
                ")" => {
                    let n = stack.pop().ok_or_else(bad)?;
                    if n.tag().is_empty() {
                        return Err(bad());
                    }
                    match stack.len() {
                        0 => {
                            if n.tag() != "kicad_pcb" {
                                return Err(bad());
                            }
                            done = true;
                        }
                        1 => {
                            nodes = 0;
                            match n.tag() {
                                "general" => {
                                    board.size[2] = n.get("thickness").ok_or_else(bad)?.num(1)?
                                }
                                "footprint" => board.footprint(&n)?,
                                _ if n.field("layer") == "Edge.Cuts" => {
                                    if n.tag() == "gr_poly" {
                                        let pts = n
                                            .get("pts")
                                            .ok_or_else(bad)?
                                            .children
                                            .iter()
                                            .map(|p| {
                                                if p.tag() == "xy" {
                                                    Ok([p.num(1)?, p.num(2)?])
                                                } else {
                                                    Err(bad())
                                                }
                                            })
                                            .collect::<Result<Vec<_>>>()?;
                                        if !(4..=64).contains(&pts.len()) {
                                            return Err(bad());
                                        }
                                        for i in 0..pts.len() {
                                            lines.push((pts[i], pts[(i + 1) % pts.len()]))
                                        }
                                        continue;
                                    }
                                    if !matches!(n.tag(), "gr_line" | "gr_rect") {
                                        return Err(invalid(
                                            "Use orthogonal Edge.Cuts lines, polygon or rectangle",
                                        ));
                                    }
                                    let a = n.xy("start")?;
                                    let b = n.xy("end")?;
                                    if n.tag() == "gr_rect" {
                                        let p = [a[0], b[1]];
                                        let q = [b[0], a[1]];
                                        lines.extend([(a, p), (p, b), (b, q), (q, a)]);
                                    } else {
                                        lines.push((a, b))
                                    }
                                }
                                _ => {}
                            }
                        }
                        _ => stack.last_mut().unwrap().children.push(n),
                    }
                }
                token => {
                    let n = stack.last_mut().ok_or_else(bad)?;
                    if n.values.len() < 16 {
                        n.values.push(token.trim_matches('"'))
                    }
                }
            }
        }
        if !done
            || !text[end..].trim().is_empty()
            || !(4..=64).contains(&lines.len())
            || board.holes.len() > 64
            || board.underside.len() > 4096
        {
            return Err(bad());
        }
        let [x, y, u, v] = bounds(&lines.iter().flat_map(|&(a, b)| [a, b]).collect::<Vec<_>>());
        let contour = profile::chain(lines)?;
        if contour.len() > 4 {
            board.outline = contour
                .into_iter()
                .map(|[a, b]| [rounded(a - x), rounded(b - y)])
                .collect()
        }
        board.origin = [x, y];
        board.size = [rounded(u - x), rounded(v - y), board.size[2]];
        if !(5.0..=500.).contains(&board.size[0])
            || !(5.0..=500.).contains(&board.size[1])
            || !(0.2..=10.).contains(&board.size[2])
        {
            return Err(bad());
        }
        let local = |r: &mut [f64]| {
            r[0] -= x;
            r[1] -= y;
            for n in r {
                *n = rounded(*n)
            }
        };
        for hole in &mut board.holes {
            local(hole)
        }
        let mut holes: Vec<_> = board.holes.into_iter().zip(board.hole_refs).collect();
        holes.sort_by(|(a, _), (b, _)| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
        (board.holes, board.hole_refs) = holes
            .into_iter()
            .map(|(hole, name)| (hole, name.filter(|r| board.references.get(r) == Some(&1))))
            .unzip();
        for part in &mut board.parts {
            local(&mut part.rect)
        }
        for pad in &mut board.underside {
            local(pad)
        }
        Ok(board)
    }
}

fn bounds(pts: &[[f64; 2]]) -> [f64; 4] {
    pts.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[x, y, u, v], &[a, b]| [x.min(a), y.min(b), u.max(a), v.max(b)],
    )
}
