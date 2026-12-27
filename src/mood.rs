// A point is 12,000 units so the five-points-per-minute drift stays exact
// with integer milliseconds, regardless of the update cadence.
const POINT: i64 = 12_000;
const MIDPOINT: i64 = 50 * POINT;
const HIGH: i64 = 65 * POINT;
const MAX: i64 = 100 * POINT;

#[derive(Clone, Copy)]
pub(crate) enum Event {
    PlayCompleted = 0,
    PatCompleted,
    ThrowReleased,
    HardLanding,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum IdleChoice {
    Box,
    Sit,
    Walk,
    Shuffle,
    Stay,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Mood {
    energy: i64,
    affection: i64,
    annoyance: i64,
    updated_at: i64,
    last_event: [Option<i64>; 4],
    throws: [Option<i64>; 2],
}

impl Default for Mood {
    fn default() -> Self {
        Self {
            energy: MIDPOINT,
            affection: MIDPOINT,
            annoyance: 0,
            updated_at: 0,
            last_event: [None; 4],
            throws: [None; 2],
        }
    }
}

impl Mood {
    pub fn update(&mut self, now: i64, enabled: bool, event: Option<Event>) {
        if !enabled {
            *self = Self::default();
            return;
        }
        let now = now.max(self.updated_at);
        let elapsed = now - self.updated_at;
        self.updated_at = now;
        let drift = |value: i64| {
            let delta = value - MIDPOINT;
            MIDPOINT + delta.signum() * delta.abs().saturating_sub(elapsed).max(0)
        };
        self.energy = drift(self.energy);
        self.affection = drift(self.affection);
        self.annoyance = self
            .annoyance
            .saturating_sub(elapsed.saturating_mul(60))
            .max(0);
        let Some(event) = event else { return };
        let last = &mut self.last_event[event as usize];
        let interval = if matches!(event, Event::PatCompleted) {
            5_000
        } else {
            1
        };
        if last.is_some_and(|last| now - last < interval) {
            return;
        }
        *last = Some(now);
        match event {
            Event::PlayCompleted => self.energy = (self.energy + 20 * POINT).min(MAX),
            Event::PatCompleted => self.affection = (self.affection + 10 * POINT).min(MAX),
            Event::HardLanding => self.energy = (self.energy - 10 * POINT).max(0),
            Event::ThrowReleased => {
                if self.throws[0].is_some_and(|oldest| now - oldest <= 20_000) {
                    self.annoyance = (self.annoyance + 70 * POINT).min(MAX);
                    self.throws = [None; 2];
                } else {
                    self.throws = [self.throws[1], Some(now)];
                }
            }
        }
    }

    pub fn energetic(&self) -> bool {
        self.energy > HIGH
    }

    pub fn annoyed(&self) -> bool {
        // A full throw streak starts the quiet period, which lasts through
        // the decay so the pet can land and recover before showing it.
        self.annoyance > 0
    }

    pub fn idle_choice(
        &self,
        enabled: bool,
        roam: bool,
        nearby_pointer: bool,
        quiet_ms: i64,
        draw: i32,
    ) -> IdleChoice {
        if enabled && self.annoyed() {
            return IdleChoice::Stay;
        }
        let energized = enabled && self.energetic();
        let bored = enabled && quiet_ms >= 20_000;
        let walk_start = (6 - 4 * i32::from(energized) - i32::from(bored)).max(2);
        match draw {
            0 => IdleChoice::Box,
            1 => IdleChoice::Sit,
            n if roam && n >= walk_start => {
                if enabled
                    && nearby_pointer
                    && self.affection > HIGH
                    && self.annoyance == 0
                    && n >= 8
                {
                    IdleChoice::Stay
                } else {
                    IdleChoice::Walk
                }
            }
            _ => IdleChoice::Shuffle,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_values_return_to_neutral_after_long_pause() {
        let mut mood = Mood::default();
        for index in 0..30 {
            mood.update(index, true, Some(Event::PlayCompleted));
        }
        assert_eq!(mood.energy, MAX);
        for index in 30..60 {
            mood.update(index, true, Some(Event::HardLanding));
        }
        assert_eq!(mood.energy, 0);
        for index in 1..12 {
            mood.update(index * 5_000, true, Some(Event::PatCompleted));
        }
        assert_eq!(mood.affection, MAX);
        for index in 1..8 {
            mood.update(55_000 + index, true, Some(Event::ThrowReleased));
        }
        assert_eq!(mood.annoyance, MAX - 60);
        mood.update(i64::MAX, true, None);
        assert_eq!(
            (mood.energy, mood.affection, mood.annoyance),
            (MIDPOINT, MIDPOINT, 0)
        );
    }

    #[test]
    fn decay_does_not_depend_on_tick_rate() {
        let events = [
            (0, Event::PlayCompleted),
            (1_000, Event::HardLanding),
            (2_000, Event::PatCompleted),
            (6_000, Event::ThrowReleased),
            (12_000, Event::ThrowReleased),
            (15_000, Event::ThrowReleased),
        ];
        let mut slow = Mood::default();
        let mut fast = Mood::default();
        let mut tick = 0;
        for (time, event) in events {
            slow.update(time, true, Some(event));
            while tick < time {
                fast.update(tick, true, None);
                tick += 7;
            }
            fast.update(time, true, Some(event));
        }
        slow.update(20_000, true, None);
        while tick < 20_000 {
            fast.update(tick, true, None);
            tick += 7;
        }
        fast.update(20_000, true, None);
        assert_eq!(slow, fast);
        assert_eq!(slow.annoyance, 45 * POINT);
    }

    #[test]
    fn pat_completion_rate_limit_and_throw_window() {
        let mut mood = Mood::default();
        mood.update(100, true, Some(Event::PatCompleted));
        mood.update(101, true, Some(Event::PatCompleted));
        assert_eq!(mood.affection, 60 * POINT - 1);
        mood.update(5_100, true, Some(Event::PatCompleted));
        assert_eq!(mood.affection, 70 * POINT - 5_000);

        for time in [5_100, 5_100, 10_000, 25_101] {
            mood.update(time, true, Some(Event::ThrowReleased));
        }
        assert_eq!(mood.annoyance, 0);
        mood.update(26_000, true, Some(Event::ThrowReleased));
        assert_eq!(mood.annoyance, 70 * POINT);
        mood.update(26_001, true, Some(Event::ThrowReleased));
        assert_eq!(mood.annoyance, 70 * POINT - 60);
    }

    #[test]
    fn fixed_draws_obey_preferences_and_mood_priority() {
        let mut mood = Mood::default();
        assert_eq!(
            mood.idle_choice(true, true, false, 0, 4),
            IdleChoice::Shuffle
        );
        assert_eq!(
            mood.idle_choice(true, true, false, 20_000, 5),
            IdleChoice::Walk
        );
        mood.update(0, true, Some(Event::PlayCompleted));
        assert_eq!(mood.idle_choice(true, true, false, 0, 4), IdleChoice::Walk);
        for draw in 0..10 {
            assert_ne!(
                mood.idle_choice(true, false, false, 30_000, draw),
                IdleChoice::Walk
            );
        }
        for time in [1, 5_001] {
            mood.update(time, true, Some(Event::PatCompleted));
        }
        assert_eq!(mood.idle_choice(true, true, true, 0, 8), IdleChoice::Stay);
        assert_eq!(mood.idle_choice(true, true, false, 0, 8), IdleChoice::Walk);
        for time in [5_010, 5_020, 5_030] {
            mood.update(time, true, Some(Event::ThrowReleased));
        }
        assert_eq!(mood.idle_choice(true, true, true, 0, 0), IdleChoice::Stay);
        assert_eq!(
            mood.idle_choice(false, true, false, 100_000, 4),
            IdleChoice::Shuffle
        );
        assert_eq!(mood.idle_choice(false, true, true, 0, 8), IdleChoice::Walk);
        mood.update(5_030, false, Some(Event::PatCompleted));
        assert_eq!(mood, Mood::default());
    }
}
