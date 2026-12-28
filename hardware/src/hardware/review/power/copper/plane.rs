use super::{network::*, *};

pub(super) const STEP: f64 = 0.5;

pub(super) struct Plane {
    cells: BTreeMap<(i32, i32), usize>,
    polygon: Vec<Point>,
    pub front: f64,
    pub back: f64,
}

fn axis(x: f64) -> i32 {
    (x / STEP).floor() as i32
}
fn centre(i: i32) -> f64 {
    (i as f64 + 0.5) * STEP
}

impl Plane {
    pub fn build(board: &Node, zone: &Node, graph: &mut Network, rho: f64, t: f64) -> Result<Self> {
        let layer = zone.field("layer");
        let fills = zone.all("filled_polygon").collect::<Vec<_>>();
        if !layer.starts_with("In")
            || !layer.ends_with(".Cu")
            || fills.len() != 1
            || fills[0].field("layer") != layer
        {
            return Err(invalid("Need one saved inner-layer fill"));
        }
        let stack = board
            .get("setup")
            .and_then(|s| s.get("stackup"))
            .ok_or_else(|| invalid("Missing via stackup"))?;
        let mut height = 0.;
        let mut levels = BTreeMap::new();
        for l in stack
            .all("layer")
            .filter(|l| matches!(l.field("type"), "copper" | "prepreg" | "core"))
        {
            let h = l.get("thickness").ok_or_else(sexpr::bad)?.num(1)?;
            if h <= 0. || l.all("thickness").count() != 1 {
                return Err(invalid("Unsupported stackup"));
            }
            levels.insert(l.val(1), height + h / 2.);
            height += h;
        }
        let level = |name: &str| {
            levels
                .get(name)
                .copied()
                .ok_or_else(|| invalid("Incomplete copper stackup"))
        };
        let front = level(layer)? - level("F.Cu")?;
        let back = level("B.Cu")? - level(layer)?;
        let points = &fills[0].get("pts").ok_or_else(sexpr::bad)?.children;
        if !(3..=20_000).contains(&points.len()) || front <= 0. || back <= 0. {
            return Err(invalid("Unsupported fill or layer depths"));
        }
        let mut polygon = vec![];
        for p in points {
            if p.tag() != "xy" {
                return Err(sexpr::bad());
            }
            polygon.push([p.num(1)?, p.num(2)?]);
        }
        polygon.push(polygon[0]);
        let mut cells = BTreeMap::new();
        // An edge must fit in one continuous span on its own scan line.
        for dir in [0, 1] {
            let mut cuts = BTreeMap::<i32, Vec<f64>>::new();
            let mut work = 0;
            for edge in polygon.windows(2) {
                let [a, b] = [edge[0], edge[1]];
                let (y, v) = (a[1 - dir], b[1 - dir]);
                for row in axis(y.min(v))..=axis(y.max(v)) {
                    work += 1;
                    if work > 250_000 {
                        return Err(invalid("Copper fill work limit"));
                    }
                    let k = centre(row);
                    if (y > k) != (v > k) {
                        cuts.entry(row)
                            .or_default()
                            .push(a[dir] + (k - y) * (b[dir] - a[dir]) / (v - y));
                    }
                }
            }
            for (row, mut xs) in cuts {
                xs.sort_unstable_by(f64::total_cmp);
                if xs.len() % 2 != 0 {
                    return Err(sexpr::bad());
                }
                // KiCad joins holes to outlines with a doubled, zero-width seam.
                let mut spans: Vec<[f64; 2]> = vec![];
                for pair in xs.chunks_exact(2) {
                    if let Some(last) = spans.last_mut().filter(|s| (s[1] - pair[0]).abs() < 1e-9) {
                        last[1] = pair[1];
                    } else {
                        spans.push([pair[0], pair[1]])
                    }
                }
                for [lo, hi] in spans {
                    let mut prev = None;
                    work += (axis(hi) - axis(lo) + 1) as usize;
                    if work > 350_000 {
                        return Err(invalid("Copper raster work limit"));
                    }
                    for col in axis(lo)..=axis(hi) {
                        if centre(col) <= lo || centre(col) >= hi {
                            continue;
                        }
                        let key = if dir == 0 { (col, row) } else { (row, col) };
                        let n = if dir == 0 {
                            if cells.len() >= 32_000 {
                                return Err(invalid("Copper mesh exceeds 32000 cells"));
                            }
                            *cells.entry(key).or_insert_with(|| graph.node())
                        } else if let Some(&n) = cells.get(&key) {
                            n
                        } else {
                            prev = None;
                            continue;
                        };
                        if let Some(p) = prev {
                            graph.link(
                                p,
                                n,
                                rho / t,
                                STEP * t,
                                "plane",
                                [centre(key.0), centre(key.1)],
                            )?;
                        }
                        prev = Some(n);
                    }
                }
            }
        }
        Ok(Self {
            cells,
            polygon,
            front,
            back,
        })
    }

    pub fn contact(&self, [x, y]: Point) -> Result<usize> {
        let key = (axis(x), axis(y));
        let target = [centre(key.0), centre(key.1)];
        let node = self
            .cells
            .get(&key)
            .ok_or_else(|| invalid("Via outside resolved fill"))?;
        let mut inside = false;
        let mut crossings = vec![];
        for e in self.polygon.windows(2) {
            let [[u, v], [w, z]] = [e[0], e[1]];
            if (v > y) != (z > y) && x < u + (w - u) * (y - v) / (z - v) {
                inside = !inside
            }
            let (dx, dy) = (target[0] - x, target[1] - y);
            let det = dx * (z - v) - dy * (w - u);
            if det.abs() > 1e-14 {
                let s = ((u - x) * (z - v) - (v - y) * (w - u)) / det;
                let r = ((u - x) * dy - (v - y) * dx) / det;
                if (0.0..=1.).contains(&s) && (0.0..1.).contains(&r) {
                    crossings.push(s);
                }
            }
        }
        crossings.sort_unstable_by(f64::total_cmp);
        if !inside
            || crossings.len() % 2 != 0
            || crossings
                .chunks_exact(2)
                .any(|c| (c[0] - c[1]).abs() > 1e-9)
        {
            return Err(invalid("Via contact crosses fill boundary"));
        }
        Ok(*node)
    }
}
