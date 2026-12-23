#[derive(Clone, Copy)]
pub(super) struct Pulse {
    // Phase and last_hit share the pet's monotonic clock in milliseconds.
    pub(super) phase: f64,
    pub(super) period: f64,
    pub(super) last_hit: f64,
    pub(super) index: i64,
}

impl Pulse {
    pub(super) fn fresh(self, now: f64) -> bool {
        now - self.last_hit < (self.period * 3.0).max(1500.0)
    }

    pub(super) fn step(self, now: i64) -> i64 {
        ((now as f64 - self.phase) * 4.0 / self.period + 0.025).floor() as i64
    }
}

pub(super) struct BeatTracker {
    block: u32,
    ms: f64,
    alpha: f64,
    low: f64,
    bass: f64,
    power: f64,
    average: f64,
    previous: f64,
    clock: f64,
    last: f64,
    count: u32,
    hits: Vec<(f64, f64)>,
    pub(super) pulse: Option<Pulse>,
}

impl BeatTracker {
    pub(super) fn new(rate: u32) -> Self {
        let rate_float = f64::from(rate);
        Self {
            block: rate / 100,
            ms: 1000.0 / rate_float,
            alpha: 1.0 - (-2.0 * std::f64::consts::PI * 160.0 / rate_float).exp(),
            low: 0.0,
            bass: 0.0,
            power: 0.0,
            average: 0.0,
            previous: 0.0,
            clock: 0.0,
            last: -2000.0,
            count: 0,
            hits: Vec::with_capacity(36),
            pulse: None,
        }
    }

    pub(super) fn duration(&self, frames: usize) -> f64 {
        frames as f64 * self.ms
    }

    pub(super) fn push(
        &mut self,
        frames: usize,
        end: f64,
        mut sample_at: impl FnMut(usize) -> f64,
    ) {
        // Keep sample spacing independent of packet arrival jitter.
        let start = end - self.duration(frames);
        if (self.clock - start).abs() > 100.0 {
            self.clock = start;
        } else {
            self.clock += (start - self.clock) * 0.08;
        }
        for frame in 0..frames {
            let sample = sample_at(frame);
            let sample = if sample.is_finite() { sample } else { 0.0 };
            self.low += self.alpha * (sample - self.low);
            self.bass += self.low * self.low;
            self.power += sample * sample;
            self.clock += self.ms;
            self.count += 1;
            if self.count < self.block {
                continue;
            }
            let level = ((self.bass + 0.08 * self.power) / f64::from(self.block)).sqrt();
            let rise = level - self.previous;
            if level > 0.0002
                && level > self.average * 1.35
                && rise > self.average * 0.25
                && self.clock - self.last > 155.0
            {
                self.hit(self.clock - 8.0, level);
            }
            self.average += 0.05 * (level - self.average);
            self.previous = level;
            self.count = 0;
            self.bass = 0.0;
            self.power = 0.0;
        }
    }

    fn hit(&mut self, mut time: f64, level: f64) {
        self.last = time;
        self.hits.retain(|&(earlier, _)| time - earlier <= 5500.0);
        self.hits.push((time, level));
        if self.hits.len() < 3 {
            return;
        }
        let peak = self
            .hits
            .iter()
            .map(|&(_, strength)| strength)
            .fold(0.0, f64::max);
        if level < peak * 0.14 {
            return;
        }

        // Fit the last attack to a beat grid that allows missing and weaker beats.
        let old = self.pulse;
        let mut best = 0.0;
        let mut period = 0.0;
        for &(earlier, _) in &self.hits {
            let span = time - earlier;
            for n in 1..=(span / 315.0).floor().min(10.0) as u32 {
                let candidate = span / f64::from(n);
                if candidate > 1010.0 {
                    continue;
                }
                let mut score = 0.0;
                let mut matches = 0;
                for &(hit, strength) in &self.hits {
                    let age = time - hit;
                    let steps = (age / candidate).round_ties_even();
                    let distance = (age - steps * candidate).abs();
                    if distance > (candidate * 0.12).min(60.0) {
                        continue;
                    }
                    matches += 1;
                    score += (strength / peak * 1.6).min(1.0)
                        * (1.0 - distance / 85.0)
                        * (-age / 2400.0).exp();
                }
                if matches < 3 {
                    continue;
                }
                let total = ((time - self.hits[0].0) / candidate).round_ties_even();
                score *= (f64::from(matches) / (1.0 + total) + 0.2).min(1.0);
                if old.is_some_and(|pulse| {
                    pulse.fresh(time) && (candidate - pulse.period).abs() < 25.0
                }) {
                    score *= 1.1;
                }
                if score > best {
                    period = candidate;
                    best = score;
                }
            }
        }
        if best < 1.35 {
            return;
        }
        if let Some(pulse) =
            old.filter(|pulse| pulse.fresh(time) && (period - pulse.period).abs() < 35.0)
        {
            let delta = time - pulse.phase;
            let error = delta - (delta / pulse.period).round_ties_even() * pulse.period;
            if error.abs() > period * 0.22 && time - pulse.last_hit < period * 1.6 {
                return;
            }
            time -= error * 0.6;
            period = pulse.period * 0.7 + period * 0.3;
        }
        let index = old.map_or(0, |pulse| {
            pulse.index + (((time - pulse.phase) / period).round_ties_even() as i64).max(1)
        });
        self.pulse = Some(Pulse {
            phase: time,
            period,
            last_hit: self.last,
            index,
        });
    }
}
