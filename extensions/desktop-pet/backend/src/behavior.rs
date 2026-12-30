use serde::Deserialize;
use std::{collections::HashMap, sync::LazyLock, time::Instant};

#[derive(Deserialize)]
pub(crate) struct Clip {
    pub duration: f64,
    pub expression: Vec<(f64, String)>,
    pub tracks: HashMap<String, Vec<Vec<f64>>>,
}

#[derive(Deserialize)]
pub(crate) struct Motion {
    pub parts: Vec<(String, f64, f64)>,
    pub base: Vec<String>,
    pub groups: Vec<String>,
    pub notices: [String; 6],
    pub clips: HashMap<String, Clip>,
}

pub(crate) static MOTION: LazyLock<Motion> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../assets/motion.json")).unwrap());
pub(crate) type Counts = [u32; 6];

pub(crate) fn pose(track: &[Vec<f64>], time: f64) -> [f64; 6] {
    fn values(row: &[f64]) -> [f64; 6] {
        let mut v = [0., 0., 0., 1., 1., 1.];
        v[..row.len() - 1].copy_from_slice(&row[1..]);
        if row.len() == 5 {
            v[4] = v[3];
        }
        v
    }
    let i = track.partition_point(|k| k[0] <= time);
    if i == 0 {
        return values(&track[0]);
    }
    let a = &track[i - 1];
    let Some(b) = track.get(i) else {
        return values(a);
    };
    let u = (time - a[0]) / (b[0] - a[0]);
    let weight = u * u * (3. - 2. * u);
    let (from, to) = (values(a), values(b));
    std::array::from_fn(|j| from[j] + (to[j] - from[j]) * weight)
}

pub(crate) struct Animation {
    paused: Option<Instant>,
    born: Instant,
    played: Instant,
    action: String,
    automatic: bool,
    counts: Counts,
    queued: [bool; 6],
}

impl Default for Animation {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            paused: None,
            born: now,
            played: now,
            action: String::new(),
            automatic: false,
            counts: [0; 6],
            queued: [false; 6],
        }
    }
}

impl Animation {
    pub fn pause(&mut self, paused: bool) {
        if paused {
            self.paused.get_or_insert_with(Instant::now);
        } else if let Some(start) = self.paused.take() {
            self.played += start.max(self.played).elapsed();
        }
    }

    pub fn play(&mut self, action: &str) {
        if action == "sleep" {
            self.queued.fill(false);
        }
        self.action = action.into();
        self.played = Instant::now();
        self.automatic = false;
    }

    pub fn notify(&mut self, counts: Counts, quiet: bool) {
        for (i, &count) in counts.iter().enumerate() {
            self.queued[i] = !quiet && count > 0 && (self.queued[i] || count > self.counts[i]);
            if self.automatic && self.action == MOTION.notices[i] && (quiet || count == 0) {
                self.play("");
            }
        }
        self.counts = counts;
        self.tick(quiet);
    }

    pub fn badge(&self) -> Option<&'static str> {
        self.counts
            .iter()
            .position(|&n| n > 0)
            .map(|i| MOTION.notices[i].as_str())
    }

    pub fn leaving(&self) -> bool {
        self.action == "depart"
    }

    pub fn switching(&self) -> bool {
        matches!(self.action.as_str(), "depart" | "arrive")
    }

    pub fn can_walk(&self) -> bool {
        self.action.is_empty()
    }

    pub fn tick(&mut self, quiet: bool) -> bool {
        if quiet && self.switching() {
            self.play("");
        }
        if self.paused.is_some() {
            return true;
        }
        let finished = !self.action.is_empty()
            && self.played.elapsed().as_secs_f64() >= MOTION.clips[&self.action].duration;
        if finished {
            self.play(if self.action == "depart" {
                "arrive"
            } else {
                ""
            });
        }
        if self.action.is_empty() || self.action == "sleep" {
            if let Some(i) = self.queued.iter().position(|&v| v) {
                self.queued[i] = false;
                self.play(&MOTION.notices[i]);
                self.automatic = true;
            }
        }
        !quiet || finished
    }

    pub fn frame(&self, quiet: bool, busy: bool) -> (&str, f64, f64) {
        let time = if quiet {
            0.
        } else {
            self.born.elapsed().as_secs_f64()
        };
        if !self.action.is_empty() {
            let phase = if quiet {
                1.
            } else {
                self.played.elapsed().as_secs_f64()
            };
            return (&self.action, time, phase);
        }
        let idle = if quiet {
            0.
        } else {
            self.played.elapsed().as_secs_f64() % 42.
        };
        if !busy {
            for (start, name) in [(9., "wash"), (28., "stretch")] {
                if (start..start + MOTION.clips[name].duration).contains(&idle) {
                    return (name, time, idle - start);
                }
            }
        }
        let name = if busy { "busy" } else { "rest" };
        (name, time, time % MOTION.clips[name].duration)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn switch_then_alert_then_work() {
        let mut a = Animation::default();
        a.play("depart");
        a.notify([1, 0, 0, 0, 0, 0], false);
        assert_eq!(a.badge(), Some("waiting"));
        for expected in ["arrive", "waiting", "busy"] {
            a.played -= Duration::from_secs(4);
            a.tick(false);
            assert_eq!(a.frame(false, true).0, expected);
        }
        a.play("depart");
        a.tick(true);
        assert!(!a.switching());
    }

    #[test]
    fn quiet_mode_still_clears_finished_reactions() {
        let mut a = Animation::default();
        a.play("sleep");
        a.played -= Duration::from_secs(3);
        assert!(!a.tick(true));
        assert_eq!(a.frame(true, false), ("sleep", 0., 1.));
        a.played -= Duration::from_secs(10);
        assert!(a.tick(true));
        assert_eq!(a.frame(true, false), ("rest", 0., 0.));
        assert!(!a.tick(true));
    }

    #[test]
    fn prioritize_coalesce_and_cancel_read_notices() {
        let mut a = Animation::default();
        a.play("toy");
        let counts = [1, 0, 0, 2, 3, 0];
        a.notify(counts, false);
        assert_eq!(a.action, "toy");
        assert_eq!(a.badge(), Some("waiting"));
        a.played -= Duration::from_secs(3);
        a.tick(false);
        assert_eq!(a.action, "waiting");
        a.notify(counts, false);
        a.notify([0, 0, 0, 0, 3, 0], false);
        assert_eq!(a.action, "group");
        a.notify([0, 0, 0, 0, 3, 0], true);
        assert_eq!(a.action, "");
        assert_eq!(a.badge(), Some("group"));
        a.notify([0, 0, 0, 0, 3, 0], false);
        assert_eq!(a.action, "");
        a.play("sleep");
        a.notify([0, 1, 0, 0, 3, 0], false);
        assert_eq!(a.action, "error");
    }
}
