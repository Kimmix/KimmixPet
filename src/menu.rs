use super::*;
use native::{cursor, wide};
use quiet::Length;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_SHIFT};
type Entries = &'static [(&'static str, &'static str)];
/// Every previewable clip, in groups. A clip's id is `ANIMATION` plus its place.
const ANIMATIONS: [(&str, Entries); 8] = [
    (
        "Companion",
        &[
            ("BOOP", "Nose boop"),
            ("HIGH_FIVE", "Paw high-five"),
            ("FAKE_DEATH", "Play dead"),
            ("USB_IN", "USB connected"),
            ("USB_OUT", "USB disconnected"),
            ("STEAL_POUNCE", "Cursor stealing"),
            ("HIDE_DOWN", "Hide and seek"),
            ("FISH_CAST", "RAM fishing"),
            ("ITCH_START", "Phantom itch"),
            ("VISOR_CLEAN", "Visor cleaning"),
            ("EAR_FIX", "Ear fix"),
            ("PHOTO", "Surprised photo"),
        ],
    ),
    (
        "Resting",
        &[
            ("IDLE", "Idle"),
            ("SIT", "Sleepy cat"),
            ("LURK", "Cranberry blanket"),
            ("BOX", "Peekaboo box"),
            ("LAPTOP", "Laptop"),
            ("LAPTOP_DOZE", "Laptop doze"),
            ("PEEK", "Sleepy peek"),
            ("SIT_DREAM_RAM", "Daytime dream: RAM"),
            ("SIT_DREAM_SNACK", "Daytime dream: Snack"),
            ("SIT_DREAM_MUSIC", "Daytime dream: Music"),
            ("SIT_DREAM_BALL", "Daytime dream: Ball"),
            ("LURK_DREAM_RAM", "Blanket dream: RAM"),
            ("LURK_DREAM_SNACK", "Blanket dream: Snack"),
            ("LURK_DREAM_MUSIC", "Blanket dream: Music"),
            ("LURK_DREAM_BALL", "Blanket dream: Ball"),
        ],
    ),
    (
        "Moves",
        &[
            ("WALK", "Walk"),
            ("STAND", "Stretch"),
            ("JUMP", "Glitch jump"),
            ("SIT_D", "Dramatic flop"),
            ("STAND_D", "Spring up"),
            ("CLIMB", "Climb"),
            ("PULL_UP", "Pull up"),
        ],
    ),
    (
        "Reactions",
        &[
            ("BLINK", "Blink"),
            ("EAR_TWITCH", "Ear twitch"),
            ("PAT", "Happy head pats"),
            ("PICKUP", "Surprised pickup"),
            ("CURIOUS", "Curious ears"),
            ("SNEEZE", "Sneeze"),
            ("REBOOT", "Visor reboot"),
            ("STARTLE", "Startled wake-up"),
            ("EDGE", "Edge hesitation"),
            ("GAZE_LEFT", "Gaze left"),
            ("GAZE_RIGHT", "Gaze right"),
            ("GAZE_UP", "Gaze up"),
            ("GAZE_DOWN", "Gaze down"),
            ("DUCK", "Cursor duck"),
            ("DIZZY", "Dizzy"),
            ("WAG", "Tail wag"),
            ("EMBARRASSED", "Embarrassed"),
            ("GLITCH", "Visor glitch"),
        ],
    ),
    (
        "Falling",
        &[
            ("FALL", "Free fall"),
            ("PANIC", "Panic fall"),
            ("DOZE", "Sleepy fall"),
        ],
    ),
    (
        "Sitting on a window",
        &[
            ("PERCH_COYOTE", "Window gone"),
            ("PERCH_LEAN_BACK", "Lean back"),
            ("PERCH_LEAN_FORWARD", "Lean forward"),
            ("PERCH_WOBBLE", "Wobble"),
            ("PERCH_SLIP_BACK", "Slip back"),
            ("PERCH_SLIP_FORWARD", "Slip forward"),
        ],
    ),
    ("Music", &MUSIC),
    (
        "Coding agents",
        &[
            ("AGENT_THINK", "Agent thinking"),
            ("AGENT_TYPE", "Agent typing"),
            ("AGENT_BUILD", "Agent building"),
            ("AGENT_SUB1", "One subagent"),
            ("AGENT_SUBS", "Multiple subagents"),
        ],
    ),
];
const MUSIC: [(&str, &str); 3] = [
    ("MUSIC_DJ", "DJ scratch"),
    ("MUSIC_CHILL", "Headphone nod"),
    ("MUSIC_DANCE", "Equalizer dance"),
];
fn animations() -> impl Iterator<Item = (&'static str, &'static str)> {
    ANIMATIONS.iter().flat_map(|group| group.1).copied()
}

