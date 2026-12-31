use crate::{
    behavior::{pose, Animation, MOTION},
    settings::Settings,
};
use gtk::{cairo, gdk::prelude::*, gdk_pixbuf::PixbufLoader};
use serde_json::Value;
use std::collections::HashMap;

const ART: &str = include_str!("../../assets/kitten.json");
struct Layer {
    surface: cairo::ImageSurface,
    x: f64,
    y: f64,
}
struct Layers {
    parts: HashMap<String, Layer>,
    fur: crate::travel::Fur,
}

fn layers(cfg: &Settings) -> Result<Layers, String> {
    let art: Value = serde_json::from_str(ART).unwrap();
    let travel: Value = serde_json::from_str(include_str!("../../assets/travel.json")).unwrap();
    let style = &art["styles"][cfg.style];
    let mut result = HashMap::new();
    for (name, part) in style
        .as_object()
        .unwrap()
        .iter()
        .chain(art["effects"].as_object().unwrap())
        .chain(travel.as_object().unwrap())
    {
        if name == "defs" {
            continue;
        }
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 220" stroke-linecap="round" stroke-linejoin="round">{}{}{}</svg>"#,
            style["defs"].as_str().unwrap(),
            part.as_str().unwrap(),
            if name == "head" {
                art["details"][cfg.coat].as_str().unwrap()
            } else {
                ""
            }
        );
        for (idx, token) in art["tokens"].as_array().unwrap().iter().enumerate() {
            svg = svg.replace(
                &format!("@{}", token.as_str().unwrap()),
                art["colors"][cfg.coat][idx].as_str().unwrap(),
            );
        }
        let loader = PixbufLoader::with_type("svg").map_err(|e| format!("GTK SVG loader: {e}"))?;
        loader.set_size(440, 440);
        loader.write(svg.as_bytes()).map_err(|e| e.to_string())?;
        loader.close().map_err(|e| e.to_string())?;
        // Cache cropped, premultiplied surfaces so a tiny ear doesn't cost a full frame.
        let image = loader.pixbuf().ok_or("Missing SVG image")?;
        let (mut left, mut top, mut right, mut bottom) = (440, 440, 0, 0);
        let pixels = image.read_pixel_bytes();
        for (y, row) in pixels.chunks(image.rowstride() as usize).enumerate() {
            for (x, pixel) in row.chunks_exact(4).enumerate() {
                if pixel[3] != 0 {
                    left = left.min(x);
                    top = top.min(y);
                    right = right.max(x);
                    bottom = bottom.max(y);
                }
            }
        }
        if right < left {
            return Err(format!("Empty layer {name}"));
        }
        let surface = cairo::ImageSurface::create(
            cairo::Format::ARgb32,
            (right + 1 - left) as i32,
            (bottom + 1 - top) as i32,
        )
        .map_err(|e| e.to_string())?;
        let ctx = cairo::Context::new(&surface).map_err(|e| e.to_string())?;
        let (x, y) = (left as f64, top as f64);
        ctx.set_source_pixbuf(&image, -x, -y);
        ctx.paint().map_err(|e| e.to_string())?;
        result.insert(name.clone(), Layer { surface, x, y });
    }
    let coat = &art["colors"][cfg.coat];
    let (edge, outline) = [("#ce8042", 2.), ("#533329", 6.), ("#2b343a", 4.5)][cfg.style];
    Ok(Layers {
        parts: result,
        fur: crate::travel::Fur {
            edge: edge.parse().unwrap(),
            fill: coat[if cfg.style == 2 { 3 } else { 0 }]
                .as_str()
                .unwrap()
                .parse()
                .unwrap(),
            outline,
        },
    })
}

pub(crate) struct Pet {
    pub cfg: Settings,
    pub hour: i32,
    pub gaze: (f64, f64),
    pub animation: Animation,
    art: Layers,
    outgoing: Option<Layers>,
    pub carry: crate::carry::Carry,
    pub chase: crate::movement::Chase,
}

impl Pet {
    pub fn new(cfg: Settings) -> Result<Self, String> {
        let mut animation = Animation::default();
        animation.notify(cfg.counts(), cfg.quiet);
        Ok(Self {
            art: layers(&cfg)?,
            outgoing: None,
            carry: Default::default(),
            chase: Default::default(),
            cfg,
            hour: crate::sky::local_hour(),
            gaze: (0., 0.),
            animation,
        })
    }

