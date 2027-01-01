use super::Pet;
use crate::awareness::{WATCH_BLINK_MS, WATCH_GRACE_MS, WATCH_TWITCH_MS};

/// How late a seated twitch or glitch may be. He waits up to 8 frames of 130 ms for one of
/// the two poses it starts from.
const PERCH_TWITCH_GRACE_MS: i64 = 1500;

const DREAMS: [[&str; 4]; 2] = [
    [
        "SIT_DREAM_RAM",
        "SIT_DREAM_SNACK",
        "SIT_DREAM_MUSIC",
        "SIT_DREAM_BALL",
    ],
    [
        "LURK_DREAM_RAM",
        "LURK_DREAM_SNACK",
        "LURK_DREAM_MUSIC",
        "LURK_DREAM_BALL",
    ],
];

#[derive(Default)]
pub struct Details {
    blink: i64,
    twitch: i64,
    glitch: i64,
    peek: i64,
    dream: i64,
    /// The watch that the two deadlines below belong to.
    watch: Option<i64>,
    watch_blink: i64,
    watch_twitch: i64,
}

pub fn is_detail(action: &str) -> bool {
    matches!(action, "BLINK" | "EAR_TWITCH" | "GLITCH")
}

/// The clips that are also drawn seated, each with its version for a window.
const SEATED: [(&str, &str); 17] = [
    ("GAZE_LEFT", "PERCH_GAZE_LEFT"),
    ("GAZE_RIGHT", "PERCH_GAZE_RIGHT"),
    ("GAZE_UP", "PERCH_GAZE_UP"),
    ("GAZE_DOWN", "PERCH_GAZE_DOWN"),
    ("PAT", "PERCH_PAT"),
    ("WAG", "PERCH_WAG"),
    ("EAR_TWITCH", "PERCH_EAR_TWITCH"),
    ("DUCK", "PERCH_DUCK"),
    ("DIZZY", "PERCH_DIZZY"),
    ("EMBARRASSED", "PERCH_EMBARRASSED"),
    ("GLITCH", "PERCH_GLITCH"),
    ("BOOP", "PERCH_BOOP"),
    ("USB_IN", "PERCH_USB_IN"),
    ("USB_OUT", "PERCH_USB_OUT"),
    ("VISOR_CLEAN", "PERCH_VISOR_CLEAN"),
    ("EAR_FIX", "PERCH_EAR_FIX"),
    ("PHOTO", "PERCH_PHOTO"),
];

