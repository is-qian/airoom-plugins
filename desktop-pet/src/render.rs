use crate::Settings;
use gtk::{
    cairo,
    gdk::prelude::*,
    gdk_pixbuf::{Pixbuf, PixbufLoader},
};
use serde_json::Value;
use std::{collections::HashMap, time::Instant};

const ART: &str = include_str!("../../ui/src/roomies/kitten.json");
type Layers = HashMap<String, Pixbuf>;

fn layers(cfg: &Settings) -> Result<Layers, String> {
    let art: Value = serde_json::from_str(ART).unwrap();
    let style = &art["styles"][cfg.style];
    let mut result = Layers::new();
    for (name, part) in style
        .as_object()
        .unwrap()
        .iter()
        .chain(art["effects"].as_object().unwrap())
    {
        if name == "defs" {
            continue;
        }
        let mut svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 220 220" stroke-linecap="round" stroke-linejoin="round">{}{}</svg>"#,
            style["defs"].as_str().unwrap(),
            part.as_str().unwrap()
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
        result.insert(name.clone(), loader.pixbuf().ok_or("Missing SVG image")?);
    }
    Ok(result)
}

pub struct Pet {
    pub cfg: Settings,
    pub gaze: (f64, f64),
    art: Layers,
    born: Instant,
    played: Instant,
    action: String,
}

impl Pet {
    pub fn new(cfg: Settings) -> Result<Self, String> {
        Ok(Self {
            art: layers(&cfg)?,
            cfg,
            gaze: (0., 0.),
            born: Instant::now(),
            played: Instant::now(),
            action: String::new(),
        })
    }

    pub fn update(&mut self, cfg: Settings) -> Result<(), String> {
        if (self.cfg.style, self.cfg.coat) != (cfg.style, cfg.coat) {
            self.art = layers(&cfg)?;
        }
        self.cfg = cfg;
        if !self.tracks() {
            self.gaze = (0., 0.);
        }
        Ok(())
    }

    pub fn tracks(&self) -> bool {
        self.cfg.follow && !self.cfg.quiet
    }

    pub fn play(&mut self, action: &str) {
        self.action = action.into();
        self.played = Instant::now();
    }

    pub fn tick(&mut self) -> bool {
        if !self.action.is_empty()
            && self.played.elapsed().as_secs_f64() >= if self.action == "sleep" { 12. } else { 2.1 }
        {
            self.play("");
            return true;
        }
        !self.cfg.quiet
    }

    pub fn draw(&self, ctx: &cairo::Context) {
        ctx.set_operator(cairo::Operator::Source);
        ctx.set_source_rgba(0., 0., 0., 0.);
        let _ = ctx.paint();
        ctx.set_operator(cairo::Operator::Over);
        let scale = self.cfg.size as f64 / 440.;
        ctx.scale(scale, scale);
        let paint = |id: &str, x: f64, y: f64| {
            ctx.set_source_pixbuf(&self.art[id], x * 2., y * 2.);
            let _ = ctx.paint();
        };
        let t = if self.cfg.quiet {
            0.
        } else {
            self.born.elapsed().as_secs_f64()
        };
        let phase = if self.cfg.quiet {
            0.
        } else {
            self.played.elapsed().as_secs_f64()
        };
        let bob = (t * 2.5).sin() * 2.;
        let action = self.action.as_str();
        let nap = action == "sleep";
        let busy = self.cfg.mood == "busy" && action.is_empty();
        let pat = action == "heart";
        let lean = if pat { (phase * 6.).sin() * 5. } else { 0. };
        let y = if nap { 12. + bob } else { bob };
        paint("tail", 0., (t * 3.).sin() * 5.);
        paint("body", 0., 0.);
        paint(
            "paw",
            0.,
            match action {
                "toy" => -16. * (phase * 5.).sin().abs(),
                _ if busy => -7. * (t * 6.).sin().abs(),
                _ => 0.,
            },
        );
        paint("head", lean, y);
        if nap || pat || t % 4.3 > 4.13 {
            paint("smile", lean, y);
        } else {
            paint("eyes", lean + self.gaze.0, y + self.gaze.1);
        }
        match action {
            "fish" => paint(action, 0., y),
            "heart" | "sleep" => paint(action, 0., bob),
            "toy" => paint(
                action,
                35. * (phase * 4.).sin(),
                -32. * (phase * 5.).sin().abs(),
            ),
            _ if busy => paint("busy", 0., bob),
            _ => (),
        }
        if self.cfg.alerts && self.cfg.mood == "waiting" {
            paint("waiting", 0., 0.);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                    pet.play(a);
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
