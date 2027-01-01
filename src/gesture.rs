//! Pointer gestures around him, told apart from the samples that attention already takes.
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};

/// A longer pause between samples means the movement was not watched.
const GAP_MS: i64 = 400;
const DUCK_COOLDOWN_MS: i64 = 10_000;
const DIZZY_COOLDOWN_MS: i64 = 20_000;
const CIRCLE_MS: i64 = 6_000;
const STALL_MS: i64 = 600;
const DEGREE: f64 = PI / 180.0;

/// A still hover is spent after it succeeds, until the pointer leaves its target.
#[derive(Default)]
pub(crate) struct Hover {
    start: Option<(i64, (f64, f64))>,
    last: i64,
    spent: bool,
}

impl Hover {
    pub fn reset(&mut self) {
        self.start = None;
    }

    pub fn sample(&mut self, now: i64, point: Option<(f64, f64)>, dwell: i64) -> bool {
        let Some(point) = point else {
            *self = Self::default();
            return false;
        };
        if self.spent {
            return false;
        }
        if now - self.last > GAP_MS
            || self
                .start
                .is_none_or(|(_, anchor)| (point.0 - anchor.0).hypot(point.1 - anchor.1) > 1.5)
        {
            self.start = Some((now, point));
        }
        self.last = now;
        self.start.is_some_and(|(start, _)| now - start >= dwell)
    }

    pub fn spend(&mut self) {
        self.spent = true;
        self.reset();
    }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub(crate) enum Gesture {
    Duck,
    Dizzy,
}

#[derive(Default)]
pub(crate) struct Gestures {
    last: Option<(i64, (f64, f64))>,
    /// The sense of the current circle, or zero before it starts.
    direction: f64,
    turned: f64,
    peak: f64,
    mark: f64,
    progressed: i64,
    /// The angle turned at each recent sample.
    history: VecDeque<(i64, f64)>,
    duck_after: i64,
    dizzy_after: i64,
}

impl Gestures {
    /// Forgets partial gestures. Cooldowns remain.
    pub fn reset(&mut self) {
        self.last = None;
        self.reset_circle();
    }

    fn reset_circle(&mut self) {
        self.direction = 0.0;
        self.turned = 0.0;
        self.peak = 0.0;
        self.mark = 0.0;
        self.history.clear();
    }

    /// The offset is measured from his head in displayed sprite widths.
    /// None means the pointer is off the pet's display.
    pub fn observe(&mut self, now: i64, offset: Option<(f64, f64)>) -> Option<Gesture> {
        let Some(current) = offset else {
            self.reset();
            return None;
        };
        let last = self.last.replace((now, current));
        let Some((then, previous)) = last.filter(|&(then, _)| now - then <= GAP_MS) else {
            self.reset_circle();
            return None;
        };
        if now <= then {
            return None;
        }
        if now >= self.duck_after && rushes(previous, current, now - then) {
            self.duck_after = now + DUCK_COOLDOWN_MS;
            self.reset();
            return Some(Gesture::Duck);
        }
        if !self.circle(now, then, previous, current) {
            return None;
        }
        // A circle finished during the cooldown is spent, not saved for later.
        self.reset_circle();
        if now < self.dizzy_after {
            return None;
        }
        self.dizzy_after = now + DIZZY_COOLDOWN_MS;
        Some(Gesture::Dizzy)
    }