fn preview_entry(action: &'static str) -> &'static str {
    match action {
        "PERCH" => "IDLE",
        "ITCH_SCRATCH" | "ITCH_END" => "ITCH_START",
        s if s.starts_with("FISH_") => "FISH_CAST",
        s if s.starts_with("STEAL_") => "STEAL_POUNCE",
        s if s.starts_with("HIDE_") => "HIDE_DOWN",
        other => other,
    }
}

mod id {
    pub const RELEASE: usize = 1;
    pub const LEAVE_PERCH: usize = 2;
    pub const FETCH: usize = 10;
    pub const STOP_FETCH: usize = 11;
    pub const QUIET_HALF_HOUR: usize = 20;
    pub const QUIET_HOUR: usize = 21;
    pub const QUIET_OPEN: usize = 22;
    pub const QUIET_OFF: usize = 23;
    pub const MUSIC_OFF: usize = 30;
    /// The first of `MUSIC`.
    pub const MUSIC: usize = 31;
    /// The first of `SIZES`.
    pub const SIZE: usize = 40;
    pub const GRAVITY_OFF: usize = 50;
    /// The first of `LEVELS`.
    pub const GRAVITY: usize = 51;
    pub const TYPING: usize = 60;
    pub const TOP: usize = 61;
    pub const FULLSCREEN: usize = 62;
    pub const STARTUP: usize = 63;
    pub const RESTART: usize = 64;
    /// The first of `connect::AGENTS`.
    pub const AGENT: usize = 65;
    pub const PRINT_SCREEN: usize = 68;
    pub const HOME: usize = 70;
    pub const QUIT: usize = 71;
    /// The first of the animations.
    pub const ANIMATION: usize = 100;
    /// The first of the windows to sit on.
    pub const WINDOW: usize = 200;
}
pub(crate) const SIZES: [f64; 9] = [1., 1.25, 1.5, 1.75, 2., 3., 4., 5., 6.];
const LEVELS: [&str; 4] = ["Moon", "Light", "Normal", "Heavy"];
unsafe fn sub(root: HMENU, label: &str) -> HMENU {
    let menu = CreatePopupMenu();
    AppendMenuW(root, MF_POPUP, menu as _, wide(label).as_ptr());
    menu
}
/// An entry whose label may mark its keyboard letter with `&`.
unsafe fn entry(menu: HMENU, id: usize, label: &str, on: bool) {
    AppendMenuW(
        menu,
        if on {
            MF_CHECKED
        } else if id == 0 {
            MF_GRAYED
        } else {
            MF_STRING
        },
        id,
        wide(label).as_ptr(),
    );
}
/// An entry showing its label as written.
unsafe fn item(menu: HMENU, id: usize, label: &str, on: bool) {
    entry(menu, id, &label.replace('&', "&&"), on)
}
/// One of a set where a single choice applies.
unsafe fn radio(menu: HMENU, id: usize, label: &str, on: bool) {
    item(menu, id, label, false);
    if on {
        CheckMenuRadioItem(menu, id as _, id as _, id as _, MF_BYCOMMAND);
    }
}
unsafe fn separator(menu: HMENU) {
    AppendMenuW(menu, MF_SEPARATOR, 0, null_mut());
}
/// Shows the menu and runs the chosen command. He keeps animating while it is open.
///
/// # Safety
/// Both pointers must be valid and not borrowed elsewhere. The menu's message loop
/// animates through them, so only short borrows are taken here.
pub unsafe fn open(pet: *mut Pet, renderer: *mut render::Renderer, start: Instant) {
    native::match_menu_theme();
    let ((root, windows), hwnd) = {
        let pet = &mut *pet;
        pet.menu_opened();
        // Only Shift is read, and only now, to offer the animation previews.
        let shift = GetAsyncKeyState(i32::from(VK_SHIFT)) < 0;
        (pet.build_menu(shift), pet.hwnd)
    };
    let pt = cursor();
    let previous = GetForegroundWindow();
    SetForegroundWindow(hwnd);
    SetTimer(hwnd, 1, 12, None);
    let id = native::animate_during((pet, renderer, start), || {
        TrackPopupMenu(
            root,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null_mut(),
        )
    }) as usize;
    DestroyMenu(root);
    // Give the keyboard back unless the user already moved to another window.
    if !previous.is_null() && GetForegroundWindow() == hwnd {
        SetForegroundWindow(previous);
    }
    PostMessageW(hwnd, WM_NULL, 0, 0);
    let pet = &mut *pet;
    pet.now = start.elapsed().as_millis() as i64;
    pet.select(id, &windows);
    pet.menu_open = false;
}
impl Pet {
    pub fn home(&mut self) {
        if self.pressed {
            return;
        }
        self.stop_fetch();
        self.clear_climb();
        self.reset_cursor_tracking();
        self.stop_flight();
        self.detach(false);
        let pt = cursor();
        self.dpi = self.display_factor(pt.x, pt.y);
        let r = monitor(pt.x, pt.y).map_or(self.bounds, |m| m.rcWork);
        self.x = (r.right - self.w() - 35) as _;
        self.y = (r.bottom - self.h()) as _;
        self.place();
        self.dirty = true;
        self.react("IDLE");
    }
    fn resize(&mut self, size: f64) {
        let (dx, dy) = self.rescale(size, self.dpi);
        if self.perched() {
            self.desk_x += dx;
            self.desk_y += dy;
            self.resize_perch()
        } else {
            self.place()
        }
    }
    /// What the held pose is called, which he may have left for a moment.
    fn held_label(&self) -> &'static str {
        let passing = self.flying
            || matches!(
                self.action,
                "PAT" | "PERCH_PAT" | "PICKUP" | "PERCH_COYOTE" | "EDGE"
            );
        let shown = if passing {
            self.return_pose
        } else {
            self.action
        };
        let shown = preview_entry(shown);
        animations()
            .find(|clip| clip.0 == shown)
            .map_or("pose", |clip| clip.1)
    }
    unsafe fn build_menu(&self, shift: bool) -> (HMENU, Vec<(HWND, String)>) {
        let s = &self.settings;
        let root = CreatePopupMenu();
        if self.locked {
            let label = format!("&Stop holding: {}", self.held_label());
            entry(root, id::RELEASE, &label, false);
        }
        if self.fetch.is_some() {
            entry(root, id::STOP_FETCH, "Stop &fetch", false);
        } else if let Some(reason) = self.fetch_blocker() {
            entry(root, 0, &format!("Play &fetch ({reason})"), false);
        } else {
            entry(root, id::FETCH, "Play &fetch", false);
        }
        let perch = sub(root, "Sit on a &window");
        if self.perched() {
            item(perch, id::LEAVE_PERCH, "Return to desktop", false)
        }
        let windows = self.windows();
        if windows.is_empty() {
            item(perch, 0, "Move a window down to make room", false)
        }
        for (i, (h, title)) in windows.iter().enumerate() {
            item(perch, id::WINDOW + i, title, *h == self.physics.perch)
        }
        self.build_quiet(root);
        separator(root);
        let music = sub(root, "&Music");
        radio(music, id::MUSIC_OFF, "Off", s.music == "Off");
        for (i, &(tag, label)) in MUSIC.iter().enumerate() {
            let tempo = (tag == "MUSIC_DJ")
                .then(|| self.audio.bpm())
                .flatten()
                .map(|n| format!(" ({n} BPM)"))
                .unwrap_or_default();
            let label = format!("{label}{tempo}");
            radio(music, id::MUSIC + i, &label, s.music == tag);
        }
        let size = sub(root, "Si&ze");
        for (i, &v) in SIZES.iter().enumerate() {
            radio(size, id::SIZE + i, &format!("{v}×"), s.size == v)
        }
        let gravity = sub(root, "&Gravity");
        radio(gravity, id::GRAVITY_OFF, "Off", !s.gravity);
        for (i, level) in LEVELS.iter().enumerate() {
            let on = s.gravity && s.gravity_level == *level;
            radio(gravity, id::GRAVITY + i, level, on)
        }
        self.build_settings(root);
        if shift {
            self.build_animations(root);
        }
        separator(root);
        entry(root, id::HOME, "&Bring home", false);
        entry(root, id::QUIT, "Qui&t Kimmix", false);
        (root, windows)
    }
    unsafe fn build_quiet(&self, root: HMENU) {
        let label = match self.quiet_minutes_left() {
            Some(minutes) => format!("&Quiet mode ({minutes} min left)"),
            None if self.quiet() => "&Quiet mode (on)".into(),
            None => "&Quiet mode".into(),
        };
        let menu = sub(root, &label);
        if self.quiet() {
            item(menu, id::QUIET_OFF, "Turn off", false);
            separator(menu);
        }
        for (id, length, label) in [
            (id::QUIET_HALF_HOUR, Length::HalfHour, "For 30 minutes"),
            (id::QUIET_HOUR, Length::Hour, "For 1 hour"),
            (id::QUIET_OPEN, Length::Open, "Until I turn it off"),
        ] {
            radio(menu, id, label, self.quiet_length() == Some(length));
        }
    }
    unsafe fn build_settings(&self, root: HMENU) {
        let s = &self.settings;
        let menu = sub(root, "S&ettings");
        entry(menu, id::TYPING, "Laptop while &typing", s.typing);
        entry(
            menu,
            id::PRINT_SCREEN,
            "React to &Print Screen",
            s.print_screen,
        );
        entry(menu, id::TOP, "Always &on top", s.top);
        let label = "&Hide during fullscreen";
        entry(menu, id::FULLSCREEN, label, s.hide_fullscreen);
        let startup = !self.test && !self.audit && startup::enabled(startup::NAME);
        entry(menu, id::STARTUP, "Start with &Windows", startup);
        separator(menu);
        let agents = sub(menu, "&Connect coding agents");
        for (i, agent) in connect::AGENTS.iter().enumerate() {
            let state = if self.test || self.audit {
                None
            } else {
                agent.state()
            };
            match state {
                Some(on) => item(agents, id::AGENT + i, agent.name, on),
                None => item(agents, 0, &format!("{} (not found)", agent.name), false),
            }
        }
        separator(menu);
        entry(menu, id::RESTART, "&Restart Kimmix", false);
        let version = concat!("Version ", env!("CARGO_PKG_VERSION"));
        item(menu, 0, version, false);
    }
    unsafe fn build_animations(&self, root: HMENU) {
        let menu = sub(root, "&Animations");
        let mut id = id::ANIMATION;
        for (group, clips) in ANIMATIONS {
            let group = sub(menu, group);
            for &(tag, label) in clips {
                if !self.preview_available(tag) {
                    item(group, 0, label, false);
                } else {
                    radio(
                        group,
                        id,
                        label,
                        self.locked && preview_entry(self.action) == tag,
                    );
                }
                id += 1;
            }
        }
    }
    fn preview_available(&self, tag: &str) -> bool {
        match tag {
            "HIDE_DOWN" => self.perched() && !self.adrift(),
            tag if details::is_nap_dream(tag) => !self.flying,
            "ITCH_START" => {
                !self.perched() && !self.flying && (self.y - self.floor_y()).abs() < 1.0
            }
            "HIGH_FIVE" | "FAKE_DEATH" | "STEAL_POUNCE" | "FISH_CAST" => {
                !self.perched() && !self.flying
            }
            _ => !tag.starts_with("PERCH_") || self.perched() && !self.adrift(),
        }
    }

    /// Shows a clip chosen from the menu, held or once through.
    fn preview(&mut self, tag: &'static str) {
        if !self.preview_available(tag) || self.preview_companion(tag) {
            return;
        }
        match tag {
            "IDLE" | "WALK" | "SIT" | "LURK" | "BOX" | "LAPTOP" | "SIT_D" => self.hold(tag),
            _ if behavior::is_music(tag) || behavior::is_agent_activity(tag) => self.hold(tag),
            "JUMP" | "STAND" | "STAND_D" => {
                self.locked = false;
                self.play(tag, 0, 0)
            }
            "PAT" | "PICKUP" | "CURIOUS" | "SNEEZE" | "REBOOT" | "FALL" | "PANIC" | "DOZE"
            | "STARTLE" | "EDGE" => self.react(tag),
            _ if !self.flying => {
                // The labels name screen sides, which mirroring swaps.
                let action = match tag {
                    "GAZE_LEFT" if self.facing < 0 => "GAZE_RIGHT",
                    "GAZE_RIGHT" if self.facing < 0 => "GAZE_LEFT",
                    action => action,
                };
                self.react(action);
            }
            _ => (),
        }
    }
    fn hold(&mut self, tag: &'static str) {
        self.cancel_companion_preview();
        if self.flying {
            self.hold_after_fall(tag)
        } else {
            self.locked = true;
            self.play(tag, 0, 0)
        }
    }
    /// Off, or a strength, which also turns gravity on.
    fn choose_gravity(&mut self, level: Option<&str>) {
        if let Some(level) = level {
            self.settings.gravity_level = level.into();
        }
        if self.settings.gravity != level.is_some() {
            self.toggle_gravity();
        }
    }
    fn toggle_startup(&mut self) {
        if self.test || self.audit {
            return;
        }
        if !startup::set(startup::NAME, !startup::enabled(startup::NAME)) {
            unsafe {
                native::tray(
                    self.hwnd,
                    windows_sys::Win32::UI::Shell::NIM_MODIFY,
                    "Kimmix • Unable to change startup",
                )
            }
        }
    }
    fn toggle_agent(&mut self, agent: &connect::Agent) {
        if self.test || self.audit {
            return;
        }
        let on = agent.state() != Some(true);
        let (text, icon) = match agent.set(on) {
            Ok(_) if !on => return,
            Ok(note) => (note, MB_ICONINFORMATION),
            Err(error) => (
                format!("{error}\n\nKimmix did not change it."),
                MB_ICONWARNING,
            ),
        };
        // A separate thread keeps him moving while the message is open.
        std::thread::spawn(move || unsafe {
            MessageBoxW(
                null_mut(),
                wide(&text).as_ptr(),
                windows_sys::w!("Kimmix"),
                icon | MB_SETFOREGROUND,
            )
        });
    }
    unsafe fn select(&mut self, id: usize, windows: &[(HWND, String)]) {
        let clip = id
            .checked_sub(id::ANIMATION)
            .and_then(|i| animations().nth(i));
        let window = id.checked_sub(id::WINDOW).and_then(|i| windows.get(i));
        match id {
            id::RELEASE => {
                self.stop_fetch();
                self.signals = Default::default();
                if self.flying {
                    self.locked = false;
                    self.return_pose = "IDLE";
                } else {
                    self.react("IDLE")
                }
            }
            id::LEAVE_PERCH => {
                self.stop_fetch();
                self.detach(true)
            }
            id::FETCH => self.start_fetch(),
            id::STOP_FETCH => self.stop_fetch(),
            id::QUIET_HALF_HOUR => self.start_quiet(Length::HalfHour),
            id::QUIET_HOUR => self.start_quiet(Length::Hour),
            id::QUIET_OPEN => self.start_quiet(Length::Open),
            id::QUIET_OFF => self.end_quiet(),
            id::MUSIC_OFF => self.settings.music = "Off".into(),
            id::MUSIC..=33 => self.settings.music = MUSIC[id - id::MUSIC].0.into(),
            id::SIZE..=48 => self.resize(SIZES[id - id::SIZE]),
            id::GRAVITY_OFF => self.choose_gravity(None),
            id::GRAVITY..=54 => self.choose_gravity(Some(LEVELS[id - id::GRAVITY])),
            id::TYPING => {
                self.settings.typing = !self.settings.typing;
                self.reset_keys();
            }
            id::TOP => {
                self.settings.top = !self.settings.top;
                SetWindowPos(
                    self.hwnd,
                    if self.settings.top {
                        HWND_TOPMOST
                    } else {
                        HWND_NOTOPMOST
                    },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            id::FULLSCREEN => self.settings.hide_fullscreen = !self.settings.hide_fullscreen,
            id::PRINT_SCREEN => self.settings.print_screen = !self.settings.print_screen,
            id::STARTUP => self.toggle_startup(),
            id::AGENT..=66 => self.toggle_agent(&connect::AGENTS[id - id::AGENT]),
            id::HOME => self.home(),
            id::RESTART | id::QUIT => {
                self.restart = id == id::RESTART;
                self.quit = true
            }
            _ => {
                if let Some((tag, _)) = clip {
                    self.stop_fetch();
                    self.preview(tag);
                } else if let Some((h, _)) = window {
                    self.stop_fetch();
                    self.perch(*h)
                } else {
                    return;
                }
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
fn animation(tag: &str) -> usize {
    id::ANIMATION + animations().position(|clip| clip.0 == tag).unwrap()
}

#[cfg(test)]
const SEATED_PREVIEWS: [&str; 6] = [
    "PERCH_COYOTE",
    "PERCH_LEAN_BACK",
    "PERCH_LEAN_FORWARD",
    "PERCH_WOBBLE",
    "PERCH_SLIP_BACK",
    "PERCH_SLIP_FORWARD",
];

#[test]
fn commands() {
    let mut p = Pet::new();
    p.test = true;
    p.x = (p.bounds.left + 320) as f64;
    p.y = (p.bounds.top + 300) as f64;
    p.place();
    let center = p.x + p.w() as f64 / 2.;
    let bottom = p.y + p.h() as f64;
    for (i, &size) in SIZES.iter().enumerate() {
        unsafe { p.select(id::SIZE + i, &[]) };
        assert_eq!(p.settings.size, size);
        assert_eq!(p.x + p.w() as f64 / 2., center);
        assert_eq!(p.y + p.h() as f64, bottom);
    }
    for tag in [
        "IDLE",
        "WALK",
        "SIT",
        "LURK",
        "BOX",
        "LAPTOP",
        "SIT_D",
        "MUSIC_DJ",
        "AGENT_SUBS",
    ] {
        unsafe { p.select(animation(tag), &[]) };
        assert_eq!((p.action, p.locked), (tag, true));
    }
    for (i, &(tag, _)) in MUSIC.iter().enumerate() {
        unsafe { p.select(id::MUSIC + i, &[]) };
        assert_eq!(p.settings.music, tag);
    }
    // Gaps between the ids, such as those of switches that are gone, do nothing.
    p.dirty = false;
    let settings = serde_json::to_value(&p.settings).unwrap();
    for id in [0, 3, 12, 16, 34, 38, 39, 49, 55, 59, 67, 72, 73, 99, 199] {
        unsafe { p.select(id, &[]) };
        assert!(!p.dirty && p.action == "AGENT_SUBS", "{id}");
        assert_eq!(serde_json::to_value(&p.settings).unwrap(), settings);
    }
    unsafe {
        p.select(id::RELEASE, &[]);
        p.select(id::MUSIC_OFF, &[])
    };
    assert!(!p.locked && p.action == "IDLE" && p.settings.music == "Off");
    for (id, key) in [
        (id::TYPING, "Typing"),
        (id::PRINT_SCREEN, "PrintScreen"),
        (id::TOP, "Top"),
        (id::FULLSCREEN, "HideFullscreen"),
    ] {
        let mut expected = serde_json::to_value(&p.settings).unwrap();
        expected[key] = false.into();
        unsafe { p.select(id, &[]) };
        assert_eq!(serde_json::to_value(&p.settings).unwrap(), expected);
        unsafe { p.select(id, &[]) };
    }
    assert!(
        p.settings.typing
            && p.settings.print_screen
            && p.settings.top
            && p.settings.hide_fullscreen
    );
    for (id, quiet) in [
        (id::QUIET_HALF_HOUR, true),
        (id::QUIET_OFF, false),
        (id::QUIET_HOUR, true),
        (id::QUIET_OPEN, true),
        (id::QUIET_OFF, false),
    ] {
        unsafe { p.select(id, &[]) };
        assert_eq!(p.quiet(), quiet);
    }
}

#[test]
fn gravity_choices_turn_it_on_and_off() {
    let mut p = Pet::new();
    p.test = true;
    for (i, &level) in LEVELS.iter().enumerate() {
        p.settings.gravity = false;
        unsafe { p.select(id::GRAVITY + i, &[]) };
        assert!(p.settings.gravity && p.settings.gravity_level == level);
        unsafe { p.select(id::GRAVITY + i, &[]) };
        assert!(p.settings.gravity && p.settings.gravity_level == level);
    }
    p.sit_for_test();
    p.play("WALK", 0, 0);
    unsafe { p.select(id::GRAVITY_OFF, &[]) };
    assert!(!p.settings.gravity && p.perched() && p.action == "PERCH");
    unsafe { p.select(id::GRAVITY_OFF, &[]) };
    assert!(!p.settings.gravity && p.settings.gravity_level == "Heavy");

    let mut p = Pet::new();
    p.test = true;
    p.launch(0.0, 0.0, false);
    unsafe { p.select(id::GRAVITY_OFF, &[]) };
    assert!(!p.flying && p.action == "IDLE");
}

#[cfg(test)]
struct Entry {
    label: String,
    grayed: bool,
    checked: bool,
    radio: bool,
    sub: Vec<Entry>,
}

/// Reads a menu back from Windows.
#[cfg(test)]
unsafe fn read(menu: HMENU) -> Vec<Entry> {
    (0..GetMenuItemCount(menu) as u32)
        .filter_map(|i| {
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as _,
                fMask: MIIM_FTYPE | MIIM_STATE | MIIM_SUBMENU,
                ..Default::default()
            };
            assert!(GetMenuItemInfoW(menu, i, 1, &mut info) != 0);
            if info.fType & MFT_SEPARATOR != 0 {
                return None;
            }
            let mut text = [0; 512];
            let n = GetMenuStringW(menu, i, text.as_mut_ptr(), 512, MF_BYPOSITION);
            Some(Entry {
                label: String::from_utf16_lossy(&text[..n as usize]),
                grayed: info.fState & MFS_GRAYED != 0,
                checked: info.fState & MFS_CHECKED != 0,
                radio: info.fType & MFT_RADIOCHECK != 0,
                sub: if info.hSubMenu.is_null() {
                    Vec::new()
                } else {
                    read(info.hSubMenu)
                },
            })
        })
        .collect()
}

#[cfg(test)]
fn shown(pet: &Pet, shift: bool) -> Vec<Entry> {
    unsafe {
        let (menu, _) = pet.build_menu(shift);
        let entries = read(menu);
        DestroyMenu(menu);
        entries
    }
}

#[cfg(test)]
fn labels(entries: &[Entry]) -> Vec<&str> {
    entries.iter().map(|e| e.label.as_str()).collect()
}

#[cfg(test)]
fn under<'a>(entries: &'a [Entry], start: &str) -> &'a [Entry] {
    &entries
        .iter()
        .find(|e| e.label.starts_with(start))
        .unwrap()
        .sub
}

#[cfg(test)]
fn unique_letters(entries: &[Entry]) {
    let letters: Vec<_> = entries
        .iter()
        .filter_map(|e| {
            let label = e.label.replace("&&", "");
            let at = label.find('&')?;
            label[at + 1..].chars().next()?.to_lowercase().next()
        })
        .collect();
    let distinct: std::collections::HashSet<_> = letters.iter().collect();
    assert_eq!(distinct.len(), letters.len(), "{:?}", labels(entries));
}

#[test]
fn the_menu_lists_actions_and_a_few_settings() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    let menu = shown(&p, false);
    assert_eq!(
        labels(&menu)[1..],
        [
            "Sit on a &window",
            "&Quiet mode",
            "&Music",
            "Si&ze",
            "&Gravity",
            "S&ettings",
            "&Bring home",
            "Qui&t Kimmix"
        ]
    );
    assert!(menu[0].label.starts_with("Play &fetch"));
    let version = format!("Version {}", env!("CARGO_PKG_VERSION"));
    assert_eq!(
        labels(under(&menu, "S&ettings")),
        [
            "Laptop while &typing",
            "React to &Print Screen",
            "Always &on top",
            "&Hide during fullscreen",
            "Start with &Windows",
            "&Connect coding agents",
            "&Restart Kimmix",
            version.as_str()
        ]
    );
    assert!(under(&menu, "S&ettings").last().unwrap().grayed);
    assert_eq!(
        labels(under(&menu, "&Quiet")),
        ["For 30 minutes", "For 1 hour", "Until I turn it off"]
    );
    for (start, chosen) in [
        ("&Music", "DJ scratch"),
        ("Si&ze", "3×"),
        ("&Gravity", "Normal"),
    ] {
        let on: Vec<_> = under(&menu, start).iter().filter(|e| e.checked).collect();
        assert!(on.len() == 1 && on[0].radio && on[0].label == chosen);
    }
    unique_letters(&menu);
    unique_letters(under(&menu, "S&ettings"));

    p.locked = true;
    p.play("BOX", 0, 0);
    p.start_quiet(Length::HalfHour);
    p.now += 8 * 60_000 + 1;
    let menu = shown(&p, true);
    assert_eq!(menu[0].label, "&Stop holding: Peekaboo box");
    assert_eq!(menu[1].label, "Play &fetch (stop holding first)");
    assert!(menu[1].grayed);
    assert!(labels(&menu).contains(&"&Quiet mode (22 min left)"));
    assert!(labels(&menu).contains(&"&Animations"));
    let quiet = under(&menu, "&Quiet");
    assert_eq!(quiet[0].label, "Turn off");
    assert!(quiet[1].checked && quiet[1].radio && !quiet[2].checked);
    unique_letters(&menu);
    p.start_quiet(Length::Open);
    assert!(labels(&shown(&p, false)).contains(&"&Quiet mode (on)"));
}

#[test]
fn every_clip_is_reachable_from_exactly_one_entry() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    let mut listed: Vec<_> = animations().map(|clip| clip.0).collect();
    // The ball is the toy's sprite, not one of his.
    for &tag in p.clips.keys().filter(|&&tag| tag != "BALL") {
        // A seated version is what its standing entry shows on a window.
        let reached = listed
            .iter()
            .filter(|&&entry| entry == preview_entry(tag) || details::seated_clip(entry) == tag)
            .count();
        assert_eq!(reached, 1, "{tag}");
    }
    let count = listed.len();
    listed.sort_unstable();
    listed.dedup();
    assert_eq!(listed.len(), count);
    for seated in [false, true] {
        if seated {
            p.sit_for_test();
        }
        let menu = shown(&p, true);
        let groups = under(&menu, "&Animations");
        assert_eq!(labels(groups), ANIMATIONS.map(|group| group.0));
        assert_eq!(groups.iter().map(|g| g.sub.len()).sum::<usize>(), count);
        let grayed = groups.iter().flat_map(|g| &g.sub).filter(|e| e.grayed);
        assert_eq!(
            grayed.count(),
            if seated { 5 } else { SEATED_PREVIEWS.len() + 1 }
        );
    }
}

#[test]
fn companion_previews_respect_the_current_pose() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    p.play("IDLE", 0, 0);
    p.preview("HIDE_DOWN");
    assert_eq!(p.action, "IDLE");
    for tag in ["FISH_CAST", "STEAL_POUNCE"] {
        p.preview(tag);
        assert_eq!(p.action, tag);
        p.preview("BOX");
        assert!(p.locked && p.action == "BOX");
        p.react("IDLE");
    }
    p.sit_for_test();
    for tag in [
        "HIGH_FIVE",
        "FAKE_DEATH",
        "STEAL_POUNCE",
        "FISH_CAST",
        "ITCH_START",
    ] {
        assert!(!p.preview_available(tag));
        p.preview(tag);
        assert!(p.perched() && p.action == "PERCH");
    }
    p.preview("HIDE_DOWN");
    assert_eq!(p.action, "HIDE_DOWN");
}

