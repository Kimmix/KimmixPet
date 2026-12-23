use super::*;
use std::fmt::Write;
use windows_sys::Win32::{
    Foundation::FILETIME,
    System::{ProcessStatus::*, Threading::*},
};
const STAGES: [(i64, &str); 12] = [
    (0, "IDLE"),
    (10, "WALK"),
    (18, "SIT"),
    (21, "STAND"),
    (23, "JUMP"),
    (25, "LURK"),
    (29, "BOX"),
    (33, "LAPTOP"),
    (39, "SIT_D"),
    (42, "STAND_D"),
    (44, "WALK"),
    (51, "IDLE"),
];
#[derive(Default)]
pub struct Log {
    stage: usize,
    due: i64,
    timings: String,
    samples: String,
}
impl Pet {
    pub fn record_frame(&mut self) {
        if !self.log.timings.is_empty() {
            writeln!(
                self.log.timings,
                "{},{},{},{},{:.2},{}",
                self.now, self.log.stage, self.action, self.frame, self.x, self.facing
            )
            .unwrap();
        }
    }
    pub fn start_audit(&mut self) {
        self.locked = true;
        self.log.timings = "ms,stage,tag,frame,x,facing\n".into();
        self.log.samples = "ms,cpuMs,workingSet,privateBytes,handles\n".into();
        self.x = (self.bounds.left + 100) as _;
        self.y = (self.bounds.bottom - self.h() - 40) as _;
        self.place();
        self.play("IDLE", 0, 0);
    }
    pub fn audit_tick(&mut self) -> Result<bool, String> {
        if self.now >= self.log.due {
            unsafe {
                let p = GetCurrentProcess();
                let mut handles = 0;
                let mut times = [FILETIME::default(); 4];
                let mut mem = PROCESS_MEMORY_COUNTERS_EX::default();
                let bytes = size_of_val(&mem) as u32;
                if GetProcessTimes(
                    p,
                    &mut times[0],
                    &mut times[1],
                    &mut times[2],
                    &mut times[3],
                ) == 0
                    || GetProcessHandleCount(p, &mut handles) == 0
                    || K32GetProcessMemoryInfo(p, (&raw mut mem).cast(), bytes) == 0
                {
                    return Err("Process counters failed".into());
                }
                let cpu = times[2..]
                    .iter()
                    .map(|t| ((t.dwHighDateTime as u64) << 32) + t.dwLowDateTime as u64)
                    .sum::<u64>() as f64
                    / 10000.;
                writeln!(
                    self.log.samples,
                    "{},{:.3},{},{},{}",
                    self.now, cpu, mem.WorkingSetSize, mem.PrivateUsage, handles
                )
                .unwrap();
                self.log.due += 1000;
            }
        }
        if self.log.stage + 1 < STAGES.len() && self.now >= STAGES[self.log.stage + 1].0 * 1000 {
            self.log.stage += 1;
            if self.log.stage == 10 {
                self.x = (self.bounds.right - self.w() - 100) as _;
                self.dir = 1;
                self.place()
            }
            self.play(STAGES[self.log.stage].1, 0, 0);
        }
        if self.now < 60000 {
            return Ok(false);
        }
        fs::write("timings.csv", &self.log.timings)
            .and_then(|_| fs::write("samples.csv", &self.log.samples))
            .map_err(|e| e.to_string())?;
        Ok(true)
    }
}
