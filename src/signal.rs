//! Status updates from other programs, sent with `--signal <name>`.
//!
//! The sending process posts two numbers to the running pet's window: the signal and
//! a hash naming the sender (`--id <text>`, or the `session_id` of hook JSON on stdin
//! with `--hook`). Nothing listens on the network and no text crosses between the
//! processes.
use super::*;
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows_sys::w;

pub const MESSAGE: u32 = WM_APP + 5;
// The class, mutex names and settings folder keep their old names so that installed
// versions and saved settings stay compatible.
pub const WINDOW_CLASS: *const u16 = w!("KimmixPetRustWindow");
/// A sender that crashed must not hold a reaction forever.
const EXPIRES_MS: i64 = 10 * 60 * 1000;
/// Two passes of Visor reboot or three of Equalizer dance.
const ANNOUNCE_MS: i64 = 4800;
const MAX_SENDERS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    Working,
    Waiting,
    Done,
    Failed,
    Clear,
    Thinking,
    Typing,
    Building,
    Subagent,
    Subagents,
}
// The order defines the message codes. Append new signals to preserve existing codes.
const NAMES: [(&str, Signal); 10] = [
    ("working", Signal::Working),
    ("waiting", Signal::Waiting),
    ("done", Signal::Done),
    ("failed", Signal::Failed),
    ("clear", Signal::Clear),
    ("thinking", Signal::Thinking),
    ("typing", Signal::Typing),
    ("building", Signal::Building),
    ("subagent", Signal::Subagent),
    ("subagents", Signal::Subagents),
];

// The window procedure fills this even while a menu runs its own message loop.
// Holds the latest code (one plus an index into NAMES) of each sender, oldest first.
static INBOX: Mutex<Vec<(usize, isize)>> = Mutex::new(Vec::new());

fn inbox() -> MutexGuard<'static, Vec<(usize, isize)>> {
    INBOX.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Adds to the end of a list holding one entry per sender, dropping the oldest.
fn replace<T>(list: &mut Vec<T>, entry: T, same: impl Fn(&T) -> bool) {
    list.retain(|old| !same(old));
    list.push(entry);
    if list.len() > MAX_SENDERS {
        list.remove(0);
    }
}

pub fn receive(code: usize, sender: isize) {
    if (1..=NAMES.len()).contains(&code) {
        replace(&mut inbox(), (code, sender), |old| old.1 == sender);
    }
}

fn code(name: &str) -> Option<usize> {
    NAMES
        .iter()
        .position(|(known, _)| known.eq_ignore_ascii_case(name))
        .map(|index| index + 1)
}

/// FNV-1a. Zero is kept for the anonymous sender.
fn sender(text: &str) -> isize {
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    hash.max(1) as isize
}

fn hook_session(mut input: impl Read) -> Option<String> {
    let mut bytes = Vec::new();
    input.read_to_end(&mut bytes).ok()?;
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes);
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let id = json.get("session_id")?.as_str()?;
    (!id.is_empty()).then(|| id.into())
}

/// Returns the message code and sender. Reads `input` only for `--hook`.
fn parse(args: &[String], input: impl Read) -> Result<(usize, isize), String> {
    let value = |flag: &str| {
        args.iter()
            .position(|a| a == flag)
            .map(|index| args.get(index + 1).map(String::as_str))
    };
    let code = value("--signal").flatten().and_then(code).ok_or_else(|| {
        let names = NAMES.map(|(name, _)| name).join(", ");
        format!("Use --signal with one of {names}")
    })?;
    let from = match value("--id") {
        Some(id) => sender(
            id.filter(|id| !id.is_empty() && !id.starts_with("--"))
                .ok_or("Use --id with a name for the sender")?,
        ),
        None if args.iter().any(|a| a == "--hook") => {
            hook_session(input).map_or(0, |id| sender(&id))
        }
        None => 0,
    };
    Ok((code, from))
}