    /// Adds one step and returns whether it completed three turns.
    fn circle(&mut self, now: i64, then: i64, previous: (f64, f64), current: (f64, f64)) -> bool {
        let orbits = |(x, y): (f64, f64)| (0.25..=2.0).contains(&x.hypot(y));
        let mut delta = current.1.atan2(current.0) - previous.1.atan2(previous.0);
        if delta > PI {
            delta -= TAU;
        } else if delta <= -PI {
            delta += TAU;
        }
        // A larger jump does not say which way round the pointer went.
        if !orbits(previous) || !orbits(current) || delta.abs() > 150.0 * DEGREE {
            self.reset_circle();
            return false;
        }
        if self.direction == 0.0 {
            if delta == 0.0 {
                return false;
            }
            self.direction = delta.signum();
            self.progressed = then;
            self.history.push_back((then, 0.0));
        }
        self.turned += delta * self.direction;
        self.peak = self.peak.max(self.turned);
        let back = self.peak - self.turned;
        if back > 20.0 * DEGREE {
            self.direction = -self.direction;
            (self.turned, self.peak, self.mark) = (back, back, back);
            self.progressed = now;
            self.history.clear();
            self.history.push_back((then, 0.0));
        }
        if self.turned >= self.mark + 5.0 * DEGREE {
            self.mark = self.turned;
            self.progressed = now;
        }
        if now - self.progressed > STALL_MS {
            self.reset_circle();
            return false;
        }
        self.history.push_back((now, self.turned));
        while self
            .history
            .front()
            .is_some_and(|&(time, _)| now - time > CIRCLE_MS)
        {
            self.history.pop_front();
        }
        self.history
            .front()
            .is_some_and(|&(_, start)| self.turned - start >= 3.0 * TAU - 1e-6)
    }
}

/// A fast approach aimed at his head, not one that merely passes or has gone by.
fn rushes(previous: (f64, f64), current: (f64, f64), elapsed: i64) -> bool {
    let was = previous.0.hypot(previous.1);
    let is = current.0.hypot(current.1);
    if was < 1.0 || is > 1.0 || (was - is) * 1000.0 < 6.0 * elapsed as f64 {
        return false;
    }
    let (x, y) = (current.0 - previous.0, current.1 - previous.1);
    let length = x.hypot(y);
    let miss = (previous.0 * y - previous.1 * x).abs() / length;
    let past = (current.0 * x + current.1 * y) / length;
    miss <= 0.3 && past <= 0.3
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(degrees: f64) -> Option<(f64, f64)> {
        let angle = degrees * DEGREE;
        Some((0.6 * angle.cos(), 0.6 * angle.sin()))
    }

    /// Feeds one sample every 100 ms and returns what was noticed.
    fn feed(
        gestures: &mut Gestures,
        now: &mut i64,
        points: impl IntoIterator<Item = Option<(f64, f64)>>,
    ) -> Vec<Gesture> {
        points
            .into_iter()
            .filter_map(|point| {
                *now += 100;
                gestures.observe(*now, point)
            })
            .collect()
    }

    /// Samples after the starting angle, ending a whole number of steps away.
    fn arc(from: i32, step: i32, steps: i32) -> impl Iterator<Item = Option<(f64, f64)>> {
        (0..=steps).map(move |i| at(f64::from(from + step * i)))
    }

    #[test]
    fn circles_count_in_both_directions_and_cool_down() {
        for step in [30, -30] {
            let mut gestures = Gestures::default();
            let mut now = 0;
            assert_eq!(feed(&mut gestures, &mut now, arc(0, step, 35)), []);
            assert_eq!(
                feed(&mut gestures, &mut now, arc(36 * step, step, 0)),
                [Gesture::Dizzy]
            );
            // Another three turns within 20 s are ignored and not stored.
            assert_eq!(feed(&mut gestures, &mut now, arc(0, step, 36)), []);
            now += 20_000;
            assert_eq!(
                feed(&mut gestures, &mut now, arc(0, step, 36)),
                [Gesture::Dizzy]
            );
        }
    }

    #[test]
    fn jitter_subtracts_but_reversals_pauses_and_jumps_restart() {
        // Small backward jitter only delays the third turn.
        let mut gestures = Gestures::default();
        let mut now = 0;
        let jitter = arc(0, 30, 18).chain(arc(530, 30, 18));
        assert_eq!(feed(&mut gestures, &mut now, jitter), []);
        assert_eq!(
            feed(&mut gestures, &mut now, arc(1100, 0, 0)),
            [Gesture::Dizzy]
        );

        // Reversing starts again the other way round.
        let mut gestures = Gestures::default();
        let mut now = 0;
        assert_eq!(feed(&mut gestures, &mut now, arc(0, 30, 24)), []);
        assert_eq!(feed(&mut gestures, &mut now, arc(690, -30, 34)), []);
        assert_eq!(
            feed(&mut gestures, &mut now, arc(-360, -30, 0)),
            [Gesture::Dizzy]
        );

        for interruption in [
            vec![at(720.0); 7],
            vec![at(900.0)],
            vec![None],
            vec![Some((0.1, 0.0))],
        ] {
            let mut gestures = Gestures::default();
            let mut now = 0;
            feed(&mut gestures, &mut now, arc(0, 30, 24));
            feed(&mut gestures, &mut now, interruption);
            assert_eq!(feed(&mut gestures, &mut now, arc(750, 30, 20)), []);
        }

        // A gap in the samples and turns that are too slow do not count.
        let mut gestures = Gestures::default();
        let mut now = 0;
        feed(&mut gestures, &mut now, arc(0, 30, 24));
        now += 400;
        assert_eq!(feed(&mut gestures, &mut now, arc(750, 30, 20)), []);
        let mut gestures = Gestures::default();
        let mut now = 0;
        assert_eq!(feed(&mut gestures, &mut now, arc(0, 15, 100)), []);
    }

    #[test]
    fn only_a_fast_approach_toward_the_head_ducks() {
        let observe = |from, to, elapsed| {
            let mut gestures = Gestures::default();
            gestures.observe(0, Some(from));
            gestures.observe(elapsed, Some(to))
        };
        assert_eq!(observe((1.5, 0.0), (0.6, 0.0), 100), Some(Gesture::Duck));
        assert_eq!(observe((0.0, -1.6), (0.0, -0.4), 100), Some(Gesture::Duck));
        // Slow, sideways, already past the head, and after a gap.
        assert_eq!(observe((1.2, 0.0), (0.9, 0.0), 100), None);
        assert_eq!(observe((1.4, 0.6), (0.3, 0.6), 100), None);
        assert_eq!(observe((1.2, 0.0), (-0.4, 0.0), 100), None);
        assert_eq!(observe((4.0, 0.0), (0.6, 0.0), 500), None);

        let mut gestures = Gestures::default();
        let mut now = 0;
        let rush = [Some((1.5, 0.0)), Some((0.6, 0.0))];
        assert_eq!(feed(&mut gestures, &mut now, rush), [Gesture::Duck]);
        assert_eq!(feed(&mut gestures, &mut now, rush), []);
        now += 10_000;
        assert_eq!(feed(&mut gestures, &mut now, rush), [Gesture::Duck]);
    }
}
