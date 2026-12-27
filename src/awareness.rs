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
