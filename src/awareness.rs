const SAMPLE_MS: i64 = 100;
const DWELL_MS: i64 = 250;
const COOLDOWN_MS: i64 = 8_000;
/// How long a pointer that has stopped moving keeps him watching.
const INTEREST_MS: i64 = 15_000;
/// How long he keeps looking after the pointer has left.
const LINGER_MS: i64 = 1_000;
/// The random delays between blinks and ear twitches while he watches.
pub(crate) const WATCH_BLINK_MS: (i32, i32) = (4_000, 8_001);
pub(crate) const WATCH_TWITCH_MS: (i32, i32) = (15_000, 30_001);
/// How late one may be. It has to outlast the other one, which it may wait for.
pub(crate) const WATCH_GRACE_MS: i64 = 600;
// Distances in displayed sprite widths.
const NOTICE: f64 = 1.5;
const RELEASE: f64 = 2.0;
const DEAD_ZONE: f64 = 0.15;
const MOVEMENT: f64 = 0.1;

#[derive(Default)]
pub(crate) struct Awareness {
    next_sample: i64,
    dwell_start: Option<i64>,
    attentive: bool,
    reacted: bool,
    react_after: i64,
    /// Since when his idle loop has been held to follow the pointer.
    watching: Option<i64>,
    /// Since when a watched pointer has been out of range.
    outside: Option<i64>,
    gaze: Option<Gaze>,
    /// Where on the screen the pointer last moved to, in sprite widths, and when.
    moved: Option<(i64, (f64, f64))>,
}

/// Where the visor looks, as seen on screen whichever way he faces.
#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Gaze {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Debug, Default, PartialEq)]
pub(crate) struct Attention {
    pub facing: Option<i32>,
    pub curious: bool,
}

/// How much a sample may do, which depends on what he is playing.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Step {
    /// Standing or walking: dwell and react.
    React,
    /// On a ledge: dwell, without a reaction he has no seated art for.
    Dwell,
    /// During a short clip: only keep track of the pointer.
    Follow,
}

impl Awareness {
    pub fn attentive(&self) -> bool {
        self.attentive
    }

    pub fn watching(&self) -> Option<i64> {
        self.watching
    }

    pub fn gaze(&self) -> Option<Gaze> {
        self.gaze
    }

    /// Stops following the pointer without forgetting that it is there.
    pub fn look_away(&mut self) {
        self.watching = None;
        self.outside = None;
        self.gaze = None;
    }

    /// Notes pointer movement. The position is on the screen, so that his own
    /// walking and turning do not count.
    pub fn track(&mut self, now: i64, (x, y): (f64, f64)) {
        if self
            .moved
            .is_none_or(|(_, (from_x, from_y))| (x - from_x).hypot(y - from_y) >= MOVEMENT)
        {
            self.moved = Some((now, (x, y)));
        }
    }

    fn look(&mut self, dx: f64, dy: f64) {
        if dx.hypot(dy) <= DEAD_ZONE {
            self.gaze = None;
            return;
        }
        // The other axis has to clearly dominate, so a diagonal does not flicker.
        let horizontal = match self.gaze {
            Some(Gaze::Left | Gaze::Right) => dy.abs() <= 1.25 * dx.abs(),
            Some(Gaze::Up | Gaze::Down) => dx.abs() > 1.25 * dy.abs(),
            None => dx.abs() >= dy.abs(),
        };
        self.gaze = Some(match (horizontal, dx < 0.0, dy < 0.0) {
            (true, true, _) => Gaze::Left,
            (true, false, _) => Gaze::Right,
            (false, _, true) => Gaze::Up,
            (false, _, false) => Gaze::Down,
        });
    }

    pub fn deadline(&self, now: i64) -> i64 {
        // Before the first sample (e.g. just returned to idle), use the normal cadence.
        if self.next_sample > now {
            self.next_sample
        } else {
            now + SAMPLE_MS
        }
    }

    pub fn due(&self, now: i64) -> bool {
        now >= self.next_sample
    }

    /// Ends attention when he starts doing something else. The pointer's last
    /// movement is kept, so a parked one does not catch his eye again.
    pub fn suspend(&mut self) {
        self.dwell_start = None;
        self.attentive = false;
        self.look_away();
    }

    /// Makes the pointer news again.
    pub fn forget(&mut self) {
        self.moved = None;
    }

