//! Status updates from other programs, sent with `--signal` or `--agent-hook`.
//!
//! The sending process posts two numbers to the running pet's window: the signal and
//! a hash naming the sender (`--id <text>`, or the `session_id` of hook JSON on stdin
//! with `--hook`). Nothing listens on the network and no text crosses between the
//! processes.
use super::*;
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};
use windows_sys::w;

mod hook;
pub use hook::{AGENT_MESSAGE, send_agent};

pub const MESSAGE: u32 = WM_APP + 5;
// The class, mutex names and settings folder keep their old names so that installed
// versions and saved settings stay compatible.
pub const WINDOW_CLASS: *const u16 = w!("KimmixPetRustWindow");
/// A sender that crashed must not hold a reaction forever.
const EXPIRES_MS: i64 = 10 * 60 * 1000;
/// Two passes of Visor reboot or three of Equalizer dance.
const ANNOUNCE_MS: i64 = 4800;
const MAX_SENDERS: usize = 32;
const MAX_HOOK_UPDATES: usize = 256;
const MAX_HELPERS: usize = 64;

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

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sender {
    Manual(isize),
    Hook(isize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Update {
    Activity(Signal),
    HelperStart(usize),
    HelperStop(usize),
}

impl Update {
    fn is_tool_activity(self) -> bool {
        matches!(
            self,
            Self::Activity(Signal::Thinking | Signal::Typing | Signal::Building)
        )
    }
}

// The window procedure fills this even while a menu runs its own message loop.
static INBOX: Mutex<Vec<(Update, Sender)>> = Mutex::new(Vec::new());

fn inbox() -> MutexGuard<'static, Vec<(Update, Sender)>> {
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
        let sender = Sender::Manual(sender);
        let mut queue = inbox();
        queue.retain(|old| old.1 != sender);
        push_update(&mut queue, Update::Activity(NAMES[code - 1].1), sender);
    }
}

pub fn receive_agent(code: usize, sender: isize) {
    if sender != 0
        && let Some(update) = hook::decode(code)
    {
        push_update(&mut inbox(), update, Sender::Hook(sender));
    }
}

