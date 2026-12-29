use std::time::Instant;

pub(crate) struct Animation {
    born: Instant,
    played: Instant,
    action: String,
}

impl Default for Animation {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            born: now,
            played: now,
            action: String::new(),
        }
    }
}

impl Animation {
    pub fn play(&mut self, action: &str) {
        self.action = action.into();
        self.played = Instant::now();
    }

    pub fn tick(&mut self, quiet: bool) -> bool {
        let duration = if self.action == "sleep" { 12. } else { 2.1 };
        if !self.action.is_empty() && self.played.elapsed().as_secs_f64() >= duration {
            self.play("");
            return true;
        }
        !quiet
    }

    pub fn frame(&self, quiet: bool) -> (&str, f64, f64) {
        if quiet {
            return (&self.action, 0., 0.);
        }
        (
            &self.action,
            self.born.elapsed().as_secs_f64(),
            self.played.elapsed().as_secs_f64(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn quiet_mode_still_clears_finished_reactions() {
        let mut animation = Animation::default();
        animation.play("sleep");
        animation.played -= Duration::from_secs(3);
        assert!(!animation.tick(true));
        assert_eq!(animation.frame(true), ("sleep", 0., 0.));
        animation.played -= Duration::from_secs(10);
        assert!(animation.tick(true));
        assert_eq!(animation.frame(true), ("", 0., 0.));
        assert!(!animation.tick(true));
    }
}
