mod beat;
mod native;

use beat::{BeatTracker, Pulse};
use native::{MediaPoll, Output};

const METER_WIDTH: usize = 21;

#[derive(Default)]
struct Meter {
    width: usize,
    release_at: i64,
}

impl Meter {
    fn update(&mut self, peak: f32, now: i64) {
        let target = if peak >= 0.008 {
            (METER_WIDTH as f64 * f64::from(peak.min(1.0)).sqrt()).round_ties_even() as usize
        } else {
            0
        };
        if target >= self.width {
            self.release_at = now + 85;
            self.width = target;
        } else if now >= self.release_at {
            self.release_at = now + 45;
            self.width = target.max(self.width.saturating_sub(3));
        }
    }

    fn paint(&self, pixels: &mut [u32]) {
        for y in 0..3 {
            for x in 0..METER_WIDTH {
                pixels[(63 + y) * 80 + 46 + x] = if x >= self.width {
                    if y == 2 { 0xff080c16 } else { 0xff1b1d39 }
                } else if x < 15 {
                    0xff98def4
                } else {
                    0xffff737a
                };
            }
        }
    }
}

#[derive(Default)]
struct DjPhase {
    pulse: Option<Pulse>,
    base_step: Option<i64>,
}

impl DjPhase {
    fn update(&mut self, pulse: Option<Pulse>, now: i64, frame: usize) {
        self.pulse = pulse.filter(|pulse| pulse.fresh(now as f64));
        if let Some(pulse) = self.pulse {
            let step = pulse.index * 4 + pulse.step(now);
            self.base_step.get_or_insert_with(|| {
                4 * (((step - frame as i64) as f64 / 4.0).round_ties_even() as i64)
            });
        } else {
            self.base_step = None;
        }
    }

    fn frame(&self, now: i64) -> Option<usize> {
        let pulse = self.pulse.filter(|pulse| pulse.fresh(now as f64))?;
        let step = pulse.index * 4 + pulse.step(now);
        Some((step - self.base_step?).rem_euclid(16) as usize)
    }
}

#[derive(Default)]
pub struct Audio {
    media: MediaPoll,
    output: Output,
    phase: DjPhase,
    meter: Meter,
    show_meter: bool,
    dj_frame: usize,
}

impl Audio {
    /// Call on the UI thread with the pet's monotonic time in milliseconds.
    pub fn update(&mut self, now: i64, detect: bool, dj_sync: bool, dj_meter: bool) {
        self.media.update(now, detect);
        let output = self.output.update(now, dj_sync, dj_meter);
        if output.reset_phase {
            self.phase = DjPhase::default();
        }
        self.phase.update(output.pulse, now, self.dj_frame);
        self.show_meter = dj_meter;
        if dj_meter {
            self.meter.update(output.peak, now);
        } else {
            self.meter = Meter::default();
        }
    }

    pub fn playing(&self) -> bool {
        self.media.playing()
    }

    pub fn bpm(&self) -> Option<f64> {
        self.phase
            .pulse
            .map(|pulse| (60_000.0 / pulse.period).round_ties_even())
    }

    /// Supply the current art frame relative to the start of DJ scratch.
    pub fn set_dj_frame(&mut self, frame: usize) {
        self.dj_frame = frame;
    }

    pub fn dj_frame(&self, now: i64) -> Option<usize> {
        self.phase.frame(now)
    }

    pub fn dj_deadline(&self, now: i64) -> Option<i64> {
        let pulse = self.phase.pulse.filter(|pulse| pulse.fresh(now as f64))?;
        let quarter_end = pulse.phase + (pulse.step(now) + 1) as f64 * pulse.period / 4.0;
        Some((quarter_end.ceil() as i64).max(now + 1))
    }

    pub fn paint(&self, pixels: &mut [u32]) {
        if self.show_meter {
            self.meter.paint(pixels);
        }
    }
}

pub fn check_audio() -> Result<(), String> {
    let mut meter = Meter::default();
    let mut pixels = [0xffad90ff; 80 * 68];
    for (peak, width) in [(0.0, 0), (0.01, 2), (0.25, 10), (0.64, 17), (1.0, 21)] {
        meter.update(peak, 0);
        meter.paint(&mut pixels);
        for y in 0..3 {
            for x in 0..21 {
                let expected = if x >= width {
                    if y == 2 { 0xff080c16 } else { 0xff1b1d39 }
                } else if x < 15 {
                    0xff98def4
                } else {
                    0xffff737a
                };
                if pixels[(63 + y) * 80 + 46 + x] != expected {
                    return Err(format!("DJ meter color at {x}, {y} for peak {peak}"));
                }
            }
        }
        if pixels[63 * 80 + 69] != 0xffad90ff {
            return Err("DJ meter covered the neighboring indicator".into());
        }
    }
    meter.update(0.0, 50);
    if meter.width != 21 {
        return Err("DJ peak hold".into());
    }
    for step in 0..7 {
        meter.update(0.0, 100 + 50 * step);
        if meter.width != 18 - 3 * step as usize {
            return Err("DJ meter decay".into());
        }
    }

    const RATE: u32 = 48_000;
    const PACKET_FRAMES: usize = RATE as usize / 20;
    for bpm in [72, 90, 120, 128, 150, 180] {
        let period = 60_000.0 / f64::from(bpm);
        let mut detector = BeatTracker::new(RATE);
        for packet in 0..160 {
            let start = f64::from(packet) * 50.0;
            detector.push(PACKET_FRAMES, start + 50.0, |sample| {
                let time = start + sample as f64 / 48.0;
                let beat = time % period;
                let offbeat = (beat + period / 2.0) % period;
                0.45 * (-beat / 45.0).exp() + 0.035 * (-offbeat / 14.0).exp() + 0.002
            });
        }
        let pulse = detector
            .pulse
            .ok_or_else(|| format!("No pulse at {bpm} BPM"))?;
        if (60_000.0 / pulse.period - f64::from(bpm)).abs() > 2.0 || !pulse.fresh(8000.0) {
            return Err(format!(
                "Expected {bpm} BPM, got {}",
                60_000.0 / pulse.period
            ));
        }
        let error = pulse.phase - (pulse.phase / period).round_ties_even() * period;
        if error.abs() > 25.0 {
            return Err(format!("DJ phase at {bpm} BPM was off by {error} ms"));
        }
        let mut audio = Audio::default();
        for step in 0..16 {
            let now = (pulse.phase + f64::from(step) * pulse.period / 4.0).round() as i64;
            let current = Pulse {
                phase: pulse.phase + f64::from(step / 4) * pulse.period,
                last_hit: now as f64,
                index: pulse.index + i64::from(step / 4),
                ..pulse
            };
            audio.phase.update(Some(current), now, 0);
            if audio.dj_frame(now) != Some(step as usize)
                || !audio
                    .dj_deadline(now)
                    .is_some_and(|deadline| deadline > now)
            {
                return Err(format!("DJ frame {step} at {bpm} BPM"));
            }
        }
        for packet in 1..=80 {
            detector.push(PACKET_FRAMES, 8000.0 + f64::from(packet) * 50.0, |_| 0.0);
        }
        audio.phase.update(detector.pulse, 12000, 0);
        if audio.dj_frame(12000).is_some() || audio.dj_deadline(12000).is_some() {
            return Err(format!("DJ silence fallback at {bpm} BPM"));
        }
    }
    Ok(())
}

#[cfg(test)]
#[test]
fn beat_and_meter() {
    check_audio().unwrap();
}
pub(crate) use native::check_endpoint;