#[test]
fn dream_previews_play_once_and_leave_a_fall_alone() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    for (tag, return_to) in [("SIT_DREAM_RAM", "IDLE"), ("LURK_DREAM_BALL", "PERCH")] {
        if return_to == "PERCH" {
            p.sit_for_test();
        }
        p.preview(tag);
        assert!(p.locked && p.action == tag);
        let (first, last) = p.clips[tag];
        for _ in first..=last {
            p.advance();
        }
        assert!(!p.locked && p.action == return_to);
    }
    p.launch(0.0, 0.0, false);
    let falling = p.action;
    for tag in ["SIT_DREAM_RAM", "LURK_DREAM_BALL"] {
        assert!(!p.preview_available(tag));
        p.preview(tag);
        assert!(p.flying && p.action == falling);
    }
}

#[test]
fn reaction_previews_play_once_without_follow_ups() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    for facing in [1, -1] {
        p.facing = facing;
        for (tag, label) in [
            "GAZE_LEFT",
            "GAZE_RIGHT",
            "GAZE_UP",
            "GAZE_DOWN",
            "DUCK",
            "DIZZY",
            "WAG",
            "PEEK",
            "LAPTOP_DOZE",
            "EMBARRASSED",
            "GLITCH",
            "BOOP",
            "HIGH_FIVE",
            "FAKE_DEATH",
            "USB_IN",
            "USB_OUT",
        ]
        .into_iter()
        .chain(SEATED_PREVIEWS)
        .map(|tag| (tag, tag))
        {
            unsafe { p.select(animation(tag), &[]) };
            // Greyed out away from a window.
            if tag.starts_with("PERCH_") {
                assert_eq!(p.action, "IDLE", "{label}");
                continue;
            }
            let shown = match (tag, facing) {
                ("GAZE_LEFT", -1) => "GAZE_RIGHT",
                ("GAZE_RIGHT", -1) => "GAZE_LEFT",
                _ => tag,
            };
            assert_eq!((p.action, p.locked), (shown, false), "{label}");
            let (first, last) = p.clips[shown];
            for _ in first..=last {
                p.advance();
            }
            assert_eq!(p.action, "IDLE", "{label}");
        }
    }
    p.flying = true;
    unsafe { p.select(animation("WAG"), &[]) };
    assert_eq!(p.action, "IDLE");
}

