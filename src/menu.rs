use super::*;
use native::{cursor, wide};
const POSES: [(&str, &str); 20] = [
    ("IDLE", "Idle"),
    ("WALK", "Walk"),
    ("SIT", "Sleepy cat"),
    ("STAND", "Stretch"),
    ("JUMP", "Glitch jump"),
    ("LURK", "Cranberry blanket"),
    ("BOX", "Peekaboo box"),
    ("LAPTOP", "Laptop"),
    ("SIT_D", "Dramatic flop"),
    ("STAND_D", "Spring up"),
    ("PAT", "Happy head pats"),
    ("PICKUP", "Surprised pickup"),
    ("CURIOUS", "Curious ears"),
    ("SNEEZE", "Sneeze"),
    ("REBOOT", "Visor reboot"),
    ("FALL", "Free fall"),
    ("PANIC", "Panic fall"),
    ("DOZE", "Sleepy fall"),
    ("STARTLE", "Startled wake-up"),
    ("EDGE", "Edge hesitation"),
];
const DETAILS: [(&str, &str); 4] = [
    ("BLINK", "Blink"),
    ("EAR_TWITCH", "Ear twitch"),
    ("CLIMB", "Climb"),
    ("PULL_UP", "Pull up"),
];
const REACTIONS: [(&str, &str); 17] = [
    ("GAZE_LEFT", "Gaze left"),
    ("GAZE_RIGHT", "Gaze right"),
    ("GAZE_UP", "Gaze up"),
    ("GAZE_DOWN", "Gaze down"),
    ("DUCK", "Cursor duck"),
    ("DIZZY", "Dizzy"),
    ("WAG", "Tail wag"),
    ("PEEK", "Sleepy peek"),
    ("LAPTOP_DOZE", "Laptop doze"),
    ("EMBARRASSED", "Embarrassed"),
    ("GLITCH", "Visor glitch"),
    ("PERCH_COYOTE", "Window gone"),
    ("PERCH_LEAN_BACK", "Lean back"),
    ("PERCH_LEAN_FORWARD", "Lean forward"),
    ("PERCH_WOBBLE", "Wobble"),
    ("PERCH_SLIP_BACK", "Slip back"),
    ("PERCH_SLIP_FORWARD", "Slip forward"),
];
const MUSIC: [(&str, &str); 3] = [
    ("MUSIC_DJ", "DJ scratch"),
    ("MUSIC_CHILL", "Headphone nod"),
    ("MUSIC_DANCE", "Equalizer dance"),
];
const AGENT_POSES: [(&str, &str); 5] = [
    ("AGENT_THINK", "Agent thinking"),
    ("AGENT_TYPE", "Agent typing"),
    ("AGENT_BUILD", "Agent building"),
    ("AGENT_SUB1", "One subagent"),
    ("AGENT_SUBS", "Multiple subagents"),
];
pub(crate) const SIZES: [f64; 9] = [1., 1.25, 1.5, 1.75, 2., 3., 4., 5., 6.];
const LEVELS: [&str; 4] = ["Moon", "Light", "Normal", "Heavy"];
unsafe fn sub(root: HMENU, label: &str) -> HMENU {
    let menu = CreatePopupMenu();
    AppendMenuW(root, MF_POPUP, menu as _, wide(label).as_ptr());
    menu
}
unsafe fn item(menu: HMENU, id: usize, label: &str, on: bool) {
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
        wide(&label.replace('&', "&&")).as_ptr(),
    );
}
/// Shows the menu and runs the chosen command. He keeps animating while it is open.
///
/// # Safety
/// Both pointers must be valid and not borrowed elsewhere. The menu's message loop
/// animates through them, so only short borrows are taken here.
pub unsafe fn open(pet: *mut Pet, renderer: *mut render::Renderer, start: Instant) {
    let ((root, windows), hwnd) = {
        let pet = &mut *pet;
        pet.menu_opened();
        (pet.build_menu(), pet.hwnd)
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
        self.flying = false;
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
    unsafe fn build_menu(&self) -> (HMENU, Vec<(HWND, String)>) {
        let s = &self.settings;
        let root = CreatePopupMenu();
        item(root, 1, "Automatic", !self.locked);
        let play = sub(root, "Play");
        if self.fetch.is_some() {
            item(play, 71, "Stop Play", false);
        } else if let Some(reason) = self.fetch_blocker() {
            item(play, 0, reason, false);
        } else {
            item(play, 70, "Fetch", false);
        }
        let perch = sub(root, "Perch on window");
        if self.perched() {
            item(perch, 2, "Return to desktop", false)
        }
        let windows = self.windows();
        if windows.is_empty() {
            item(perch, 0, "Move a window down to make room", false)
        }
        for (i, (h, title)) in windows.iter().enumerate() {
            item(perch, 200 + i, title, *h == self.physics.perch)
        }
        let physics = sub(root, "Physics");
        for (i, (name, on)) in [
            ("Enable gravity", s.gravity),
            ("Land on windows", s.platforms),
            ("Jump between windows", s.window_jumps),
            ("Allow throwing", s.throwing),
            ("Bounce on impact", s.bounce),
            ("Hard landing reactions", s.hard_landing),
        ]
        .into_iter()
        .enumerate()
        {
            item(physics, 10 + i, name, on)
        }
        item(physics, 72, "Climb window sides", s.window_climbing);
        item(physics, 16, "Balance on moving windows", s.balance);
        let strength = sub(physics, "Gravity strength");
        for (i, l) in LEVELS.iter().enumerate() {
            item(strength, 20 + i, l, s.gravity_level == *l)
        }
        let poses = sub(root, "Animations");
        let music = sub(root, "When music plays");
        item(music, 30, "Off", s.music == "Off");
        for (i, &(k, l)) in POSES.iter().chain(&MUSIC).chain(&AGENT_POSES).enumerate() {
            item(poses, 100 + i, l, self.locked && self.action == k)
        }
        for (i, &(_, label)) in DETAILS.iter().enumerate() {
            item(poses, 74 + i, label, false);
        }
        let reactions = sub(poses, "Reactions");
        for (i, &(tag, label)) in REACTIONS.iter().enumerate() {
            // Those are only drawn sitting on a window.
            let id = if tag.starts_with("PERCH_") && !self.perched() {
                0
            } else {
                78 + i
            };
            item(reactions, id, label, false);
        }
        item(root, 73, "Idle details", s.idle_details);
        for (i, &(k, l)) in MUSIC.iter().enumerate() {
            item(music, 31 + i, l, s.music == k)
        }
        AppendMenuW(music, MF_SEPARATOR, 0, null_mut());
        let tempo = self
            .audio
            .bpm()
            .map(|n| format!(" ({n} BPM)"))
            .unwrap_or_default();
        item(music, 38, &format!("Sync DJ to beat{tempo}"), s.beat_sync);
        item(music, 39, "Show output level on DJ deck", s.dj_meter);
        let size = sub(root, "Size");
        for (i, &v) in SIZES.iter().enumerate() {
            item(size, 40 + i, &format!("{v}×"), s.size == v)
        }
        for (i, (name, on)) in [
            ("Roam", s.roam),
            ("Laptop while typing", s.typing),
            ("Rest after 1 minute", s.sleep),
            ("Hide during fullscreen", s.hide_fullscreen),
            ("Always on top", s.top),
            ("React to signals", s.signals),
        ]
        .into_iter()
        .enumerate()
        {
            item(root, 50 + i, name, on)
        }
        item(root, 63, "Notice nearby pointer", s.cursor_awareness);
        item(root, 64, "React to recent play and pats", s.mood);
        let startup = !self.test && !self.audit && startup::enabled(startup::NAME);
        item(root, 56, "Start with Windows", startup);
        let agents = sub(root, "Connect coding agents");
        for (i, agent) in connect::AGENTS.iter().enumerate() {
            let state = if self.test || self.audit {
                None
            } else {
                agent.state()
            };
            match state {
                Some(on) => item(agents, 57 + i, agent.name, on),
                None => item(agents, 0, &format!("{} (not found)", agent.name), false),
            }
        }
        AppendMenuW(root, MF_SEPARATOR, 0, null_mut());
        item(root, 60, "Bring home", false);
        item(root, 61, "Restart Kimmix", false);
        item(root, 62, "Quit Kimmix", false);
        (root, windows)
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
            Ok(note) => {
                self.settings.signals = true;
                (note, MB_ICONINFORMATION)
            }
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
        if id != 0 && !matches!(id, 70 | 71) {
            self.stop_fetch();
        }
        let s = &mut self.settings;
        match id {
            70 => self.start_fetch(),
            71 => self.stop_fetch(),
            72 => s.window_climbing = !s.window_climbing,
            73 => {
                s.idle_details = !s.idle_details;
                self.details = Default::default();
            }
            74..=77 => {
                if !self.flying {
                    self.react(DETAILS[id - 74].0);
                }
            }
            78..=94 => {
                if !self.flying {
                    // The labels name screen sides, which mirroring swaps.
                    let action = match REACTIONS[id - 78].0 {
                        "GAZE_LEFT" if self.facing < 0 => "GAZE_RIGHT",
                        "GAZE_RIGHT" if self.facing < 0 => "GAZE_LEFT",
                        action => action,
                    };
                    // Seated ones need a window, and do not restart a real fall.
                    if !action.starts_with("PERCH_") || self.perched() && !self.adrift() {
                        self.react(action);
                    }
                }
            }
            1 => {
                self.signals = Default::default();
                if self.flying {
                    self.locked = false;
                    self.return_pose = "IDLE";
                } else {
                    self.react("IDLE")
                }
            }
            2 => self.detach(true),
            10 => self.toggle_gravity(),
            11 => {
                s.platforms = !s.platforms;
                if !s.platforms && s.gravity && self.perched() {
                    self.drop_window()
                }
            }
            12 => s.window_jumps = !s.window_jumps,
            16 => s.balance = !s.balance,
            13 => s.throwing = !s.throwing,
            14 => s.bounce = !s.bounce,
            15 => s.hard_landing = !s.hard_landing,
            20..=23 => s.gravity_level = LEVELS[id - 20].into(),
            30 => s.music = "Off".into(),
            31..=33 => s.music = MUSIC[id - 31].0.into(),
            38 => s.beat_sync = !s.beat_sync,
            39 => s.dj_meter = !s.dj_meter,
            40..=48 => self.resize(SIZES[id - 40]),
            50 => {
                s.roam = !s.roam;
                if self.action == "WALK" {
                    self.react("IDLE")
                }
            }
            51 => s.typing = !s.typing,
            52 => s.sleep = !s.sleep,
            53 => s.hide_fullscreen = !s.hide_fullscreen,
            54 => {
                s.top = !s.top;
                SetWindowPos(
                    self.hwnd,
                    if s.top { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
            55 => {
                s.signals = !s.signals;
                self.signals = Default::default();
            }
            56 => self.toggle_startup(),
            57..=58 => self.toggle_agent(&connect::AGENTS[id - 57]),
            60 => self.home(),
            61 | 62 => {
                self.restart = id == 61;
                self.quit = true
            }
            63 => self.toggle_cursor_awareness(),
            64 => self.toggle_mood(),
            100..=109 => {
                let key = POSES[id - 100].0;
                let held = !matches!(key, "JUMP" | "STAND" | "STAND_D");
                if held && self.flying {
                    self.hold_after_fall(key)
                } else {
                    self.locked = held;
                    self.play(key, 0, 0)
                }
            }
            110..=119 => self.react(POSES[id - 100].0),
            120..=127 => {
                let key = MUSIC.iter().chain(&AGENT_POSES).nth(id - 120).unwrap().0;
                if self.flying {
                    self.hold_after_fall(key)
                } else {
                    self.locked = true;
                    self.play(key, 0, 0)
                }
            }
            200.. => {
                if let Some((h, _)) = windows.get(id - 200) {
                    self.perch(*h)
                }
            }
            _ => return,
        }
        self.dirty = true;
    }
}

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
        unsafe { p.select(40 + i, &[]) };
        assert_eq!(p.settings.size, size);
        assert_eq!(p.x + p.w() as f64 / 2., center);
        assert_eq!(p.y + p.h() as f64, bottom);
    }
    for (i, &(tag, _)) in POSES.iter().chain(&MUSIC).chain(&AGENT_POSES).enumerate() {
        unsafe { p.select(100 + i, &[]) };
        assert_eq!(p.action, tag);
        if i >= POSES.len() + MUSIC.len() {
            assert!(p.locked);
        }
    }
    for (i, &(tag, _)) in MUSIC.iter().enumerate() {
        unsafe { p.select(31 + i, &[]) };
        assert_eq!(p.settings.music, tag);
    }
    for id in (34..=37).chain(128..=131) {
        unsafe { p.select(id, &[]) };
        assert_eq!(p.settings.music, "MUSIC_DANCE");
        assert_eq!(p.action, "AGENT_SUBS");
    }
    unsafe {
        p.select(1, &[]);
        p.select(30, &[])
    };
    assert!(!p.locked && p.settings.music == "Off");
    for id in [
        10, 11, 12, 13, 14, 15, 16, 38, 39, 50, 51, 52, 53, 55, 63, 64, 72, 73,
    ] {
        let initial = serde_json::to_value(&p.settings).unwrap();
        unsafe { p.select(id, &[]) };
        assert_ne!(serde_json::to_value(&p.settings).unwrap(), initial);
        unsafe { p.select(id, &[]) };
        assert_eq!(serde_json::to_value(&p.settings).unwrap(), initial);
    }
}

#[test]
fn reaction_previews_play_once_without_follow_ups() {
    let mut p = Pet::new();
    p.test = true;
    p.y = p.floor_y();
    for facing in [1, -1] {
        p.facing = facing;
        for (i, &(tag, label)) in REACTIONS.iter().enumerate() {
            unsafe { p.select(78 + i, &[]) };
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
    unsafe { p.select(84, &[]) };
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
            let id = 78 + REACTIONS.iter().position(|r| r.0 == tag).unwrap();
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
    let wag = 78 + REACTIONS.iter().position(|r| r.0 == "WAG").unwrap();
    let twitch = 74 + DETAILS.iter().position(|r| r.0 == "EAR_TWITCH").unwrap();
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
        let id = 78 + REACTIONS.iter().position(|r| r.0 == tag).unwrap();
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
        (106, "BOX", false),
        (106, "BOX", true),
        (121, "MUSIC_CHILL", false),
        (121, "MUSIC_CHILL", true),
        (125, "AGENT_BUILD", true),
        (1, "IDLE", false),
    ] {
        let mut p = Pet::new();
        p.test = true;
        p.settings.platforms = false;
        p.settings.sleep = false;
        p.settings.roam = false;
        p.now = 10_000;
        p.x = f64::from(p.bounds.left + 200);
        p.y = p.floor_y() - 100.0;
        if id == 1 {
            p.locked = true;
            p.play("BOX", 0, 0);
        }
        p.launch(0.0, 0.0, sleepy);
        unsafe { p.select(id, &[]) };
        assert!(p.flying);
        assert_eq!(p.action, if sleepy && id == 1 { "DOZE" } else { "FALL" });
        for _ in 0..200 {
            p.now += 16;
            p.tick();
        }
        assert!(!p.flying);
        assert_eq!((p.action, p.locked), (pose, id != 1), "{id} {sleepy}");
    }
}
