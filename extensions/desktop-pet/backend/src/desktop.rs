use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{fs, path::PathBuf};

#[derive(Default, Deserialize, Serialize, Debug, PartialEq)]
#[serde(default)]
struct Saved {
    visible: bool,
    position: Option<(i32, i32)>,
    coat: Option<usize>,
    chase: Option<bool>,
    background: Option<crate::sky::Background>,
    style: Option<usize>,
    size: Option<i32>,
    follow: Option<bool>,
    quiet: Option<bool>,
    alerts: Option<bool>,
}

#[derive(Default)]
pub struct Desktop {
    data: Saved,
    path: Option<PathBuf>,
    unsaved: bool,
}

impl Desktop {
    pub fn load() -> Self {
        let path = gtk::glib::user_config_dir().join("airoom/desktop-pet.json");
        Self::read(path)
    }

    fn read(path: PathBuf) -> Self {
        let data = fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self {
            data,
            path: Some(path),
            unsaved: false,
        }
    }

    pub fn visible(&self) -> bool {
        self.data.visible
    }
    pub fn position(&self) -> Option<(i32, i32)> {
        self.data.position
    }

    pub fn merge(&self, cfg: &mut Settings) {
        if let Some(coat) = self.data.coat.filter(|n| *n < 3) {
            cfg.coat = coat;
        }
        cfg.chase = self.data.chase.unwrap_or(cfg.chase);
        cfg.background = self.data.background.unwrap_or(cfg.background);
        cfg.style = self.data.style.filter(|n| *n < 3).unwrap_or(cfg.style);
        cfg.size = self
            .data
            .size
            .filter(|n| (90..=280).contains(n))
            .unwrap_or(cfg.size);
        cfg.follow = self.data.follow.unwrap_or(cfg.follow);
        cfg.quiet = self.data.quiet.unwrap_or(cfg.quiet);
        cfg.alerts = self.data.alerts.unwrap_or(cfg.alerts);
    }

    pub fn save(&mut self, visible: bool, pos: Option<(i32, i32)>, cfg: &Settings) {
        self.data = Saved {
            visible,
            position: pos.or(self.data.position),
            coat: Some(cfg.coat),
            chase: Some(cfg.chase),
            background: Some(cfg.background),
            style: Some(cfg.style),
            size: Some(cfg.size),
            follow: Some(cfg.follow),
            quiet: Some(cfg.quiet),
            alerts: Some(cfg.alerts),
        };
        if let Some(path) = &self.path {
            let write = || -> std::io::Result<()> {
                fs::create_dir_all(path.parent().unwrap())?;
                let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
                fs::write(&tmp, serde_json::to_vec(&self.data)?)?;
                fs::rename(tmp, path)
            };
            self.unsaved = write().is_err();
        }
    }

    pub fn status(&self, visible: bool, cfg: &Settings) -> Value {
        json!({
            "visible": visible, "coat": cfg.coat, "chase": cfg.chase, "unsaved": self.unsaved,
            "background": cfg.background, "size": cfg.size, "style": cfg.style, "follow": cfg.follow, "quiet": cfg.quiet,
            "alerts": cfg.alerts
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_once_and_preserve_menu_choices_during_sync() {
        let mut store = Desktop {
            data: serde_json::from_str(r#"{"coat":1,"chase":true,"style":7,"size":999}"#).unwrap(),
            ..Default::default()
        };
        let mut legacy = Settings {
            size: 137,
            style: 2,
            quiet: true,
            follow: false,
            alerts: false,
            ..Default::default()
        };
        store.merge(&mut legacy);
        assert_eq!(
            (legacy.coat, legacy.chase, legacy.style, legacy.size),
            (1, true, 2, 137)
        );
        store.save(false, None, &legacy);
        let mut next = Settings {
            mood: "busy".into(),
            notices: [3; 6],
            english: true,
            ..Default::default()
        };
        store.merge(&mut next);
        assert_eq!(
            next,
            Settings {
                mood: "busy".into(),
                notices: [3; 6],
                english: true,
                ..legacy
            }
        );
        assert_eq!(next.counts(), [0; 6]);
        assert!(!store.visible());
    }

    #[test]
    fn restart_and_explicit_hide() {
        let path = std::env::temp_dir().join(format!("airoom-pet-{}.json", std::process::id()));
        let mut store = Desktop::read(path.clone());
        let mut cfg = Settings {
            coat: 1,
            chase: true,
            ..Default::default()
        };
        store.save(true, Some((-120, 79)), &cfg);
        let mut store = Desktop::read(path.clone());
        assert!(store.visible());
        assert_eq!(store.position(), Some((-120, 79)));
        cfg = Settings::default();
        store.merge(&mut cfg);
        assert!(cfg.chase && cfg.coat == 1);
        store.save(false, None, &cfg);
        assert!(!Desktop::read(path.clone()).visible());
        fs::write(&path, b"{").unwrap();
        assert!(!Desktop::read(path.clone()).visible());
        fs::remove_file(path).unwrap();
    }
}
