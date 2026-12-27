const SAMPLE_MS: i64 = 100;
const DWELL_MS: i64 = 250;
const COOLDOWN_MS: i64 = 8_000;

#[derive(Default)]
pub(crate) struct Awareness {
    next_sample: i64,
    dwell_start: Option<i64>,
    attentive: bool,
    reacted: bool,
    react_after: i64,
    /// Whether the pointer has come close enough to be followed by the visor.
    watching: bool,
    gaze: Option<Gaze>,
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

impl Awareness {
    pub fn attentive(&self) -> bool {
        self.attentive
    }

    pub fn gaze(&self) -> Option<Gaze> {
        self.gaze
    }

    pub fn look_away(&mut self) {
        self.gaze = None;
    }

    /// Keeps the sampling cadence when a sample is used for gestures alone.
    pub fn skip(&mut self, now: i64) {
        self.next_sample = now + SAMPLE_MS;
    }

    fn look(&mut self, dx: f64, dy: f64) {
        let distance = dx.hypot(dy);
        self.watching |= distance <= 1.5;
        if !self.watching || distance <= 0.15 {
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

    pub fn suspend(&mut self) {
        self.dwell_start = None;
        self.attentive = false;
        self.watching = false;
        self.gaze = None;
    }

    /// The offset is measured from the visor in displayed sprite widths.
    /// None means the pointer is off the pet's display.
    pub fn observe(&mut self, now: i64, offset: Option<(f64, f64)>) -> Attention {
        let mut attention = Attention::default();
        if !self.due(now) {
            return attention;
        }
        self.next_sample = now + SAMPLE_MS;
        let (dx, dy) = offset.unwrap_or((f64::INFINITY, 0.0));
        let distance_squared = dx * dx + dy * dy;
        if distance_squared > 2.0_f64.powi(2) {
            self.suspend();
            self.reacted = false;
        } else if !self.attentive {
            if distance_squared <= 1.5_f64.powi(2) {
                let start = *self.dwell_start.get_or_insert(now);
                self.attentive = now - start >= DWELL_MS;
                if self.attentive && !self.reacted {
                    self.reacted = true;
                    if now >= self.react_after {
                        self.react_after = now + COOLDOWN_MS;
                        attention.curious = true;
                    }
                }
            } else {
                self.dwell_start = None;
            }
        }
        if distance_squared <= 2.0_f64.powi(2) {
            self.look(dx, dy);
        }
        if self.attentive && dx.abs() > 0.15 {
            attention.facing = Some(dx.signum() as i32);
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
            (1_000, (2.1, 0.0), None),
            (1_100, (1.7, 0.0), None),
        ] {
            awareness.observe(time, Some(offset));
            assert_eq!(awareness.gaze(), gaze, "{time}");
        }
        awareness.observe(1_200, Some((1.0, 0.0)));
        awareness.observe(1_300, None);
        assert_eq!(awareness.gaze(), None);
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
