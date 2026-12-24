use super::*;
type Point = [f64; 2];
fn bad() -> AiRoomError {
    invalid("Use one closed, simple orthogonal outline. Check narrow necks and offsets")
}

pub fn chain(mut lines: Vec<(Point, Point)>) -> Result<Vec<Point>> {
    if !(4..=64).contains(&lines.len()) {
        return Err(bad());
    }
    let (first, mut p) = lines.pop().unwrap();
    let mut points = vec![first];
    while !lines.is_empty() {
        if points.contains(&p) {
            return Err(bad());
        }
        points.push(p);
        let i = lines
            .iter()
            .position(|&(a, b)| p == a || p == b)
            .ok_or_else(bad)?;
        let (a, b) = lines.swap_remove(i);
        p = if p == a { b } else { a };
    }
    if p != first {
        return Err(bad());
    }
    let mut area = 0.;
    for i in 0..points.len() {
        let [x, y] = points[i];
        let [u, v] = points[(i + 1) % points.len()];
        if (x == u) == (y == v) {
            return Err(bad());
        }
        area += x * v - y * u;
    }
    if area < 0. {
        points.reverse()
    }
    check(&points)?;
    Ok(points)
}

fn check(points: &[Point]) -> Result<()> {
    let n = points.len();
    for i in 0..n {
        let a = points[i];
        let b = points[(i + 1) % n];
        let c = points[(i + 2) % n];
        if (a[0] == b[0]) == (b[0] == c[0]) {
            return Err(bad());
        }
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let p = points[j];
            let q = points[(j + 1) % n];
            if (0..2).all(|k| a[k].min(b[k]) <= p[k].max(q[k]) && a[k].max(b[k]) >= p[k].min(q[k]))
            {
                return Err(bad());
            }
        }
    }
    Ok(())
}
pub fn expand(points: &[Point], d: f64) -> Result<Vec<Point>> {
    let n = points.len();
    let mut result = vec![];
    for i in 0..n {
        let [x, y] = points[i];
        let [a, b] = points[(i + n - 1) % n];
        let [u, v] = points[(i + 1) % n];
        result.push([x + d * (v - b).signum(), y - d * (u - a).signum()]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        if (0..2).any(|k| {
            (points[j][k] - points[i][k]) * (result[j][k] - result[i][k]) < 0.
                || result[i] == result[j]
        }) {
            return Err(bad());
        }
    }
    check(&result)?;
    for p in &mut result {
        p[1] = -p[1];
    }
    Ok(result)
}

pub fn contains(points: &[Point], [x, y, w, h]: [f64; 4]) -> bool {
    let mut inside = false;
    for i in 0..points.len() {
        let [a, b] = points[i];
        let [p, q] = points[(i + 1) % points.len()];
        if (b > y) != (q > y) && x < a {
            inside = !inside
        }
        if a.min(p) <= x + w / 2.
            && a.max(p) >= x - w / 2.
            && b.min(q) <= y + h / 2.
            && b.max(q) >= y - h / 2.
        {
            return false;
        }
    }
    inside
}