    pub fn update(&mut self, cfg: Settings) -> Result<(), String> {
        if (self.cfg.style, self.cfg.coat) != (cfg.style, cfg.coat) {
            let next = layers(&cfg)?;
            let previous = std::mem::replace(&mut self.art, next);
            if self.cfg.coat != cfg.coat && !cfg.quiet && !self.animation.leaving() {
                self.outgoing = Some(previous);
                self.animation.play("depart");
            }
        }
        self.animation.notify(cfg.counts(), cfg.quiet);
        self.cfg = cfg;
        if !self.tracks() {
            self.gaze = (0., 0.);
        }
        Ok(())
    }

    pub fn tracks(&self) -> bool {
        self.cfg.follow && !self.cfg.quiet
    }

    pub fn tick(&mut self) -> bool {
        self.carry.tick(self.cfg.size);
        self.animation.pause(self.carry.active() && !self.cfg.quiet);
        let redraw = self.animation.tick(self.cfg.quiet);
        if !self.animation.switching() {
            self.outgoing = None;
        }
        redraw
    }

    pub fn draw(&self, ctx: &cairo::Context) {
        ctx.set_operator(cairo::Operator::Source);
        ctx.set_source_rgba(0., 0., 0., 0.);
        let _ = ctx.paint();
        ctx.set_operator(cairo::Operator::Over);
        crate::sky::draw(ctx, self.cfg.background, self.hour, self.cfg.size);
        let frame = if self.carry.active() && !self.cfg.quiet {
            ("carry", self.carry.phase(), self.carry.phase())
        } else {
            self.animation
                .frame(self.cfg.quiet, self.cfg.mood == "busy")
        };
        self.draw_frame(ctx, frame);
    }

    fn draw_frame(&self, ctx: &cairo::Context, (action, time, phase): (&str, f64, f64)) {
        let _ = ctx.save();
        let scale = self.cfg.size as f64 / 220.;
        ctx.scale(scale, scale);
        let clip = &MOTION.clips[action];
        let rest = &MOTION.clips["rest"];
        let expression = clip
            .expression
            .iter()
            .rev()
            .find(|(t, _)| phase >= *t)
            .map_or("eyes", |(_, name)| name.as_str());
        let paint = |name: &str, alpha: f64| {
            ctx.scale(0.5, 0.5);
            let art = if action == "depart" || (action == "carry" && self.animation.leaving()) {
                self.outgoing.as_ref().unwrap_or(&self.art)
            } else {
                &self.art
            };
            let layer = &art.parts[name];
            let _ = ctx.set_source_surface(&layer.surface, layer.x, layer.y);
            ctx.rectangle(
                layer.x - 1.,
                layer.y - 1.,
                layer.surface.width() as f64 + 2.,
                layer.surface.height() as f64 + 2.,
            );
            ctx.clip();
            let _ = ctx.paint_with_alpha(alpha);
        };
        let journey = self
            .chase
            .journey
            .filter(|_| self.animation.can_walk() && !self.cfg.quiet);
        if let Some(j) = journey {
            crate::travel::draw(ctx, &self.art.fur, paint, j, time, self.gaze);
        } else {
            for (part, cx, cy) in &MOTION.parts {
                if part == "/" {
                    let _ = ctx.restore();
                    continue;
                }
                let arm = match part.as_str() {
                    "armL" => Some(("handL", -10.)),
                    "armR" => Some(("handR", 10.)),
                    _ => None,
                };
                let joint = arm.map_or(part.as_str(), |(hand, _)| hand);
                let track = clip.tracks.get(joint);
                if track.is_none() && !MOTION.base.contains(part) {
                    continue;
                }
                let mut transform = match track {
                    Some(keys) => pose(keys, phase),
                    None => rest
                        .tracks
                        .get(part)
                        .map_or([0., 0., 0., 1., 1., 1.], |keys| {
                            pose(keys, time % rest.duration)
                        }),
                };
                if action == "carry" {
                    self.carry
                        .pose(joint, &mut transform, MOTION.base.contains(part));
                }
                let [mut x, mut y, mut angle, sx, mut sy, alpha] = transform;
                if alpha <= 0. {
                    continue;
                }
                if let Some((_, shoulder)) = arm {
                    let (dx, dy) = (shoulder - x, -24. - y);
                    angle = dx.atan2(-dy).to_degrees();
                    sy = dx.hypot(dy).max(1.) / 36.;
                }
                let mut name = part.as_str();
                if part == "eyes" {
                    name = expression;
                    if expression == "eyes" {
                        if track.is_none() {
                            x += self.gaze.0;
                            y += self.gaze.1;
                        }
                        let blink = ((time % 4.3 - 4.14) / 0.1).abs().min(1.);
                        sy *= 0.08 + 0.92 * blink;
                    }
                }
                let offset = if self.cfg.style == 2
                    && matches!(part.as_str(), "eyes" | "mouth" | "worry" | "fish")
                {
                    7.
                } else {
                    0.
                };
                if offset > 0. && !matches!(name, "eyes" | "smile" | "wink") {
                    y -= offset;
                }
                let _ = ctx.save();
                ctx.translate(cx + x, cy + y);
                ctx.rotate(angle.to_radians());
                ctx.scale(sx, sy);
                ctx.translate(-cx, -cy);
                if MOTION.groups.contains(part) {
                    continue;
                }
                paint(name, alpha);
                let _ = ctx.restore();
            }
        }
        if journey.is_some() && self.cfg.mood == "busy" {
            let _ = ctx.save();
            ctx.translate(-8., -44.);
            ctx.scale(0.42, 0.42);
            paint("laptop", 1.);
            let _ = ctx.restore();
        }
        if let Some(badge) = self.animation.badge().filter(|&badge| badge != action) {
            if MOTION.notices.iter().any(|name| name == action) {
                ctx.translate(-158., -5.);
            }
            paint(badge, 1.);
        }
        let _ = ctx.restore();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_clip_renders_and_uses_sorted_keyframes() {
        let pet = Pet::new(Settings::default()).unwrap();
        let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 180, 180).unwrap();
        for (name, clip) in &MOTION.clips {
            for (part, keys) in &clip.tracks {
                assert!(MOTION.parts.iter().any(|(id, _, _)| id == part));
                assert!(keys.windows(2).all(|v| v[0][0] < v[1][0]));
            }
            for n in 0..30 {
                let ctx = cairo::Context::new(&surface).unwrap();
                pet.draw_frame(&ctx, (name, 0., clip.duration * n as f64 / 30.));
                ctx.status().unwrap();
            }
        }
    }