/// What to play for a clip while he is on a window.
pub fn seated_clip(action: &'static str) -> &'static str {
    SEATED
        .iter()
        .find(|pair| pair.0 == action)
        .map_or(action, |pair| pair.1)
}

/// One-shots on the seated pose, which need a window under him. The seated pat is
/// not one, as the standing pat is not.
pub fn is_seated_one_shot(action: &str) -> bool {
    matches!(
        action,
        "HIDE_DOWN" | "HIDE_EARS" | "HIDE_FOUND" | "HIDE_PEEK"
    ) || action != "PERCH_PAT" && SEATED.iter().any(|pair| pair.1 == action)
}

/// One-shots on the standing or seated pose, which give way to anything else.
pub fn is_standing_one_shot(action: &str) -> bool {
    is_detail(action)
        || is_seated_one_shot(action)
        || matches!(
            action,
            "GAZE_LEFT"
                | "GAZE_RIGHT"
                | "GAZE_UP"
                | "GAZE_DOWN"
                | "DUCK"
                | "DIZZY"
                | "WAG"
                | "EMBARRASSED"
                | "BOOP"
                | "HIGH_FIVE"
                | "USB_IN"
                | "USB_OUT"
                | "VISOR_CLEAN"
                | "EAR_FIX"
                | "PHOTO"
        )
}

pub fn is_nap_dream(action: &str) -> bool {
    DREAMS.iter().any(|dreams| dreams.contains(&action))
}

impl Pet {
    // Retain deadlines over short walks. Expired deadlines during other activities
    // are discarded so an interruption never queues a burst of reactions.
    pub fn idle_detail(&mut self) -> bool {
        if self.audit || self.menu_open {
            return false;
        }
        if self.action == "PERCH" {
            return self.seated_detail();
        }
        if self.action != "IDLE" {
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
        self.start_watch(since);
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

    fn start_watch(&mut self, since: i64) {
        if self.details.watch != Some(since) {
            self.details.watch = Some(since);
            self.details.watch_blink = since + self.watch_delay(WATCH_BLINK_MS);
            self.details.watch_twitch = since + self.watch_delay(WATCH_TWITCH_MS);
        }
    }

    /// The details on a window, where the seated loop has its own blinks. They
    /// start from a pose with his legs where their clips draw them.
    fn seated_detail(&mut self) -> bool {
        if !self.settings.idle_details {
            return false;
        }
        let watching = self.watching_since();
        let ready = (self.frame - self.clips["PERCH"].0).is_multiple_of(8);
        let left = self.decision - self.now;
        let missed = |now, deadline| deadline == 0 || now - deadline > PERCH_TWITCH_GRACE_MS;
        // No glitch while he watches the pointer, as on the desktop.
        if watching.is_none() {
            let deadline = self.details.glitch;
            let (first, last) = self.clips["PERCH_GLITCH"];
            let fits = left >= self.durations[first..=last].iter().sum::<i64>();
            let dropped = missed(self.now, deadline);
            let starts = !dropped && self.now >= deadline && ready && fits;
            if dropped || starts {
                self.details.glitch = self.now + i64::from(self.rng(180_000, 480_001));
            }
            if starts {
                self.play("PERCH_GLITCH", 0, 0);
                return true;
            }
        }
        let deadline = match watching {
            Some(since) => {
                self.start_watch(since);
                self.details.watch_twitch
            }
            None => self.details.twitch,
        };
        let dropped = missed(self.now, deadline);
        if !dropped && (self.now < deadline || left < 400 || !ready) {
            return false;
        }
        if watching.is_some() {
            self.details.watch_twitch = self.now + self.watch_delay(WATCH_TWITCH_MS);
        } else {
            self.details.twitch = self.now + i64::from(self.rng(45000, 90001));
        }
        if dropped {
            return false;
        }
        self.play("PERCH_EAR_TWITCH", 0, 0);
        true
    }

    fn watch_delay(&mut self, (low, high): (i32, i32)) -> i64 {
        i64::from(self.rng(low, high))
    }

    /// Opens an eye now and then while he holds the automatic daytime nap.
    pub(crate) fn sleepy_peek(&mut self) -> bool {
        if !self.settings.idle_details
            || self.quiet()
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

    pub(crate) fn reset_dream_deadline(&mut self, action: &str) {
        if !matches!(action, "SIT" | "LURK" | "PEEK") && !is_nap_dream(action) {
            self.details.dream = 0;
        }
    }

    /// Adds a bubble once he has settled into the final nap pose.
    pub(crate) fn sleepy_dream(&mut self) -> bool {
        let pose = self.action;
        if !self.settings.idle_details
            || self.quiet()
            || self.audit
            || self.menu_open
            || !matches!(pose, "SIT" | "LURK")
            || self.until != 0
            || self.frame != self.clips[pose].1
        {
            return false;
        }
        let deadline = self.details.dream;
        if self.now < deadline {
            return false;
        }
        self.details.dream = self.now + i64::from(self.rng(60_000, 120_001));
        if deadline == 0 {
            return false;
        }
        let kind = self.rng(0, 4) as usize;
        self.play_within(DREAMS[usize::from(pose == "LURK")][kind], pose);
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
    fn a_seated_twitch_waits_for_its_pose_and_is_dropped_when_missed() {
        let mut pet = Pet::new();
        pet.sit_for_test();
        pet.now = 100_000;
        pet.decision = i64::MAX;
        let first = pet.clips["PERCH"].0;

        pet.details.twitch = pet.now - 1600;
        assert!(!pet.idle_detail());
        assert!(pet.details.twitch >= pet.now + 45_000);

        pet.details.twitch = pet.now;
        pet.show_frame(first + 3);
        assert!(!pet.idle_detail());
        assert_eq!(pet.details.twitch, pet.now);
        pet.now += 650;
        pet.show_frame(first + 8);
        assert!(pet.idle_detail());
        assert_eq!(pet.action, "PERCH_EAR_TWITCH");

        // Not right before a decision, which it would hold up.
        pet.play("PERCH", 0, 0);
        pet.decision = pet.now + 399;
        pet.details.twitch = pet.now;
        assert!(!pet.idle_detail());
        pet.decision = pet.now + 400;
        assert!(pet.idle_detail());
    }

    #[test]
    fn a_seated_glitch_comes_first_and_is_dropped_when_missed() {
        let mut pet = Pet::new();
        pet.sit_for_test();
        pet.now = 500_000;
        pet.decision = i64::MAX;
        pet.details.glitch = pet.now - 1600;
        assert!(!pet.idle_detail());
        assert!(pet.details.glitch >= pet.now + 180_000);

        (pet.details.glitch, pet.details.twitch) = (pet.now, pet.now);
        // Too close to the next decision for the glitch, not for the twitch.
        pet.decision = pet.now + 410;
        assert!(pet.idle_detail());
        assert_eq!(pet.action, "PERCH_EAR_TWITCH");
        pet.play("PERCH", 0, 0);
        pet.decision = i64::MAX;
        pet.details.twitch = pet.now;
        assert!(pet.idle_detail());
        assert_eq!(pet.action, "PERCH_GLITCH");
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
            ("PERCH_WAG", &[90; 8]),
            ("PERCH_EAR_TWITCH", &[80, 60, 80, 100]),
            ("PERCH_PAT", &[100; 24]),
            (
                "PERCH_EMBARRASSED",
                &[100, 100, 150, 200, 200, 150, 100, 100],
            ),
            ("PERCH_DUCK", &[60, 60, 120, 100, 80, 80]),
            ("PERCH_DIZZY", &[100; 10]),
            ("PERCH_GLITCH", &[60, 60, 60, 80, 60, 100]),
            ("PERCH_LEAN_BACK", &[70, 110, 110, 110, 110]),
            ("PERCH_LEAN_FORWARD", &[70, 110, 110, 110, 110]),
            ("PERCH_WOBBLE", &[70; 6]),
            ("PERCH_SLIP_BACK", &[70, 90, 130, 80]),
            ("PERCH_SLIP_FORWARD", &[70, 90, 130, 80]),
            (
                "PERCH_COYOTE",
                &[250, 110, 110, 90, 420, 80, 160, 80, 260, 80, 300, 70, 90],
            ),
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