#[test]
fn gaze_previews_on_a_window_stay_seated() {
    use render::{GAZE_CLIPS, PERCH_GAZE_CLIPS};
    let mut p = Pet::new();
    p.test = true;
    for facing in [1, -1] {
        for (i, tag) in GAZE_CLIPS.into_iter().enumerate() {
            p.sit_for_test();
            p.facing = facing;
            let id = animation(tag);
            unsafe { p.select(id, &[]) };
            // Mirroring swaps the sides.
            let shown = if facing < 0 && i < 2 { 1 - i } else { i };
            let shown = PERCH_GAZE_CLIPS[shown];
            assert_eq!((p.action, p.locked), (shown, false), "{tag}");
            let (first, last) = p.clips[shown];
            for _ in first..=last {
                p.advance();
            }
            assert!(p.perched());
            assert_eq!(p.action, "PERCH", "{tag}");
        }
    }
}

#[test]
fn wag_and_twitch_previews_on_a_window_stay_seated() {
    let mut p = Pet::new();
    p.test = true;
    let wag = animation("WAG");
    let twitch = animation("EAR_TWITCH");
    for (id, shown) in [(wag, "PERCH_WAG"), (twitch, "PERCH_EAR_TWITCH")] {
        p.sit_for_test();
        unsafe { p.select(id, &[]) };
        assert_eq!((p.action, p.locked), (shown, false));
        let (first, last) = p.clips[shown];
        for _ in first..=last {
            p.advance();
        }
        assert!(p.perched());
        assert_eq!((p.action, p.frame), ("PERCH", p.clips["PERCH"].0 + 1));
    }
}

