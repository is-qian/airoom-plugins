use gtk::{gio, prelude::*};
use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

type Reading = ((i32, i32), bool);
type Sample = (i32, i32, i32, i32, bool);
const FRESH: Duration = Duration::from_millis(150);

fn project((x, y, w, h, drag): Sample, (width, height): (i32, i32)) -> Option<Reading> {
    if !(0..w).contains(&x) || !(0..h).contains(&y) || width <= 0 || height <= 0 {
        return None;
    }
    let scale = |v, from, to| (i64::from(v) * i64::from(to) / i64::from(from)) as i32;
    Some(((scale(x, w, width), scale(y, h, height)), drag))
}

#[derive(Default)]
struct State {
    pending: Cell<bool>,
    retry: Cell<Option<Instant>>,
    sample: Cell<Option<(Instant, Sample)>>,
}

impl State {
    fn complete(&self, started: Instant, sample: Option<Sample>, now: Instant) {
        self.pending.set(false);
        if let Some(sample) = sample.filter(|_| now.duration_since(started) <= FRESH) {
            self.sample.set(Some((started, sample)));
            self.retry.set(None);
        } else {
            // Retry a transient timeout quickly, then back off if the extension is absent.
            let delay = if self.retry.get().is_some() {
                3000
            } else {
                200
            };
            self.retry.set(Some(now + Duration::from_millis(delay)));
        }
    }

    fn fresh(&self, now: Instant) -> Option<Sample> {
        let (at, sample) = self.sample.get()?;
        (now.duration_since(at) <= FRESH).then_some(sample)
    }
}

pub(crate) struct Pointer {
    bus: Option<gio::DBusConnection>,
    state: Rc<State>,
    using_shell: bool,
}

impl Pointer {
    pub fn new() -> Self {
        let gnome = std::env::var_os("WAYLAND_DISPLAY").is_some()
            && std::env::var("XDG_CURRENT_DESKTOP")
                .is_ok_and(|v| v.split(':').any(|d| d.eq_ignore_ascii_case("gnome")));
        let bus = if gnome {
            gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE).ok()
        } else {
            None
        };
        Self {
            bus,
            state: Rc::default(),
            using_shell: false,
        }
    }

    pub fn wayland_fallback(&self) -> bool {
        self.state.retry.get().is_some() && !self.using_shell
    }

    pub fn reset(&mut self) {
        if self.using_shell
            || self.state.pending.get()
            || self.state.sample.get().is_some()
            || self.state.retry.get().is_some()
        {
            self.state = Rc::default();
            self.using_shell = false;
        }
    }

    pub fn read(&mut self, window: &gtk::Window) -> (Option<Reading>, bool) {
        let Some(bus) = &self.bus else {
            return (None, false);
        };
        let state = &self.state;
        let now = Instant::now();
        if !state.pending.get() && state.retry.get().is_none_or(|t| now >= t) {
            state.pending.set(true);
            let state = state.clone();
            bus.call(
                Some("org.gnome.Shell"),
                "/io/github/airoom/DesktopPet",
                "io.github.airoom.DesktopPet",
                "ReadPointer",
                None,
                None,
                gio::DBusCallFlags::NO_AUTO_START,
                FRESH.as_millis() as i32,
                gio::Cancellable::NONE,
                move |result| {
                    state.complete(
                        now,
                        result.ok().and_then(|v| v.get::<Sample>()),
                        Instant::now(),
                    );
                },
            );
        }
        let sample = state.fresh(now).and_then(|sample| {
            let root = WidgetExt::screen(window)?.root_window()?;
            project(sample, (root.width(), root.height()))
        });
        // A different source may still report the position from a previous window.
        let changed = self.using_shell != sample.is_some();
        self.using_shell = sample.is_some();
        (sample, changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_stage_to_root_and_preserves_drag_state() {
        assert_eq!(
            project((960, 540, 1920, 1080, true), (3840, 2160)),
            Some(((1920, 1080), true))
        );
        assert_eq!(
            project((3839, 2159, 3840, 2160, false), (1920, 1080)),
            Some(((1919, 1079), false))
        );
        for invalid in [
            (-1, 10, 100, 100, false),
            (100, 0, 100, 100, false),
            (0, 0, 0, 0, false),
        ] {
            assert_eq!(project(invalid, (100, 100)), None);
        }
    }

    #[test]
    fn retries_brief_interruptions_then_backs_off_until_recovery() {
        let mut pointer = Pointer {
            bus: None,
            state: Rc::default(),
            using_shell: false,
        };
        let now = Instant::now();
        assert!(!pointer.wayland_fallback());
        pointer.state.complete(now, None, now);
        assert!(pointer.wayland_fallback());
        assert_eq!(
            pointer.state.retry.get(),
            Some(now + Duration::from_millis(200))
        );
        let later = now + Duration::from_secs(1);
        let sample = (20, 30, 100, 100, false);
        pointer.state.complete(now, Some(sample), later);
        assert_eq!(
            pointer.state.retry.get(),
            Some(later + Duration::from_secs(3))
        );
        assert_eq!(pointer.state.fresh(later), None);
        pointer.state.complete(later, Some(sample), later);
        assert!(!pointer.wayland_fallback());
        assert_eq!(pointer.state.fresh(later), Some(sample));
        pointer.state.complete(later, None, later);
        pointer.reset();
        assert!(!pointer.wayland_fallback());
    }

    #[test]
    fn stale_and_late_replies_cannot_resume_following() {
        let mut pointer = Pointer {
            bus: None,
            state: Rc::default(),
            using_shell: true,
        };
        let pending = pointer.state.clone();
        let now = Instant::now();
        let sample = (20, 30, 100, 100, false);
        pending.sample.set(Some((now, sample)));
        assert_eq!(pending.fresh(now), Some(sample));
        assert_eq!(pending.fresh(now + FRESH + Duration::from_millis(1)), None);
        pending.pending.set(true);
        pointer.reset();
        pending.sample.set(Some((now, sample)));
        assert_eq!(pointer.state.fresh(now), None);
        assert!(!pointer.using_shell);
    }
}
