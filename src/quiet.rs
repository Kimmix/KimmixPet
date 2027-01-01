//! Quiet mode: he does nothing by himself and ignores the background until the
//! user ends it or its time runs out. What the user does to him still works.
use crate::Pet;
use crate::behavior::{IDLE_ACTIONS, is_agent_activity, is_music};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Length {
    HalfHour,
    Hour,
    /// Until turned off, which alone is saved and survives a restart.
    Open,
}

/// A timed quiet, which lives only in memory.
#[derive(Default)]
pub struct Timer {
    until: i64,
    length: Option<Length>,
}

impl Pet {
    /// Asked wherever he would act on his own.
    pub(crate) fn quiet(&self) -> bool {
        self.settings.quiet || self.now < self.quiet_timer.until
    }

    pub(crate) fn quiet_length(&self) -> Option<Length> {
        if self.settings.quiet {
            Some(Length::Open)
        } else {
            self.quiet_timer.length.filter(|_| self.quiet())
        }
    }

    /// Minutes left of a timed quiet, rounded up.
    pub(crate) fn quiet_minutes_left(&self) -> Option<i64> {
        (!self.settings.quiet && self.quiet())
            .then_some((self.quiet_timer.until - self.now + 59_999) / 60_000)
    }

    /// Both reactions share the same keyboard registration.
    pub(crate) fn wants_keys(&self) -> bool {
        (self.settings.typing || self.settings.print_screen) && !self.hidden && !self.quiet()
    }

    pub(crate) fn start_quiet(&mut self, length: Length) {
        let was_quiet = self.quiet();
        self.settings.quiet = length == Length::Open;
        self.quiet_timer = Timer {
            until: match length {
                Length::HalfHour => self.now + 30 * 60_000,
                Length::Hour => self.now + 60 * 60_000,
                Length::Open => 0,
            },
            length: Some(length),
        };
        if !was_quiet {
            self.calm_down();
        }
        self.dirty = true;
    }

    /// Back to normal, with nothing stored up from the quiet time.
    pub(crate) fn end_quiet(&mut self) {
        self.settings.quiet = false;
        self.quiet_timer = Timer::default();
        self.decision = self.now + i64::from(self.rng(3500, 9000));
        self.details = Default::default();
        self.reset_keys();
        self.reset_cursor_tracking();
        self.dirty = true;
    }

    pub(crate) fn expire_quiet(&mut self) {
        if self.quiet_timer.length.is_some() && !self.settings.quiet && !self.quiet() {
            self.end_quiet();
        }
    }

