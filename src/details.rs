use super::Pet;
use crate::awareness::{WATCH_BLINK_MS, WATCH_GRACE_MS, WATCH_TWITCH_MS};

#[derive(Default)]
pub struct Details {
    blink: i64,
    twitch: i64,
    glitch: i64,
    peek: i64,
    /// The watch that the two deadlines below belong to.
    watch: Option<i64>,
    watch_blink: i64,
    watch_twitch: i64,
}

pub fn is_detail(action: &str) -> bool {
    matches!(action, "BLINK" | "EAR_TWITCH" | "GLITCH")
}

/// One-shots on the standing or seated pose, which give way to anything else.
pub fn is_standing_one_shot(action: &str) -> bool {
    is_detail(action)
        || matches!(
            action,
            "GAZE_LEFT"
                | "GAZE_RIGHT"
                | "GAZE_UP"
                | "GAZE_DOWN"
                | "PERCH_GAZE_LEFT"
                | "PERCH_GAZE_RIGHT"
                | "PERCH_GAZE_UP"
                | "PERCH_GAZE_DOWN"
                | "DUCK"
                | "DIZZY"
                | "WAG"
                | "EMBARRASSED"
        )
}

impl Pet {
    // Retain deadlines over short walks. Expired deadlines during other activities
    // are discarded so an interruption never queues a burst of reactions.
    pub fn idle_detail(&mut self) -> bool {
        if self.audit || self.menu_open || self.action != "IDLE" {
            return false;
        }
        if let Some(since) = self.watching_since() {
            return self.watching_detail(since);
        }
        if !self.settings.idle_details {
            return false;
        }
        let blink = self.details.blink;
        let twitch = self.details.twitch;
        let glitch = self.details.glitch;
        if self.now >= blink {
            self.details.blink = self.now + i64::from(self.rng(12000, 30001));
        }
        if self.now >= twitch {
            self.details.twitch = self.now + i64::from(self.rng(45000, 90001));
        }
        if self.now >= glitch {
            self.details.glitch = self.now + i64::from(self.rng(180_000, 480_001));
        }
        let left = self.decision - self.now;
        if left < 400 {
            return false;
        }
        let due = |deadline| deadline > 0 && (0..=400).contains(&(self.now - deadline));
        // The glitch outlasts the margin above.
        let (first, last) = self.clips["GLITCH"];
        if due(glitch) && left >= self.durations[first..=last].iter().sum::<i64>() {
            self.play("GLITCH", 0, 0);
        } else if due(twitch) {
            self.play("EAR_TWITCH", 0, 0);
        } else if due(blink) {
            self.play("BLINK", 0, 0);
        } else {
            return false;
        }
        true
    }

    /// The held pose has no blinks of its own, so they come even with details off.
    fn watching_detail(&mut self, since: i64) -> bool {
        if self.details.watch != Some(since) {
            self.details.watch = Some(since);
            self.details.watch_blink = since + self.watch_delay(WATCH_BLINK_MS);
            self.details.watch_twitch = since + self.watch_delay(WATCH_TWITCH_MS);
        }
        // Missed ones are dropped. One that waits for the other stays due.
        if self.now - self.details.watch_blink > WATCH_GRACE_MS {
            self.details.watch_blink = self.now + self.watch_delay(WATCH_BLINK_MS);
        }
        if self.now - self.details.watch_twitch > WATCH_GRACE_MS {
            self.details.watch_twitch = self.now + self.watch_delay(WATCH_TWITCH_MS);
        }
        if self.now >= self.details.watch_blink {
            self.details.watch_blink = self.now + self.watch_delay(WATCH_BLINK_MS);
            self.play("BLINK", 0, 0);
        } else if self.settings.idle_details && self.now >= self.details.watch_twitch {
            self.details.watch_twitch = self.now + self.watch_delay(WATCH_TWITCH_MS);
            self.play("EAR_TWITCH", 0, 0);
        } else {
            return false;
        }
        true
    }

    fn watch_delay(&mut self, (low, high): (i32, i32)) -> i64 {
        i64::from(self.rng(low, high))
    }

