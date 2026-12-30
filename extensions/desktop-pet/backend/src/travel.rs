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

struct Step {
    x: f64,
    height: f64,
    curl: f64,
    load: f64,
}

// Stance cancels the distance travelled. During swing the wrist folds before the paw reaches forward.
fn step(distance: f64, stride: f64, phase: f64, stance: f64, lift: f64) -> Step {
    let p = (distance / stride + phase).rem_euclid(1.);
    let t = ((p - stance) / (1. - stance)).max(0.);
    let arc = (PI * t).sin().powi(2);
    Step {
        x: (p - stance / 2. - ease(t)) * stride,
        height: lift * arc * (1. + 0.17 * (PI * t).cos()),
        curl: -23. * (TAU * t).sin() * (PI * t).sin(),
        load: if p < stance {
            (PI * (p / stance).sqrt()).sin().powi(2)
        } else {
            0.
        },
    }
}

pub struct Fur {
    pub edge: gtk::gdk::RGBA,
    pub fill: gtk::gdk::RGBA,
    pub outline: f64,
}

impl Fur {
    fn leg(
        &self,
        ctx: &Context,
        (x, y): (f64, f64),
        (hip, top): (f64, f64),
        bend: f64,
        width: f64,
        alpha: f64,
    ) {
        if width < 0.1 || alpha <= 0. {
            return;
        }
        let _ = ctx.save();
        ctx.set_line_cap(gtk::cairo::LineCap::Round);
        let mid = 0.5 * (top + y);
        ctx.move_to(hip, top);
        ctx.curve_to(hip + bend, mid, x + bend * 0.55, mid, x, y);
        for (color, w) in [(self.edge, width + self.outline), (self.fill, width)] {
            ctx.set_source_rgba(color.red(), color.green(), color.blue(), alpha);
            ctx.set_line_width(w);
            let _ = ctx.stroke_preserve();
        }
        ctx.new_path();
        let _ = ctx.restore();
    }
}

pub fn draw(
    ctx: &Context,
    fur: &Fur,
    paint: impl Fn(&str, f64),
    j: Journey,
    time: f64,
    gaze: (f64, f64),
) {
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
    let stride = if running { 112. } else { 80. };
    let cycle = d * TAU / stride;
    let spin = -d / 28.;
    let crank = spin * 0.57;
    let wave = (d / 77.).sin();
    let bob = match j.gait {
        Gait::Walk => 3.2 * (cycle - 0.65).sin().powi(2),
        Gait::Trot => 9. * (cycle - 1.25).sin().powi(2),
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
    let foot = |i: usize| {
        let front = matches!(i, 0 | 2);
        let near = i >= 2;
        let phase = if running {
            [0., 0.48, 0.5, 0.98]
        } else {
            [0., 0.24, 0.5, 0.74]
        };
        let stance = if running { 0.42 } else { 0.61 };
        let lift = if running { 23. } else { 15. };
        let f = step(
            d,
            stride,
            phase[i],
            stance,
            if front { lift } else { lift * 0.88 },
        );
        let from = if front { 81. } else { 126. };
        let x = mix(from, [80., 144., 73., 137.][i] + f.x, mount);
        let ground = if near { 200. } else { 196. };
        let press = f.load * mount;
        let sy = mix(1., 0.62, mount) - 0.08 * press;
        let y = mix(198., ground - f.height, mount) - 19. * sy;
        let hip = mix(from, if front { 88. } else { 143. }, mount);
        let top = mix(155., 148. - bob, mount);
        let fold = (if front { 1. } else { -1. }) * (6. + f.height * 0.66 + 4. * f.load);
        let alpha = if near { 1. } else { mount };
        fur.leg(
            ctx,
            (x, y),
            (hip, top),
            fold * mount,
            16.,
            alpha * ease(mount * 2.),
        );
        place(
            if front { "handL" } else { "footL" },
            (81., 179.),
            (x, y),
            f.curl * mount,
            1. - 0.24 * mount + 0.08 * press,
            sy,
            alpha,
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
        if bike || flying {
            0.
        } else {
            mount * 2.6 * (cycle - 0.3).sin()
        },
        mix(1., scale_x, mount),
        mix(1., scale_y, mount),
        1.,
    );
    if !(bike || flying) {
        foot(3);
        foot(2);
    }
    if bike {
        let pedal = |side: f64| {
            let x = 109. + side * 15. * mount * crank.cos();
            let y = 170. + (1. - mount) * 20. + side * 15. * mount * crank.sin();
            let near = side > 0.;
            let hip = mix(109., if near { 131. } else { 123. }, mount);
            let top = mix(172., 124. - bob, mount);
            let flex = (1. - side * crank.sin()) * 0.5;
            fur.leg(
                ctx,
                (x, y),
                (hip, top),
                -(9. + 21. * flex) * mount,
                14. * mount,
                mount,
            );
            paw(
                x,
                y,
                if near { 0.69 * mount } else { 0.56 * mount },
                side * 18. * (crank + 0.48).cos(),
                mount,
            );
        };
        pedal(-1.);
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
        pedal(1.);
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
            let pulse = if bike {
                (crank + i as f64 * PI).sin()
            } else {
                wave
            };
            fur.leg(
                ctx,
                (px, py),
                (
                    mix(x, 93. + i as f64 * 19., mount),
                    mix(155., ty - 13. - bob * 0.55, mount),
                ),
                8. + 3. * pulse,
                15.,
                ease(mount * 2.),
            );
            paw(px, py, 1. - 0.39 * mount, mount * (pulse * 8. - 7.), 1.);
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
    fn planted_feet_hold_the_ground_and_swing_without_a_jump() {
        for (stride, stance) in [(80., 0.61), (112., 0.42)] {
            let sample = |p| step(p * stride, stride, 0., stance, 20.);
            for d in [0., 0.125, 0.25, 0.375] {
                let f = sample(d);
                assert!((f.x - (d - stance / 2.) * stride).abs() < 1e-9);
                assert_eq!(f.height, 0.);
                assert_eq!(f.curl, 0.);
            }
            assert!((sample((1. + stance) / 2.).height - 20.).abs() < 1e-9);
            assert!(sample(stance + (1. - stance) * 0.25).curl < 0.);
            assert!(sample(stance + (1. - stance) * 0.75).curl > 0.);
            for p in [stance, 1.] {
                let (a, b) = (sample(p - 1e-6), sample(p + 1e-6));
                assert!((a.x - b.x).abs() < 0.001 && (a.height - b.height).abs() < 0.001);
            }
        }
    }
}