/// Succeeds without a running pet, so scripts keep working after Kimmix quits.
pub fn send(args: &[String], input: impl Read) -> Result<(), String> {
    let (code, from) = parse(args, input)?;
    unsafe {
        let pet = FindWindowW(WINDOW_CLASS, std::ptr::null());
        if !pet.is_null() && PostMessageW(pet, MESSAGE, code, from) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Entry {
    sender: isize,
    signal: Signal,
    until: i64,
    shown: bool,
}

#[derive(Default)]
pub struct Signals {
    /// Working and waiting senders.
    sustained: Vec<Entry>,
    /// The latest done or failed, shown ahead of the sustained signals.
    announced: Option<Entry>,
}

impl Signals {
    /// The index of the sustained entry to show, waiting before working.
    fn foremost(&self) -> Option<usize> {
        let waiting = self
            .sustained
            .iter()
            .position(|entry| entry.signal == Signal::Waiting);
        waiting.or_else(|| (!self.sustained.is_empty()).then_some(0))
    }

    fn current(&self) -> Option<&Entry> {
        self.announced
            .as_ref()
            .or_else(|| self.foremost().map(|index| &self.sustained[index]))
    }
}

impl Pet {
    /// Called only while Kimmix is visible, so a signal sent during a fullscreen app
    /// is shown afterward.
    pub fn read_signals(&mut self) {
        let received = std::mem::take(&mut *inbox());
        for (code, sender) in received {
            self.signal(NAMES[code - 1].1, sender);
        }
    }

    pub fn signal(&mut self, signal: Signal, sender: isize) {
        if !self.settings.signals {
            return;
        }
        let now = self.now;
        let entry = Entry {
            sender,
            signal,
            until: now + EXPIRES_MS,
            shown: false,
        };
        let signals = &mut self.signals;
        let own = signals.announced.is_some_and(|old| old.sender == sender);
        match signal {
            Signal::Working
            | Signal::Waiting
            | Signal::Thinking
            | Signal::Typing
            | Signal::Building
            | Signal::Subagent
            | Signal::Subagents => {
                replace(&mut signals.sustained, entry, |old| old.sender == sender);
                if own {
                    signals.announced = None;
                }
            }
            Signal::Done | Signal::Failed => {
                signals.sustained.retain(|old| old.sender != sender);
                // Another sender's success must not hide a failure.
                let hides_failure = signal == Signal::Done
                    && !own
                    && signals
                        .announced
                        .is_some_and(|old| old.signal == Signal::Failed && now < old.until);
                if !hides_failure {
                    signals.announced = Some(entry);
                }
            }
            Signal::Clear => {
                signals.sustained.retain(|old| old.sender != sender);
                if own {
                    signals.announced = None;
                }
            }
        }
    }

    /// Clicking Kimmix acknowledges requests for attention.
    pub fn acknowledge_signal(&mut self) {
        self.signals
            .sustained
            .retain(|entry| entry.signal != Signal::Waiting);
    }

    /// Returns the animation for the current signal and drops those that have run out.
    pub fn signal_action(&mut self) -> Option<&'static str> {
        let now = self.now;
        let signals = &mut self.signals;
        signals.sustained.retain(|entry| now < entry.until);
        if signals.announced.is_some_and(|entry| now >= entry.until) {
            signals.announced = None;
        }
        if let Some(entry) = &mut signals.announced {
            if !entry.shown {
                entry.shown = true;
                entry.until = now + ANNOUNCE_MS;
            }
            return Some(entry.signal.action());
        }
        let index = signals.foremost()?;
        let entry = &mut signals.sustained[index];
        entry.shown = true;
        Some(entry.signal.action())
    }

    pub fn signal_loops(&self) -> bool {
        self.signals
            .current()
            .is_some_and(|entry| entry.shown && entry.signal.action() == self.action)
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
            Signal::Thinking => "AGENT_THINK",
            Signal::Typing => "AGENT_TYPE",
            Signal::Building => "AGENT_BUILD",
            Signal::Subagent => "AGENT_SUB1",
            Signal::Subagents => "AGENT_SUBS",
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

    fn args(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    /// Fails the test if stdin would be read.
    struct Untouchable;
    impl Read for Untouchable {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("read stdin")
        }
    }

    // The only test of the shared inbox, so that tests cannot race on it.
    #[test]
    fn names_and_inbox() {
        assert_eq!(code("working"), Some(1));
        assert_eq!(code("waiting"), Some(2));
        assert_eq!(code("DONE"), Some(3));
        assert_eq!(code("failed"), Some(4));
        assert_eq!(code("clear"), Some(5));
        assert_eq!(code("dance"), None);
        receive(0, 0);
        receive(NAMES.len() + 1, 0);
        assert!(inbox().is_empty());
        receive(1, 7);
        receive(2, 8);
        receive(3, 7);
        assert_eq!(*inbox(), [(2, 8), (3, 7)]);
        for from in 100..140 {
            receive(1, from);
        }
        assert_eq!(inbox().len(), MAX_SENDERS);
        assert_eq!(inbox()[0], (1, 108));
        inbox().clear();
        receive(2, 0);
        let mut pet = pet();
        pet.read_signals();
        pet.tick();
        assert_eq!(pet.action, "CURIOUS");
        assert!(inbox().is_empty());

        for (name, wire_code, action) in [
            ("thinking", 6, "AGENT_THINK"),
            ("typing", 7, "AGENT_TYPE"),
            ("building", 8, "AGENT_BUILD"),
            ("subagent", 9, "AGENT_SUB1"),
            ("subagents", 10, "AGENT_SUBS"),
        ] {
            let (code, from) = parse(&args(&format!("--signal {name}")), Untouchable).unwrap();
            assert_eq!((code, from), (wire_code, 0));
            receive(code, from);
            pet.read_signals();
            pet.tick();

            let (first, last) = pet.clips[action];
            assert_eq!(pet.durations[first..=last], [100; 16]);
            for frame in (first..=last).cycle().take(33) {
                assert_eq!((pet.action, pet.frame), (action, frame));
                assert_eq!(pet.next, pet.now + 100);
                pet.now = pet.next;
                pet.tick();
            }

            receive(5, 0);
            pet.read_signals();
            pet.tick();
            assert_eq!(pet.action, "IDLE");
        }
    }

    #[test]
    fn arguments_and_hashing() {
        let plain = |line| parse(&args(line), Untouchable);
        assert_eq!(plain("--signal done"), Ok((3, 0)));
        assert_eq!(plain("--signal done --id a"), Ok((3, sender("a"))));
        assert_eq!(plain("--id a --signal done --hook"), Ok((3, sender("a"))));
        for bad in [
            "--signal",
            "--signal dance",
            "--signal dance --hook",
            "--signal done --id",
            "--signal done --id ",
            "--signal done --id --hook",
        ] {
            assert!(plain(bad).is_err(), "{bad}");
        }
        assert_eq!(sender("a") as u64, 0xaf63_dc4c_8601_ec8c);
        assert_ne!(sender("a"), sender("b"));
        let hook = |input: &str| parse(&args("--signal working --hook"), input.as_bytes());
        assert_eq!(hook(r#"{"session_id":"a","x":1}"#), Ok((1, sender("a"))));
        assert_eq!(hook("\u{feff}{\"session_id\":\"a\"}"), Ok((1, sender("a"))));
        for input in [
            "",
            "nonsense",
            "{}",
            r#"{"session_id":""}"#,
            r#"{"session_id":5}"#,
        ] {
            assert_eq!(hook(input), Ok((1, 0)), "{input}");
        }
    }

    #[test]
    fn one_sender_finishing_leaves_the_others_working() {
        let mut pet = pet();
        pet.signal(Signal::Working, 1);
        pet.signal(Signal::Working, 2);
        run(&mut pet, 100);
        pet.signal(Signal::Done, 1);
        assert_eq!(run(&mut pet, ANNOUNCE_MS - 100), ["LAPTOP", "MUSIC_DANCE"]);
        assert_eq!(run(&mut pet, 3000).last(), Some(&"LAPTOP"));
    }

    #[test]
    fn waiting_beats_working_until_clicked() {
        let mut pet = pet();
        pet.signal(Signal::Waiting, 1);
        pet.signal(Signal::Working, 2);
        assert_eq!(run(&mut pet, 30_000), ["IDLE", "CURIOUS"]);
        pet.press(10, 10);
        pet.release(10, 10);
        assert_eq!(run(&mut pet, 5000).last(), Some(&"LAPTOP"));
    }

    #[test]
    fn clear_affects_only_its_sender() {
        let mut pet = pet();
        pet.signal(Signal::Working, 1);
        pet.signal(Signal::Waiting, 2);
        pet.signal(Signal::Failed, 3);
        pet.signal(Signal::Building, 5);
        pet.signal(Signal::Clear, 4);
        assert_eq!(run(&mut pet, 100), ["IDLE", "REBOOT"]);
        pet.signal(Signal::Clear, 3);
        assert_eq!(run(&mut pet, 100), ["REBOOT", "CURIOUS"]);
        pet.signal(Signal::Clear, 2);
        assert_eq!(run(&mut pet, 100), ["CURIOUS", "LAPTOP"]);
        pet.signal(Signal::Clear, 1);
        assert_eq!(run(&mut pet, 100), ["LAPTOP", "AGENT_BUILD"]);
        pet.signal(Signal::Thinking, 5);
        assert_eq!(run(&mut pet, 100), ["AGENT_BUILD", "AGENT_THINK"]);
    }

    #[test]
    fn done_does_not_hide_another_failure() {
        let mut pet = pet();
        pet.signal(Signal::Failed, 1);
        pet.signal(Signal::Done, 2);
        assert_eq!(run(&mut pet, 100), ["IDLE", "REBOOT"]);
        pet.signal(Signal::Done, 1);
        assert_eq!(run(&mut pet, 100), ["REBOOT", "MUSIC_DANCE"]);
        pet.signal(Signal::Failed, 2);
        assert_eq!(run(&mut pet, 100), ["MUSIC_DANCE", "REBOOT"]);
    }

    #[test]
    fn sustained_until_replaced_or_expired() {
        let mut pet = pet();
        pet.signal(Signal::Working, 0);
        assert_eq!(run(&mut pet, 60_000), ["IDLE", "LAPTOP"]);
        pet.signal(Signal::Waiting, 0);
        assert_eq!(run(&mut pet, 60_000), ["LAPTOP", "CURIOUS"]);
        assert_eq!(run(&mut pet, EXPIRES_MS), ["CURIOUS", "IDLE"]);
        pet.signal(Signal::Working, 0);
        run(&mut pet, 100);
        pet.signal(Signal::Clear, 0);
        assert_eq!(run(&mut pet, 100), ["LAPTOP", "IDLE"]);
    }

    #[test]
    fn announcements_end_by_themselves() {
        for (signal, action) in [(Signal::Done, "MUSIC_DANCE"), (Signal::Failed, "REBOOT")] {
            let mut pet = pet();
            pet.signal(Signal::Working, 0);
            run(&mut pet, 500);
            pet.signal(signal, 0);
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
        pet.signal(Signal::Failed, 0);
        assert_eq!(run(&mut pet, 100), ["MUSIC_DJ", "REBOOT"]);
        assert_eq!(run(&mut pet, 8000).last(), Some(&"MUSIC_DJ"));

        // A held pose stays, and the announcement waits for its release.
        pet.locked = true;
        pet.play("BOX", 0, 0);
        pet.signal(Signal::Done, 0);
        assert_eq!(run(&mut pet, 20_000), ["BOX"]);
        pet.locked = false;
        assert_eq!(run(&mut pet, 100), ["BOX", "MUSIC_DANCE"]);
    }

    #[test]
    fn click_acknowledges_waiting_only() {
        for (signal, after) in [
            (Signal::Waiting, "IDLE"),
            (Signal::Working, "LAPTOP"),
            (Signal::Typing, "AGENT_TYPE"),
        ] {
            let mut pet = pet();
            pet.signal(signal, 0);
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
        pet.signal(Signal::Working, 0);
        assert_eq!(run(&mut pet, 100), ["IDLE"]);
    }
}
