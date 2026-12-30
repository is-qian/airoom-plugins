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
        if let Some(chase) = self.data.chase {
            cfg.chase = chase;
        }
    }

    pub fn save(&mut self, visible: bool, pos: Option<(i32, i32)>, cfg: &Settings) {
        self.data = Saved {
            visible,
            position: pos.or(self.data.position),
            coat: Some(cfg.coat),
            chase: Some(cfg.chase),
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
        json!({"visible": visible, "coat": cfg.coat, "chase": cfg.chase, "unsaved": self.unsaved})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
