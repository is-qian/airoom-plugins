use std::time::Instant;

#[derive(Default)]
pub(crate) struct Carry {
    last: Option<Instant>,
    cursor: (f64, f64),
    origin: (f64, f64),
    age: f64,
    released: Option<f64>,
    swing: f64,
    speed: f64,
    heave: f64,
}

fn smooth(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

impl Carry {
    pub fn active(&self) -> bool {
        self.last.is_some()
    }

    pub fn held(&self) -> bool {
        self.active() && self.released.is_none()
    }

    pub fn grab(&mut self, point: (f64, f64)) {
        *self = Self {
            last: Some(Instant::now()),
            cursor: point,
            origin: point,
            ..Default::default()
        };
    }

    pub fn move_to(&mut self, point: (f64, f64)) {
        self.cursor = point;
    }

    pub fn release(&mut self) {
        if self.held() {
            self.released = Some(self.age);
        }
    }

    pub fn tick(&mut self, size: i32) {
        if let Some(last) = self.last {
            let now = Instant::now();
            self.last = Some(now);
            self.advance(now.duration_since(last).as_secs_f64(), size as f64);
        }
    }

    fn advance(&mut self, dt: f64, size: f64) {
        self.age += dt;
        if self.released.is_some_and(|t| self.age - t >= 0.45) {
            *self = Self::default();
            return;
        }
        // Sample displacement once per frame so mouse polling rate doesn't affect the spring.
        let dx = (self.cursor.0 - self.origin.0) / size;
        let dy = (self.cursor.1 - self.origin.1) / size;
        self.origin = self.cursor;
        self.speed = (self.speed + 320. * dx).clamp(-230., 230.);
        self.heave = (self.heave - 24. * dy).clamp(-5., 6.) * (-10. * dt).exp();
        let mut left = dt.min(0.25);
        while left > 0. {
            let h = left.min(0.008);
            self.speed -= (118. * self.swing + 9. * self.speed) * h;
            self.swing += self.speed * h;
            left -= h;
        }
    }

    pub fn phase(&self) -> f64 {
        self.age % super::behavior::MOTION.clips["carry"].duration
    }

    // The actor's normal pivot is at its feet. Rotate the hanging pose about the scruff.
    pub fn pose(&self, part: &str, pose: &mut [f64; 6], base: bool) {
        let drop = self.released.map_or(0., |start| self.age - start);
        let up = smooth(self.age / 0.18) * (1. - smooth(drop / 0.18));
        let impact = smooth((drop - 0.13) / 0.07)
            - smooth((drop - 0.20) / 0.11)
            - 0.22 * (smooth((drop - 0.22) / 0.09) - smooth((drop - 0.31) / 0.14));
        let tilt = 18. * (self.swing / 18.).tanh();
        let [x, y, angle, sx, sy, alpha] = pose;
        match part {
            "actor" => {
                let r = tilt.to_radians();
                *x -= 126. * r.sin();
                *y += self.heave + 0.34 * tilt.abs() + 126. * (r.cos() - 1.);
                *angle += tilt;
            }
            "face" => *angle -= tilt * 0.55,
            "tail" => *angle += tilt * 0.65,
            "handL" | "handR" | "footL" | "footR" | "pad" | "padR" => {
                *x -= self.speed * 0.032;
                *angle += self.speed * 0.06;
            }
            _ => (),
        }
        *x *= up;
        *y *= up;
        *angle *= up;
        *sx = 1. + (*sx - 1.) * up;
        *sy = 1. + (*sy - 1.) * up;
        *alpha = if base { 1. - up } else { 0. } + *alpha * up;
        match part {
            "actor" => {
                *sx += 0.09 * impact;
                *sy -= 0.12 * impact;
            }
            "tail" => {
                *x -= 10. * impact.max(0.);
                *angle -= 14. * impact.max(0.);
            }
            "handL" | "handR" => {
                *sx += 0.13 * impact;
                *sy -= 0.16 * impact;
                *y += 3. * impact;
            }
            _ => (),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direction_tracks_drag_and_swing_decays_at_rest() {
        for size in [90., 180., 280.] {
            let mut c = Carry::default();
            c.grab((0., 0.));
            for i in 1..=12 {
                c.move_to((size * i as f64 / 12., 0.));
                c.advance(1. / 60., size);
            }
            assert!(c.swing > 5.);
            for i in 1..=12 {
                c.move_to((size * (1. - i as f64 / 12.), 0.));
                c.advance(1. / 60., size);
            }
            assert!(c.swing < -5.);
            for _ in 0..120 {
                c.advance(1. / 60., size);
            }
            assert!(c.swing.abs() < 0.01 && c.held());
        }
    }

    #[test]
    fn release_squashes_then_recovers_and_regrab_cancels_landing() {
        let mut c = Carry::default();
        c.grab((0., 0.));
        c.advance(0.3, 180.);
        c.release();
        c.advance(0.2, 180.);
        let mut actor = [0., -18., 0., 0.91, 0.97, 1.];
        c.pose("actor", &mut actor, true);
        assert!(actor[3] > 1. && actor[4] < 0.9 && !c.held());
        c.grab((300., 0.));
        c.advance(1., 180.);
        assert!(c.held() && c.swing == 0.);
        c.release();
        c.advance(0.46, 180.);
        assert!(!c.active());
    }
}