#[test]
fn reaction_previews_on_a_window_stay_seated() {
    let mut p = Pet::new();
    p.test = true;
    for (tag, shown) in [
        ("BOOP", "PERCH_BOOP"),
        ("USB_IN", "PERCH_USB_IN"),
        ("USB_OUT", "PERCH_USB_OUT"),
        ("DUCK", "PERCH_DUCK"),
        ("DIZZY", "PERCH_DIZZY"),
        ("EMBARRASSED", "PERCH_EMBARRASSED"),
        ("GLITCH", "PERCH_GLITCH"),
        ("PERCH_COYOTE", "PERCH_COYOTE"),
        ("PERCH_LEAN_BACK", "PERCH_LEAN_BACK"),
        ("PERCH_LEAN_FORWARD", "PERCH_LEAN_FORWARD"),
        ("PERCH_WOBBLE", "PERCH_WOBBLE"),
        ("PERCH_SLIP_BACK", "PERCH_SLIP_BACK"),
        ("PERCH_SLIP_FORWARD", "PERCH_SLIP_FORWARD"),
    ] {
        p.sit_for_test();
        let id = animation(tag);
        unsafe { p.select(id, &[]) };
        assert_eq!((p.action, p.locked), (shown, false));
        let (first, last) = p.clips[shown];
        for _ in first..=last {
            p.advance();
        }
        assert!(p.perched() && !p.adrift());
        let offset = i32::from(!tag.starts_with("PERCH_"));
        let frame = p.clips["PERCH"].0 + offset as usize;
        assert_eq!((p.action, p.frame), ("PERCH", frame));
    }
}

