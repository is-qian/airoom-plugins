use crate::movement::{Gait, Journey};
use gtk::cairo::Context;
use std::f64::consts::{PI, TAU};

fn ease(x: f64) -> f64 {
    let t = x.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn mix(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

// The planted foot moves back by exactly the distance the cat travels.
fn step(distance: f64, stride: f64, phase: f64, lift: f64) -> (f64, f64) {
    let p = (distance / stride + phase).fract();
    if p < 0.5 {
        ((p - 0.25) * stride, 0.)
    } else {
        let t = 2. * p - 1.;
        (
            (0.25 + t * 0.5 - ease(t)) * stride,
            lift * (PI * t).sin().powi(2),
        )
    }
}

pub fn draw(ctx: &Context, paint: impl Fn(&str, f64), j: Journey, time: f64, gaze: (f64, f64)) {
    let _ = ctx.save();
    if j.right {
        ctx.translate(208., 0.);
        ctx.scale(-1., 1.);
    }
    let place = |name: &str,
                 (cx, cy): (f64, f64),
                 (x, y): (f64, f64),
                 angle: f64,
                 sx: f64,
                 sy: f64,
                 alpha: f64| {
        if alpha <= 0. || sx.abs() < 0.001 || sy.abs() < 0.001 {
            return;
        }
        let _ = ctx.save();
        ctx.translate(x, y);
        ctx.rotate(angle.to_radians());
        ctx.scale(sx, sy);
        ctx.translate(-cx, -cy);
        paint(name, alpha);
        let _ = ctx.restore();
    };
    let bike = j.gait == Gait::Bike;
    let flying = j.gait == Gait::Plane;
    let running = j.gait == Gait::Trot;
    let prep = ease(j.anticipation);
    let land = j.landing;
    let turn = ease(j.anticipation * 1.5) * (1. - ease(land * 1.4));
    let mount = (ease((j.anticipation - 0.55) / 0.45) * 0.62 + 0.38 * ease(j.progress))
        * (1. - ease(land * 1.6));
    let crouch = (prep * PI).sin() + 0.84 * ((land * PI).sin().max(0.)).powi(3);
    let bounce = (land * TAU).sin();
    let d = j.distance;
    let stride = if running { 108. } else { 86. };
    let cycle = d * TAU / stride;
    let spin = -d / 28.;
    let crank = spin * 0.57;
    let wave = (d / 77.).sin();
    let bob = match j.gait {
        Gait::Walk => 4. * cycle.sin().powi(2),
        Gait::Trot => 10. * cycle.sin().powi(2),
        Gait::Bike => 2. * (crank * 2.).sin(),
        Gait::Plane => 6. * wave,
    };
    let sky = if flying { mount } else { 0. };
    place(
        "shadow",
        (105., 195.),
        (105., 197.),
        0.,
        1. - sky * 0.5,
        1. - sky * 0.6,
        1. - sky * 0.76,
    );
    let _ = ctx.save();
    ctx.translate(
        104. + if j.right { 10. * sky } else { 0. },
        145. - sky * (11. + bob),
    );
    ctx.rotate((sky * (2. + wave * 3.5 - 6. * j.incline) - bounce * 3.).to_radians());
    ctx.translate(-104., -145.);
    let prop = |name: &str, anchor: (f64, f64), angle: f64| {
        place(
            name,
            anchor,
            (anchor.0, anchor.1 + (1. - mount) * 20.),
            angle,
            mount,
            mount,
            mount.min(1.),
        )
    };
    if flying {
        prop("planeBack", (108., 141.), 0.);
        place(
            "breeze",
            (189., 79.),
            (174. + 4. * (d / 19.).cos(), 79. + 4. * wave),
            0.,
            1.,
            1.,
            sky,
        );
    }
    let (body_x, body_y, scale_x, scale_y, face_x, face_y, head) = match j.gait {
        Gait::Bike => (122., 135. - bob, 0.67, 0.74, 94., 78. - bob, 0.73),
        Gait::Plane => (111., 158., 0.76, 0.83, 95., 94., 0.75),
        _ => (119., 180. - bob, 1.05, 0.95, 78., 106. - 0.72 * bob, 0.81),
    };
    let bx = mix(104., body_x, mount);
    let by = mix(194., body_y, mount);
    let tail_side = if j.right { 2. * turn - 1. } else { 1. };
    let wag = match j.gait {
        Gait::Bike => crank.sin(),
        Gait::Plane => wave,
        _ => (cycle - 0.7).sin(),
    };
    place(
        "tail",
        (139., 177.),
        (104. + tail_side * (35. + mount * 5.), by - 17.),
        tail_side * ((-18. - wag * 16.) * mount - 20. * crouch),
        tail_side * (1. - 0.29 * mount),
        1. - 0.15 * mount,
        1.,
    );
    if bike || flying {
        place(
            "ribbon",
            (111., 117.),
            (116., if bike { 103. } else { 116. }),
            wag * 10.,
            mount,
            mount,
            mount,
        );
    }
    let paw = |x: f64, y: f64, s: f64, angle: f64, alpha: f64| {
        place("handL", (81., 179.), (x, y), angle, s, s * 0.88, alpha);
    };
    let leg = |x: f64, y: f64, hip: f64, top: f64, s: f64| {
        let dx = hip - x;
        let dy = y - top;
        place(
            "limb",
            (81., 179.),
            (x, y),
            dx.atan2(dy).to_degrees(),
            s,
            dx.hypot(dy) / 30.,
            ease(mount * 2.),
        );
    };
    let foot = |i: usize| {
        let base = [80., 144., 73., 137.][i];
        let phase = [
            0.,
            if running { 0.5 } else { 0.29 },
            0.5,
            if running { 0. } else { 0.79 },
        ][i];
        let (dx, h) = step(d, stride, phase, if running { 25. } else { 17. });
        let near = i >= 2;
        let from = if i % 2 == 0 { 81. } else { 126. };
        let x = mix(from, base + dx, mount);
        let y = mix(179., if near { 188. - h } else { 184. - h }, mount);
        let hip = if i % 2 == 0 { 88. } else { 143. };
        leg(
            x,
            y,
            mix(from, hip, mount),
            mix(155., 148. - bob, mount),
            0.64,
        );
        paw(
            x,
            y,
            1. - 0.27 * mount,
            dx * 0.36 * mount,
            if near { 1. } else { mount },
        );
    };
    if !(bike || flying) {
        foot(0);
        foot(1);
    }
    place(
        "body",
        (104., 194.),
        (bx, by),
        0.,
        mix(1., scale_x, mount),
        mix(1., scale_y, mount),
        1.,
    );
    if !(bike || flying) {
        foot(3);
        foot(2);
    }
    if bike {
        for x in [50., 162.] {
            place(
                "wheel",
                (50., 170.),
                (mix(105., x, mount), 170. + (1. - mount) * 22.),
                spin.to_degrees(),
                mount,
                mount,
                mount,
            );
        }
        prop("cycle", (105., 192.), 0.);
        prop("crank", (109., 170.), crank.to_degrees());
        let (px, py) = (109. + 15. * crank.cos(), 170. + 15. * crank.sin());
        let foot_x = mix(109., px, mount);
        let foot_y = mix(190., py, mount);
        paw(
            mix(109., 218. - px, mount),
            mix(190., 340. - py, mount),
            0.54 * mount,
            0.,
            mount,
        );
        leg(
            foot_x,
            foot_y,
            mix(109., 131., mount),
            mix(172., 124., mount),
            0.63 * mount,
        );
        paw(foot_x, foot_y, 0.69 * mount, 8. * crank.sin(), mount);
    }
    if flying {
        prop("plane", (104., 166.), 0.);
    }
    let _ = ctx.save();
    let tilt = if bike {
        3. * crank.sin()
    } else if flying {
        5. * wave
    } else {
        5. * cycle.sin()
    };
    let zoom = mix(1., head, mount);
    ctx.translate(
        mix(104., face_x, mount) - 6. * crouch,
        mix(94., face_y, mount) + crouch * 9. + bounce * 4.,
    );
    ctx.rotate((mount * (tilt - 4.) - 8. * crouch).to_radians());
    ctx.scale(
        if j.right { -zoom } else { zoom },
        zoom * (1. - 0.05 * crouch),
    );
    ctx.translate(-104., -94.);
    let sign = if j.right { -1. } else { 1. };
    for (name, cx, side) in [("earL", 57., -1.), ("earR", 150., 1.)] {
        place(
            name,
            (cx, 61.),
            (cx, 61.),
            sign * mount * (if flying { 22. } else { 9. } + 7. * wag) + side * 18. * crouch,
            1.,
            1.,
            1.,
        );
    }
    place("head", (104., 94.), (104., 94.), 0., 1., 1., 1.);
    let blink = ((time % 4.3 - 4.14) / 0.1).abs().clamp(0.08, 1.);
    let smile = land > 0.35 && land < 0.77;
    place(
        if smile { "smile" } else { "eyes" },
        (103., 94.),
        (103. + gaze.0, 94. + gaze.1),
        0.,
        1.,
        if smile { 1. } else { blink },
        1.,
    );
    let _ = ctx.restore();
    if bike || flying {
        for (i, x) in [81., 126.].into_iter().enumerate() {
            let (tx, ty) = if bike {
                ([59., 81.][i], 120.)
            } else {
                ([67., 115.][i], 138.)
            };

            let px = mix(x, tx, mount);
            let py = mix(179., ty, mount);
            leg(
                px,
                py,
                mix(x, 93. + i as f64 * 19., mount),
                mix(155., ty - 13., mount),
                0.64,
            );
            paw(px, py, 1. - 0.39 * mount, 0., 1.);
        }
    }
    let _ = ctx.restore();
    if land > 0. || running || bike {
        let p = if land > 0. { land } else { (d / 90.).fract() };
        place(
            "puff",
            (180., 180.),
            (164. + 28. * p, 188. - 11. * p),
            -10.,
            0.3 + p * 0.46,
            0.3 + p * 0.46,
            (PI * p).sin() * if land > 0. { 0.9 } else { 0.64 * mount },
        );
    }
    let _ = ctx.restore();
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn foot_stays_planted_then_lifts_and_returns_smoothly() {
        for stride in [86., 108.] {
            for d in [0., 0.125, 0.25, 0.375, 0.5] {
                let (x, h) = step(d * stride, stride, 0., 20.);
                assert!((x - d * stride + stride / 4.).abs() < 1e-9);
                assert_eq!(h, 0.);
            }
            assert_eq!(step(0., stride, 0.75, 20.).1, 20.);
            assert_eq!(step(0., stride, 0., 20.), step(stride, stride, 0., 20.));
        }
    }
}
