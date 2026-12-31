use crate::behavior::{Counts, MOTION};
use serde_json::Value;

#[derive(Debug, PartialEq, Clone)]
pub(crate) struct Settings {
    pub(crate) background: crate::sky::Background,
    pub(crate) style: usize,
    pub(crate) coat: usize,
    pub(crate) size: i32,
    pub(crate) mood: String,
    pub(crate) follow: bool,
    pub(crate) chase: bool,
    pub(crate) quiet: bool,
    pub(crate) alerts: bool,
    pub(crate) notices: Counts,
    pub(crate) english: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            background: Default::default(),
            style: 0,
            coat: 0,
            size: 180,
            mood: "idle".into(),
            follow: true,
            quiet: false,
            chase: false,
            alerts: true,
            notices: [0; 6],
            english: false,
        }
    }
}
impl Settings {
    pub fn counts(&self) -> Counts {
        if !self.alerts {
            return [0; 6];
        }
        let mut counts = self.notices;
        if self.mood == "waiting" {
            counts[0] = counts[0].max(1);
        }
        counts
    }

    fn parse(p: &Value) -> Result<Self, String> {
        let number = |key: &str, default: u64, min: u64, max: u64| {
            p.get(key)
                .map_or(Some(default), Value::as_u64)
                .filter(|n| (min..=max).contains(n))
                .ok_or_else(|| format!("Invalid {key}"))
        };
        let flag = |key: &str, default| {
            p.get(key)
                .map_or(Some(default), Value::as_bool)
                .ok_or_else(|| format!("Invalid {key}"))
        };
        let mood = p["mood"]
            .as_str()
            .filter(|s| matches!(*s, "idle" | "busy" | "waiting"))
            .ok_or("Invalid mood")?;
        let mut notices = [0; 6];
        if let Some(input) = p.get("notices") {
            let map = input.as_object().ok_or("Invalid notices")?;
            for (i, key) in MOTION.notices.iter().enumerate() {
                if let Some(count) = map.get(key) {
                    notices[i] = count
                        .as_u64()
                        .and_then(|v| v.try_into().ok())
                        .ok_or("Invalid notice count")?;
                }
            }
        }
        Ok(Self {
            notices,
            background: p
                .get("background")
                .map(|v| serde_json::from_value(v.clone()))
                .transpose()
                .map_err(|_| "Invalid background")?
                .unwrap_or_default(),
            style: number("style", 0, 0, 2)? as usize,
            coat: number("coat", 0, 0, 2)? as usize,
            size: number("size", 180, 90, 280)? as i32,
            mood: mood.into(),
            follow: flag("follow", true)?,
            chase: flag("chase", false)?,
            quiet: flag("quiet", false)?,
            alerts: flag("alerts", true)?,
            english: flag("english", false)?,
        })
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Command {
    Show(Option<Settings>),
    Restore(Settings),
    Sync(Settings),
    Pick(usize),
    Chase(bool),
    Hide,
    Status,
    Update(Settings),
    Play(String),
}

pub(crate) fn parse(method: &str, params: &Value) -> Result<Command, String> {
    if method != "query" {
        return Err("Unsupported method".into());
    }
    match params["action"].as_str() {
        Some("show") => Ok(Command::Show(
            params
                .get("mood")
                .map(|_| Settings::parse(params))
                .transpose()?,
        )),
        Some("restore") => Ok(Command::Restore(Settings::parse(params)?)),
        Some("sync") => Ok(Command::Sync(Settings::parse(params)?)),
        Some("pick") => Ok(Command::Pick(
            params["coat"]
                .as_u64()
                .filter(|n| *n < 3)
                .ok_or("Invalid coat")? as usize,
        )),
        Some("chase") => Ok(Command::Chase(
            params["chase"].as_bool().ok_or("Invalid chase")?,
        )),
        Some("hide") => Ok(Command::Hide),
        Some("status") => Ok(Command::Status),
        Some("update") => Ok(Command::Update(Settings::parse(params)?)),
        Some(action)
            if MOTION.clips.contains_key(action)
                && !matches!(action, "rest" | "busy" | "carry" | "depart" | "arrive") =>
        {
            Ok(Command::Play(action.into()))
        }
        _ => Err("Unknown action".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn only_known_commands_and_settings() {
        assert!(parse("agent", &json!({"action":"show"})).is_err());
        for (k, v) in [
            ("coat", json!(3)),
            ("style", json!(-1)),
            ("background", json!("invalid")),
            ("size", json!(89)),
            ("size", json!(281)),
            ("quiet", json!(1)),
            ("notices", json!({"dm": -1})),
            ("notices", json!("error")),
            ("mood", json!("test")),
        ] {
            let mut p = json!({"action":"update","mood":"idle"});
            p[k] = v;
            assert!(parse("query", &p).is_err());
        }
        assert!(parse(
            "query",
            &json!({"action":"update","coat":2,"mood":"waiting"})
        )
        .is_ok());
        assert_eq!(
            parse("query", &json!({"action":"toy"})),
            Ok(Command::Play("toy".into()))
        );
    }
}