    #[test]
    fn signs_replace_matching_badges_and_leave_other_badges_visible() {
        let pet = Pet::new(Settings {
            mood: "waiting".into(),
            size: 220,
            ..Settings::default()
        })
        .unwrap();
        let plain = Pet::new(Settings {
            size: 220,
            ..Settings::default()
        })
        .unwrap();
        let render = |pet: &Pet, name: &str| {
            let mut surface = cairo::ImageSurface::create(cairo::Format::ARgb32, 220, 220).unwrap();
            pet.draw_frame(&cairo::Context::new(&surface).unwrap(), (name, 1., 1.));
            let pixels = surface.data().unwrap().to_vec();
            pixels
        };
        for name in &MOTION.notices {
            let image = render(&pet, name);
            let reference = render(&plain, name);
            assert_eq!(image == reference, name == "waiting");
            for y in 10..50 {
                let start = (y * 220 + 158) * 4;
                assert_eq!(image[start..start + 200], reference[start..start + 200]);
            }
            if name != "waiting" {
                assert_eq!(image[(29 * 220 + 30) * 4 + 3], 255);
            }
        }
    }

    #[test]
    fn all_styles_render_with_alert_during_play() {
        for style in 0..3 {
            for coat in 0..3 {
                let cfg = Settings {
                    style,
                    coat,
                    size: 220,
                    mood: "waiting".into(),
                    ..Settings::default()
                };
                let mut pet = Pet::new(cfg).unwrap();
                let mut surface =
                    cairo::ImageSurface::create(cairo::Format::ARgb32, 220, 220).unwrap();
                for a in ["heart", "fish", "sleep", "toy", ""] {
                    pet.animation.play(a);
                    pet.draw(&cairo::Context::new(&surface).unwrap());
                    let data = surface.data().unwrap();
                    assert_eq!(data[3], 0);
                    for (x, y) in [(104, 82), (188, 34)] {
                        assert_eq!(data[(y * 220 + x) * 4 + 3], 255);
                    }
                }
            }
        }
    }
}