fn push_update(queue: &mut Vec<(Update, Sender)>, update: Update, sender: Sender) {
    let limit = match sender {
        Sender::Manual(_) => MAX_SENDERS,
        Sender::Hook(_) => MAX_HOOK_UPDATES,
    };
    if matches!(sender, Sender::Hook(_))
        && update.is_tool_activity()
        && let Some(index) = queue.iter().rposition(|(_, from)| *from == sender)
        && queue[index].0.is_tool_activity()
    {
        queue.remove(index);
    }
    let family = std::mem::discriminant(&sender);
    let mut same_family = queue
        .iter()
        .enumerate()
        .filter(|(_, (_, from))| std::mem::discriminant(from) == family);
    if let Some((first, _)) = same_family.next()
        && same_family.count() + 1 >= limit
    {
        let discard = match sender {
            Sender::Hook(_) => queue
                .iter()
                .position(|(update, from)| {
                    matches!(from, Sender::Hook(_)) && update.is_tool_activity()
                })
                .unwrap_or(first),
            Sender::Manual(_) => first,
        };
        queue.remove(discard);
    }
    queue.push((update, sender));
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

struct Entry {
    sender: Sender,
    signal: Signal,
    until: i64,
    shown: bool,
    helpers: Vec<(usize, i64)>,
}

impl Entry {
    fn effective_signal(&self) -> Signal {
        match (self.signal, self.helpers.len()) {
            (Signal::Waiting, _) | (_, 0) => self.signal,
            (_, 1) => Signal::Subagent,
            _ => Signal::Subagents,
        }
    }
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
        waiting
            .or_else(|| {
                self.sustained
                    .iter()
                    .position(|entry| !entry.helpers.is_empty())
            })
            .or_else(|| (!self.sustained.is_empty()).then_some(0))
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
        for (update, sender) in received {
            self.apply_update(update, sender);
        }
    }

    fn apply_update(&mut self, update: Update, sender: Sender) {
        if !self.settings.signals || self.quiet() {
            return;
        }
        match update {
            Update::Activity(signal) => self.apply_signal(signal, sender),
            Update::HelperStart(id) => self.update_helper(sender, id, true),
            Update::HelperStop(id) => self.update_helper(sender, id, false),
        }
    }

    fn update_helper(&mut self, sender: Sender, id: usize, start: bool) {
        let signals = &mut self.signals;
        let now = self.now;
        signals.expire_sustained(now);
        if start && !signals.sustained.iter().any(|entry| entry.sender == sender) {
            self.apply_signal(Signal::Thinking, sender);
        }
        let Some(entry) = self
            .signals
            .sustained
            .iter_mut()
            .find(|entry| entry.sender == sender)
        else {
            return;
        };
        let existing = entry.helpers.iter().position(|(agent, _)| *agent == id);
        if start {
            let until = now + EXPIRES_MS;
            if let Some(index) = existing {
                entry.helpers[index].1 = until;
            } else if entry.helpers.len() < MAX_HELPERS {
                entry.helpers.push((id, until));
            }
            entry.until = until;
        } else if let Some(index) = existing {
            entry.helpers.swap_remove(index);
            if entry.helpers.is_empty() {
                self.apply_signal(Signal::Thinking, sender);
            }
        }
    }

    fn apply_signal(&mut self, signal: Signal, sender: Sender) {
        let now = self.now;
        let mut entry = Entry {
            sender,
            signal,
            until: now + EXPIRES_MS,
            shown: false,
            helpers: Vec::new(),
        };
        let signals = &mut self.signals;
        let own = signals
            .announced
            .as_ref()
            .is_some_and(|old| old.sender == sender);
        match signal {
            Signal::Working
            | Signal::Waiting
            | Signal::Thinking
            | Signal::Typing
            | Signal::Building
            | Signal::Subagent
            | Signal::Subagents => {
                if let Some(old) = signals
                    .sustained
                    .iter_mut()
                    .find(|old| old.sender == sender)
                {
                    entry.helpers = std::mem::take(&mut old.helpers);
                }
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
                        .as_ref()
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
        self.signals.sustained.retain_mut(|entry| {
            if entry.signal == Signal::Waiting && !entry.helpers.is_empty() {
                entry.signal = Signal::Thinking;
            }
            entry.signal != Signal::Waiting
        });
    }

    /// Returns the animation for the current signal and drops those that have run out.
    pub fn signal_action(&mut self) -> Option<&'static str> {
        let now = self.now;
        let signals = &mut self.signals;
        signals.expire_sustained(now);
        if signals
            .announced
            .as_ref()
            .is_some_and(|entry| now >= entry.until)
        {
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
        Some(entry.effective_signal().action())
    }

    /// The animation the current signal asks for, without counting it as shown.
    pub fn signal_showing(&self) -> Option<&'static str> {
        self.signals
            .current()
            .map(|entry| entry.effective_signal().action())
    }

    #[cfg(test)]
    pub(crate) fn signal_for_test(&mut self) {
        self.apply_update(Update::Activity(Signal::Working), Sender::Manual(1));
    }

    pub fn signal_pending(&self) -> bool {
        self.signals.current().is_some()
    }

    pub fn signal_loops(&self) -> bool {
        self.signals
            .current()
            .is_some_and(|entry| entry.shown && entry.effective_signal().action() == self.action)
    }
}

impl Signals {
    fn expire_sustained(&mut self, now: i64) {
        self.sustained.retain_mut(|entry| {
            entry.helpers.retain(|(_, until)| now < *until);
            now < entry.until
        });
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

    impl Pet {
        fn signal(&mut self, signal: Signal, sender: isize) {
            self.apply_update(Update::Activity(signal), Sender::Manual(sender));
        }
    }

    fn pet() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.now = 10_000;
        pet.settings.gravity = false;
        pet.settings.sleep = false;
        pet.settings.roam = false;
        // This fixture records only transitions caused by signals.
        pet.settings.idle_details = false;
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
        assert_eq!(
            *inbox(),
            [
                (Update::Activity(Signal::Waiting), Sender::Manual(8)),
                (Update::Activity(Signal::Done), Sender::Manual(7)),
            ]
        );
        for from in 100..140 {
            receive(1, from);
        }
        assert_eq!(inbox().len(), MAX_SENDERS);
        assert_eq!(
            inbox()[0],
            (Update::Activity(Signal::Working), Sender::Manual(108))
        );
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

        receive_agent(0x10b, 1);
        receive_agent(0x20b, 1);
        receive_agent(0x20b, 1);
        receive_agent(0x10c, 1);
        pet.read_signals();
        assert_eq!(pet.signal_action(), Some("AGENT_SUB1"));
        receive_agent(0x30b, 1);
        receive_agent(8, 1);
        pet.read_signals();
        assert_eq!(pet.signal_action(), Some("AGENT_SUBS"));
        receive_agent(0x30c, 1);
        receive_agent(0x20c, 1);
        pet.read_signals();
        assert_eq!(pet.signal_action(), Some("AGENT_THINK"));
        assert!(inbox().is_empty());
    }

    #[test]
    fn helpers_prioritize_tool_work_and_resume_after_waiting() {
        use Signal::{Building, Thinking, Typing, Waiting};
        use Update::{Activity, HelperStart, HelperStop};
        let mut pet = pet();
        let parent = Sender::Hook(1);
        let other = Sender::Hook(2);
        pet.signal(Signal::Working, 1);
        for (update, from, expected) in [
            (HelperStart(1), parent, "AGENT_SUB1"),
            (Activity(Typing), parent, "AGENT_SUB1"),
            (Activity(Building), other, "AGENT_SUB1"),
            (HelperStart(2), parent, "AGENT_SUBS"),
            (Activity(Waiting), parent, "CURIOUS"),
            (Activity(Building), parent, "AGENT_SUBS"),
            (HelperStop(2), other, "AGENT_SUBS"),
            (HelperStop(1), parent, "AGENT_SUB1"),
            (HelperStop(2), parent, "LAPTOP"),
        ] {
            pet.apply_update(update, from);
            assert_eq!(pet.signal_action(), Some(expected));
        }
        pet.signal(Signal::Clear, 1);
        assert_eq!(pet.signal_action(), Some("AGENT_BUILD"));
        pet.apply_update(Activity(Signal::Clear), other);
        assert_eq!(pet.signal_action(), Some(Thinking.action()));
    }

    #[test]
    fn helper_state_clears_on_completion_reset_and_expiry() {
        use Signal::{Building, Clear, Done, Failed};
        use Update::{Activity, HelperStart, HelperStop};
        let parent = Sender::Hook(1);
        for terminal in [Clear, Done, Failed] {
            let mut pet = pet();
            pet.apply_update(HelperStart(9), parent);
            pet.apply_update(Activity(terminal), parent);
            pet.apply_update(HelperStop(9), parent);
            assert_eq!(
                pet.signal_action(),
                (terminal != Clear).then_some(terminal.action())
            );
            pet.apply_update(Activity(Building), parent);
            assert_eq!(pet.signal_action(), Some("AGENT_BUILD"));
        }

        let mut pet = pet();
        pet.settings.signals = false;
        pet.apply_update(HelperStart(9), parent);
        assert_eq!(pet.signal_action(), None);
        pet.settings.signals = true;
        pet.apply_update(HelperStart(9), parent);
        pet.signals = Default::default();
        pet.apply_update(HelperStop(9), parent);
        assert_eq!(pet.signal_action(), None);

        pet.apply_update(HelperStart(9), parent);
        pet.now += EXPIRES_MS - 1;
        pet.apply_update(Activity(Building), parent);
        assert_eq!(pet.signal_action(), Some("AGENT_SUB1"));
        pet.now += 1;
        pet.apply_update(HelperStop(9), parent);
        assert_eq!(pet.signal_action(), Some("AGENT_BUILD"));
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
    fn signals_interrupt_reactions_and_block_follow_ups() {
        for action in [
            "DUCK",
            "DIZZY",
            "WAG",
            "PEEK",
            "LAPTOP_DOZE",
            "GLITCH",
            "PERCH_WAG",
            "PERCH_EAR_TWITCH",
            "PERCH_EMBARRASSED",
            "PERCH_DUCK",
            "PERCH_DIZZY",
            "PERCH_GLITCH",
        ] {
            let mut pet = pet();
            pet.react(action);
            pet.signal(Signal::Waiting, 1);
            assert_eq!(run(&mut pet, 100), [action, "CURIOUS"]);
        }
        let mut pet = pet();
        pet.settings.idle_details = true;
        pet.y = pet.floor_y();
        for x in [24.0, 34.0, 24.0] {
            pet.now += 50;
            pet.stroke(x, 27.0);
        }
        pet.signal(Signal::Working, 1);
        assert_eq!(run(&mut pet, 5000), ["PAT", "IDLE", "LAPTOP"]);
    }

    #[test]
    fn a_signal_waits_for_the_seated_pat() {
        let mut pet = pet();
        pet.sit_for_test();
        pet.react("PAT");
        pet.signal(Signal::Working, 1);
        assert_eq!(run(&mut pet, 5000).first(), Some(&"PERCH_PAT"));
        assert_eq!(pet.action, "LAPTOP");
    }

    #[test]
    fn a_close_pointer_leaves_signal_animations_alone() {
        for (signal, action) in [(Signal::Failed, "REBOOT"), (Signal::Waiting, "CURIOUS")] {
            // Also when an idle decision had already started the same animation.
            for decided in [false, true] {
                let mut pet = pet();
                if decided {
                    pet.play(action, 0, 0);
                    pet.mark_ambient();
                }
                pet.signal(signal, 1);
                run(&mut pet, 100);
                let point = windows_sys::Win32::Foundation::POINT {
                    x: pet.x as i32 + pet.w() * 3 / 2,
                    y: pet.y as i32 + pet.h() * 28 / 68,
                };
                for _ in 0..4 {
                    pet.now += 100;
                    assert!(!pet.observe_cursor(Some(point)));
                    assert_eq!(pet.action, action);
                }
            }
        }
    }

    #[test]
    fn signals_end_watching() {
        for signal in [Signal::Working, Signal::Waiting] {
            let mut pet = pet();
            let point = windows_sys::Win32::Foundation::POINT {
                x: pet.x as i32 + pet.w() * 3 / 2,
                y: pet.y as i32 + pet.h() * 28 / 68,
            };
            // Through to the curious reaction, which a waiting signal also shows.
            for _ in 0..4 {
                pet.now += 100;
                pet.observe_cursor(Some(point));
            }
            assert_eq!(pet.action, "CURIOUS");
            assert!(pet.watching_since().is_some());
            pet.signal(signal, 1);
            run(&mut pet, 100);
            assert!(pet.watching_since().is_none());
        }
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