    /// Drops whatever he is doing in the background. A held pose stays, and so does
    /// a nap, a fall or anything the user started, which calms down by itself.
    fn calm_down(&mut self) {
        let signalled = self.signal_showing() == Some(self.action);
        self.cancel_hidden_companion();
        self.stop_fetch();
        self.signals = Default::default();
        self.reset_keys();
        self.reset_cursor_tracking();
        self.details = Default::default();
        self.behavior.forget_background();
        self.edge_jump = false;
        let asleep = self.sleeping() && self.until == 0;
        let background = signalled
            || !asleep
                && (is_music(self.action)
                    || is_agent_activity(self.action)
                    || IDLE_ACTIONS.contains(&self.action)
                    || matches!(
                        self.action,
                        "WALK"
                            | "BOX"
                            | "SIT"
                            | "LURK"
                            | "LAPTOP"
                            | "LAPTOP_DOZE"
                            | "EDGE"
                            | "DUCK"
                            | "DIZZY"
                            | "PERCH_DUCK"
                            | "PERCH_DIZZY"
                    ));
        if background && !self.locked && !self.flying && !self.pressed && !self.climbing() {
            self.play("IDLE", 0, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;

    fn pet() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.now = 10_000;
        pet.x = f64::from(pet.bounds.left + 300);
        pet.y = pet.floor_y();
        pet.play("IDLE", 0, 0);
        pet
    }

    fn calm(pet: &Pet) -> bool {
        matches!(pet.action, "IDLE" | "PERCH")
    }

    /// Runs him for a time and reports whether he stayed in the calm loop.
    fn stays_calm(pet: &mut Pet, ms: i64) -> bool {
        (0..ms / 50).all(|_| {
            pet.now += 50;
            pet.tick();
            calm(pet)
        })
    }

    fn typing(pet: &mut Pet) {
        pet.behavior.repeat_gap = 33;
        for step in 0..12 {
            pet.now += [70, 55][step % 2];
            pet.key();
        }
    }

    #[test]
    fn it_ends_at_the_exact_time_and_only_the_open_one_is_saved() {
        for (length, ms) in [(Length::HalfHour, 1_800_000), (Length::Hour, 3_600_000)] {
            let mut pet = pet();
            pet.settings.quiet = true;
            pet.start_quiet(length);
            assert_eq!(pet.quiet_length(), Some(length));
            assert_eq!(pet.quiet_minutes_left(), Some(ms / 60_000));
            let saved = serde_json::to_vec(&pet.settings).unwrap();
            assert!(!Settings::parse(&saved).unwrap().quiet);
            pet.now += ms - 60_001;
            assert_eq!(pet.quiet_minutes_left(), Some(2));
            pet.now += 1;
            assert_eq!(pet.quiet_minutes_left(), Some(1));
            pet.now += 59_999;
            assert!(pet.quiet() && !pet.wants_keys());
            pet.now += 1;
            assert!(!pet.quiet() && pet.wants_keys());
            pet.tick();
            assert_eq!(pet.quiet_length(), None);
        }
        let mut pet = pet();
        pet.start_quiet(Length::Open);
        pet.now += 100 * 3_600_000;
        pet.tick();
        assert_eq!(
            (pet.quiet_length(), pet.quiet_minutes_left()),
            (Some(Length::Open), None)
        );
        let saved = serde_json::to_vec(&pet.settings).unwrap();
        assert!(Settings::parse(&saved).unwrap().quiet);
        pet.end_quiet();
        assert!(!pet.quiet() && pet.wants_keys());
    }

    #[test]
    fn he_starts_nothing_and_ignores_the_background() {
        let mut pet = pet();
        pet.start_quiet(Length::Open);
        pet.awake_until = i64::MAX;
        assert!(stays_calm(&mut pet, 120_000));

        pet.music_playing = true;
        assert!(stays_calm(&mut pet, 1000));
        typing(&mut pet);
        assert!(stays_calm(&mut pet, 1000));
        pet.signal_for_test();
        assert!(!pet.signal_pending());
        assert!(stays_calm(&mut pet, 1000));
        pet.decision = 0;
        assert!(stays_calm(&mut pet, 1000));
        assert!(!pet.can_window_jump() && !pet.try_window_climb());
        let close = windows_sys::Win32::Foundation::POINT {
            x: pet.x as i32 + pet.w() / 2,
            y: pet.y as i32 - 20,
        };
        for _ in 0..20 {
            pet.now += 300;
            assert!(!pet.observe_cursor(Some(close)));
        }
        assert!(calm(&pet) && pet.watching_since().is_none());

        // Ending it leaves no burst behind, and what goes on is picked up.
        pet.end_quiet();
        pet.tick();
        assert_eq!(pet.action, "MUSIC_DJ");
        pet.music_playing = false;
        assert!(stays_calm(&mut pet, 3000));
        typing(&mut pet);
        pet.tick();
        assert_eq!(pet.action, "LAPTOP");
    }

    #[test]
    fn he_still_answers_the_user() {
        let mut pet = pet();
        pet.settings.gravity = false;
        pet.start_quiet(Length::Open);
        pet.press(10, 10);
        pet.release(10, 10);
        assert_eq!(pet.action, "JUMP");
        pet.play("IDLE", 0, 0);
        pet.now += 10_000;
        pet.press(10, 10);
        pet.release(10, 10);
        pet.press(10, 10);
        pet.release(10, 10);
        assert_eq!(pet.action, "SIT_D");
        pet.play("IDLE", 0, 0);
        for x in [24.0, 34.0, 24.0] {
            pet.now += 50;
            pet.stroke(x, 27.0);
        }
        assert_eq!(pet.action, "PAT");
        pet.frame = pet.clips["PAT"].1;
        pet.advance();
        assert_eq!(pet.action, "WAG");
        pet.press(10, 10);
        pet.motion(30, 10);
        assert_eq!(pet.action, "PICKUP");
        pet.release(30, 10);
        pet.home();
        assert_eq!(pet.action, "IDLE");
        pet.react("SNEEZE");
        assert_eq!(pet.action, "SNEEZE");
        pet.sit_for_test();
        assert!(pet.perched() && pet.action == "PERCH");
    }

    #[test]
    fn turning_it_on_calms_whatever_he_was_doing() {
        for action in [
            "WALK",
            "BOX",
            "SIT",
            "LAPTOP",
            "LAPTOP_DOZE",
            "MUSIC_DJ",
            "AGENT_BUILD",
            "CURIOUS",
            "EDGE",
        ] {
            let mut pet = pet();
            pet.play(action, if action == "SIT" { 5000 } else { 0 }, 0);
            pet.start_quiet(Length::Hour);
            assert_eq!(pet.action, "IDLE", "{action}");
        }
        // A nap goes on, and so does a held pose.
        let mut sleeper = pet();
        sleeper.play("SIT", 0, 0);
        sleeper.start_quiet(Length::Hour);
        assert_eq!(sleeper.action, "SIT");
        let mut held = pet();
        held.locked = true;
        held.play("BOX", 0, 0);
        held.start_quiet(Length::Hour);
        assert!(held.locked && held.action == "BOX");

        let mut signalled = pet();
        signalled.signal_for_test();
        signalled.tick();
        assert!(!calm(&signalled));
        signalled.start_quiet(Length::Hour);
        assert!(calm(&signalled) && !signalled.signal_pending());

        let mut playing = pet();
        playing.start_fetch();
        assert!(playing.fetch.is_some());
        playing.start_quiet(Length::Hour);
        assert!(playing.fetch.is_none() && calm(&playing));
        // Asking for a game is the user's own doing.
        playing.start_fetch();
        assert!(playing.fetch.is_some());

        let mut falling = pet();
        falling.y -= 300.0;
        falling.awake_until = i64::MAX;
        falling.launch(0.0, 0.0, false);
        falling.start_quiet(Length::Hour);
        assert!(falling.flying && falling.action == "FALL");
        for _ in 0..400 {
            falling.now += 16;
            falling.tick();
        }
        assert!(!falling.flying && calm(&falling), "{}", falling.action);

        let mut climber = pet();
        climber.climb_for_test();
        climber.start_quiet(Length::Hour);
        assert!(climber.climbing());
    }
}
