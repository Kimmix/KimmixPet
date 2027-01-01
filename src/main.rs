#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, fs, path::PathBuf, ptr::null_mut, time::Instant};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::*,
    },
};
mod audio;
mod audit;
mod awareness;
mod behavior;
mod check;
mod connect;
mod details;
mod gesture;
mod menu;
mod mood;
mod native;
mod physics;
mod quiet;
mod render;
mod signal;
mod startup;
mod toys;
use behavior::Behavior;
use physics::Physics;

#[derive(Serialize, Deserialize, Clone)]
#[serde(default, rename_all = "PascalCase")]
struct Settings {
    size: f64,
    typing: bool,
    print_screen: bool,
    top: bool,
    x: Option<i32>,
    y: Option<i32>,
    music: String,
    hide_fullscreen: bool,
    gravity: bool,
    gravity_level: String,
    /// Quiet mode until it is turned off.
    quiet: bool,
    // His behaviours are there to be discovered, so they are always on. They are
    // fields only so that tests can switch one off.
    #[serde(skip)]
    roam: bool,
    #[serde(skip)]
    cursor_awareness: bool,
    #[serde(skip)]
    mood: bool,
    #[serde(skip)]
    sleep: bool,
    #[serde(skip)]
    beat_sync: bool,
    #[serde(skip)]
    dj_meter: bool,
    #[serde(skip)]
    platforms: bool,
    #[serde(skip)]
    throwing: bool,
    #[serde(skip)]
    bounce: bool,
    #[serde(skip)]
    hard_landing: bool,
    #[serde(skip)]
    window_jumps: bool,
    #[serde(skip)]
    window_climbing: bool,
    #[serde(skip)]
    idle_details: bool,
    #[serde(skip)]
    signals: bool,
    #[serde(skip)]
    balance: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            size: 3.,
            typing: true,
            print_screen: true,
            top: true,
            x: None,
            y: None,
            music: "MUSIC_DJ".into(),
            hide_fullscreen: true,
            gravity: true,
            gravity_level: "Normal".into(),
            quiet: false,
            roam: true,
            cursor_awareness: true,
            mood: true,
            sleep: true,
            beat_sync: true,
            dj_meter: true,
            platforms: true,
            throwing: true,
            bounce: true,
            hard_landing: true,
            window_jumps: true,
            window_climbing: true,
            idle_details: true,
            signals: true,
            balance: true,
        }
    }
}
fn settings_path() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap())
        .join("KimmixPet-Rust")
        .join("settings.json")
}
impl Settings {
    fn load() -> Self {
        let path = settings_path();
        let mut s = match fs::read(&path) {
            Ok(bytes) => Self::parse(&bytes).unwrap_or_else(|| {
                // Keep an unreadable file recoverable before the next save replaces it.
                let _ = fs::copy(&path, path.with_extension("invalid.json"));
                Self::default()
            }),
            Err(_) => Self::default(),
        };
        s.size = s.size.clamp(1., 6.);
        if s.music != "Off" && !behavior::is_music(&s.music) {
            s.music = "Off".into();
        }
        s
    }
    /// Falls back to the default for each invalid value and keeps the rest.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let saved: serde_json::Map<String, serde_json::Value> =
            serde_json::from_slice(bytes).ok()?;
        let mut settings = Self::default();
        let mut valid = serde_json::Map::new();
        for (key, value) in saved {
            valid.insert(key.clone(), value);
            match serde_json::from_value(valid.clone().into()) {
                Ok(parsed) => settings = parsed,
                Err(_) => {
                    valid.remove(&key);
                }
            }
        }
        Some(settings)
    }
}
#[derive(Default)]
struct Pet {
    settings: Settings,
    hwnd: HWND,
    bounds: RECT,
    x: f64,
    y: f64,
    desk_x: f64,
    desk_y: f64,
    pickup_desk_x: f64,
    pickup_desk_y: f64,
    dir: i32,
    facing: i32,
    now: i64,
    next: i64,
    until: i64,
    decision: i64,
    last_tick: i64,
    awake_until: i64,
    refresh_bounds: i64,
    /// A click pressed before this is the second of a double click.
    double_until: i64,
    /// Display scaling factor of the monitor he is on.
    dpi: f64,
    locked: bool,
    drag: bool,
    pressed: bool,
    flying: bool,
    edge_jump: bool,
    audit: bool,
    test: bool,
    hidden: bool,
    dirty: bool,
    music_playing: bool,
    menu_open: bool,
    action: &'static str,
    return_pose: &'static str,
    frame: usize,
    clips: HashMap<&'static str, (usize, usize)>,
    durations: Vec<i64>,
    dj_frame: Option<usize>,
    dj_deadline: Option<i64>,
    behavior: Behavior,
    physics: Physics,
    details: details::Details,
    fetch: Option<toys::Fetch>,
    quiet_timer: quiet::Timer,
    landing: bool,
    pending: bool,
    visible_until: i64,
    screen_due: i64,
    seed: u64,
    keys: bool,
    log: audit::Log,
    restart: bool,
    quit: bool,
    audio: audio::Audio,
    signals: signal::Signals,
}
#[derive(Deserialize)]
struct Tag<'a> {
    name: &'a str,
    from: usize,
    to: usize,
}
#[derive(Deserialize)]
struct Meta<'a> {
    #[serde(borrow, rename = "frameTags")]
    tags: Vec<Tag<'a>>,
}
#[derive(Deserialize)]
struct Frame {
    duration: i64,
    frame: BoxRect,
}
#[derive(Deserialize)]
struct BoxRect {
    x: usize,
    y: usize,
    w: usize,
    h: usize,
}
#[derive(Deserialize)]
struct Sheet<'a> {
    frames: Vec<Frame>,
    #[serde(borrow)]
    meta: Meta<'a>,
}
fn sheet() -> Sheet<'static> {
    serde_json::from_str(include_str!("../assets/frames.json")).unwrap()
}
/// Returns None while Windows is between display layouts, such as during docking.
fn monitor(x: i32, y: i32) -> Option<MONITORINFO> {
    let mut m = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as _,
        ..Default::default()
    };
    let found = unsafe {
        GetMonitorInfoW(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            &mut m,
        )
    };
    (found != 0).then_some(m)
}
/// The display scaling factor of the nearest monitor, 1 at 96 DPI.
fn monitor_scale(x: i32, y: i32) -> Option<f64> {
    let (mut dpi_x, mut dpi_y) = (0, 0);
    let status = unsafe {
        GetDpiForMonitor(
            MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST),
            MDT_EFFECTIVE_DPI,
            &mut dpi_x,
            &mut dpi_y,
        )
    };
    (status == 0 && dpi_x != 0).then(|| f64::from(dpi_x) / 96.0)
}
impl Pet {
    fn new() -> Self {
        let data = sheet();
        Self {
            dir: -1,
            facing: 1,
            dpi: 1.0,
            action: "IDLE",
            return_pose: "IDLE",
            bounds: monitor(0, 0).map(|m| m.rcWork).unwrap_or_default(),
            seed: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64,
            clips: data
                .meta
                .tags
                .into_iter()
                .map(|t| (t.name, (t.from, t.to)))
                .collect(),
            durations: data.frames.into_iter().map(|f| f.duration).collect(),
            ..Default::default()
        }
    }
    fn rng(&mut self, low: i32, high: i32) -> i32 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        low + ((self.seed >> 32) % (high - low) as u64) as i32
    }
    /// Screen pixels per sprite pixel: the chosen size at the display's scaling.
    fn scale(&self) -> f64 {
        self.settings.size * self.dpi
    }
    fn scaled(&self, n: i32) -> i32 {
        (n as f64 * self.scale()).round_ties_even() as i32
    }
    fn w(&self) -> i32 {
        self.scaled(80)
    }
    fn h(&self) -> i32 {
        self.scaled(68)
    }
    /// Tests and audits keep the current factor so that they do not depend on the PC.
    fn display_factor(&self, x: i32, y: i32) -> f64 {
        if self.test || self.audit {
            return self.dpi;
        }
        monitor_scale(x, y).unwrap_or(self.dpi)
    }
    /// Changes his pixel size around the middle of his feet and returns how far the
    /// top left corner moved.
    fn rescale(&mut self, size: f64, dpi: f64) -> (f64, f64) {
        self.reset_cursor_tracking();
        let (w, h) = (self.w(), self.h());
        self.settings.size = size;
        self.dpi = dpi;
        let dx = ((w - self.w()) / 2) as f64;
        let dy = (h - self.h()) as f64;
        self.x += dx;
        self.y += dy;
        (dx, dy)
    }
    fn place(&mut self) {
        self.refresh_bounds = self.now + 2000;
        let (x, y) = (self.x as i32 + self.w() / 2, self.y as i32 + self.h() / 2);
        let Some(m) = monitor(x, y) else {
            return;
        };
        let dpi = self.display_factor(x, y);
        if dpi != self.dpi {
            self.rescale(self.settings.size, dpi);
        }
        let r = m.rcWork;
        self.bounds = r;
        self.x = self
            .x
            .clamp(r.left as _, (r.right - self.w()).max(r.left) as _);
        self.y = self
            .y
            .clamp(r.top as _, (r.bottom - self.h()).max(r.top) as _);
    }
    fn save(&mut self) {
        self.dirty = false;
        if self.test || self.audit {
            return;
        }
        let (x, y) = if let Some(origin) = self.climb_desktop_position() {
            origin
        } else if self.perched() {
            (self.desk_x, self.desk_y)
        } else {
            (self.x, self.y)
        };
        self.settings.x = Some(x as _);
        self.settings.y = Some(y as _);
        let path = settings_path();
        let staged = path.with_extension("json.tmp");
        // Replace the file in one step so an interrupted save cannot truncate it.
        if fs::create_dir_all(path.parent().unwrap())
            .and_then(|_| fs::write(&staged, serde_json::to_vec(&self.settings)?))
            .and_then(|_| fs::rename(&staged, &path))
            .is_err()
        {
            unsafe {
                native::tray(
                    self.hwnd,
                    windows_sys::Win32::UI::Shell::NIM_MODIFY,
                    "Kimmix • Unable to save settings",
                )
            }
        }
    }
    fn protect_landing(&mut self) {
        self.landing = true;
        self.pending = false
    }
    fn check_landing_transition(&mut self, name: &str) {
        if !self.landing
            || name == "PICKUP"
            || (!self.locked && matches!(name, "SIT_D" | "STAND_D" | "STARTLE" | "FAKE_DEATH"))
        {
            return;
        }
        self.landing = false;
        let (a, b) = self.clips[name];
        self.visible_until = self.now + self.durations[a..=b].iter().sum::<i64>().clamp(1000, 2500);
    }
    fn update_audio(&mut self) {
        let active = !self.hidden && !self.test && !self.audit;
        // In quiet mode nothing is captured, not even for a held pose.
        let active = active && !self.quiet();
        let dj = active && self.action == "MUSIC_DJ";
        if dj {
            self.audio
                .set_dj_frame(self.frame - self.clips["MUSIC_DJ"].0)
        }
        self.audio.update(
            self.now,
            active && self.settings.music != "Off",
            dj && self.settings.beat_sync,
            dj && self.settings.dj_meter,
        );
        self.music_playing = active && self.settings.music != "Off" && self.audio.playing();
        self.dj_frame = self.audio.dj_frame(self.now);
        self.dj_deadline = self.audio.dj_deadline(self.now);
    }
}
fn main() -> std::process::ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let result = unsafe { native::run(&args) };
    match result {
        Ok(true) => {
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            if args.iter().any(|s| s == "--test") {
                if !cmd.arg("--test").status().unwrap().success() {
                    return std::process::ExitCode::FAILURE;
                }
            } else if cmd.spawn().is_err() {
                return std::process::ExitCode::FAILURE;
            }
        }
        Ok(false) => (),
        Err(e) => {
            eprintln!("{e}");
            if args.is_empty() {
                unsafe {
                    MessageBoxW(
                        null_mut(),
                        native::wide(&e).as_ptr(),
                        windows_sys::w!("Kimmix"),
                        MB_ICONERROR,
                    );
                }
            }
            return std::process::ExitCode::FAILURE;
        }
    }
    std::process::ExitCode::SUCCESS
}