#[test]
fn picks_during_a_fall() {
    for (id, pose, sleepy) in [
        ("BOX", "BOX", false),
        ("BOX", "BOX", true),
        ("MUSIC_CHILL", "MUSIC_CHILL", false),
        ("MUSIC_CHILL", "MUSIC_CHILL", true),
        ("AGENT_BUILD", "AGENT_BUILD", true),
        ("", "IDLE", false),
    ] {
        let mut p = Pet::new();
        p.test = true;
        p.settings.platforms = false;
        p.settings.sleep = false;
        p.settings.roam = false;
        p.now = 10_000;
        p.x = f64::from(p.bounds.left + 200);
        p.y = p.floor_y() - 100.0;
        if id.is_empty() {
            p.locked = true;
            p.play("BOX", 0, 0);
        }
        p.launch(0.0, 0.0, sleepy);
        let command = if id.is_empty() {
            id::RELEASE
        } else {
            animation(id)
        };
        unsafe { p.select(command, &[]) };
        assert!(p.flying);
        assert_eq!(
            p.action,
            if sleepy && id.is_empty() {
                "DOZE"
            } else {
                "FALL"
            }
        );
        for _ in 0..200 {
            p.now += 16;
            p.tick();
        }
        assert!(!p.flying);
        assert_eq!(
            (p.action, p.locked),
            (pose, !id.is_empty()),
            "{id} {sleepy}"
        );
    }
}
