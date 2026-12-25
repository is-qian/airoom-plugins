use super::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write,
};

mod access;
mod links;
use links::Port;

type Rect = [f64; 4];

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Plan {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) screw: Option<access::Screw>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plug: Option<Plug>,
    #[serde(default)]
    pub(super) solid_check: bool,
    #[serde(default)]
    pub(super) timeline: bool,
    #[serde(default)]
    pub(super) snaps: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) motion: Option<Motion>,
    #[serde(default)]
    pub(super) lid_screws: bool,
    #[serde(default)]
    ribs: bool,
    #[serde(default)]
    radius: f64,
    wall: f64,
    gap: f64,
    bottom: f64,
    headroom: f64,
    post_diameter: f64,
    bore: f64,
    mounts: Vec<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    mount_refs: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    ports: Vec<Port>,
    openings: Vec<Rect>,
    #[serde(default)]
    sides: Vec<Side>,
    #[serde(default)]
    heights: BTreeMap<String, f64>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub(super) struct Motion {
    from: [f64; 3],
    to: [f64; 3],
    size: [f64; 3],
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Plug {
    reference: String,
    width: f64,
    depth: f64,
    stop: f64,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct Side {
    face: Face,
    rect: Rect,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Face {
    Top,
    North,
    South,
    West,
    East,
}

#[derive(Serialize)]
pub struct Shape {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    polygon: Vec<[f64; 2]>,
    kind: &'static str,
    at: [f64; 3],
    size: [f64; 3],
    bore: f64,
    cut: bool,
    radius: f64,
}

impl Shape {
    fn cuboid(kind: &'static str, [x, y, z]: [f64; 3], size: [f64; 3]) -> Self {
        Self {
            kind,
            polygon: vec![],
            at: [x, -y - size[1], z],
            size,
            bore: 0.,
            cut: false,
            radius: 0.,
        }
    }
    fn cut(mut self) -> Self {
        self.cut = true;
        self
    }
}

fn fits([x, y, w, h]: Rect, width: f64, height: f64, border: f64) -> bool {
    w >= 0.1
        && h >= 0.1
        && x - w / 2. >= border
        && y - h / 2. >= border
        && x + w / 2. <= width - border
        && y + h / 2. <= height - border
}
fn near([x, y, w, h]: Rect, [a, b, u, v]: Rect) -> bool {
    (x - a).abs() < (w + u) / 2. + 0.5 && (y - b).abs() < (h + v) / 2. + 0.5
}
fn covered([x, y, w, h]: Rect, [a, b, u, v]: Rect) -> bool {
    (x - a).abs() + w / 2. + 0.2 <= u / 2. && (y - b).abs() + h / 2. + 0.2 <= v / 2.
}
fn hits([x, y, w, h]: Rect, a: f64, b: f64, r: f64) -> bool {
    ((x - a).abs() - w / 2.)
        .max(0.)
        .hypot(((y - b).abs() - h / 2.).max(0.))
        < r + 0.2
}

impl Plan {
    pub fn suggested(board: &Board) -> Self {
        let mut openings = vec![];
        for p in &board.parts {
            if p.back || openings.len() >= 12 || !p.reference.starts_with(['J', 'D']) {
                continue;
            }
            let [x, y, w, h] = p.rect;
            let rect = [x, y, w + 1.2, h + 1.2].map(|n| (n * 10000.).round() / 10000.);
            if fits(rect, board.size[0], board.size[1], 0.)
                && !openings.iter().any(|&other| near(rect, other))
            {
                openings.push(rect)
            }
        }
        let mut mounts = vec![];
        let mut mount_refs = vec![];
        for (i, name) in board.hole_refs.iter().take(12).enumerate() {
            if let Some(r) = name.as_ref().filter(|r| r.starts_with('H')) {
                mount_refs.push(r.clone());
            } else {
                mounts.push(i + 1);
            }
        }
        Self {
            screw: None,
            plug: None,
            solid_check: false,
            timeline: false,
            snaps: false,
            motion: None,
            lid_screws: false,
            ribs: false,
            radius: 0.,
            wall: 2.,
            gap: 0.5,
            bottom: 4.,
            headroom: 8.,
            post_diameter: 5.,
            bore: 2.,
            mounts,
            mount_refs,
            ports: vec![],
            openings,
            sides: vec![],
            heights: BTreeMap::new(),
        }
    }

    fn build(&self, b: &mut Board) -> Result<(Vec<Shape>, BTreeSet<String>)> {
        let [w, h, t] = b.size;
        let Self {
            wall: l,
            gap: g,
            bottom: d,
            headroom: z,
            post_diameter: post,
            bore,
            ..
        } = *self;
        if self.lid_screws && self.mounts.is_empty() {
            return Err(invalid("Select mounting holes for the lid"));
        }
        if !(0.0..=l).contains(&self.radius) {
            return Err(invalid(
                "Corner radius must be between zero and wall thickness",
            ));
        }
        if !(1.0..=6.).contains(&l)
            || !(0.2..=5.).contains(&g)
            || !(1.0..=60.).contains(&d)
            || !(1.0..=100.).contains(&z)
            || !(2.0..=20.).contains(&post)
            || !(0.8..=8.).contains(&bore)
            || post - bore < 1.6
            || self.openings.len() > 12
            || self.sides.len() > 8
            || self.mounts.len() > 12
        {
            return Err(invalid(
                "Check wall, gaps, post dimensions and feature counts",
            ));
        }
        for (key, &height) in &self.heights {
            if key.is_empty()
                || !(0.1..=150.).contains(&height)
                || b.parts.iter().filter(|p| p.reference == *key).count() != 1
            {
                return Err(invalid(
                    "Expected one known reference per height (0.1–150 mm)",
                ));
            }
        }
        let m = l + g;
        let (a, v) = (w + 2. * m, h + 2. * m);
        let top = t + z;
        let mut shapes = vec![
            Shape::cuboid("tray", [-m, -m, -d - l], [a, v, top + d + l]),
            Shape::cuboid("tray", [-g, -g, -d], [w + 2. * g, h + 2. * g, top + d + 1.]).cut(),
            Shape::cuboid("lid", [-m, -m, top], [a, v, l]),
        ];
        shapes[0].radius = self.radius;
        shapes[2].radius = self.radius;
        if self.timeline && (self.radius > 0. || !b.outline.is_empty()) {
            return Err(invalid(
                "SolidCraft feature history requires a rectangular case with zero radius",
            ));
        }
        if !b.outline.is_empty() {
            if self.radius > 0. || self.snaps || self.ribs || !self.sides.is_empty() {
                return Err(invalid(
                    "Orthogonal outlines support flat walls, posts and lid windows",
                ));
            }
            shapes[0].polygon = profile::expand(&b.outline, m)?;
            shapes[1].polygon = profile::expand(&b.outline, g)?;
            shapes[2].polygon = shapes[0].polygon.clone();
            for rect in self
                .openings
                .iter()
                .copied()
                .chain(b.parts.iter().map(|p| p.rect))
            {
                if !profile::contains(&b.outline, rect) {
                    return Err(invalid("Opening or part crosses the irregular contour"));
                }
            }
        }
        if self.snaps {
            if h < 14.
                || z < 7.
                || l < 1.5
                || self
                    .sides
                    .iter()
                    .any(|s| matches!(s.face, Face::East | Face::West))
            {
                return Err(invalid("Snap tabs need 14 mm depth, 7 mm headroom, 1.5 mm walls and free east/west sides"));
            }
            for (outer, direction) in [(-m, -1.), (w + m, 1.)] {
                let mut feature =
                    |kind, start: f64, end: f64, span: f64, low: f64, high: f64, cut| {
                        let x = outer + (start * direction).min(end * direction);
                        let mut s = Shape::cuboid(
                            kind,
                            [x, (h - span) / 2., top + low],
                            [end - start, span, high - low],
                        );
                        s.cut = cut;
                        shapes.push(s);
                    };
                feature("tray", -0.95, 0.1, 6.6, -6.4, -4.6, true);
                feature("lid", -0.5, 1.5, 6., 0., l, false);
                feature("lid", 0.3, 1.5, 6., -6., 0.25, false);
                feature("lid", -0.65, 0.45, 6., -6., -5., false);
            }
        }
        if let Some(motion) = &self.motion {
            if motion.size.iter().any(|d| !(0.05..=300.).contains(d))
                || motion
                    .from
                    .iter()
                    .chain(&motion.to)
                    .any(|d| d.abs() > 1200.)
                || motion.from == motion.to
            {
                return Err(invalid(
                    "Specify distinct start/end centres and a 0.05–300 mm probe box",
                ));
            }
        }
        let mut issues = BTreeSet::new();
        for (i, &rect) in self.openings.iter().enumerate() {
            let [x, y, u, v] = rect;
            if !fits(rect, w, h, 0.) || self.openings[..i].iter().any(|&r| near(rect, r)) {
                return Err(invalid("Keep lid windows on the board and 0.5 mm apart"));
            }
            shapes.push(
                Shape::cuboid("lid", [x - u / 2., y - v / 2., top - 1.], [u, v, l + 2.]).cut(),
            );
        }
        for (i, side) in self.sides.iter().enumerate() {
            let [along, up, u, sz] = side.rect;
            let horizontal = matches!(side.face, Face::North | Face::South);
            if side.face == Face::Top
                || !fits(
                    [along, up + d, u, sz],
                    if horizontal { w } else { h },
                    top + d,
                    0.5,
                )
                || self.sides[..i]
                    .iter()
                    .any(|s| s.face == side.face && near(side.rect, s.rect))
            {
                return Err(invalid(
                    "Keep side openings within the wall with 0.5 mm margins",
                ));
            }
            let x = along - u / 2.;
            let z0 = up - sz / 2.;
            let (at, size) = if horizontal {
                (
                    [
                        x,
                        if side.face == Face::North {
                            -m - 0.1
                        } else {
                            h + g - 0.1
                        },
                        z0,
                    ],
                    [u, l + 0.2, sz],
                )
            } else {
                (
                    [
                        if side.face == Face::West {
                            -m - 0.1
                        } else {
                            w + g - 0.1
                        },
                        x,
                        z0,
                    ],
                    [l + 0.2, u, sz],
                )
            };
            shapes.push(Shape::cuboid("tray", at, size).cut());
        }
        for p in &b.parts {
            if p.height + 0.5 > if p.back { d } else { z }
                && (p.back || !self.openings.iter().any(|&r| covered(p.rect, r)))
            {
                issues.insert(format!("{} · insufficient vertical clearance", p.reference));
            }
            if p.through && d < 3.5 {
                issues.insert(format!(
                    "{} · allow 3.5 mm for estimated lead clearance",
                    p.reference
                ));
            }
            if !fits(p.rect, w, h, 0.2 - g) {
                let [x, y, u, v] = p.rect;
                let mid = if p.back {
                    -p.height / 2.
                } else {
                    t + p.height / 2.
                };
                for (face, over, along, length) in [
                    (Face::North, y - v / 2. < 0.2 - g, x, u),
                    (Face::South, y + v / 2. > h + g - 0.2, x, u),
                    (Face::West, x - u / 2. < 0.2 - g, y, v),
                    (Face::East, x + u / 2. > w + g - 0.2, y, v),
                ] {
                    if over
                        && !self.sides.iter().any(|cut| {
                            cut.face == face && covered([along, mid, length, p.height], cut.rect)
                        })
                    {
                        issues.insert(format!("{} · side wall interference", p.reference));
                    }
                }
            }
        }
        for (i, &id) in self.mounts.iter().enumerate() {
            let &[x, y, hole] = b
                .holes
                .get(id.wrapping_sub(1))
                .ok_or_else(|| invalid("Unknown mounting hole"))?;
            if self.mounts[..i].iter().any(|&j| {
                let [a, b, _] = b.holes[j - 1];
                (x - a).hypot(y - b) < post + 0.2
            }) {
                return Err(invalid("Duplicate or overlapping posts"));
            }
            if (!b.outline.is_empty() && !profile::contains(&b.outline, [x, y, post, post]))
                || !fits([x, y, post, post], w, h, 0.)
                || hole >= post - 0.5
                || bore > hole
            {
                issues.insert(format!(
                    "#{id} · post or pilot diameter does not fit mounting hole"
                ));
            }
            if b.underside.iter().any(|&r| hits(r, x, y, post / 2.)) {
                issues.insert(format!("#{id} · underside pad near post"));
            }
            for p in &b.parts {
                if p.back && hits(p.rect, x, y, post / 2.) {
                    issues.insert(format!("#{} · {} touches post", id, p.reference));
                }
            }
            if self.lid_screws {
                if self.openings.iter().any(|r| hits(*r, x, y, post / 2.)) || hole + 1.2 > post {
                    issues.insert(format!("#{id} · lid post wall or window clearance"));
                }
                for p in &b.parts {
                    if !p.back && hits(p.rect, x, y, post / 2.) {
                        issues.insert(format!("#{id} · {} touches lid spacer", p.reference));
                    }
                }
                shapes.push(Shape {
                    polygon: vec![],
                    kind: "lid",
                    at: [x, -y, t],
                    size: [post, post, z + l],
                    cut: false,
                    bore: hole,
                    radius: 0.,
                });
            }
            if self.ribs {
                let pad = post / 2. + 0.6;
                let rib_height = (d * 0.45).min(2.);
                let start = if x < w / 2. {
                    x + post / 2. - 0.4
                } else {
                    x - post / 2. - 2.
                };
                let rib = [start + 1.2, y, 2.4, 1.];
                if !fits(rib, w, h, 0.)
                    || b.underside.iter().any(|&r| near(rib, r))
                    || b.parts.iter().any(|p| p.back && near(rib, p.rect))
                    || b.holes
                        .iter()
                        .any(|&[a, u, _]| (a != x || u != y) && hits(rib, a, u, pad))
                {
                    issues.insert(format!("#{id} · insufficient space for rib"));
                }
                shapes.push(Shape::cuboid(
                    "tray",
                    [start, y - 0.5, -d],
                    [2.4, 1., rib_height],
                ));
            }
            shapes.push(Shape {
                polygon: vec![],
                kind: "tray",
                at: [x, -y, -d],
                size: [post, post, d],
                bore,
                cut: false,
                radius: 0.,
            });
        }
        if let Some(plug) = &self.plug {
            let mut candidates = b.parts.iter().filter(|p| p.reference == plug.reference);
            let part = candidates
                .next()
                .ok_or_else(|| invalid("Unknown plug reference"))?;
            if part.back
                || candidates.next().is_some()
                || plug.reference.is_empty()
                || !(0.1..=200.).contains(&plug.width)
                || !(0.1..=200.).contains(&plug.depth)
                || !(0.0..=z + l).contains(&plug.stop)
            {
                return Err(invalid("Use one top-side connector, dimensions 0.1–200 mm and stop between PCB and lid exterior"));
            }
            let [x, y, _, _] = part.rect;
            let rect = [x, y, plug.width, plug.depth];
            if !self.openings.iter().any(|&r| covered(rect, r)) {
                issues.insert(format!(
                    "{} · plug path blocked by lid or insufficient window clearance",
                    part.reference
                ));
            }
            for other in &b.parts {
                if !other.back
                    && other.reference != part.reference
                    && other.height + 0.5 > plug.stop
                    && near(other.rect, rect)
                {
                    issues.insert(format!(
                        "{} · plug path near {}",
                        part.reference, other.reference
                    ));
                }
            }
            if self.lid_screws {
                for &id in &self.mounts {
                    let [a, b, _] = b.holes[id - 1];
                    if hits(rect, a, b, post / 2.) {
                        issues.insert(format!(
                            "{} · plug path near lid post #{id}",
                            part.reference
                        ));
                    }
                }
            }
            // A constant rectangular plug translated along Z sweeps one prism.
            shapes.push(Shape::cuboid(
                "sweep",
                [x - plug.width / 2., y - plug.depth / 2., t + plug.stop],
                [plug.width, plug.depth, z + l + 5. - plug.stop],
            ));
        }
        Ok((shapes, issues))
    }
}

pub fn scad(shapes: &[Shape], b: &Board) -> String {
    let mut text = String::from("$fn=64;\nshow_tray=true;\nshow_lid=true;\nshow_pcba=false;\n");
    for kind in ["tray", "lid"] {
        writeln!(text, "if(show_{kind}) union() {{\ndifference() {{").unwrap();
        let mut parts = shapes.iter().filter(|s| s.kind == kind && s.bore == 0.);
        let base = parts.next().unwrap();
        if !base.polygon.is_empty() {
            writeln!(
                text,
                "translate([0,0,{}]) linear_extrude({}) polygon({:?});",
                base.at[2], base.size[2], base.polygon
            )
            .unwrap();
        } else if base.radius > 0. {
            let r = base.radius;
            let [w, h, d] = base.size;
            writeln!(text,"translate({:?}) hull() for(x=[{r},{}], y=[{r},{}]) translate([x,y,0]) cylinder(r={r},h={d});",base.at,w-r,h-r).unwrap();
        } else {
            writeln!(text, "translate({:?}) cube({:?});", base.at, base.size).unwrap();
        }
        for s in parts.clone().filter(|s| s.cut) {
            if !s.polygon.is_empty() {
                writeln!(
                    text,
                    "translate([0,0,{}]) linear_extrude({}) polygon({:?});",
                    s.at[2], s.size[2], s.polygon
                )
                .unwrap();
                continue;
            }
            writeln!(text, "translate({:?}) cube({:?});", s.at, s.size).unwrap();
        }
        for s in shapes
            .iter()
            .filter(|s| kind == "lid" && s.kind == kind && s.bore > 0.)
        {
            writeln!(
                text,
                "translate({:?}) translate([0,0,-0.1]) cylinder(d={},h={});",
                s.at,
                s.bore,
                s.size[2] + 0.2
            )
            .unwrap();
        }
        text.push_str("}\n");
        for s in parts.filter(|s| !s.cut) {
            writeln!(text, "translate({:?}) cube({:?});", s.at, s.size).unwrap();
        }
        for s in shapes.iter().filter(|s| s.kind == kind && s.bore > 0.) {
            writeln!(text,"translate({:?}) difference() {{ cylinder(d={},h={}); translate([0,0,-0.1]) cylinder(d={},h={}); }}",s.at,s.size[0],s.size[2],s.bore,s.size[2]+0.2).unwrap();
        }
        text.push_str("}\n");
    }
    writeln!(
        text,
        "if(show_pcba) {{\ncolor(\"SeaGreen\") translate([0,{},0]) cube({:?});",
        -b.size[1], b.size
    )
    .unwrap();
    for p in &b.parts {
        let [x, y, u, v] = p.rect;
        writeln!(
            text,
            "translate({:?}) cube({:?});",
            [
                x - u / 2.,
                -y - v / 2.,
                if p.back { -p.height } else { b.size[2] }
            ],
            [u, v, p.height]
        )
        .unwrap();
    }
    text.push_str("}\n");
    text
}

pub(super) fn script(shapes: &[Shape], kind: &str) -> Value {
    let mut steps = vec![];
    for s in shapes.iter().filter(|s| s.kind == kind) {
        let [x, y, z] = s.at;
        let [w, h, d] = s.size;
        let op = if steps.is_empty() {
            "new"
        } else if s.cut {
            "cut"
        } else {
            "join"
        };
        if s.bore > 0. {
            steps.push(json!({"command":"solid.cylinder","params":{"operation":op,"base":[x,y,z],"diameter":w,"height":d}}));
            steps.push(json!({"command":"solid.cylinder","params":{"operation":"cut","base":[x,y,z],"diameter":s.bore,"height":d}}));
        } else {
            steps.push(json!({"command":"solid.box","params":{"operation":op,"corner":s.at,"length":w,"width":h,"height":d}}));
        }
    }
    json!(steps)
}