#[test]
fn display_scaling_keeps_feet_and_chosen_size() {
    let mut p = Pet::new();
    (p.x, p.y) = (500.0, 400.0);
    let (center, bottom) = (p.x + f64::from(p.w() / 2), p.y + f64::from(p.h()));
    for dpi in [1.5, 2.25, 1.0] {
        p.rescale(p.settings.size, dpi);
        assert_eq!((p.w(), p.h()), ((240.0 * dpi) as i32, (204.0 * dpi) as i32));
        assert_eq!(p.x + f64::from(p.w() / 2), center);
        assert_eq!(p.y + f64::from(p.h()), bottom);
        assert_eq!(p.settings.size, 3.0);
    }
}

#[test]
fn behaviours_switched_off_by_an_old_file_are_on_again() {
    let old = br#"{
        "Size":1.75,"Roam":false,"CursorAwareness":false,"Mood":false,"Typing":false,
        "Sleep":false,"Top":false,"X":-1200,"Y":500,"Music":"MUSIC_CHILL",
        "BeatSync":false,"HideFullscreen":false,"DjMeter":false,"Gravity":false,
        "Platforms":false,"Throwing":false,"Bounce":false,"HardLanding":false,
        "GravityLevel":"Moon","WindowJumps":false,"WindowClimbing":false,
        "IdleDetails":false,"Signals":false,"Balance":false
    }"#;
    let s = Settings::parse(old).unwrap();
    assert!(s.roam && s.cursor_awareness && s.mood && s.sleep && s.beat_sync && s.dj_meter);
    assert!(s.platforms && s.throwing && s.bounce && s.hard_landing && s.window_jumps);
    assert!(s.window_climbing && s.idle_details && s.signals && s.balance && !s.quiet);
    let kept: serde_json::Value = serde_json::from_slice(old).unwrap();
    let saved = serde_json::to_value(&s).unwrap();
    let saved = saved.as_object().unwrap();
    assert!(s.print_screen && !s.typing);
    assert_eq!(saved.len(), 11);
    for (key, value) in saved {
        if key != "Quiet" && key != "PrintScreen" {
            assert_eq!(*value, kept[key], "{key}");
        }
    }
}
