use super::super::*;
type XY = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Dimension {
    edge: usize,
    dx: Option<f64>,
    dy: Option<f64>,
    angle: Option<f64>,
    radius: Option<f64>,
}

fn cross(a: XY, b: XY, c: XY) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn intersect(a: XY, b: XY, c: XY, d: XY) -> bool {
    for k in 0..2 {
        if a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k]) {
            return false;
        }
    }
    cross(a, b, c) * cross(a, b, d) <= 0. && cross(c, d, a) * cross(c, d, b) <= 0.
}

pub(super) fn validate(points: &[XY], dimensions: &[Dimension], lathe: bool) -> Result<()> {
    let n = points.len();
    if !(3..=64).contains(&n)
        || points
            .iter()
            .any(|[x, y]| x.abs() > 1000. || y.abs() > 1000. || (lathe && *x < 0.))
    {
        return Err(invalid(
            "Use 3–64 sketch points within ±1000 mm and nonnegative radii",
        ));
    }
    let mut locked = [false; 64];
    for d in dimensions {
        if d.edge == 0
            || d.edge > n
            || locked[d.edge - 1]
            || (d.dx.is_none() && d.dy.is_none() && d.angle.is_none() && d.radius.is_none())
        {
            return Err(invalid(
                "Specify dimensions once per sketch edge (numbered from 1)",
            ));
        }
        locked[d.edge - 1] = true;
        if let Some(angle) = d.angle {
            let [x, y] = delta(points[d.edge % n], points[d.edge - 1]);
            let err = (y.atan2(x).to_degrees() - angle + 180.).rem_euclid(360.) - 180.;
            if angle.abs() > 360. || err.abs() > 1e-7 {
                return Err(invalid(&format!(
                    "Sketch angle mismatch on edge {}",
                    d.edge
                )));
            }
        }
        for (k, value) in [d.dx, d.dy].iter().enumerate() {
            if value
                .is_some_and(|v| (points[d.edge % n][k] - points[d.edge - 1][k] - v).abs() > 1e-7)
            {
                return Err(invalid(&format!(
                    "Sketch dimension mismatch on edge {}",
                    d.edge
                )));
            }
        }
    }
    let mut area = 0.;
    for i in 0..n {
        let (a, b, c) = (points[i], points[(i + 1) % n], points[(i + 2) % n]);
        let dot = (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]);
        if (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6 || (cross(a, b, c).abs() < 1e-10 && dot < 0.) {
            return Err(invalid("Zero length or overlapping sketch edges"));
        }
        area += cross([0., 0.], a, b);
        for j in i + 2..n {
            if (j + 1) % n != i && intersect(a, b, points[j], points[(j + 1) % n]) {
                return Err(invalid(&format!(
                    "Sketch edges {} and {} intersect",
                    i + 1,
                    j + 1
                )));
            }
        }
    }
    if area.abs() < 1e-8 {
        return Err(invalid("Sketch has no area"));
    }
    Ok(())
}

fn delta(a: XY, b: XY) -> XY {
    [a[0] - b[0], a[1] - b[1]]
}
fn length([x, y]: XY) -> f64 {
    x.hypot(y)
}

#[derive(Clone, Copy)]
struct Corner {
    start: XY,
    through: Option<XY>,
    end: XY,
    trim: f64,
}

fn rounded(a: XY, b: XY, c: XY, r: f64) -> Result<Corner> {
    let unit = |p: XY| {
        let v = delta(p, b);
        v.map(|x| x / length(v))
    };
    let u = unit(a);
    let v = unit(c);
    let bisector = [u[0] + v[0], u[1] + v[1]];
    let cos = length(bisector) * 0.5;
    let sin = length(delta(u, v)) * 0.5;
    if !(0.01..=1000.).contains(&r) || sin < 1e-6 || cos < 1e-6 {
        return Err(invalid(
            "A tangent arc needs a corner and radius 0.01–1000 mm",
        ));
    }
    let trim = r * cos / sin;
    let offset = |d: XY, t: f64| [b[0] + t * d[0], b[1] + t * d[1]];
    // The mid-arc point lies on the bisector, at r*(1/sin - 1) from the vertex.
    let through = offset(bisector, trim / (2. * (1. + sin)));
    Ok(Corner {
        start: offset(u, trim),
        end: offset(v, trim),
        through: Some(through),
        trim,
    })
}

pub(super) fn contour(points: &[XY], dimensions: &[Dimension], lathe: bool) -> Result<Vec<Value>> {
    validate(points, dimensions, lathe)?;
    if dimensions.iter().all(|d| d.radius.is_none()) {
        return Ok(vec![
            json!({"command":"sketch.line","params":{"points":points,"closed":true}}),
        ]);
    }
    let n = points.len();
    let mut corners: Vec<_> = points
        .iter()
        .map(|&p| Corner {
            start: p,
            end: p,
            through: None,
            trim: 0.,
        })
        .collect();
    for d in dimensions {
        if let Some(radius) = d.radius {
            let i = d.edge - 1;
            corners[i] = rounded(
                points[(i + n - 1) % n],
                points[i],
                points[(i + 1) % n],
                radius,
            )?;
        }
    }
    let mut commands = vec![];
    for (i, &corner) in corners.iter().enumerate() {
        let next = (i + 1) % n;
        if length(delta(points[i], points[next])) - corner.trim - corners[next].trim < 1e-5 {
            return Err(invalid(&format!(
                "Tangent radii consume sketch edge {}",
                i + 1
            )));
        }
        if let Some(through) = corner.through {
            // Each arc stays in its trim triangle. Keep other edges and trims outside it.
            for (j, &other) in corners.iter().enumerate() {
                if j == i || (j + 1) % n == i {
                    continue;
                }
                if intersect(corner.start, corner.end, points[j], points[(j + 1) % n])
                    || (other.through.is_some()
                        && intersect(corner.start, corner.end, other.start, other.end))
                {
                    return Err(invalid(&format!(
                        "Insufficient room for arc at vertex {}",
                        i + 1
                    )));
                }
            }
            commands.push(json!({"command":"sketch.arc.three_point","params":{"start":corner.start,"through":through,"end":corner.end}}));
        }
        commands.push(
            json!({"command":"sketch.line","params":{"points":[corner.end,corners[next].start]}}),
        );
    }
    Ok(commands)
}