    /// The offset is measured from the visor in displayed sprite widths.
    /// None means the pointer is off the pet's display.
    #[cfg(test)]
    pub fn observe(&mut self, now: i64, offset: Option<(f64, f64)>) -> Attention {
        self.sample(now, offset, Step::React)
    }

    pub fn sample(&mut self, now: i64, offset: Option<(f64, f64)>, step: Step) -> Attention {
        let mut attention = Attention::default();
        if !self.due(now) {
            return attention;
        }
        self.next_sample = now + SAMPLE_MS;
        let (dx, dy) = offset.unwrap_or((f64::INFINITY, 0.0));
        let distance = dx.hypot(dy);
        let interested = self.moved.is_none_or(|(at, _)| now - at < INTEREST_MS);
        if distance > RELEASE {
            self.dwell_start = None;
            self.attentive = false;
            self.reacted = false;
            if self.watching.is_some() && now - *self.outside.get_or_insert(now) >= LINGER_MS {
                self.look_away();
            }
        } else {
            self.outside = None;
            if !self.attentive && step != Step::Follow {
                if distance <= NOTICE {
                    let start = *self.dwell_start.get_or_insert(now);
                    self.attentive = now - start >= DWELL_MS;
                } else {
                    self.dwell_start = None;
                }
            }
            if interested && distance <= NOTICE {
                self.watching.get_or_insert(now);
            }
            if step == Step::React && self.attentive && self.watching.is_some() && !self.reacted {
                self.reacted = true;
                if now >= self.react_after {
                    self.react_after = now + COOLDOWN_MS;
                    attention.curious = true;
                }
            }
            if self.watching.is_some() {
                self.look(dx, dy);
            }
            if self.attentive && interested && dx.abs() > DEAD_ZONE {
                attention.facing = Some(dx.signum() as i32);
            }
        }
        if !interested {
            self.look_away();
        }
        attention
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dwell_ignores_brief_passes_and_keeps_center_facing() {
        let mut awareness = Awareness::default();
        for (time, dx) in [
            (0, 1.4),
            (50, 0.6),
            (100, 1.6),
            (200, 0.1),
            (300, -0.1),
            (400, 0.0),
        ] {
            assert_eq!(
                awareness.observe(time, Some((dx, 0.0))),
                Attention::default()
            );
        }
        assert_eq!(
            awareness.observe(500, Some((-0.1, 0.0))),
            Attention {
                facing: None,
                curious: true
            }
        );
        assert_eq!(awareness.observe(600, Some((0.2, 0.0))).facing, Some(1));
        assert_eq!(awareness.observe(700, Some((-0.2, 0.0))).facing, Some(-1));
    }

    #[test]
    fn exit_rearms_and_cooldown_ignores_early_return() {
        let mut awareness = Awareness::default();
        awareness.observe(0, Some((1.4, 0.0)));
        assert!(awareness.observe(300, Some((1.4, 0.0))).curious);
        // Once attentive, oscillating at the entry threshold does not count as leaving.
        for (time, dx) in [(400, 1.55), (500, 1.45), (9_000, 1.95)] {
            let attention = awareness.observe(time, Some((dx, 0.0)));
            assert!(!attention.curious);
            assert_eq!(attention.facing, Some(1));
        }

        let mut awareness = Awareness::default();
        awareness.observe(0, Some((1.4, 0.0)));
        assert!(awareness.observe(300, Some((1.4, 0.0))).curious);
        assert_eq!(
            awareness.observe(400, Some((2.05, 0.0))),
            Attention::default()
        );
        awareness.observe(500, Some((1.4, 0.0)));
        assert!(!awareness.observe(800, Some((1.4, 0.0))).curious);
        assert!(!awareness.observe(8_300, Some((1.4, 0.0))).curious);
        assert_eq!(awareness.observe(8_400, None), Attention::default());
        awareness.observe(8_500, Some((1.4, 0.0)));
        assert!(awareness.observe(8_800, Some((1.4, 0.0))).curious);
    }

    #[test]
    fn gaze_has_a_dead_zone_hysteresis_and_a_wider_exit() {
        let mut awareness = Awareness::default();
        for (time, offset, gaze) in [
            (0, (1.7, 0.0), None),
            (100, (1.4, 0.0), Some(Gaze::Right)),
            (200, (1.9, 0.0), Some(Gaze::Right)),
            (300, (0.1, 0.1), None),
            (400, (-0.5, 0.4), Some(Gaze::Left)),
            (500, (-0.5, 0.6), Some(Gaze::Left)),
            (600, (-0.5, 0.7), Some(Gaze::Down)),
            (700, (-0.6, 0.5), Some(Gaze::Down)),
            (800, (-0.7, -0.5), Some(Gaze::Left)),
            (900, (0.1, -0.9), Some(Gaze::Up)),
            // Leaving keeps the last look for a second, and coming back continues it.
            (1_000, (2.1, 0.0), Some(Gaze::Up)),
            (1_100, (1.7, 0.0), Some(Gaze::Right)),
        ] {
            awareness.observe(time, Some(offset));
            assert_eq!(awareness.gaze(), gaze, "{time}");
        }
        awareness.observe(1_200, Some((1.0, 0.0)));
        for (time, gaze) in [(1_300, Some(Gaze::Right)), (2_299, Some(Gaze::Right))] {
            awareness.observe(time, None);
            assert_eq!(awareness.gaze(), gaze);
        }
        awareness.observe(2_400, None);
        assert_eq!((awareness.gaze(), awareness.watching()), (None, None));
    }

    #[test]
    fn notice_and_release_happen_at_their_boundaries() {
        let mut awareness = Awareness::default();
        awareness.observe(0, Some((1.501, 0.0)));
        assert_eq!(awareness.watching(), None);
        awareness.observe(100, Some((1.5, 0.0)));
        assert_eq!(awareness.watching(), Some(100));
        assert!(!awareness.attentive());
        assert!(!awareness.sample(349, Some((1.5, 0.0)), Step::React).curious);
        assert!(!awareness.attentive());
        assert!(awareness.observe(450, Some((1.5, 0.0))).curious);
        awareness.observe(550, Some((2.0, 0.0)));
        assert!(awareness.attentive() && awareness.watching().is_some());
        // Attention ends at once, the look a second later.
        awareness.observe(650, Some((2.001, 0.0)));
        assert!(!awareness.attentive() && awareness.watching().is_some());
        awareness.observe(1_550, Some((2.001, 0.0)));
        assert!(awareness.watching().is_some());
        awareness.observe(1_650, Some((2.001, 0.0)));
        assert_eq!(awareness.watching(), None);
    }

    #[test]
    fn a_still_pointer_loses_interest_until_it_moves() {
        let mut awareness = Awareness::default();
        let mut sample = |time, at: f64| {
            awareness.track(time, (at, 0.0));
            let attention = awareness.observe(time, Some((1.0, 0.0)));
            (awareness.watching(), attention, awareness.attentive())
        };
        sample(0, 5.0);
        // Less than the movement distance from where it stopped does not count.
        assert_eq!(sample(14_900, 5.09).0, Some(0));
        let (watching, attention, attentive) = sample(15_000, 5.0);
        assert_eq!((watching, attention), (None, Attention::default()));
        // He still knows that it is nearby.
        assert!(attentive);
        assert_eq!(sample(15_100, 5.11).0, Some(15_100));
        assert_eq!(sample(30_100, 5.11).0, None);
    }

    #[test]
    fn short_clips_follow_without_dwelling_or_reacting() {
        let mut awareness = Awareness::default();
        for time in [0, 300, 600] {
            let attention = awareness.sample(time, Some((1.0, 0.0)), Step::Follow);
            assert!(!attention.curious && !awareness.attentive());
        }
        assert_eq!(awareness.watching(), Some(0));
        assert_eq!(awareness.gaze(), Some(Gaze::Right));
        awareness.sample(700, Some((1.0, 0.0)), Step::Dwell);
        assert!(
            !awareness
                .sample(1_000, Some((1.0, 0.0)), Step::Dwell)
                .curious
        );
        assert!(awareness.attentive());
        assert!(awareness.observe(1_100, Some((1.0, 0.0))).curious);
    }

    #[test]
    fn suspension_discards_undelivered_attention() {
        let mut awareness = Awareness::default();
        awareness.observe(0, Some((1.2, 0.0)));
        awareness.suspend();
        assert_eq!(
            awareness.observe(400, Some((1.2, 0.0))),
            Attention::default()
        );
        assert!(awareness.observe(700, Some((1.2, 0.0))).curious);
        awareness.suspend();
        awareness.observe(8_800, Some((1.2, 0.0)));
        assert!(!awareness.observe(9_100, Some((1.2, 0.0))).curious);
    }
}
