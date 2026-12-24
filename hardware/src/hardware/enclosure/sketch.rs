use super::super::*;
type XY = [f64; 2];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Dimension {
    edge: usize,
    dx: Option<f64>,
    dy: Option<f64>,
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

pub(super) fn check(points: &[XY], dimensions: &[Dimension], lathe: bool) -> Result<()> {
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
        if d.edge == 0 || d.edge > n || locked[d.edge - 1] || (d.dx.is_none() && d.dy.is_none()) {
            return Err(invalid(
                "Specify dx or dy once per sketch edge (numbered from 1)",
            ));
        }
        locked[d.edge - 1] = true;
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
