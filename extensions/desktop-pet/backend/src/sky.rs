use gtk::{cairo, glib};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Background {
    #[default]
    Transparent,
    Auto,
    Day,
    Night,
}

fn period(hour: i32) -> usize {
    match hour {
        5..=7 => 0,
        8..=16 => 1,
        17..=18 => 2,
        _ => 3,
    }
}

pub fn local_hour() -> i32 {
    glib::DateTime::now_local().map_or(12, |time| time.hour())
}

pub fn draw(ctx: &cairo::Context, mode: Background, hour: i32, size: i32) {
    let scene = match mode {
        Background::Transparent => return,
        Background::Auto => period(hour),
        Background::Day => 1,
        Background::Night => 3,
    };
    let [sky, horizon, far, hill, light] = [
        [0xb0b7e7, 0xffe0af, 0xd3a5ae, 0x968faa, 0xffedb8],
        [0x89d1ef, 0xfff8da, 0x92cfbc, 0x439787, 0xfff4c1],
        [0xb084bf, 0xffa66a, 0xdd7974, 0x653f69, 0xffdb85],
        [0x192550, 0x796ba7, 0x514f88, 0x353465, 0xfff3ca],
    ][scene];
    let rgb = |c: u32| {
        [
            (c >> 16) as f64 / 255.,
            ((c >> 8) & 255) as f64 / 255.,
            (c & 255) as f64 / 255.,
        ]
    };
    let fill = |c| {
        let [r, g, b] = rgb(c);
        ctx.set_source_rgb(r, g, b);
        let _ = ctx.fill();
    };
    let _ = ctx.save();
    let scale = f64::from(size) / 220.;
    ctx.scale(scale, scale);
    ctx.arc(110., 110., 107., 0., TAU);
    ctx.clip();
    let gradient = cairo::LinearGradient::new(0., 0., 0., 158.);
    for (pos, color) in [(0., sky), (1., horizon)] {
        let [r, g, b] = rgb(color);
        gradient.add_color_stop_rgb(pos, r, g, b);
    }
    let _ = ctx.set_source(&gradient);
    let _ = ctx.paint();
    let _ = ctx.save();
    ctx.arc(104., 28., 13., 0., TAU);
    if scene == 3 {
        ctx.clip_preserve();
        ctx.new_sub_path();
        ctx.arc(110., 24., 12., 0., TAU);
        ctx.set_fill_rule(cairo::FillRule::EvenOdd);
    }
    fill(light);
    let _ = ctx.restore();
    if scene == 3 {
        for (x, y) in [
            (32., 61.),
            (58., 28.),
            (78., 18.),
            (131., 22.),
            (153., 38.),
            (190., 66.),
            (204., 97.),
            (19., 113.),
        ] {
            ctx.move_to(x, y - 4.);
            for (dx, dy) in [
                (1., -1.),
                (4., 0.),
                (1., 1.),
                (0., 4.),
                (-1., 1.),
                (-4., 0.),
                (-1., -1.),
            ] {
                ctx.line_to(x + dx, y + dy);
            }
            fill(light);
        }
    } else {
        for (x, y) in [(36., 62.), (162., 46.), (202., 85.)] {
            for (dx, r) in [(-10., 6.), (0., 10.), (10., 7.)] {
                ctx.new_sub_path();
                ctx.arc(x + dx, y - r, r, 0., TAU);
            }
            fill(0xfff9ef);
        }
    }
    for (color, y, dy) in [(far, 125., -44.), (hill, 155., 34.)] {
        ctx.move_to(0., y);
        ctx.curve_to(75., y + dy, 135., y - dy, 220., y - 12.);
        ctx.line_to(220., 220.);
        ctx.line_to(0., 220.);
        fill(color);
    }
    let _ = ctx.restore();
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_boundaries() {
        assert_eq!(
            [4, 5, 7, 8, 16, 17, 18, 19, 23, 0].map(super::period),
            [3, 0, 0, 1, 1, 2, 2, 3, 3, 3]
        );
    }
}
