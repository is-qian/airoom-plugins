use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::collections::{BTreeMap, HashSet};

use super::sketch::{self, Dimension};

mod advanced;
mod cables;
mod mass;
pub use advanced::{profiles, tray};
pub use cables::cable_example;

type Point = [f64; 3];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Assembly {
    parts: Vec<Part>,
    #[serde(default)]
    cables: Vec<cables::Cable>,
    #[serde(rename = "systemMass")]
    system_mass: Option<mass::SystemMass>,
    enclosure: Option<Plan>,
    drawings: Option<bool>,
    motion: Option<Motion>,
    #[serde(default)]
    removal: Vec<Removal>,
    #[serde(default)]
    clearance: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Removal {
    part: String,
    direction: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Motion {
    part: String,
    pivot: Point,
    axis: Point,
    angle: f64,
    travel: Point,
    steps: usize,
    #[serde(default)]
    adaptive: bool,
    joint: Option<Joint>,
    #[serde(default)]
    drives: Vec<Drive>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
enum Joint {
    Hinge { limits: [f64; 2] },
    Slider { limits: [f64; 2] },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, tag = "kind", rename_all = "snake_case")]
enum Drive {
    Gear {
        part: String,
        pivot: Point,
        teeth: [u16; 2],
        limits: [f64; 2],
    },
    Crank {
        rod: String,
        slider: String,
        direction: Point,
        radius: f64,
        length: f64,
        limits: [f64; 2],
    },
}

impl Motion {
    fn pair_count(&self, parts: &[Part], external: usize) -> Result<usize> {
        if !self.drives.is_empty() && !matches!(self.joint, Some(Joint::Hinge { .. })) {
            return Err(invalid("Drives require a hinge with explicit limits"));
        }
        let mut roots = vec![self.part.as_str()];
        for drive in &self.drives {
            match drive {
                Drive::Gear {
                    part,
                    pivot,
                    teeth: [a, b],
                    limits: [lo, hi],
                } => {
                    if !valid(pivot) || *a == 0 || *b == 0 {
                        return Err(invalid("Check the gear pivot and positive tooth counts"));
                    }
                    let end = -self.angle * f64::from(*a) / f64::from(*b);
                    if end.abs() > 360. || lo >= hi || *lo > end.min(0.) || *hi < end.max(0.) {
                        return Err(invalid(
                            "Gear limits must cover the driven angle up to one turn",
                        ));
                    }
                    roots.push(part);
                }
                Drive::Crank {
                    rod,
                    slider,
                    direction,
                    radius: r,
                    length: l,
                    limits: [lo, hi],
                } => {
                    let norm = |v: Point| v.iter().map(|x| x * x).sum::<f64>().sqrt();
                    let dot = direction
                        .iter()
                        .zip(self.axis)
                        .map(|(x, y)| x * y)
                        .sum::<f64>();
                    if !valid(direction)
                        || norm(*direction) < 1e-6
                        || dot.abs() > 1e-9 * norm(*direction) * norm(self.axis)
                        || *r < 0.001
                        || *l - *r < 0.001
                        || *l > 1000.
                    {
                        return Err(invalid("Crank needs a perpendicular slide direction and 0 < radius < rod length ≤ 1000 mm"));
                    }
                    // The furthest retraction can precede the final pose.
                    let theta = self.angle.abs().min(180.).to_radians();
                    let stroke =
                        r * (theta.cos() - 1.) + (l * l - (r * theta.sin()).powi(2)).sqrt() - l;
                    if lo >= hi || *hi < 0. || *lo > 0. || *lo > stroke + 1e-9 {
                        return Err(invalid(
                            "Slider limits must include zero and the full retraction",
                        ));
                    }
                    roots.extend([rod.as_str(), slider.as_str()]);
                }
            }
        }
        let mut groups = BTreeMap::new();
        let mut sizes = vec![0; roots.len()];
        for part in parts {
            let parent = part.parent.as_ref().and_then(|p| groups.get(p)).copied();
            if let Some(i) = roots.iter().position(|name| *name == part.name) {
                if parent.is_some() || part.mate.is_some() {
                    return Err(invalid(
                        "Driven parts need independent poses outside other moving groups",
                    ));
                }
                groups.insert(part.name.clone(), i);
                sizes[i] += 1;
            } else if let Some(i) = parent {
                groups.insert(part.name.clone(), i);
                sizes[i] += 1;
            }
        }
        if sizes.contains(&0) {
            return Err(invalid("Every drive needs distinct existing parts"));
        }
        let mut remaining = parts.len() + external;
        Ok(sizes
            .into_iter()
            .map(|n| {
                remaining -= n;
                n * remaining
            })
            .sum())
    }
}

impl Motion {
    fn check_joint(&self) -> Result<()> {
        let (end, [lo, hi]) = match self.joint {
            None => return Ok(()),
            Some(Joint::Hinge { limits }) => {
                if self.travel != [0.; 3] {
                    return Err(invalid("A hinge requires zero translation"));
                }
                (self.angle, limits)
            }
            Some(Joint::Slider { limits }) => {
                let length = self.axis.iter().map(|v| v * v).sum::<f64>().sqrt();
                let direction = self.axis.map(|v| v / length);
                let stroke = self
                    .travel
                    .iter()
                    .zip(direction)
                    .map(|(v, d)| v * d)
                    .sum::<f64>();
                if self.angle != 0.
                    || self
                        .travel
                        .iter()
                        .zip(direction)
                        .any(|(v, d)| (v - stroke * d).abs() > 1e-9)
                {
                    return Err(invalid(
                        "A slider requires zero rotation and travel along its axis",
                    ));
                }
                (stroke, limits)
            }
        };
        if lo >= hi || lo > 0. || hi < 0. || end < lo - 1e-9 || end > hi + 1e-9 {
            return Err(invalid(
                "Joint limits must include zero and the signed final angle or stroke",
            ));
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    material: Option<String>,
    tilt: Option<[f64; 2]>,
    name: String,
    #[serde(default)]
    parent: Option<String>,
    at: Option<Point>,
    turn: Option<f64>,
    mate: Option<Mate>,
    features: Vec<Feature>,
    process: Option<tooling::Process>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Mate {
    axes: Option<[usize; 2]>,
    plane: String,
    distance: f64,
    angle: f64,
    #[serde(default)]
    contact: bool,
    fit: Option<tooling::Fit>,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Feature {
    Grid {
        seed: usize,
        columns: u16,
        rows: u16,
        pitch_x: f64,
        pitch_y: f64,
    },
    Circular {
        seed: usize,
        count: u16,
        cx: f64,
        cy: f64,
    },
    Mirror {
        seed: usize,
        axis: String,
        distance: f64,
    },
    Shell {
        face: String,
        thickness: f64,
    },
    Loft {
        at: Point,
        op: Op,
        diameter: f64,
        end_diameter: f64,
        height: f64,
    },
    Sweep {
        at: Point,
        op: Op,
        diameter: f64,
        radius: f64,
        angle: f64,
    },
    Rib {
        at: Point,
        dx: f64,
        dy: f64,
        thickness: f64,
        height: f64,
    },
    Fastener {
        family: String,
        size: String,
        length: Option<u16>,
    },
    Box {
        at: Point,
        size: Point,
        op: Op,
    },
    Cylinder {
        at: Point,
        diameter: f64,
        height: f64,
        op: Op,
    },
    Extrude {
        at: Point,
        points: Vec<[f64; 2]>,
        #[serde(default)]
        dimensions: Vec<Dimension>,
        height: f64,
        op: Op,
    },
    Revolve {
        at: Point,
        points: Vec<[f64; 2]>,
        #[serde(default)]
        dimensions: Vec<Dimension>,
        op: Op,
    },
    OffsetFace {
        face: String,
        distance: f64,
    },
    Fillet {
        edges: Vec<Point>,
        targets: Option<Vec<String>>,
        radius: f64,
    },
    Chamfer {
        edges: Vec<Point>,
        targets: Option<Vec<String>>,
        distance: f64,
    },
}

#[derive(Serialize, Deserialize, Copy, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Op {
    New,
    Join,
    Cut,
}

pub fn parametric() -> Value {
    let bore = |x: i32, formula: &str| {
        json!({
            "kind":"cylinder","op":"cut","at":[x,16,-1],"diameter":5.4,"height":6,
            "formulas":{"at.0":formula,"at.1":"Width / 2","diameter":"Bore","height":"Thick + 2"}
        })
    };
    let pin = json!({"kind":"cylinder","op":"new","at":[0,0,0],"diameter":5,"height":10,
        "formulas":{"diameter":"Shaft","height":"Thick + 6"}});
    json!({"clearance":0.1,
    "parameters":{"Length":"60","Width":"32","Thick":"4","Inset":"10","Shaft":"5","Bore":"Shaft + 0.4"},
    "parts":[
        {"name":"Plate","material":"Aluminum","at":[0,0,0],"features":[
            {"kind":"box","op":"new","size":[60,32,4],"at":[0,0,0],
             "formulas":{"size.0":"Length","size.1":"Width","size.2":"Thick"}},
            bore(10,"Inset"),bore(30,"Length / 2"),bore(50,"Length - Inset")
        ]},
        {"name":"Left","material":"Steel","parent":"Plate","features":[pin],
         "mate":{"plane":"bottom","axes":[2,1],"distance":0,"angle":0}},
        {"name":"Right","material":"Steel","parent":"Plate","features":[pin],
         "mate":{"plane":"bottom","axes":[4,1],"distance":0,"angle":0}}
    ]})
}

pub(super) fn validate_inactive(feature: Value) -> Result<()> {
    let _: Feature = serde_json::from_value(feature)?;
    Ok(())
}

async fn prepare(
    root: &Path,
    req: &Request,
) -> Result<(parameters::Resolved, Option<(Design, Board)>)> {
    let plan = req
        .plan
        .as_ref()
        .ok_or_else(|| invalid("Supply a solid plan or request solid_example"))?;
    let linked = match (req.path.is_empty(), &req.revision) {
        (true, None) => None,
        (false, Some(revision)) => {
            let d = snapshot(root.to_owned(), req.path.clone()).await?;
            if &d.revision != revision || !d.issues.is_empty() {
                return Err(invalid("PCB changed or incomplete"));
            }
            let key = d.board.as_ref().ok_or_else(|| invalid("PCB required"))?;
            let board = Board::parse(&d.files[key])?;
            Some((d, board))
        }
        _ => return Err(invalid("Supply PCB path and revision together")),
    };
    let size = linked.as_ref().map(|(_, b)| b.size);
    Ok((parameters::resolve_for(plan.clone(), size)?, linked))
}

pub async fn resolve(root: &Path, req: Request) -> Result<Value> {
    let (resolved, linked) = prepare(root, &req).await?;
    scripts_for(&resolved.active, linked.is_some())?;
    Ok(json!({"plan":resolved.source,"parameters":resolved.summary}))
}

pub fn example() -> Value {
    json!({"clearance":0.1,"parts":[
        {"name":"Plate","at":[0,0,0],"features":[
            {"kind":"extrude","op":"new","at":[0,0,0],"points":[[0,0],[36,0],[40,4],[40,20],[0,20]],"height":4},
            {"kind":"fillet","edges":[[0,0,2]],"radius":2},
            {"kind":"cylinder","op":"cut","at":[12,10,-1],"diameter":6.4,"height":6},
            {"kind":"chamfer","edges":[[20,20,4]],"distance":0.6}]},
        {"name":"Pin","parent":"Plate","at":[12,10,0],"features":[
            {"kind":"revolve","op":"new","at":[0,0,0],"points":[[0,0],[3,0],[3,5],[5,5],[5,7],[0,7]]}]}]})
}

pub fn transmission(crank: bool) -> Value {
    let mut plan = json!({"clearance":0.15,"motion":{"part":"Driver","pivot":[0,0,0],"axis":[0,0,1],
        "angle":180,"travel":[0,0,0],"steps":8,"adaptive":true,"joint":{"kind":"hinge","limits":[0,180]}}});
    let bar = |name: &str, x: i32, z: i32, length: i32| {
        json!({"name":name,"at":[x,0,z],"features":[
        {"kind":"extrude","op":"new","at":[0,0,0],"height":2,"points":[[-3,-3],[length+3,-3],[length+3,3],[-3,3]],
         "dimensions":[{"edge":1,"radius":2.8},{"edge":2,"radius":2.8},{"edge":3,"radius":2.8},{"edge":4,"radius":2.8}]},
        {"kind":"cylinder","op":"cut","at":[0,0,-1],"diameter":2.4,"height":4},
        {"kind":"cylinder","op":"cut","at":[length,0,-1],"diameter":2.4,"height":4}]})
    };
    if crank {
        plan["removal"] =
            json!([{"part":"Slider","direction":"+Z"},{"part":"Rod","direction":"+Z"}]);
        plan["parts"] = json!([bar("Driver",0,0,10),bar("Rod",10,5,24),
            {"name":"Slider","at":[34,0,10],"features":[
                {"kind":"box","op":"new","at":[-5,-5,0],"size":[10,10,4]},
                {"kind":"cylinder","op":"cut","at":[0,0,-1],"diameter":2.4,"height":6}]}]);
        plan["motion"]["drives"] = json!([{"kind":"crank","rod":"Rod","slider":"Slider","direction":[1,0,0],
            "radius":10,"length":24,"limits":[-20,0]}]);
    } else {
        plan["parts"] = json!([bar("Driver", 0, 0, 10), bar("Follower", 28, 0, 14)]);
        plan["parts"][0]["turn"] = json!(-45);
        plan["parts"][1]["turn"] = json!(202.5);
        plan["motion"]["steps"] = json!(2);
        plan["motion"]["drives"] = json!([{"kind":"gear","part":"Follower","pivot":[28,0,0],
            "teeth":[20,40],"limits":[-90,0]}]);
    }
    plan
}

pub fn lever() -> Value {
    json!({"clearance":0.2,"motion":{"part":"Arm","pivot":[0,0,0],"axis":[0,-1,0],"angle":90,"travel":[0,0,0],"steps":12},
    "parts":[
      {"name":"Arm","at":[0,0,0],"features":[{"kind":"extrude","op":"new","at":[0,0,-2],"height":4,
        "points":[[-4,-4],[30,-4],[30,4],[-4,4]],"dimensions":[{"edge":1,"radius":3,"angle":0},{"edge":2,"radius":3},{"edge":3,"radius":3},{"edge":4,"radius":3}]},
        {"kind":"cylinder","op":"cut","at":[0,0,-3],"height":6,"diameter":3}]},
      {"name":"Stop","at":[14,7,14],"tilt":[90,0],"features":[{"kind":"cylinder","op":"new","at":[0,0,0],"height":14,"diameter":4}]}
    ]})
}

pub fn joint(post: bool) -> Value {
    let mut v = json!({"drawings":true,"parts":[
        {"name":"Plate","at":[0,0,0],"features":[
            {"kind":"box","op":"new","size":[32,18,4],"at":[0,0,0]},
            {"kind":"cylinder","op":"cut","diameter":3.4,"height":6,"at":[12,9,-1]}]},
        {"name":"Screw","parent":"Plate","features":[
            {"kind":"fastener","family":"socket_head_cap_screw","size":"M3","length":8}],
            "mate":{"axes":[2,1],"plane":"above","distance":-7.5,"angle":0,
            "fit":{"bore":[3.4,3.5],"shaft":[2.95,3],"required":[0.4,0.55],"source":"Test coupon"}}},
        {"name":"Washer","parent":"Plate","mate":{"axes":[2,1],"plane":"above","angle":0,"distance":0,"contact":true},"features":[{"kind":"fastener","family":"washer","size":"M3"}]},
        {"name":"Nut","parent":"Plate","mate":{"axes":[2,1],"plane":"below","angle":0,"distance":0,"contact":true},"features":[{"kind":"fastener","family":"hex_nut","size":"M3"}]}
    ]});
    if post {
        v["parts"][3]["name"] = json!("Post");
        v["parts"][3]["features"] =
            json!([{"kind":"fastener","family":"brass_standoff","size":"M3","length":10}]);
    }
    v
}

fn topology_name(name: &str) -> bool {
    name.starts_with('F') && name.len() <= 512 && !name.chars().any(char::is_control)
}

fn positive(n: f64) -> bool {
    (0.01..=1000.).contains(&n)
}
fn valid(p: &Point) -> bool {
    p.iter().all(|v| v.abs() <= 1000.)
}

impl Part {
    fn has_axis(&self, index: usize) -> bool {
        matches!(
            index.checked_sub(1).and_then(|i| self.features.get(i)),
            Some(Feature::Cylinder { .. } | Feature::Revolve { .. } | Feature::Fastener { .. })
        )
    }

    fn check_pose(&self, parent: Option<&Part>) -> Result<()> {
        let Some(m) = &self.mate else {
            if self.tilt.is_none_or(|t| t.iter().all(|x| x.abs() <= 360.))
                && self.at.as_ref().is_some_and(valid)
                && self.turn.unwrap_or_default().abs() <= 360.
            {
                return Ok(());
            }
            return Err(invalid("Expected a valid at/turn/tilt pose"));
        };
        let parent = parent.ok_or_else(|| invalid("A mate needs an earlier parent"))?;
        if m.fit
            .as_ref()
            .is_some_and(|fit| !fit.valid() || m.axes.is_none())
        {
            return Err(invalid(
                "Fit needs coaxial datums, ordered mm limits and a source",
            ));
        }
        if self.tilt.is_some()
            || self.at.is_some()
            || self.turn.is_some()
            || !matches!(m.plane.as_str(), "top" | "bottom" | "above" | "below")
            || m.distance.abs() > 1000.
            || m.angle.abs() > 360.
            || m.axes
                .is_some_and(|[a, b]| !parent.has_axis(a) || !self.has_axis(b))
        {
            return Err(invalid(
                "Check mate planes and cylinder/revolve axes. Omit at, turn and tilt",
            ));
        }
        Ok(())
    }

    fn script(&self) -> Result<Value> {
        let mut steps = self.geometry()?;
        if let Some(m) = &self.material {
            if !matches!(
                m.as_str(),
                "Steel"
                    | "Stainless Steel"
                    | "Aluminum"
                    | "Brass"
                    | "Copper"
                    | "Titanium"
                    | "Cast Iron"
                    | "ABS Plastic"
                    | "PLA"
                    | "Nylon"
                    | "Polycarbonate"
                    | "Oak"
                    | "Glass"
            ) {
                return Err(invalid(
                    "Use a supported SolidCraft material or omit material",
                ));
            }
            steps.as_array_mut().unwrap().push(
                json!({"command":"material.assign","params":{"bodies":["Body1"],"material":m}}),
            );
        }
        Ok(steps)
    }

    fn geometry(&self) -> Result<Value> {
        if let [Feature::Fastener {
            family,
            size,
            length,
        }] = self.features.as_slice()
        {
            return tooling::insert(family, size, *length);
        }
        let seeds = self.pattern_seeds()?;
        let mut steps = vec![];
        for (i, f) in self.features.iter().enumerate() {
            let err = || {
                invalid(&format!(
                    "Invalid dimensions or operation at {} feature {}",
                    self.name,
                    i + 1
                ))
            };
            let check = |at: &Point, op: &Op| valid(at) && (*op == Op::New) == (i == 0);
            let edge = |edges: &[Point], targets: &Option<Vec<String>>, size: f64| {
                i > 0
                    && positive(size)
                    && (1..=16).contains(&edges.len())
                    && edges.iter().all(valid)
                    && targets.as_ref().is_none_or(|names| {
                        names.len() == edges.len() && names.iter().all(|n| topology_name(n))
                    })
            };
            let (command, mut params) = match f {
                Feature::Box {
                    at,
                    size: [x, y, z],
                    op,
                } if check(at, op) && [*x, *y, *z].into_iter().all(positive) => (
                    "solid.box",
                    json!({"corner":at,"length":x,"width":y,"height":z,"operation":op}),
                ),
                Feature::Cylinder {
                    at,
                    diameter,
                    height,
                    op,
                } if check(at, op) && positive(*height) && positive(*diameter) => (
                    "solid.cylinder",
                    json!({"base":at,"diameter":diameter,"height":height,"operation":op}),
                ),
                Feature::Extrude {
                    at,
                    points,
                    dimensions,
                    op,
                    ..
                }
                | Feature::Revolve {
                    at,
                    points,
                    dimensions,
                    op,
                } if check(at, op) => {
                    let lathe = matches!(f, Feature::Revolve { .. });
                    let contour = sketch::contour(points, dimensions, lathe)?;
                    let y = if lathe { [0, 0, 1] } else { [0, 1, 0] };
                    steps.push(json!({"command":"sketch.create","params":{"plane":{"origin":at,"x_dir":[1,0,0],"y_dir":y}}}));
                    steps.extend(contour);
                    steps.push(json!({"command":"sketch.finish","params":{}}));
                    match f {
                        Feature::Extrude { height, .. } if positive(*height) => {
                            ("solid.extrude", json!({"operation":op,"distance":height}))
                        }
                        Feature::Revolve { .. } => (
                            "solid.revolve",
                            json!({"operation":op,"axis":{"origin":at,"dir":[0,0,1]}}),
                        ),
                        _ => return Err(err()),
                    }
                }
                Feature::OffsetFace { face, distance }
                    if i > 0 && topology_name(face) && positive(distance.abs()) =>
                {
                    (
                        "solid.offset_face",
                        json!({"faces":[face],"distance":distance}),
                    )
                }
                Feature::Fillet {
                    edges,
                    radius,
                    targets,
                } if edge(edges, targets, *radius) => (
                    "solid.fillet",
                    json!({"edges":edges,"radius":radius,"tangent_chain":false}),
                ),
                Feature::Chamfer {
                    edges,
                    distance,
                    targets,
                } if edge(edges, targets, *distance) => (
                    "solid.chamfer",
                    json!({"edges":edges,"distance":distance,"tangent_chain":false}),
                ),
                _ => f.advanced(i, &mut steps).ok_or_else(err)?,
            };
            if seeds.contains(&(i + 1)) {
                params["name"] = json!(format!("Seed{}", i + 1));
            }
            steps.push(json!({"command":command,"params":params}));
        }
        Ok(json!(steps))
    }
}

#[cfg(test)]
fn compile(plan: &Value) -> Result<Vec<Value>> {
    Ok(scripts_for(&parameters::resolve(plan.clone())?.active, false)?.0)
}

fn scripts_for(plan: &Value, linked: bool) -> Result<(Vec<Value>, Vec<Value>)> {
    if plan.to_string().len() > 32768 {
        return Err(invalid("Mechanical plan exceeds 32 KiB"));
    }
    let a: Assembly = serde_json::from_value(plan.clone())?;
    if !(1..=8).contains(&a.parts.len()) || !(0.0..=20.).contains(&a.clearance) {
        return Err(invalid("Use 1–8 parts and clearance 0–20 mm"));
    }
    if let Some(mass) = &a.system_mass {
        mass.validate(linked, a.enclosure.is_some())?;
    }
    if let Some(shell) = &a.enclosure {
        if !linked || shell.motion.is_some() || shell.timeline {
            return Err(invalid(
                "Link a PCB and use a static enclosure without a separate motion probe or timeline",
            ));
        }
    }
    if a.drawings == Some(true)
        && a.parts
            .iter()
            .all(|p| matches!(p.features.first(), Some(Feature::Fastener { .. })))
    {
        return Err(invalid("Drawings need a custom part"));
    }
    let mut names = HashSet::new();
    let mut scripts = vec![];
    for p in &a.parts {
        if p.mate.as_ref().is_some_and(|m| {
            m.contact
                && (a.clearance != 0.
                    || m.distance != 0.
                    || !matches!(m.plane.as_str(), "above" | "below"))
        }) {
            return Err(invalid(
                "Face contact requires above/below, zero offset and zero minimum clearance",
            ));
        }
        if p.process.as_ref().is_some_and(|v| {
            !v.valid() || matches!(p.features.first(), Some(Feature::Fastener { .. }))
        }) {
            return Err(invalid(
                "Check process limits. Select a custom part, not purchased hardware",
            ));
        }
        p.check_pose(
            a.parts[..scripts.len()]
                .iter()
                .find(|q| Some(&q.name) == p.parent.as_ref()),
        )?;
        if !(1..=24).contains(&p.features.len())
            || !(1..=32).contains(&p.name.len())
            || p.name == "PCBA"
            || (a.enclosure.is_some() && matches!(p.name.as_str(), "Tray" | "Lid"))
            || !p
                .name
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'))
            || p.parent.as_ref().is_some_and(|s| !names.contains(s))
            || !names.insert(p.name.clone())
        {
            return Err(invalid(
                "Check unique part names, earlier parents, pose and 1–24 features",
            ));
        }
        scripts.push(p.script()?);
    }
    if a.cables.len() > 4 {
        return Err(invalid("Use at most four fixed cables"));
    }
    let routes = a
        .cables
        .iter()
        .enumerate()
        .map(|(i, c)| c.layout(i + 1))
        .collect::<Result<Vec<_>>>()?;
    let external = usize::from(linked) + 2 * usize::from(a.enclosure.is_some()) + routes.len();
    if external == 0 && a.removal.len() >= a.parts.len() {
        return Err(invalid(
            "Leave a fixed part, cable or PCB for removal checks",
        ));
    }
    for step in &a.removal {
        if !names.remove(&step.part)
            || !matches!(
                step.direction.as_str(),
                "+X" | "-X" | "+Y" | "-Y" | "+Z" | "-Z"
            )
        {
            return Err(invalid("Remove each part once along signed X, Y or Z"));
        }
    }
    if (1..=a.removal.len())
        .map(|i| 3 * (a.parts.len() + external - i))
        .sum::<usize>()
        > 240
    {
        return Err(invalid("Removal needs more than 240 initial pair checks"));
    }
    if let Some(m) = &a.motion {
        if !a.parts.iter().any(|p| p.name == m.part && p.mate.is_none())
            || !valid(&m.axis)
            || !valid(&m.pivot)
            || !valid(&m.travel)
            || m.axis.iter().all(|x| x.abs() < 1e-6)
            || m.angle.abs() > 360.
            || (m.angle.abs() < 1e-6 && m.travel.iter().all(|x| x.abs() < 1e-6))
            || !(2..=48).contains(&m.steps)
        {
            return Err(invalid("Motion needs a free part, nonzero axis and displacement, 2–48 intervals, up to 360 degrees"));
        }
        m.check_joint()?;
        let pairs = m.pair_count(&a.parts, external)?;
        if pairs == 0 || pairs * (m.steps + 1) > 240 {
            return Err(invalid(if m.adaptive {
                "Adaptive sweep needs independent groups and at most 240 initial pair checks"
            } else {
                "Select independent groups and limit sampled pair checks to 240"
            }));
        }
    }
    Ok((scripts, routes))
}

pub(super) async fn invoke(exe: &Path, dir: &Path, args: &[&str], label: &str) -> Result<()> {
    let mut cmd = tokio::process::Command::new(exe);
    cmd.current_dir(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(45), cmd.status())
        .await
        .map_err(|_| invalid(&format!("{label} timed out")))??;
    if !status.success() {
        return Err(invalid(&format!("{label} failed")));
    }
    Ok(())
}

pub(super) fn artifact(dir: &Path, name: &str) -> Result<Vec<u8>> {
    let p = dir.join(name);
    let meta = fs::symlink_metadata(&p)?;
    if !meta.is_file() || !(1..=16 * 1024 * 1024).contains(&meta.len()) {
        return Err(invalid("Empty or oversize CAD artifact"));
    }
    Ok(fs::read(p)?)
}

async fn model(
    exe: &Path,
    dir: &Path,
    stem: &str,
    script: &Value,
    part: &Value,
    export: bool,
) -> Result<()> {
    let input = format!("{stem}.json");
    let sc = format!("{stem}.sc");
    let step = format!("{stem}.step");
    let stl = format!("{stem}.stl");
    fs::write(dir.join(&input), serde_json::to_vec_pretty(script)?)?;
    let mut args = vec![
        "run",
        &input,
        "--save",
        &sc,
        "--param-check",
        "strict",
        "--quiet",
        "--results",
        "--json-out",
        "steps.json",
    ];
    if export {
        args.extend(["--out", &step, "--out", &stl]);
    }
    invoke(exe, dir, &args, &format!("SolidCraft {stem} features")).await?;
    let results: Value = serde_json::from_slice(&artifact(dir, "steps.json")?)?;
    let mut features = part["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| matches!(f["kind"].as_str(), Some("fillet" | "chamfer")));
    let steps = script.as_array().unwrap();
    let rows = results
        .as_array()
        .filter(|r| r.len() == steps.len())
        .ok_or_else(|| invalid("Incomplete feature results"))?;
    for (op, result) in steps.iter().zip(rows) {
        if !matches!(
            op["command"].as_str(),
            Some("solid.fillet" | "solid.chamfer")
        ) {
            continue;
        }
        let feature = features
            .next()
            .ok_or_else(|| invalid("Missing edge feature"))?;
        // SolidCraft snaps a stale point to the nearest edge. A graphical pick must still be exact.
        if let Some(names) = feature["targets"].as_array() {
            let picks = result["picks"]
                .as_array()
                .ok_or_else(|| invalid("Missing edge selection"))?;
            if picks.len() != names.len()
                || picks.iter().zip(names).any(|(pick, name)| {
                    pick["edge"] != *name
                        || !pick["distance"].as_f64().is_some_and(|d| d.abs() <= 1e-5)
                })
            {
                return Err(invalid(
                    "Selected edge changed. Rebuild the part and select the edge again",
                ));
            }
        }
    }
    Ok(())
}

pub async fn topology(root: &Path, req: Request) -> Result<Value> {
    let plan = prepare(root, &req).await?.0.active;
    let (scripts, _) = scripts_for(&plan, false)?;
    let part = &plan["parts"][0];
    if scripts.len() != 1 || part["features"][0]["kind"] == "fastener" {
        return Err(invalid("Select a single custom part"));
    }
    let exe =
        cli::runtime("sc-0.67/solidcraft-cli").ok_or_else(|| invalid("SolidCraft unavailable"))?;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    model(&exe, dir, "part", &scripts[0], part, false).await?;
    invoke(
        &exe,
        dir,
        &[
            "export-snapshot",
            "part.sc",
            "--out",
            "mesh.json",
            "--tolerance",
            "0.02",
        ],
        "SolidCraft topology",
    )
    .await?;
    let bytes = artifact(dir, "mesh.json")?;
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(invalid(
            "Topology exceeds 2 MiB. Use the feature parameters instead",
        ));
    }
    let mut snapshot: Value = serde_json::from_slice(&bytes)?;
    if snapshot["unit"] != "mm"
        || snapshot["schema"] != 1
        || snapshot["failures"] != json!([])
        || snapshot["bodies"].as_array().map(Vec::len) != Some(1)
        || snapshot["bodies"][0]["closed"] != true
    {
        return Err(invalid("Expected one closed SolidCraft body"));
    }
    let body = &mut snapshot["bodies"][0];
    Ok(
        json!({"positions":body["positions"].take(),"faces":body["faces"].take(),"edges":body["edges"].take()}),
    )
}

pub async fn run(root: PathBuf, room: Option<&str>, req: Request, agent: bool) -> Result<Value> {
    tokio::time::timeout(Duration::from_secs(110), build(root, room, req, agent))
        .await
        .map_err(|_| invalid("Assembly check timed out"))?
}

async fn build(root: PathBuf, room: Option<&str>, req: Request, agent: bool) -> Result<Value> {
    let (resolved, linked) = prepare(&root, &req).await?;
    let plan = resolved.active;
    let (scripts, routes) = scripts_for(&plan, !req.path.is_empty())?;
    let exe =
        cli::runtime("sc-0.67/solidcraft-cli").ok_or_else(|| invalid("SolidCraft unavailable"))?;
    let python = worker().ok_or_else(|| invalid("CAD runtime unavailable"))?;
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path();
    let numbers: Vec<Vec<usize>> = resolved.source["parts"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| {
            p["features"]
                .as_array()
                .unwrap()
                .iter()
                .enumerate()
                .filter_map(|(i, f)| (f["suppressed"] != true).then_some(i + 1))
                .collect()
        })
        .collect();
    let mut job = json!({"plan":plan,"routes":routes,"preview":!agent,"featureNumbers":numbers});
    let parent = if let Some((d, mut board)) = linked {
        if !plan["enclosure"].is_null() {
            let shell: Plan = serde_json::from_value(plan["enclosure"].clone())?;
            if shell.screw.is_some() {
                return Err(invalid(
                    "Check screw access separately before linking a static enclosure",
                ));
            }
            let (geometry, issues, _) = shell.evaluate(&mut board)?;
            if !issues.is_empty() {
                return Err(invalid(&format!("Enclosure: {}", issues.join(", "))));
            }
            fs::write(dir.join("geometry.json"), serde_json::to_vec(&geometry)?)?;
            fs::write(dir.join("options.json"), br#"{"pcba":false,"motion":null}"#)?;
            export(dir, python.clone()).await?;
            let check: Value =
                serde_json::from_str(&project::read(&dir.join("interference.json"))?)?;
            if check.get("plug_mm3").is_some() {
                return Err(invalid(
                    "Check the plug separately before linking a static enclosure",
                ));
            }
        }
        let refs = board
            .parts
            .iter()
            .map(|p| p.reference.as_str())
            .collect::<Vec<_>>();
        job["coverage"] = models::pcba(dir, &d, board.origin, &refs).await?;
        job["board"] = json!(board.size);
        if !plan["systemMass"].is_null() && plan["systemMass"]["pcba"].is_null() {
            if board.parts.len() > 256 {
                return Err(invalid(
                    "More than 256 components. Provide combined PCBA mass and center instead",
                ));
            }
            job["components"] = mass::components(&board);
        }
        job["revision"] = json!(d.revision);
        Some((req.path, d.revision))
    } else {
        None
    };
    let mut paths = vec!["assembly.step".to_owned(), "assembly.json".to_owned()];
    paths.extend((1..=routes.len()).map(|i| format!("cable{i}.step")));
    let mut drawings = vec![];
    let mut process = vec![];
    for (i, script) in scripts.iter().enumerate() {
        let stem = format!("part{}", i + 1);
        let input = format!("{stem}.json");
        let sc = format!("{stem}.sc");
        let step = format!("{stem}.step");
        let stl = format!("{stem}.stl");
        let data = format!("{stem}.summary");
        let part = &plan["parts"][i];
        model(&exe, dir, &stem, script, part, true).await?;
        let saved = sc.clone();
        if part["features"][0]["kind"] == "fastener" {
            if !paths.iter().any(|s| s == "hardware-bom.json") {
                paths.push("hardware-bom.json".to_owned());
            }
            paths.extend([input, sc, step]);
        } else {
            if plan["drawings"] == true {
                drawings.push(
                    tooling::drawing(&exe, dir, &stem, part["name"].as_str().unwrap()).await?,
                );
                paths.push(format!("{stem}.pdf"));
            }
            paths.extend([input, sc, step, stl]);
        }
        invoke(
            &exe,
            dir,
            &["eval", &saved, "--quiet", "--json-out", &data],
            &format!("SolidCraft {stem} readback"),
        )
        .await?;
        if !part["process"].is_null() {
            process.push(tooling::inspect(&exe, dir, &stem, part).await?);
        }
    }
    fs::write(dir.join("job.json"), serde_json::to_vec(&job)?)?;
    invoke(
        &python,
        dir,
        &[
            "-I",
            "-B",
            "-c",
            concat!(
                include_str!("solid/cables.py"),
                "\n",
                include_str!("solid/mass.py"),
                "\n",
                include_str!("assembly.py")
            ),
        ],
        "STEP geometry, coordinate frame or collision check",
    )
    .await?;
    let mut report: Value = serde_json::from_str(&project::read(&dir.join("result.json"))?)?;
    if let Some(name) = report["invalidCable"].as_str() {
        return Err(invalid(&format!("{name}: cable sweep or STEP verification failed. Check for self-intersections and short bends")));
    }
    if let Some((path, rev)) = &parent {
        if snapshot(root.clone(), path.clone()).await?.revision != *rev {
            return Err(invalid("PCB changed during check"));
        }
        report["revision"] = json!(rev);
        report["coverage"] = job["coverage"].clone();
    }
    if !process.is_empty() {
        report["process"] = json!(process);
    }
    if !drawings.is_empty() {
        report["drawings"] = json!(drawings);
    }
    if plan != resolved.source {
        report["parameters"] = resolved.summary;
    }
    let clear = report["issues"].as_array().is_some_and(Vec::is_empty);
    report["status"] = json!(if clear { "clear" } else { "blocked" });
    if agent {
        return Ok(report);
    }
    let parent_linked = parent.is_some();
    let model = if parent_linked || !routes.is_empty() {
        "preview.step"
    } else {
        "assembly.step"
    };
    for view in ["iso", "front", "bottom"] {
        let output = format!("{view}.png");
        if invoke(
            &exe,
            dir,
            &[
                "snapshot",
                model,
                "--view",
                view,
                "--out",
                &output,
                "--width",
                "800",
                "--height",
                "480",
                "--no-grid",
                "--no-axes",
                "--transparent",
            ],
            "Snapshot",
        )
        .await
        .is_ok()
        {
            let png = artifact(dir, &output)?;
            if png.len() < 512 * 1024 {
                report["views"][view] = json!(STANDARD.encode(png))
            }
        }
    }
    // Interactive meshes are for local display only. Keep them out of reports and MCP.
    let mut meshes = vec![];
    let mut remaining = 2 * 1024 * 1024;
    for i in 1..=scripts.len() {
        let bytes = artifact(dir, &format!("part{i}.stl"))?;
        if bytes.len() > remaining {
            break;
        }
        remaining -= bytes.len();
        meshes.push(STANDARD.encode(bytes));
    }
    if clear {
        let mut files = BTreeMap::new();
        let mut hashes = vec![];
        fs::write(
            dir.join("assembly.json"),
            serde_json::to_vec_pretty(&resolved.source)?,
        )?;
        let mut budget = 63 * 1024 * 1024usize;
        for path in paths {
            let bytes = artifact(dir, &path)?;
            budget = budget
                .checked_sub(bytes.len())
                .ok_or_else(|| invalid("CAD package too large"))?;
            hashes.push(json!({"path":path,"sha256":format!("{:x}",Sha256::digest(&bytes))}));
            files.insert(PathBuf::from(path), bytes);
        }
        report["artifacts"] = json!(hashes);
        let mut review = report.clone();
        review.as_object_mut().unwrap().remove("views");
        files.insert("review.json".into(), serde_json::to_vec_pretty(&review)?);
        let folder = format!(
            "hw-solid-{}-{}",
            chrono::Utc::now().format("%Y%m%d-%H%M%S"),
            &uuid::Uuid::new_v4().to_string()[..8]
        );
        report["folder"] = json!(folder);
        report["proposal"] = json!(proposal::stage(root, room, parent, folder, files)?);
    }
    if meshes.len() == scripts.len() {
        if parent_linked || !routes.is_empty() {
            let mut names = vec![];
            if parent_linked {
                if plan["enclosure"].is_null() {
                    names.push("PCBA");
                } else {
                    names.extend(["Tray", "PCBA", "Lid"]);
                }
            }
            names.extend(routes.iter().map(|r| r["name"].as_str().unwrap()));
            let mut fixed = vec![];
            for name in &names {
                let Ok(bytes) = artifact(dir, &format!("view-{name}.stl")) else {
                    break;
                };
                if bytes.len() > remaining {
                    break;
                }
                remaining -= bytes.len();
                fixed.push(json!({"name":name,"mesh":STANDARD.encode(bytes)}));
            }
            if fixed.len() == names.len() {
                report["fixedMeshes"] = json!(fixed);
            }
        }
        report["meshes"] = json!(meshes);
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn material_and_topology_contracts() {
        let mut p = example();
        p["parts"][0]["material"] = json!("Aluminum");
        let scripts = compile(&p).unwrap();
        assert_eq!(
            scripts[0].as_array().unwrap().last().unwrap()["command"],
            "material.assign"
        );
        for bad in ["Default", "alloy", ""] {
            p["parts"][0]["material"] = json!(bad);
            assert!(compile(&p).is_err());
        }
        let mut p = example();
        p["parts"][0]["features"][1]["targets"] = json!([]);
        assert!(compile(&p).is_err());
        for (face, d) in [
            ("", 1.),
            ("F1:top", 0.),
            ("F1:top", -1001.),
            ("F1:top\n", 1.),
        ] {
            p["parts"][0]["features"][1] = json!({"kind":"offset_face","face":face,"distance":d});
            assert!(compile(&p).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_named_topology_and_stale_edge() {
        let dir = tempfile::tempdir().unwrap();
        let run = |plan: Value, action: &str, agent| {
            query(
                dir.path(),
                serde_json::from_value(json!({"action":action,"plan":plan})).unwrap(),
                agent,
            )
        };
        let mut plan = json!({"parts":[{"name":"Block","at":[0,0,0],"features":[{"kind":"box","op":"new","size":[20,10,4],"at":[0,0,0]}]}]});
        assert!(run(plan.clone(), "solid_topology", true).await.is_err());
        let data = run(plan.clone(), "solid_topology", false).await.unwrap();
        assert_eq!(data["faces"].as_array().unwrap().len(), 6);
        assert_eq!(data["edges"].as_array().unwrap().len(), 12);
        assert!(data.get("proposal").is_none());
        let top = data["faces"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| {
                f["surface"]["point"][2] == 4.0
                    && f["surface"]["normal"][2].as_f64().unwrap().abs() == 1.
            })
            .unwrap();
        plan["parts"][0]["features"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"offset_face","face":top["name"],"distance":1}));
        let moved = run(plan.clone(), "solid", true).await.unwrap();
        assert!((moved["parts"][0]["volume"].as_f64().unwrap() - 1000.).abs() < 1e-4);
        let snap = run(plan.clone(), "solid_topology", false).await.unwrap();
        let e = &snap["edges"][0];
        let mid: Vec<f64> = (0..3)
            .map(|k| {
                (e["curve"]["start"][k].as_f64().unwrap() + e["curve"]["end"][k].as_f64().unwrap())
                    / 2.
            })
            .collect();
        plan["parts"][0]["features"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"fillet","edges":[mid],"targets":[e["name"]],"radius":1}));
        let r = run(plan.clone(), "solid", true).await.unwrap();
        assert!(r["parts"][0]["volume"].as_f64().unwrap() < 1000.);
        plan["parts"][0]["features"][2]["targets"][0] = json!("F1:wrong");
        assert!(run(plan, "solid", false).await.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_hole_resize_invalidates_chamfer_pick() {
        let dir = tempfile::tempdir().unwrap();
        let run = |plan: Value, action: &str| {
            query(
                dir.path(),
                serde_json::from_value(json!({"action":action,"plan":plan})).unwrap(),
                false,
            )
        };
        let mut plan = example();
        plan["parts"].as_array_mut().unwrap().truncate(1);
        let body = run(plan.clone(), "solid_topology").await.unwrap();
        let edge = body["edges"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["curve"]["type"] == "circle" && e["curve"]["radius"].as_f64().unwrap() > 3.)
            .unwrap();
        let path = edge["path"].as_array().unwrap();
        let i = path[path.len() / 2].as_u64().unwrap() as usize;
        let point = &body["positions"][i];
        plan["parts"][0]["features"]
            .as_array_mut()
            .unwrap()
            .push(json!({
                "kind":"chamfer","distance":0.25,"edges":[point],"targets":[edge["name"]]
            }));
        run(plan.clone(), "solid_topology").await.unwrap();
        plan["parts"][0]["features"][2]["diameter"] = json!(6.6);
        let error = run(plan, "solid").await.unwrap_err();
        assert!(error.to_string().contains("Selected edge changed"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_mass_in_assembly_frame() {
        let dir = tempfile::tempdir().unwrap();
        let run = |plan: Value| {
            query(
                dir.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                true,
            )
        };
        let mut p = json!({"parts":[
            {"name":"A","material":"Aluminum","at":[0,0,0],"features":[{"kind":"box","op":"new","at":[-10,-5,-2.5],"size":[20,10,5]}]},
            {"name":"B","parent":"A","turn":90,"at":[30,20,0],"features":[{"kind":"box","op":"new","at":[-10,-5,-2.5],"size":[20,10,5]}]}
        ]});
        let incomplete = run(p.clone()).await.unwrap();
        assert_eq!(incomplete["massProperties"]["missing"], json!(["B"]));
        assert!(incomplete["massProperties"].get("massG").is_none());
        p["parts"][1]["material"] = json!("Steel");
        let r = run(p).await.unwrap();
        let m = &r["massProperties"];
        let close =
            |v: &Value, x: f64| assert!((v.as_f64().unwrap() - x).abs() < 1e-5, "{v} vs {x}");
        let (a, b) = (2.7, 7.85);
        close(&m["massG"], a + b);
        close(&m["centerMm"][0], 30. * b / (a + b));
        close(&m["centerMm"][1], 20. * b / (a + b));
        let u = a * b / (a + b);
        close(
            &m["inertiaGmm2"][0][0],
            (125. * a + 425. * b) / 12. + 400. * u,
        );
        close(
            &m["inertiaGmm2"][1][1],
            (425. * a + 125. * b) / 12. + 900. * u,
        );
        close(&m["inertiaGmm2"][0][1], -600. * u);
        close(&m["inertiaGmm2"][1][0], -600. * u);
        close(&m["inertiaGmm2"][2][2], 500. * (a + b) / 12. + 1300. * u);
    }

    #[test]
    fn constrained_scripts_and_parent_order() {
        let plan = example();
        let scripts = compile(&plan).unwrap();
        assert_eq!(scripts[0][3]["command"], "solid.extrude");
        assert_eq!(scripts[1][3]["command"], "solid.revolve");
        for (ptr, bad) in [
            ("/parts/0/features/0/op", json!("join")),
            ("/parts/0/features/0/points", json!([[0, 0], [2, 2]])),
            ("/parts/0/features/1/radius", json!(-1)),
            ("/parts/0/features/2/kind", json!("file.import")),
            ("/parts/1/features/0/points/1/0", json!(-1)),
            ("/parts/1/parent", json!("Pin")),
            ("/parts/1/name", json!("Plate")),
            ("/parts/0/at/1", json!(1001)),
            ("/clearance", json!(-1)),
        ] {
            let mut v = plan.clone();
            *v.pointer_mut(ptr).unwrap() = bad;
            assert!(compile(&v).is_err(), "{ptr}");
        }
        let mut extra = plan;
        extra["parts"][0]["features"][0]["file"] = json!("part.sc");
        assert!(compile(&extra).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_assembly_preview_collision_and_approval() {
        let ws = tempfile::tempdir().unwrap();
        let root = ws.path();
        let preview = |p: Value, agent| {
            query(
                root,
                serde_json::from_value(json!({"action":"solid","plan":p})).unwrap(),
                agent,
            )
        };
        let mut plan = example();
        plan["parts"][0]["turn"] = json!(90);
        let ok = preview(plan.clone(), false).await.unwrap();
        assert!((ok["checks"][0]["gap"].as_f64().unwrap() - 0.2).abs() < 1e-5);
        assert!((ok["parts"][1]["bounds"][0].as_f64().unwrap() + 15.).abs() < 1e-5);
        assert_eq!(fs::read_dir(root).unwrap().count(), 0);
        let publish = || {
            serde_json::from_value(json!({"action":"publish","proposal":ok["proposal"]})).unwrap()
        };
        assert!(query(root, publish(), true).await.is_err());
        query(root, publish(), false).await.unwrap();
        let dest = root.join(ok["folder"].as_str().unwrap());
        for row in ok["artifacts"].as_array().unwrap() {
            let data = fs::read(dest.join(row["path"].as_str().unwrap())).unwrap();
            assert_eq!(row["sha256"], format!("{:x}", Sha256::digest(data)));
        }
        for (x, expected, agent) in [
            (12.15, "gap", true),
            (13., "overlap", false),
            (12., "clear", true),
        ] {
            plan["parts"][1]["at"][0] = json!(x);
            let r = preview(plan.clone(), agent).await.unwrap();
            assert_eq!(r["checks"][0]["status"], expected);
            assert!(r.get("proposal").is_none());
        }
    }

    #[test]
    fn solid_dimensions_and_simple_contours() {
        let mut plan = example();
        let f = &mut plan["parts"][0]["features"][0];
        f["dimensions"] = json!([{"edge":1,"dx":36,"dy":0},{"edge":5,"dy":-20}]);
        assert!(compile(&plan).is_ok());
        for bad in [
            json!([{"edge":1,"dx":35}]),
            json!([{"edge":0,"dy":0}]),
            json!([{"edge":6,"dx":0}]),
            json!([{"edge":1,"dx":36},{"edge":1,"dy":0}]),
            json!([{"edge":1}]),
        ] {
            plan["parts"][0]["features"][0]["dimensions"] = bad;
            assert!(compile(&plan).is_err());
        }
        plan["parts"][0]["features"][0]["dimensions"] = json!([]);
        for p in [
            json!([[0, 0], [2, 2], [0, 2], [3, 0]]),
            json!([[0, 0], [1, 0], [1, 0], [0, 1]]),
            json!([[0, 0], [3, 0], [2, 0], [1, 1]]),
            json!([[0, 0], [1, 0], [2, 0]]),
        ] {
            plan["parts"][0]["features"][0]["points"] = p;
            assert!(compile(&plan).is_err());
        }
    }

    fn coupled() -> Value {
        let mut p = example();
        let pin = &mut p["parts"][1];
        pin.as_object_mut().unwrap().remove("at");
        pin["mate"] = json!({"axes":[3,1],"plane":"bottom","distance":0,"angle":45});
        p
    }

    #[test]
    fn solid_rejects_conflicting_pose_and_invalid_datums() {
        assert!(compile(&coupled()).is_ok());
        for (field, v) in [
            ("/mate/axes", json!([0, 1])),
            ("/mate/axes", json!([1, 1])),
            ("/mate/axes", json!([3, 2])),
            ("/mate/distance", json!(1001)),
            ("/mate/angle", json!(361)),
            ("/mate/plane", json!("side")),
            ("/parent", json!("Absent")),
        ] {
            let mut p = coupled();
            *p["parts"][1].pointer_mut(field).unwrap() = v;
            assert!(compile(&p).is_err());
        }
        for key in ["at", "turn"] {
            let mut p = coupled();
            p["parts"][1][key] = if key == "at" {
                json!([0, 0, 0])
            } else {
                json!(0)
            };
            assert!(compile(&p).is_err());
        }
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_mate_tracks_hole_and_step_planes() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let mut p = coupled();
        p["parts"][0]["turn"] = json!(90);
        p["parts"][0]["features"][2]["at"][0] = json!(16);
        let r = preview(p.clone(), false).await.unwrap();
        assert_eq!(r["status"], "clear");
        assert!(r["proposal"].is_string());
        assert_eq!(r["meshes"].as_array().unwrap().len(), 2);
        let pin = &r["parts"][1];
        assert_eq!(pin["relative"]["at"][0], 16.);
        assert!((pin["pose"][0][3].as_f64().unwrap() + 10.).abs() < 1e-6);
        assert!((pin["pose"][1][3].as_f64().unwrap() - 16.).abs() < 1e-6);
        assert!((pin["pose"][0][0].as_f64().unwrap() + 0.5f64.sqrt()).abs() < 1e-6);
        assert!((r["checks"][0]["gap"].as_f64().unwrap() - 0.2).abs() < 1e-5);
        p["parts"][1]["mate"]["plane"] = json!("above");
        p["parts"][1]["mate"]["distance"] = json!(0.25);
        let a = preview(p.clone(), true).await.unwrap();
        assert!(a.get("meshes").is_none() && a.get("proposal").is_none());
        assert!((a["parts"][1]["bounds"][2].as_f64().unwrap() - 4.25).abs() < 1e-5);
        p["parts"][1]["mate"]["plane"] = json!("top");
        p["parts"][1]["mate"]["distance"] = json!(0);
        let hit = preview(p, true).await.unwrap();
        assert_eq!(hit["checks"][0]["status"], "overlap");
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_face_contact_requires_area_on_saved_parts() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                false,
            )
        };
        let mut p = coupled();
        p["clearance"] = json!(0);
        p["parts"][1]["mate"] =
            json!({"plane":"above","axes":[3,1],"distance":0,"angle":45,"contact":true});
        let r = preview(p.clone()).await.unwrap();
        assert_eq!(r["checks"][0]["status"], "no_contact");
        assert!(r.get("proposal").is_none());
        p["parts"][0]["features"][2]["diameter"] = json!(4);
        p["parts"][0]["tilt"] = json!([25, -30]);
        let ok = preview(p.clone()).await.unwrap();
        assert!(ok["proposal"].is_string());
        let area = ok["checks"][0]["contactArea"].as_f64().unwrap();
        assert!((area - 5. * std::f64::consts::PI).abs() < 1e-5);
        p["clearance"] = json!(0.1);
        assert!(compile(&p).is_err());
    }

    #[test]
    fn fastener_whitelist_and_fit_limits() {
        let plan = joint(true);
        let ops = compile(&plan).unwrap();
        assert_eq!(ops[1][0]["command"], "parts.insert");
        assert_eq!(ops[3][4]["params"]["diameter"], 3);
        for (key, bad) in [
            ("/drawings", json!("yes")),
            ("/parts/1/mate/axes", Value::Null),
            ("/parts/1/mate/fit/source", json!(" ")),
            ("/parts/1/mate/fit/bore", json!([3.5, 3.4])),
            ("/parts/1/mate/fit/shaft", json!([-1, 3])),
            ("/parts/1/mate/fit/required", json!([0.6, 0.4])),
            ("/parts/1/features/0/family", json!("unknown")),
            ("/parts/1/features/0/length", json!(1)),
            ("/parts/2/features/0/size", json!("M35")),
            ("/parts/3/features/0/length", json!(12)),
        ] {
            let mut p = plan.clone();
            *p.pointer_mut(key).unwrap() = bad;
            assert!(compile(&p).is_err(), "{key}");
        }
        let mut mixed = plan;
        mixed["parts"][1]["features"]
            .as_array_mut()
            .unwrap()
            .push(json!({"kind":"fillet","radius":1,"edges":[[0,0,0]]}));
        assert!(compile(&mixed).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_joint_drawing_bom_and_fit_gate() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let mut plan = joint(true);
        plan["parts"][0]["tilt"] = json!([30, 0]);
        plan["parts"][0]["process"] = json!({"kind":"sheet","thickness":4});
        plan["parts"].as_array_mut().unwrap().push(json!({"name":"Nut","at":[45,9,0],"features":[{"kind":"fastener","family":"hex_nut","size":"M3"}]}));
        let mut copy = plan["parts"][2].clone();
        copy["name"] = json!("Spare");
        copy["mate"]["distance"] = json!(10);
        copy["mate"]["contact"] = json!(false);
        plan["parts"].as_array_mut().unwrap().push(copy);
        let ok = preview(plan.clone(), false).await.unwrap();
        assert_eq!(ok["status"], "clear");
        assert_eq!(ok["process"][0]["status"], "screened");
        assert_eq!(ok["process"][0]["blank"], json!([32., 18.]));
        assert_eq!(ok["hardware"][1]["quantity"], 2);
        assert_eq!(ok["checks"][0]["fit"]["measured"], json!([0.4, 0.55]));
        assert_eq!(ok["drawings"][0]["dimensions"], 4);
        let req =
            serde_json::from_value(json!({"action":"publish","proposal":ok["proposal"]})).unwrap();
        query(ws.path(), req, false).await.unwrap();
        let dest = ws.path().join(ok["folder"].as_str().unwrap());
        assert!(fs::read(dest.join("part1.pdf"))
            .unwrap()
            .starts_with(b"%PDF-"));
        assert!(!dest.join("part2.stl").exists());
        assert_eq!(
            serde_json::from_slice::<Value>(&fs::read(dest.join("hardware-bom.json")).unwrap())
                .unwrap(),
            ok["hardware"]
        );
        plan["parts"].as_array_mut().unwrap().truncate(2);
        plan["drawings"] = json!(false);
        for (key, val, status) in [
            ("/parts/1/mate/fit/required/0", json!(0.41), "out_of_range"),
            ("/parts/1/mate/fit/bore/0", json!(3.45), "outside_limits"),
            ("/parts/1/mate/distance", json!(1), "ambiguous_geometry"),
        ] {
            let mut p = plan.clone();
            *p.pointer_mut(key).unwrap() = val;
            let report = preview(p, false).await.unwrap();
            assert_eq!(report["checks"][0]["fit"]["status"], status);
            assert!(report.get("proposal").is_none());
        }
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_process_reports_are_separate_from_assembly_pose() {
        let ws = tempfile::tempdir().unwrap();
        let mut plan = joint(false);
        plan["parts"].as_array_mut().unwrap().truncate(1);
        plan["drawings"] = json!(false);
        plan["parts"][0]["turn"] = json!(90);
        for (settings, expected) in [
            (json!({"kind":"print","angle":45}), "screened"),
            (
                json!({"kind":"cnc","radius":1.5,"wall":1.5,"ratio":5}),
                "screened",
            ),
            (json!({"kind":"sheet","thickness":2.5}), "review"),
        ] {
            plan["parts"][0]["process"] = settings;
            let r = query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                true,
            )
            .await
            .unwrap();
            assert_eq!(r["process"][0]["status"], expected, "{}", r["process"]);
            assert!(r.get("proposal").is_none());
        }
        for bad in [
            json!({"kind":"print","angle":91}),
            json!({"kind":"sheet","thickness":0}),
            json!({"kind":"cnc","radius":1,"wall":-1,"ratio":5}),
        ] {
            plan["parts"][0]["process"] = bad;
            assert!(compile(&plan).is_err());
        }
    }
    fn arc_plan() -> Value {
        json!({"parts":[{"name":"Rounded","at":[0,0,0],"features":[
            {"kind":"extrude","at":[0,0,0],"op":"new","height":4,"points":[[0,0],[32,0],[32,18],[0,18]],
            "dimensions":[{"edge":1,"angle":0,"radius":4},{"edge":2,"angle":90,"radius":4},{"edge":3,"angle":180,"radius":4},{"edge":4,"angle":-90,"radius":4}]}]}]})
    }

    #[test]
    fn solid_tangent_limits_and_angles() {
        let mut p = arc_plan();
        let commands = compile(&p).unwrap();
        assert_eq!(commands[0][1]["command"], "sketch.arc.three_point");
        let mid = commands[0][1]["params"]["through"][0].as_f64().unwrap();
        assert!((mid - 4. + 8f64.sqrt()).abs() < 1e-8);
        for d in [
            json!([{"edge":1,"angle":0.01}]),
            json!([{"edge":1,"angle":720}]),
            json!([{"edge":2,"radius":10},{"edge":3,"radius":8}]),
            json!([{"edge":4,"radius":0}]),
        ] {
            p["parts"][0]["features"][0]["dimensions"] = d;
            assert!(compile(&p).is_err());
        }
        let f = &mut p["parts"][0]["features"][0];
        f["points"] = json!([
            [0, 0],
            [32, 0],
            [32, 18],
            [3, 18],
            [3, 1],
            [2, 1],
            [2, 18],
            [0, 18]
        ]);
        f["dimensions"] = json!([{"edge":1,"radius":6}]);
        assert!(compile(&p).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_tangent_arc_extrude_and_revolve() {
        let ws = tempfile::tempdir().unwrap();
        let mut p = arc_plan();
        p["parts"].as_array_mut().unwrap().push(json!({"name":"Roller","at":[50,0,0],"features":[
            {"kind":"revolve","op":"new","at":[0,0,0],"points":[[0,0],[6,0],[6,12],[0,12]],"dimensions":[{"edge":3,"radius":2,"angle":-180}]}]}));
        let r = query(
            ws.path(),
            serde_json::from_value(json!({"action":"solid","plan":p})).unwrap(),
            true,
        )
        .await
        .unwrap();
        let pi = std::f64::consts::PI;
        let plate = (32. * 18. - (4. - pi) * 16.) * 4.;
        let roller = pi * (360. + 32. + 8. * pi + 16. / 3.);
        for (i, expected) in [plate, roller].into_iter().enumerate() {
            let actual = r["parts"][i]["volume"].as_f64().unwrap();
            assert!((actual - expected).abs() < 1e-4, "{actual} != {expected}");
        }
    }

    #[test]
    fn solid_removal_requires_distinct_parts_and_a_base() {
        let mut p = transmission(true);
        for bad in [
            json!([{"part":"Missing","direction":"+Z"}]),
            json!([{"part":"Rod","direction":"Z"}]),
            json!([{"part":"Rod","direction":"+Z"},{"part":"Rod","direction":"-Y"}]),
            json!([{"part":"Rod","direction":"+Z"},{"part":"Slider","direction":"+Z"},{"part":"Driver","direction":"+X"}]),
        ] {
            p["removal"] = bad;
            assert!(compile(&p).is_err());
        }
        assert!(scripts_for(&p, true).is_ok());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_removal_order_and_reverse_insertion() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let mut p = transmission(true);
        let ok = preview(p.clone(), true).await.unwrap();
        assert_eq!(ok["removal"]["insertion"], json!(["Rod", "Slider"]));
        assert_eq!(ok["removal"]["steps"][1]["fixed"], json!(["Driver"]));
        assert_eq!(ok["removal"]["steps"][1]["removed"], json!(["Slider"]));
        p["removal"].as_array_mut().unwrap().reverse();
        let blocked = preview(p, false).await.unwrap();
        assert!(blocked.get("proposal").is_none());
        assert_eq!(blocked["removal"]["skipped"], 1);
        assert_eq!(blocked["removal"]["insertion"], json!([]));
        let step = &blocked["removal"]["steps"][0];
        assert_eq!(step["sweep"]["status"], "blocked");
        assert!(step["frames"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["pair"] == json!(["Rod", "Slider"]) && x["status"] == "overlap"));
    }

    #[test]
    fn solid_drive_limits_groups_and_budget() {
        let gear = transmission(false);
        let crank = transmission(true);
        assert!(compile(&gear).is_ok() && compile(&crank).is_ok());
        for (path, bad) in [
            ("/motion/drives/0/part", json!("Driver")),
            ("/motion/drives/0/part", json!("Missing")),
            ("/motion/drives/0/teeth", json!([1, 0])),
            ("/motion/drives/0/teeth", json!([1.5, 2])),
            ("/motion/drives/0/limits", json!([-89, 1])),
            ("/motion/drives/0/pivot", json!([1001, 0, 0])),
            ("/motion/joint", Value::Null),
        ] {
            let mut p = gear.clone();
            *p.pointer_mut(path).unwrap() = bad;
            assert!(compile(&p).is_err(), "{path}");
        }
        let mut p = gear;
        p["parts"][1]["parent"] = json!("Driver");
        assert!(compile(&p).is_err());
        for (key, bad) in [
            ("rod", json!("Slider")),
            ("radius", json!(24)),
            ("length", json!(9)),
            ("direction", json!([1, 0, 1])),
            ("direction", json!([0, 0, 0])),
        ] {
            let mut p = crank.clone();
            p["motion"]["drives"][0][key] = bad;
            assert!(compile(&p).is_err());
        }
        let mut p = crank;
        p["motion"]["angle"] = json!(-360);
        p["motion"]["joint"]["limits"] = json!([-360, 0]);
        assert!(compile(&p).is_ok());
        p["motion"]["drives"][0]["limits"] = json!([-19, 0]);
        assert!(compile(&p).is_err());
        p["motion"]["drives"][0]["limits"] = json!([-20, 0]);
        p["parts"].as_array_mut().unwrap().push(json!({"name":"Tip","parent":"Rod","at":[0,0,6],"features":[{"kind":"box","op":"new","at":[0,0,0],"size":[1,1,1]}]}));
        p["motion"]["steps"] = json!(47);
        assert!(compile(&p).is_ok());
        assert!(scripts_for(&p, true).is_err());
        p["motion"]["steps"] = json!(48);
        assert!(compile(&p).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_drives_cross_group_collision_and_crank_closure() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let p = transmission(false);
        let hit = preview(p.clone(), false).await.unwrap();
        assert!(hit.get("proposal").is_none());
        assert_eq!(hit["motion"]["sweep"]["status"], "blocked");
        let frames = hit["motion"]["frames"].as_array().unwrap();
        for t in [0., 0.5, 1.] {
            assert_eq!(
                frames.iter().find(|x| x["t"] == t).unwrap()["status"],
                "clear"
            );
        }
        let mid = frames.iter().find(|x| x["t"] == 0.25).unwrap();
        assert_eq!(mid["outputs"][0]["angle"], -22.5);
        assert_eq!(mid["pair"], json!(["Driver", "Follower"]));
        assert!((mid["overlap"].as_f64().unwrap() - 12.84152).abs() < 1e-4);
        let mut safe = p;
        safe["parts"][1]["turn"] = json!(0);
        assert_eq!(preview(safe, true).await.unwrap()["status"], "clear");
        let crank = preview(transmission(true), true).await.unwrap();
        assert_eq!(crank["status"], "clear");
        let frames = crank["motion"]["frames"].as_array().unwrap();
        assert_eq!(crank["motion"]["sweep"]["checks"], frames.len() * 3);
        for f in frames {
            let out = &f["outputs"];
            let angle = out[0]["angle"].as_f64().unwrap().to_radians();
            let tip = |axis: usize| out[0]["travel"][axis].as_f64().unwrap();
            let slide = out[1]["travel"][0].as_f64().unwrap();
            assert!((tip(1) + 24. * angle.sin()).abs() < 1e-8);
            assert!((10. + tip(0) + 24. * angle.cos() - 34. - slide).abs() < 1e-8);
        }
        assert_eq!(frames.last().unwrap()["outputs"][1]["travel"][0], -20.);
    }

    #[test]
    fn solid_rejects_invalid_motion_and_mated_tilt() {
        let mut isolated = lever();
        isolated["parts"].as_array_mut().unwrap().truncate(1);
        assert!(compile(&isolated).is_err());
        assert!(scripts_for(&isolated, true).is_ok());
        for i in 1..=5 {
            let mut item = lever()["parts"][1].clone();
            item["name"] = json!(format!("Post{i}"));
            isolated["parts"].as_array_mut().unwrap().push(item);
        }
        isolated["motion"]["steps"] = json!(47);
        assert!(compile(&isolated).is_ok());
        isolated["motion"]["steps"] = json!(48);
        assert!(compile(&isolated).is_err());
        for (field, bad) in [
            ("/motion/part", json!("Missing")),
            ("/motion/axis", json!([0, 0, 0])),
            ("/motion/steps", json!(49)),
            ("/motion/steps", json!(1)),
            ("/motion/angle", json!(0)),
            ("/motion/travel", json!([0, 1001, 0])),
            ("/parts/1/tilt", json!([361, 0])),
        ] {
            let mut p = lever();
            *p.pointer_mut(field).unwrap() = bad;
            assert!(compile(&p).is_err());
        }
        let mut p = coupled();
        p["parts"][1]["tilt"] = json!([0, 90]);
        assert!(compile(&p).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_motion_checks_intermediate_collision_and_subtree() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let mut p = lever();
        p["parts"].as_array_mut().unwrap().push(json!({"name":"Tip","parent":"Arm","at":[24,0,4],"features":[{"kind":"box","op":"new","at":[0,0,0],"size":[2,2,2]}]}));
        let r = preview(p.clone(), false).await.unwrap();
        assert!(r.get("proposal").is_none());
        assert_eq!(r["motion"]["moving"], json!(["Arm", "Tip"]));
        let frames = &r["motion"]["frames"];
        assert_eq!(frames[0]["status"], "clear");
        assert_eq!(frames[12]["status"], "clear");
        assert_eq!(frames[6]["status"], "overlap");
        assert!((frames[6]["overlap"].as_f64().unwrap() - 32. * std::f64::consts::PI).abs() < 1e-4);
        p["parts"][1]["at"] = json!([30, 7, 30]);
        let ok = preview(p.clone(), false).await.unwrap();
        assert_eq!(ok["motion"]["failed"], 0);
        assert!(ok["proposal"].is_string());
        p["motion"]["angle"] = json!(0);
        p["motion"]["travel"] = json!([0, 0, 26]);
        let shifted = preview(p, true).await.unwrap();
        assert_eq!(shifted["motion"]["frames"][12]["status"], "gap");
    }

    #[test]
    fn solid_joint_signed_limits_and_directions() {
        let mut p = lever();
        p["motion"]["joint"] = json!({"kind":"hinge","limits":[0,90]});
        assert!(compile(&p).is_ok());
        for limits in [json!([1, 90]), json!([-10, 89]), json!([90, 0])] {
            p["motion"]["joint"]["limits"] = limits;
            assert!(compile(&p).is_err());
        }
        p["motion"]["joint"]["limits"] = json!([-90, 90]);
        p["motion"]["travel"] = json!([-3, -4, 0]);
        assert!(compile(&p).is_err());
        p["motion"]["joint"] = json!({"kind":"slider","limits":[-5,0]});
        p["motion"]["axis"] = json!([6, 8, 0]);
        assert!(compile(&p).is_err());
        p["motion"]["angle"] = json!(0);
        assert!(compile(&p).is_ok());
        for travel in [json!([3, 4, 0]), json!([-3, -4, 0.01]), json!([-6, -8, 0])] {
            p["motion"]["travel"] = travel;
            assert!(compile(&p).is_err());
        }
        p["motion"]["joint"]["kind"] = json!("unknown");
        assert!(compile(&p).is_err());
    }

    #[tokio::test]
    #[ignore = "requires SolidCraft and Open CASCADE"]
    async fn solid_sweep_detects_hidden_collision_and_blocks_incomplete_coverage() {
        let ws = tempfile::tempdir().unwrap();
        let preview = |plan: Value, agent| {
            query(
                ws.path(),
                serde_json::from_value(json!({"action":"solid","plan":plan})).unwrap(),
                agent,
            )
        };
        let mut p = lever();
        p["motion"]["steps"] = json!(2);
        p["motion"]["joint"] = json!({"kind":"hinge","limits":[0,90]});
        p["parts"][1]["at"] = json!([22, 7, 9]);
        let coarse = preview(p.clone(), true).await.unwrap();
        assert_eq!(coarse["status"], "clear");
        assert!(coarse["motion"].get("sweep").is_none());
        p["motion"]["adaptive"] = json!(true);
        let hit = preview(p.clone(), false).await.unwrap();
        assert!(hit.get("proposal").is_none());
        assert_eq!(hit["motion"]["sweep"]["status"], "blocked");
        let frames = hit["motion"]["frames"].as_array().unwrap();
        assert!(frames
            .windows(2)
            .all(|w| w[0]["t"].as_f64() < w[1]["t"].as_f64()));
        assert!(frames
            .iter()
            .any(|f| f["t"] == 0.25 && f["status"] == "overlap"));
        p["parts"][1]["at"] = json!([30, 7, 30]);
        let clear = preview(p, true).await.unwrap();
        assert_eq!(clear["motion"]["sweep"]["covered"], 2);
        assert!(clear["motion"]["sweep"]["marginBound"].as_f64().unwrap() > 0.);
        assert_eq!(clear["status"], "clear");
        let parallel = json!({"parts":[
            {"name":"Slide","at":[0,0,0],"features":[{"kind":"box","op":"new","at":[0,0,0],"size":[1,1,1]}]},
            {"name":"Rail","at":[0,1.1,0],"features":[{"kind":"box","op":"new","at":[0,0,0],"size":[20,1,1]}]}],
            "clearance":0.1,"motion":{"part":"Slide","angle":0,"axis":[1,0,0],"pivot":[0,0,0],"travel":[16,0,0],
              "steps":2,"joint":{"kind":"slider","limits":[0,16]},"adaptive":true}});
        let incomplete = preview(parallel, false).await.unwrap();
        assert_eq!(incomplete["motion"]["failed"], 0);
        assert_eq!(incomplete["motion"]["sweep"]["checks"], 240);
        assert_eq!(incomplete["motion"]["sweep"]["status"], "unresolved");
        assert_eq!(
            incomplete["motion"]["sweep"]["unresolved"][0]["reason"],
            "budget"
        );
        assert!(incomplete.get("proposal").is_none());
    }
}
