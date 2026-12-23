//! Status updates from other programs, sent with `--signal <name>`.
//!
//! The sending process posts one number to the running pet's window. Nothing listens
//! on the network and no text crosses between the processes.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use windows_sys::w;

pub const MESSAGE: u32 = WM_APP + 5;
pub const WINDOW_CLASS: *const u16 = w!("KimmixPetRustWindow");
/// A sender that crashed must not hold a reaction forever.
const EXPIRES_MS: i64 = 10 * 60 * 1000;
/// Two passes of Visor reboot or three of Equalizer dance.
const ANNOUNCE_MS: i64 = 4800;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    Working,
    Waiting,
    Done,
    Failed,
    Clear,
}
const NAMES: [(&str, Signal); 5] = [
    ("working", Signal::Working),
    ("waiting", Signal::Waiting),
    ("done", Signal::Done),
    ("failed", Signal::Failed),
    ("clear", Signal::Clear),
];

// The window procedure fills this even while a menu runs its own message loop.
// Zero means empty, otherwise one plus an index into NAMES. The latest signal wins.
static INBOX: AtomicUsize = AtomicUsize::new(0);

pub fn receive(code: usize) {
    if (1..=NAMES.len()).contains(&code) {
        INBOX.store(code, Ordering::Relaxed);
    }
}

fn code(name: &str) -> Option<usize> {
    NAMES
        .iter()
        .position(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|index| index + 1)
}

/// Succeeds without a running pet, so scripts keep working after Kimmix quits.
pub fn send(name: Option<&str>) -> Result<(), String> {
    let code = name.and_then(code).ok_or_else(|| {
        let names = NAMES.map(|(name, _)| name).join(", ");
        format!("Use --signal with one of {names}")
    })?;
    unsafe {
        let pet = FindWindowW(WINDOW_CLASS, std::ptr::null());
        if !pet.is_null() && PostMessageW(pet, MESSAGE, code, 0) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub struct Active {
    signal: Signal,
    until: i64,
    shown: bool,
}

impl Pet {
    /// Called only while Kimmix is visible, so a signal sent during a fullscreen app
    /// is shown afterward.
    pub fn read_signals(&mut self) {
        let code = INBOX.swap(0, Ordering::Relaxed);
        if code != 0 {
            self.signal(NAMES[code - 1].1);
        }
    }

    pub fn signal(&mut self, signal: Signal) {
        self.active_signal = (self.settings.signals && signal != Signal::Clear).then_some(Active {
            signal,
            until: self.now + EXPIRES_MS,
            shown: false,
        });
    }

    /// Clicking Kimmix acknowledges a request for attention.
    pub fn acknowledge_signal(&mut self) {
        if self
            .active_signal
            .is_some_and(|active| active.signal == Signal::Waiting)
        {
            self.active_signal = None;
        }
    }

    /// Returns the animation for the current signal and drops it once it has run out.
    pub fn signal_action(&mut self) -> Option<&'static str> {
        let active = self.active_signal.as_mut()?;
        if self.now >= active.until {
            self.active_signal = None;
            return None;
        }
        if !active.shown {
            active.shown = true;
            if matches!(active.signal, Signal::Done | Signal::Failed) {
                active.until = self.now + ANNOUNCE_MS;
            }
        }
        Some(active.signal.action())
    }

    pub fn signal_loops(&self) -> bool {
        self.active_signal
            .is_some_and(|active| active.shown && active.signal.action() == self.action)
    }
}

impl Signal {
    fn action(self) -> &'static str {
        match self {
            Signal::Working => "LAPTOP",
            Signal::Waiting => "CURIOUS",
            Signal::Done => "MUSIC_DANCE",
            Signal::Failed => "REBOOT",
            Signal::Clear => "IDLE",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pet() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.now = 10_000;
        pet.settings.gravity = false;
        pet.settings.sleep = false;
        pet.settings.roam = false;
        pet.play("IDLE", 0, 0);
        pet
    }

    /// Runs the pet and returns each animation it changed to.
    fn run(pet: &mut Pet, ms: i64) -> Vec<&'static str> {
        let mut seen = vec![pet.action];
        for _ in 0..ms / 10 {
            pet.now += 10;
            pet.decision = i64::MAX;
            pet.tick();
            if seen.last() != Some(&pet.action) {
                seen.push(pet.action);
            }
        }
        seen
    }

    #[test]
    fn names() {
        assert_eq!(code("working"), Some(1));
        assert_eq!(code("DONE"), Some(3));
        assert_eq!(code("dance"), None);
        assert!(send(None).is_err() && send(Some("dance")).is_err());
        receive(0);
        receive(NAMES.len() + 1);
        assert_eq!(INBOX.load(Ordering::Relaxed), 0);
        receive(2);
        let mut pet = pet();
        pet.read_signals();
        pet.tick();
        assert_eq!(pet.action, "CURIOUS");
        assert_eq!(INBOX.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn sustained_until_replaced_or_expired() {
        let mut pet = pet();
        pet.signal(Signal::Working);
        assert_eq!(run(&mut pet, 60_000), ["IDLE", "LAPTOP"]);
        pet.signal(Signal::Waiting);
        assert_eq!(run(&mut pet, 60_000), ["LAPTOP", "CURIOUS"]);
        assert_eq!(run(&mut pet, EXPIRES_MS), ["CURIOUS", "IDLE"]);
        pet.signal(Signal::Working);
        run(&mut pet, 100);
        pet.signal(Signal::Clear);
        assert_eq!(run(&mut pet, 100), ["LAPTOP", "IDLE"]);
    }

    #[test]
    fn announcements_end_by_themselves() {
        for (signal, action) in [(Signal::Done, "MUSIC_DANCE"), (Signal::Failed, "REBOOT")] {
            let mut pet = pet();
            pet.signal(Signal::Working);
            run(&mut pet, 500);
            pet.signal(signal);
            assert_eq!(run(&mut pet, ANNOUNCE_MS - 100), ["LAPTOP", action]);
            assert_eq!(run(&mut pet, 3000), [action, "IDLE"]);
        }
    }

    #[test]
    fn priorities() {
        let mut pet = pet();
        pet.music_playing = true;
        pet.tick();
        assert_eq!(pet.action, "MUSIC_DJ");
        pet.signal(Signal::Failed);
        assert_eq!(run(&mut pet, 100), ["MUSIC_DJ", "REBOOT"]);
        assert_eq!(run(&mut pet, 8000).last(), Some(&"MUSIC_DJ"));

        // A held pose stays, and the announcement waits for its release.
        pet.locked = true;
        pet.play("BOX", 0, 0);
        pet.signal(Signal::Done);
        assert_eq!(run(&mut pet, 20_000), ["BOX"]);
        pet.locked = false;
        assert_eq!(run(&mut pet, 100), ["BOX", "MUSIC_DANCE"]);
    }

    #[test]
    fn click_acknowledges_waiting_only() {
        for (signal, after) in [(Signal::Waiting, "IDLE"), (Signal::Working, "LAPTOP")] {
            let mut pet = pet();
            pet.signal(signal);
            run(&mut pet, 100);
            pet.press(10, 10);
            pet.release(10, 10);
            let seen = run(&mut pet, 5000);
            assert!(seen.contains(&"JUMP"));
            assert_eq!(pet.action, after);
        }
    }

    #[test]
    fn opt_out() {
        let mut pet = pet();
        pet.settings.signals = false;
        pet.signal(Signal::Working);
        assert_eq!(run(&mut pet, 100), ["IDLE"]);
    }
}
