use crate::render::Pet;
use gtk::{gdk, prelude::*};
use std::time::Instant;

pub fn supported(window: &gtk::Window) -> bool {
    WidgetExt::display(window).type_().name() == "GdkX11Display"
}

pub fn bounded(window: &gtk::Window, (x, y): (i32, i32), size: i32) -> (i32, i32) {
    let display = WidgetExt::display(window);
    let Some(monitor) =
        display.monitor_at_point(x.saturating_add(size / 2), y.saturating_add(size / 2))
    else {
        return (x, y);
    };
    clamp(&monitor, (x, y), size)
}

fn clamp(monitor: &gdk::Monitor, (x, y): (i32, i32), size: i32) -> (i32, i32) {
    let area = monitor.workarea();
    (
        x.clamp(area.x(), area.x() + (area.width() - size).max(0)),
        y.clamp(area.y(), area.y() + (area.height() - size).max(0)),
    )
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Gait {
    Walk,
    Trot,
    Bike,
    Plane,
}

impl Gait {
    fn choose(gap: f64, size: f64) -> Self {
        match gap / size {
            d if d < 1.05 => Self::Walk,
            d if d < 1.85 => Self::Trot,
            d if d < 3.7 => Self::Bike,
            _ => Self::Plane,
        }
    }

    fn profile(self) -> (f64, f64) {
        // Reaction time and top speed in window widths per second.
        match self {
            Self::Walk => (0.62, 0.67),
            Self::Trot => (0.36, 1.38),
            Self::Bike => (0.44, 2.25),
            Self::Plane => (0.51, 3.65),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Stage {
    Watch,
    Travel,
    Land,
}

const LAND: f64 = 0.39;

#[derive(Clone, Copy)]
pub(crate) struct Journey {
    pub gait: Gait,
    pub right: bool,
    pub distance: f64,
    pub incline: f64,
    pub progress: f64,
    pub anticipation: f64,
    pub landing: f64,
}

#[derive(Default)]
pub(crate) struct Chase {
    last: Option<Instant>,
    anchor: Option<(i32, i32)>,
    stage: Option<Stage>,
    age: f64,
    speed: f64,
    residue: (f64, f64),
    direction: (f64, f64),
    pub journey: Option<Journey>,
}

impl Chase {
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    fn step(
        &mut self,
        size: f64,
        center: (i32, i32),
        cursor: (i32, i32),
        dt: f64,
    ) -> Option<(i32, i32)> {
        let (x, y) = ((cursor.0 - center.0) as f64, (cursor.1 - center.1) as f64);
        let distance = x.hypot(y);
        let gap = distance - (size * 0.62 + 16.);
        if self.stage == Some(Stage::Land) {
            self.age += dt;
            if self.age >= LAND {
                self.stage = None;
                self.journey = None;
            } else if let Some(j) = &mut self.journey {
                j.landing = self.age / LAND;
            }
            return None;
        }
        if self.stage.is_none() {
            let (ax, ay) = *self.anchor.get_or_insert(cursor);
            if gap < 18. || ((cursor.0 - ax) as f64).hypot((cursor.1 - ay) as f64) < 7. {
                return None;
            }
            self.stage = Some(Stage::Watch);
            self.age = 0.;
            self.residue = (0., 0.);
            self.journey = Some(Journey {
                gait: Gait::choose(gap, size),
                right: x > 0.,
                distance: 0.,
                incline: 0.,
                progress: 0.,
                anticipation: 0.,
                landing: 0.,
            });
        }
        if gap <= 3. {
            self.stop(cursor);
            return None;
        }
        let j = self.journey.as_mut()?;
        self.age += dt;
        if self.stage == Some(Stage::Watch) {
            if j.anticipation < 0.5 {
                j.gait = Gait::choose(gap, size);
                j.right = x > 0.;
            }
            let delay = j.gait.profile().0;
            j.anticipation = (j.anticipation + dt / delay).min(1.);
            if j.anticipation < 1. - 1e-9 {
                return None;
            }
            self.stage = Some(Stage::Travel);
            self.age = 0.;
        }
        let (_, speed) = j.gait.profile();
        // Dismount before changing vehicles or facing the other way.
        let reverse = x * self.direction.0 + y * self.direction.1 < -0.3 * distance
            || (j.right != (x > 0.) && x.abs() > 0.36 * distance);
        if (self.speed > 0. && reverse) || (gap > size * speed * 2.5 && j.gait != Gait::Plane) {
            self.stop(center);
            return None;
        }
        self.direction = (x / distance, y / distance);
        j.incline += (self.direction.1 - j.incline) * (dt * 7.).min(1.);
        j.progress = (self.age / 0.17).min(1.);
        let acceleration = size * (speed * 3.4).max(3.);
        self.speed = (self.speed + acceleration * dt)
            .min(speed * size)
            .min((2. * acceleration * gap).sqrt());
        let step = (self.speed * dt).min(gap);
        let dx = step * self.direction.0 + self.residue.0;
        let dy = step * self.direction.1 + self.residue.1;
        self.residue = (dx - dx.round(), dy - dy.round());
        let delta = (dx.round() as i32, dy.round() as i32);
        if delta == (0, 0) {
            return None;
        }
        j.distance += dx.round().hypot(dy.round()) * 220. / size;
        Some(delta)
    }

    fn stop(&mut self, cursor: (i32, i32)) {
        if self.stage == Some(Stage::Travel) || self.journey.is_some_and(|j| j.anticipation > 0.55)
        {
            self.stage = Some(Stage::Land);
        } else {
            self.stage = None;
            self.journey = None;
        }
        self.speed = 0.;
        self.age = 0.;
        self.anchor = Some(cursor);
    }
}

pub fn follow(window: &gtk::Window, pet: &mut Pet, source: &mut crate::pointer::Pointer) {
    let display = WidgetExt::display(window);
    if pet.cfg.quiet || !(pet.cfg.chase || pet.tracks()) || !supported(window) {
        source.reset();
        pet.chase.reset();
        return;
    }
    let (wx, wy) = window.position();
    let (shell, changed) = if pet.cfg.chase {
        source.read(window)
    } else {
        source.reset();
        (None, false)
    };
    if changed {
        pet.chase.reset();
    }
    let (cursor, dragging) = if let Some(sample) = shell {
        sample
    } else {
        let Some(pointer) = display.default_seat().and_then(|s| s.pointer()) else {
            pet.chase.reset();
            return;
        };
        let Some(surface) = window.window() else {
            return;
        };
        let (_, x, y, buttons) = surface.device_position(&pointer);
        (
            (wx + x, wy + y),
            buttons.intersects(gdk::ModifierType::BUTTON1_MASK | gdk::ModifierType::BUTTON3_MASK),
        )
    };
    let (x, y) = (cursor.0 - wx, cursor.1 - wy);
    let size = pet.cfg.size;
    if pet.tracks() {
        let scale = 220. / size as f64;
        pet.gaze = (
            ((x as f64 * scale - 104.) / 25.).clamp(-3., 3.),
            ((y as f64 * scale - 94.) / 30.).clamp(-2., 2.),
        );
    }
    if !pet.cfg.chase || dragging {
        pet.chase.reset();
        return;
    }
    let now = Instant::now();
    let dt = pet
        .chase
        .last
        .replace(now)
        .map_or(0., |last| now.duration_since(last).as_secs_f64().min(0.067));
    if !pet.animation.can_walk() {
        pet.chase.anchor.get_or_insert(cursor);
        pet.chase.journey = None;
        pet.chase.stage = None;
        pet.chase.speed = 0.;
        return;
    }
    let Some((dx, dy)) = pet
        .chase
        .step(size as f64, (wx + size / 2, wy + size / 2), cursor, dt)
    else {
        return;
    };
    let next = (wx + dx, wy + dy);
    // Let the window straddle adjacent monitors instead of teleporting at the seam.
    let target = if display.monitor_at_point(wx + size / 2, wy + size / 2)
        != display.monitor_at_point(cursor.0, cursor.1)
    {
        next
    } else {
        bounded(window, next, size)
    };
    if target != (wx, wy) {
        if target != next {
            if let Some(j) = &mut pet.chase.journey {
                let actual = ((target.0 - wx) as f64).hypot((target.1 - wy) as f64);
                j.distance += (actual - (dx as f64).hypot(dy as f64)) * 220. / size as f64;
            }
        }
        window.move_(target.0, target.1);
    } else {
        pet.chase.stop(cursor);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restored_position_stays_put_until_deliberate_motion() {
        let mut chase = Chase::default();
        for offset in [0, 1, 2, 0, -2] {
            for _ in 0..60 {
                assert_eq!(chase.step(180., (0, 0), (1500 + offset, 0), 0.033), None);
                assert!(chase.journey.is_none());
            }
        }
        chase.step(180., (0, 0), (800, 20), 0.033);
        assert_eq!(chase.stage, Some(Stage::Watch));
        chase.step(180., (0, 0), (20, 30), 0.033);
        assert!(chase.journey.is_none());
    }

    #[test]
    fn distinct_delays_strides_and_speeds_stop_outside_pointer() {
        for size in [90., 180., 280.] {
            for (widths, name, ticks, speed) in [
                (0.9, Gait::Walk, 19, 0.67),
                (1.8, Gait::Trot, 11, 1.38),
                (3., Gait::Bike, 14, 2.25),
                (6., Gait::Plane, 16, 3.65),
            ] {
                let mut chase = Chase::default();
                let gap = size * 0.62 + 16.;
                let cursor = ((gap + size * widths) as i32, 0);
                let mut center = (0, 0);
                chase.step(size, center, center, 0.033);
                let mut peak: f64 = 0.;
                for tick in 1..=150 {
                    let delta = chase.step(size, center, cursor, 0.033);
                    if tick < ticks {
                        assert!(delta.is_none());
                        assert_eq!(chase.stage, Some(Stage::Watch));
                    }
                    if tick == ticks {
                        assert_eq!(chase.stage, Some(Stage::Travel));
                        assert_eq!(chase.journey.unwrap().gait, name);
                    }
                    if let Some((dx, dy)) = delta {
                        assert!(dx > 0 && dy == 0);
                        center.0 += dx;
                        peak = peak.max(chase.speed);
                    }
                }
                assert!((peak - speed * size).abs() < 0.1);
                assert!(((cursor.0 - center.0) as f64 - gap).abs() < 3.6);
                assert!(chase.journey.is_none());
            }
        }
    }

    #[test]
    fn diagonal_steps_accumulate_subpixels_at_high_frame_rates() {
        for dt in [1. / 120., 1. / 60., 1. / 30.] {
            for (cursor, gait) in [
                ((100, 100), Gait::Walk),
                ((-150, 150), Gait::Trot),
                ((270, -180), Gait::Bike),
                ((-420, -300), Gait::Plane),
            ] {
                let mut chase = Chase::default();
                let mut center = (0, 0);
                chase.step(90., center, center, dt);
                let mut moved = false;
                for _ in 0..500 {
                    if let Some((dx, dy)) = chase.step(90., center, cursor, dt) {
                        assert_eq!(chase.journey.unwrap().gait, gait);
                        moved = true;
                        center.0 += dx;
                        center.1 += dy;
                    }
                }
                assert!(moved && chase.journey.is_none());
                let distance = ((cursor.0 - center.0) as f64).hypot((cursor.1 - center.1) as f64);
                assert!((distance - 71.8).abs() < 3.6);
            }
        }
    }

    #[test]
    fn reversal_lands_before_chasing_in_new_direction() {
        let mut chase = Chase::default();
        chase.step(180., (0, 0), (0, 0), 0.033);
        for _ in 0..22 {
            chase.step(180., (0, 0), (900, 0), 0.033);
        }
        assert!(chase.journey.unwrap().right);
        assert_eq!(chase.step(180., (0, 0), (-900, 0), 0.033), None);
        assert_eq!(chase.stage, Some(Stage::Land));
        for _ in 0..32 {
            chase.step(180., (0, 0), (-900, 0), 0.033);
        }
        assert!(chase.speed > 0. && !chase.journey.unwrap().right);
    }
}