    /// Opens an eye now and then while he holds the automatic daytime nap.
    pub(crate) fn sleepy_peek(&mut self) -> bool {
        if !self.settings.idle_details
            || self.audit
            || self.menu_open
            || self.action != "SIT"
            || self.until != 0
            || self.frame != self.clips["SIT"].1
        {
            return false;
        }
        let deadline = self.details.peek;
        let missed = deadline == 0 || self.now - deadline > 400;
        if !missed && self.now < deadline {
            return false;
        }
        self.details.peek = self.now + i64::from(self.rng(25_000, 60_001));
        if missed {
            return false;
        }
        self.play_within("PEEK", "SIT");
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ambient_motion_never_postpones_roaming() {
        let mut pet = Pet::new();
        pet.play("IDLE", 0, 0);
        pet.decision = 30000;
        pet.now = 1000;
        pet.details.blink = 1000;
        assert!(pet.idle_detail());
        assert_eq!(pet.action, "BLINK");
        for _ in 0..4 {
            pet.now = pet.next;
            pet.advance();
        }
        assert_eq!(pet.action, "IDLE");
        assert_eq!(pet.decision, 30000);
        pet.details.twitch = pet.now;
        pet.menu_open = true;
        assert!(!pet.idle_detail());
        pet.menu_open = false;
        pet.now += 600;
        assert!(!pet.idle_detail());
        pet.details.twitch = pet.now;
        assert!(pet.idle_detail());
        pet.begin_pickup();
        assert_eq!(pet.action, "PICKUP");
    }
    #[test]
    fn glitch_waits_for_quiet_and_preserves_the_decision() {
        let mut pet = Pet::new();
        pet.play("IDLE", 0, 0);
        pet.now = 1000;
        // Too close to the next decision for the whole clip.
        pet.decision = 1410;
        pet.details.glitch = 1000;
        assert!(!pet.idle_detail());
        pet.decision = 30_000;
        pet.details = Default::default();
        pet.details.glitch = 1000;
        assert!(pet.idle_detail());
        assert_eq!(pet.action, "GLITCH");
        assert!(pet.details.glitch >= 181_000 && pet.details.glitch <= 481_000);
        for _ in 0..6 {
            pet.now = pet.next;
            pet.advance();
        }
        assert_eq!((pet.action, pet.decision), ("IDLE", 30_000));

        for blocked in 0..3 {
            pet.details = Default::default();
            pet.details.glitch = pet.now;
            match blocked {
                0 => pet.settings.idle_details = false,
                1 => pet.now += 401,
                _ => pet.menu_open = true,
            }
            assert!(!pet.idle_detail());
            pet.settings.idle_details = true;
            pet.menu_open = false;
        }
    }

    #[test]
    fn old_preferences_load_and_new_switches_round_trip() {
        let mut settings =
            crate::Settings::parse(br#"{"Size":2,"Roam":false,"Signals":false}"#).unwrap();
        assert!(!settings.window_climbing && settings.idle_details && settings.cursor_awareness);
        settings.window_climbing = true;
        settings.idle_details = false;
        settings.cursor_awareness = false;
        let saved = serde_json::to_vec(&settings).unwrap();
        let restored = crate::Settings::parse(&saved).unwrap();
        assert!(!restored.roam && !restored.signals && restored.size == 2.);
        assert!(restored.window_climbing && !restored.idle_details && !restored.cursor_awareness);
    }

    #[test]
    fn exported_timing_contract() {
        let p = Pet::new();
        for (name, durations) in [
            ("BLINK", &[60, 80, 60, 80][..]),
            ("EAR_TWITCH", &[80, 60, 80, 100]),
            ("BALL", &[100]),
            ("CLIMB", &[100; 6]),
            ("PULL_UP", &[100, 100, 120, 100, 100]),
            ("IDLE", &[100; 10]),
            ("GAZE_LEFT", &[100; 10]),
            ("GAZE_RIGHT", &[100; 10]),
            ("GAZE_UP", &[100; 10]),
            ("GAZE_DOWN", &[100; 10]),
            ("PERCH_GAZE_LEFT", &[130; 16]),
            ("PERCH_GAZE_RIGHT", &[130; 16]),
            ("PERCH_GAZE_UP", &[130; 16]),
            ("PERCH_GAZE_DOWN", &[130; 16]),
            ("DUCK", &[60, 60, 120, 100, 80, 80]),
            ("DIZZY", &[100; 10]),
            ("WAG", &[90; 8]),
            ("PEEK", &[120, 100, 100, 250, 250, 100, 100, 120]),
            (
                "LAPTOP_DOZE",
                &[150, 150, 150, 200, 250, 300, 250, 150, 100, 100],
            ),
            ("EMBARRASSED", &[100, 100, 150, 200, 200, 150, 100, 100]),
            ("GLITCH", &[60, 60, 60, 80, 60, 100]),
        ] {
            let (start, end) = p.clips[name];
            assert_eq!(&p.durations[start..=end], durations);
        }
    }
}
