use super::Pet;

#[derive(Default)]
pub struct Details {
    blink: i64,
    twitch: i64,
}

pub fn is_detail(action: &str) -> bool {
    matches!(action, "BLINK" | "EAR_TWITCH")
}

impl Pet {
    // Retain deadlines over short walks. Expired deadlines during other activities
    // are discarded so an interruption never queues a burst of reactions.
    pub fn idle_detail(&mut self) -> bool {
        if !self.settings.idle_details || self.audit || self.menu_open || self.action != "IDLE" {
            return false;
        }
        let blink = self.details.blink;
        let twitch = self.details.twitch;
        if self.now >= blink {
            self.details.blink = self.now + i64::from(self.rng(12000, 30001));
        }
        if self.now >= twitch {
            self.details.twitch = self.now + i64::from(self.rng(45000, 90001));
        }
        if self.decision - self.now < 400 {
            return false;
        }
        let due = |deadline| deadline > 0 && (0..=400).contains(&(self.now - deadline));
        if due(twitch) {
            self.play("EAR_TWITCH", 0, 0);
        } else if due(blink) {
            self.play("BLINK", 0, 0);
        } else {
            return false;
        }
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
        ] {
            let (start, end) = p.clips[name];
            assert_eq!(&p.durations[start..=end], durations);
        }
    }
}
