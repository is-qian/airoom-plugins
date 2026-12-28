use super::*;

pub(super) type Point = [f64; 2];

pub(super) struct Edge {
    pub a: usize,
    pub b: usize,
    pub conductance: f64,
    pub area: f64,
    pub kind: &'static str,
    pub at: Point,
}

#[derive(Default)]
pub(super) struct Network {
    pub nodes: usize,
    pub edges: Vec<Edge>,
    terminals: BTreeMap<(bool, i64, i64), usize>,
}

impl Network {
    pub fn node(&mut self) -> usize {
        self.nodes += 1;
        self.nodes - 1
    }

    pub fn terminal(&mut self, back: bool, [x, y]: Point) -> usize {
        let key = (back, (x * 1e6).round() as i64, (y * 1e6).round() as i64);
        if let Some(&n) = self.terminals.get(&key) {
            return n;
        }
        let n = self.node();
        self.terminals.insert(key, n);
        n
    }

    pub fn link(
        &mut self,
        a: usize,
        b: usize,
        ohm: f64,
        area: f64,
        kind: &'static str,
        at: Point,
    ) -> Result<()> {
        if a == b || !(1e-12..1e6).contains(&ohm) || area <= 0. {
            return Err(invalid("Degenerate copper edge"));
        }
        self.edges.push(Edge {
            a,
            b,
            conductance: 1. / ohm,
            area,
            kind,
            at,
        });
        Ok(())
    }

    pub fn solve(
        &self,
        source: usize,
        loads: &[(usize, Currents)],
        budget: &mut usize,
    ) -> Result<Vec<Currents>> {
        let mut adjacent = vec![vec![]; self.nodes];
        let mut diagonal = vec![0.; self.nodes];
        for e in &self.edges {
            adjacent[e.a].push(e.b);
            adjacent[e.b].push(e.a);
            diagonal[e.a] += e.conductance;
            diagonal[e.b] += e.conductance;
        }
        let mut connected = vec![false; self.nodes];
        let mut stack = vec![source];
        connected[source] = true;
        while let Some(n) = stack.pop() {
            for &m in &adjacent[n] {
                if !connected[m] {
                    connected[m] = true;
                    stack.push(m);
                }
            }
        }
        if loads.iter().any(|&(n, _)| !connected[n]) {
            return Err(invalid("No modelled path to a load pad"));
        }
        // Ground the drop at the supply. Unused islands have zero forcing.
        let mut result = vec![[0.; 3]; self.nodes];
        for mode in 0..3 {
            let mut residual = vec![0.; self.nodes];
            for &(n, ma) in loads {
                residual[n] += ma[mode]
            }
            residual[source] = 0.;
            let norm = dot(&residual, &residual);
            if norm == 0. {
                continue;
            }
            let mut p = vec![0.; self.nodes];
            let mut ap = p.clone();
            let mut z = p.clone();
            let mut prev = 0.;
            for iteration in 0..=1600 {
                *budget = budget
                    .checked_sub(self.nodes + self.edges.len())
                    .ok_or_else(|| invalid("Copper solver work limit"))?;
                if iteration == 1600 {
                    return Err(invalid("Copper solver did not converge"));
                }
                for i in 0..self.nodes {
                    if diagonal[i] > 0. {
                        z[i] = residual[i] / diagonal[i];
                    }
                }
                let rz = dot(&residual, &z);
                let beta = if iteration == 0 { 0. } else { rz / prev };
                for i in 0..self.nodes {
                    p[i] = z[i] + beta * p[i];
                }
                prev = rz;
                ap.fill(0.);
                for e in &self.edges {
                    let flow = (p[e.a] - p[e.b]) * e.conductance;
                    ap[e.a] += flow;
                    ap[e.b] -= flow;
                }
                ap[source] = 0.;
                let step = rz / dot(&p, &ap);
                if !step.is_finite() || step <= 0. {
                    return Err(invalid("Unstable copper network"));
                }
                for i in 0..self.nodes {
                    result[i][mode] += step * p[i];
                    residual[i] -= step * ap[i];
                }
                if dot(&residual, &residual) <= norm * 1e-16 {
                    break;
                }
            }
        }
        Ok(result)
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}
