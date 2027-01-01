use crate::behavior::{is_agent_activity, is_music};
use crate::details::is_seated_one_shot;
use crate::*;
use balance::{is_balance, is_slip};
use std::collections::VecDeque;
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetClassNameW, GetWindowLongW, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, IsZoomed, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};

pub mod balance;
mod climb;

/// The first pose of PERCH_COYOTE from which he is bound to fall.
const COMMIT_POSE: usize = 11;

/// The wanted direction, or the other when it lacks the needed room and the other
/// side has more.
fn roomier(wanted: i32, ahead: f64, behind: f64, needed: f64) -> i32 {
    if ahead < needed && behind > ahead {
        -wanted
    } else {
        wanted
    }
}

#[test]
fn a_nudged_walk_avoids_a_close_edge() {
    assert_eq!(roomier(1, 200.0, 10.0, 48.0), 1);
    assert_eq!(roomier(1, 48.0, 300.0, 48.0), 1);
    assert_eq!(roomier(1, 47.0, 300.0, 48.0), -1);
    assert_eq!(roomier(-1, 10.0, 90.0, 48.0), 1);
    assert_eq!(roomier(-1, 30.0, 10.0, 48.0), -1);
}

/// How long after a hard landing he will not jump to windows by himself.
const HARD_LANDING_REST_MS: i64 = 30 * 60_000;
const FAST_THROW_SPEED: f64 = 1650.0;
const FAKE_DEATH_COOLDOWN_MS: i64 = 60_000;

#[derive(Default)]
pub struct Physics {
    pub perch: HWND,
    perch_process: u32,
    perch_fraction: f64,
    sleepy: bool,
    bounced: bool,
    hard: bool,
    fast_throw: bool,
    fake_death_ready_at: i64,
    /// When the rest after a hard landing ends. Not saved.
    jump_rest_until: i64,
    /// Where he sat, during the cartoon pause in mid-air after his window has gone.
    adrift: Option<f64>,
    /// The way the window was yanked, while he is slipping off it.
    slip: Option<i32>,
    balance: balance::Balance,
    vx: f64,
    vy: f64,
    apex: f64,
    skip_platform: HWND,
    jump_target: HWND,
    trail: VecDeque<(i64, POINT)>,
    platforms: Vec<(HWND, RECT)>,
    scan_due: i64,
    exposed: bool,
    covered_since: Option<i64>,
    cover_due: i64,
    climb: Option<climb::Climb>,
}

struct WindowEntry {
    id: HWND,
    rect: RECT,
    title: String,
}

fn window_frame(id: HWND, pet: HWND, min_width: i32, maximized: bool) -> Option<RECT> {
    let mut rect = RECT::default();
    let mut cloaked = 0u32;
    // Extended frame bounds omit the invisible resize border.
    unsafe {
        if id == pet
            || IsWindowVisible(id) == 0
            || IsIconic(id) != 0
            || (!maximized && IsZoomed(id) != 0)
            || (DwmGetWindowAttribute(
                id,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            ) == 0
                && cloaked != 0)
            || DwmGetWindowAttribute(
                id,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&mut rect as *mut RECT).cast(),
                size_of::<RECT>() as u32,
            ) != 0
        {
            return None;
        }
    }
    (rect.right - rect.left >= min_width && rect.bottom - rect.top >= 80).then_some(rect)
}

fn list_windows(pet: HWND, min_width: i32, maximized: bool) -> Vec<WindowEntry> {
    struct Scan {
        pet: HWND,
        min_width: i32,
        maximized: bool,
        windows: Vec<WindowEntry>,
    }

    unsafe extern "system" fn visit(id: HWND, data: LPARAM) -> i32 {
        // EnumWindows calls this synchronously with the live Scan pointer.
        let scan = unsafe { &mut *(data as *mut Scan) };
        let Some(rect) = window_frame(id, scan.pet, scan.min_width, scan.maximized) else {
            return 1;
        };
        let mut title = [0; 256];
        let mut class = [0; 128];
        let (title_length, class_length) = unsafe {
            // Click-through overlays neither support Kimmix nor cover a ledge.
            if GetWindowLongW(id, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT) != 0
            {
                return 1;
            }
            (
                GetWindowTextW(id, title.as_mut_ptr(), title.len() as i32),
                GetClassNameW(id, class.as_mut_ptr(), class.len() as i32),
            )
        };
        if title_length > 0
            && !matches!(
                String::from_utf16_lossy(&class[..class_length.max(0) as usize]).as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
            )
        {
            scan.windows.push(WindowEntry {
                id,
                rect,
                title: String::from_utf16_lossy(&title[..title_length as usize]),
            });
        }
        1
    }

    let mut scan = Scan {
        pet,
        min_width,
        maximized,
        windows: Vec::new(),
    };
    unsafe { EnumWindows(Some(visit), (&mut scan as *mut Scan) as LPARAM) };
    scan.windows
}

fn work_area(x: i32, y: i32) -> Option<RECT> {
    monitor(x, y).map(|m| m.rcWork)
}

fn process_id(id: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(id, &mut pid) };
    pid
}

fn contains(rect: RECT, x: i32, y: i32) -> bool {
    x >= rect.left && x < rect.right && y >= rect.top && y < rect.bottom
}

/// Whether any of the windows in front of a ledge hides this point of it.
fn covered(mut front: impl Iterator<Item = RECT>, x: i32, y: i32) -> bool {
    front.any(|rect| contains(rect, x, y))
}

impl Pet {
    pub fn perched(&self) -> bool {
        !self.physics.perch.is_null()
    }

    pub fn physics_enabled(&self) -> bool {
        self.settings.gravity && !self.audit
    }

    pub fn floor_y(&self) -> f64 {
        self.bounds.top.max(self.bounds.bottom - self.h()) as f64
    }

    fn gravity(&self) -> f64 {
        match self.settings.gravity_level.as_str() {
            "Moon" => 580.0,
            "Light" => 1450.0,
            "Heavy" => 4800.0,
            _ => 2700.0,
        }
    }

    pub fn toggle_gravity(&mut self) {
        self.settings.gravity = !self.settings.gravity;
        if !self.physics_enabled() && (self.flying || self.edge_jump) {
            self.stop_flight();
            self.react("IDLE");
        }
        if !self.physics_enabled() && self.perched() && self.action == "WALK" {
            self.react("IDLE");
        }
        self.dirty = true;
    }

    /// Seats him on a window that does not exist.
    #[cfg(test)]
    pub(crate) fn sit_for_test(&mut self) {
        self.physics.perch = std::ptr::dangling_mut();
        self.play("IDLE", 0, 0);
    }

    pub fn clear_trail(&mut self) {
        self.physics.trail.clear();
    }

    pub fn sample_drag(&mut self, x: i32, y: i32) {
        let trail = &mut self.physics.trail;
        while trail
            .front()
            .is_some_and(|(time, _)| self.now - *time > 100)
        {
            trail.pop_front();
        }
        trail.push_back((self.now, POINT { x, y }));
    }

    pub fn release_speed(&self, x: i32, y: i32) -> (f64, f64) {
        let Some(&(time, start)) = self.physics.trail.front() else {
            return (0.0, 0.0);
        };
        if !self.settings.throwing || self.now - time > 110 {
            return (0.0, 0.0);
        }
        let seconds = ((self.now - time) as f64 / 1000.0).max(0.035);
        let dx = (f64::from(x) - f64::from(start.x)) / seconds;
        let dy = (f64::from(y) - f64::from(start.y)) / seconds;
        let speed = dx.hypot(dy);
        if speed < 850.0 {
            return (0.0, 0.0);
        }
        let scale = (2100.0 / speed).min(0.8);
        (dx * scale, dy * scale)
    }

    fn min_window_width(&self) -> i32 {
        120.max(self.scaled(48))
    }

    fn perch_frame(&self, id: HWND) -> Option<RECT> {
        window_frame(id, self.hwnd, self.min_window_width(), false)
    }

    fn seat(&self, rect: RECT, fraction: f64) -> Option<POINT> {
        let half_width = self.w() / 2;
        let center =
            rect.left + (f64::from(rect.right - rect.left) * fraction).round_ties_even() as i32;
        let work = work_area(center, rect.top)?;
        let min = (work.left + half_width).max(rect.left + self.scaled(24));
        let max = (work.right - half_width).min(rect.right - self.scaled(24));
        let top = rect.top - self.scaled(60);
        if min > max || top < work.top || top + self.h() > work.bottom {
            return None;
        }
        Some(POINT {
            x: center.clamp(min, max) - half_width,
            y: top,
        })
    }

    fn set_seat(&mut self, seat: POINT) {
        self.refresh_bounds = self.now + 2000;
        self.x = f64::from(seat.x);
        self.y = f64::from(seat.y);
        // The point on the ledge is the same at every size, so scaling cannot
        // move him back and forth between two displays.
        let dpi = self.display_factor(seat.x + self.w() / 2, seat.y + self.scaled(60));
        if dpi != self.dpi {
            self.rescale(self.settings.size, dpi);
        }
        if let Some(work) = work_area(self.x as i32 + self.w() / 2, self.y as i32 + self.h() / 2) {
            self.bounds = work;
        }
    }

    /// Sits down, then again in case the new display changed his size.
    fn take_seat(&mut self, seat: POINT) {
        self.set_seat(seat);
        if let Some(seat) = self.current_seat() {
            self.set_seat(seat);
        }
    }

    fn attach(&mut self, id: HWND, fraction: f64, dropping: bool) -> bool {
        let Some(seat) = self
            .perch_frame(id)
            .and_then(|rect| self.seat(rect, fraction))
        else {
            return false;
        };
        let pid = process_id(id);
        if pid == 0 {
            return false;
        }
        if !self.perched() {
            (self.desk_x, self.desk_y) = if dropping {
                (self.pickup_desk_x, self.pickup_desk_y)
            } else {
                (self.x, self.y)
            };
        }
        self.physics.adrift = None;
        self.physics.slip = None;
        self.physics.balance = Default::default();
        self.physics.perch = id;
        self.physics.perch_process = pid;
        self.physics.perch_fraction = fraction;
        self.physics.exposed = false;
        self.physics.covered_since = None;
        self.physics.cover_due = 0;
        self.stop_flight();
        if !dropping || !self.physics_enabled() {
            self.locked = false;
        }
        self.take_seat(seat);
        if !dropping {
            self.play("IDLE", 0, 0);
        }
        true
    }

    pub fn windows(&self) -> Vec<(HWND, String)> {
        list_windows(self.hwnd, self.min_window_width(), false)
            .into_iter()
            .filter(|window| self.seat(window.rect, 0.5).is_some())
            .map(|window| {
                let title = if window.title.encode_utf16().count() > 65 {
                    let short: Vec<_> = window.title.encode_utf16().take(62).collect();
                    format!("{}…", String::from_utf16_lossy(&short))
                } else {
                    window.title
                };
                (window.id, title)
            })
            .collect()
    }

    pub fn perch(&mut self, id: HWND) {
        self.attach(id, 0.5, false);
    }

    pub fn snap_to_window(&mut self, cursor_x: i32, cursor_y: i32) {
        let center = self.x + f64::from(self.w() / 2);
        let feet = self.y + f64::from(self.scaled(60));
        for WindowEntry { id, rect, .. } in list_windows(self.hwnd, self.min_window_width(), true) {
            if center < f64::from(rect.left) || center > f64::from(rect.right) {
                continue;
            }
            let near = (feet - f64::from(rect.top)).abs() <= (10.0 * self.scale()).max(18.0)
                || (f64::from(cursor_y) - f64::from(rect.top)).abs() <= 16.0;
            let fraction = (center - f64::from(rect.left)) / f64::from(rect.right - rect.left);
            if (near && self.attach(id, fraction, true))
                || contains(rect, center as i32, feet as i32)
                || contains(rect, cursor_x, cursor_y)
            {
                break;
            }
        }
    }

    pub fn detach(&mut self, restore: bool) {
        if !self.perched() {
            return;
        }
        self.physics.perch = null_mut();
        self.physics.adrift = None;
        self.physics.slip = None;
        if restore {
            self.x = self.desk_x;
            self.y = self.desk_y;
            self.dpi = self.display_factor(self.x as i32, self.y as i32);
            self.place();
        }
        if matches!(self.action, "PERCH_PAT" | "PERCH_COYOTE")
            || is_balance(self.action)
            || is_slip(self.action)
        {
            // A held pose comes back, as after the pat.
            let pose = if self.locked {
                self.return_pose
            } else {
                "IDLE"
            };
            self.play(pose, 0, 0);
        } else if self.action == "PERCH" || is_seated_one_shot(self.action) {
            self.play("IDLE", 0, 0);
        }
    }

    pub fn resize_perch(&mut self) {
        if self.perched() {
            self.follow_window();
        }
    }

    /// The frame of the window he sits on, if it is still there.
    fn current_ledge(&self) -> Option<RECT> {
        let id = self.physics.perch;
        if id.is_null() || process_id(id) != self.physics.perch_process {
            return None;
        }
        self.perch_frame(id)
    }

    fn current_seat(&self) -> Option<POINT> {
        self.current_ledge()
            .and_then(|rect| self.seat(rect, self.physics.perch_fraction))
    }

    /// Whether another window is in front of the ledge at this point.
    fn seat_hidden(&self, x: i32) -> bool {
        let windows = list_windows(self.hwnd, self.min_window_width(), true);
        windows
            .iter()
            .position(|window| window.id == self.physics.perch)
            .is_some_and(|i| {
                covered(
                    windows[..i].iter().map(|window| window.rect),
                    x,
                    windows[i].rect.top,
                )
            })
    }

    /// True once another window has hidden a previously visible seat for long enough.
    fn perch_covered(&mut self) -> bool {
        if self.now < self.physics.cover_due {
            return false;
        }
        self.physics.cover_due = self.now + 250;
        if !self.seat_hidden(self.x as i32 + self.w() / 2) {
            self.physics.exposed = true;
            self.physics.covered_since = None;
            return false;
        }
        // Longer than the fullscreen debounce of up to 800 ms, so that a fullscreen
        // app hides him instead of making him fall.
        self.physics.exposed
            && self.now - *self.physics.covered_since.get_or_insert(self.now) >= 1200
    }

    pub fn follow_window(&mut self) {
        // A yank is noticed before he is moved along with it.
        let ledge = self.current_ledge();
        if !self.adrift()
            && let Some(rect) = ledge
        {
            self.watch_window(rect);
        }
        let seat = ledge.and_then(|rect| self.seat(rect, self.physics.perch_fraction));
        if self.adrift() {
            self.drift(seat);
            return;
        }
        if let Some(seat) = seat
            && (self.x != f64::from(seat.x)
                || self.y != f64::from(seat.y)
                || self.now >= self.refresh_bounds)
        {
            // Display scaling can change while the window stays put.
            self.take_seat(seat);
        }
        if seat.is_some() && !self.perch_covered() {
            return;
        }
        if !self.physics_enabled() {
            self.detach(true);
        } else if self.pauses_before_fall() {
            self.pause_in_air();
        } else {
            self.drop_window();
        }
    }

    pub fn adrift(&self) -> bool {
        self.physics.adrift.is_some()
    }

    /// Whether he is sitting calmly enough to not notice at once that his window
    /// has gone.
    fn pauses_before_fall(&self) -> bool {
        !self.sleeping()
            && !self.climbing()
            && !matches!(
                self.action,
                "WALK" | "EDGE" | "SIT_D" | "STAND_D" | "STARTLE" | "PICKUP"
            )
            && (self.locked
                || matches!(
                    self.action,
                    "PERCH" | "PERCH_PAT" | "PERCH_COYOTE" | "LAPTOP" | "LAPTOP_DOZE"
                )
                || is_seated_one_shot(self.action)
                || is_balance(self.action)
                || is_music(self.action)
                || is_agent_activity(self.action)
                || self.signal_showing() == Some(self.action))
    }

    fn pause_in_air(&mut self) {
        // The pose to come back to, as detaching would have left it.
        if self.locked && self.action != "PERCH_PAT" {
            let seated = is_seated_one_shot(self.action) || is_balance(self.action);
            self.return_pose = if self.action == "PERCH" || seated {
                "IDLE"
            } else {
                self.action
            };
        }
        self.physics.adrift = Some(self.y);
        self.play("PERCH_COYOTE", 0, 0);
    }

    /// Follows the pause. The seat is where he could sit again, if anywhere.
    pub(crate) fn drift(&mut self, seat: Option<POINT>) {
        // Anything that took over from the pause or the slip drops him. Signals wait
        // for the landing.
        let slipping = is_slip(self.action) && self.physics.slip.is_some();
        if self.action != "PERCH_COYOTE" && !slipping {
            self.drop_window();
            return;
        }
        if !self.physics_enabled() {
            self.detach(true);
            return;
        }
        // There is no way back onto a window he has slipped off.
        let Some(seat) = seat.filter(|_| !slipping) else {
            return;
        };
        if self.frame - self.clips["PERCH_COYOTE"].0 >= COMMIT_POSE
            || self.now < self.physics.cover_due
        {
            return;
        }
        self.physics.cover_due = self.now + 250;
        if self.seat_hidden(seat.x + self.w() / 2) {
            return;
        }
        self.physics.adrift = None;
        self.physics.exposed = true;
        self.physics.covered_since = None;
        self.take_seat(seat);
        let pose = if self.locked {
            self.return_pose
        } else {
            "PERCH"
        };
        self.play(pose, 0, 0);
    }

    /// Shows the next pose of the pause, or lets him fall after the last.
    pub(crate) fn advance_adrift(&mut self) {
        let (first, last) = self.clips["PERCH_COYOTE"];
        if self.frame == last {
            // As fast as if he had fallen the way his body already dropped.
            let speed = (2.0 * self.gravity() * f64::from(self.scaled(7))).sqrt();
            self.drop_window();
            self.physics.vy = speed.min(self.terminal());
            return;
        }
        self.show_frame(self.frame + 1);
        // The neck stretches in the last two poses, so that the head stays put.
        let sink = match self.frame - first {
            COMMIT_POSE => 3,
            pose if pose > COMMIT_POSE => 7,
            _ => return,
        };
        if let Some(y) = self.physics.adrift {
            self.y = y + f64::from(self.scaled(sink));
            self.dirty = true;
        }
    }

    pub fn drop_window(&mut self) {
        let sleeping = self.sleeping();
        let seat = self.physics.adrift.take();
        // He cannot land right back on the window that threw him off.
        let slipped = self.physics.slip.take().map(|_| self.physics.perch);
        self.detach(false);
        self.place();
        self.launch(0.0, 0.0, sleeping);
        if let Some(window) = slipped {
            self.physics.skip_platform = window;
        }
        // The fall counts from where he sat.
        if let Some(y) = seat {
            self.physics.apex = self.physics.apex.min(y);
        }
    }

    pub fn launch(&mut self, vx: f64, vy: f64, sleepy: bool) {
        self.launch_toward(vx, vy, sleepy, null_mut(), null_mut());
    }

    pub(crate) fn launch_from_release(&mut self, vx: f64, vy: f64) {
        self.launch(vx, vy, false);
        self.physics.fast_throw = vx.hypot(vy) >= FAST_THROW_SPEED;
    }

    pub(crate) fn stop_flight(&mut self) {
        self.flying = false;
        self.physics.fast_throw = false;
    }

    fn launch_toward(&mut self, vx: f64, vy: f64, sleepy: bool, skip: HWND, target: HWND) {
        if self.locked
            && !matches!(
                self.action,
                "PICKUP" | "PAT" | "PERCH_PAT" | "PERCH_COYOTE" | "EDGE"
            )
        {
            self.return_pose = self.action;
        }
        if sleepy {
            self.locked = false;
        }
        self.flying = true;
        self.physics.sleepy = sleepy;
        self.physics.bounced = false;
        self.physics.hard = false;
        self.physics.fast_throw = false;
        self.physics.vx = vx;
        self.physics.vy = if target.is_null() {
            vy.min(self.terminal())
        } else {
            vy
        };
        self.physics.apex = self.y;
        self.physics.skip_platform = skip;
        self.physics.jump_target = target;
        self.pickup_desk_x = self.x;
        self.pickup_desk_y = self.floor_y();
        self.physics.scan_due = 0;
        self.last_tick = self.now;
        self.play(if sleepy { "DOZE" } else { "FALL" }, 0, 0);
    }

    /// A held pose picked mid-fall waits for the landing instead of replacing the fall.
    pub fn hold_after_fall(&mut self, pose: &'static str) {
        self.locked = true;
        self.return_pose = pose;
        if self.physics.sleepy {
            self.physics.sleepy = false;
            self.play("FALL", 0, 0);
        }
    }

    fn terminal(&self) -> f64 {
        (f64::from(self.h()) * 12.0).clamp(1150.0, 2350.0)
    }

    fn scan_platforms(&mut self) {
        // Preserve native front-to-back order for ledge occlusion.
        self.physics.platforms = list_windows(self.hwnd, self.min_window_width(), true)
            .into_iter()
            .map(|window| (window.id, window.rect))
            .collect();
        self.physics.scan_due = self.now + 65;
    }

    pub fn limit_drop_target(&mut self, id: HWND) {
        self.scan_platforms();
        self.physics.platforms.retain(|(window, _)| *window == id);
        self.physics.scan_due = i64::MAX;
    }

    fn crossing(&mut self, old_x: f64, old_feet: f64, feet: f64) -> (HWND, f64, f64) {
        let mut top = self.floor_y() + f64::from(self.scaled(60));
        let mut result = (null_mut(), 0.0, top);
        if !self.settings.platforms || feet <= old_feet {
            return result;
        }
        if self.now >= self.physics.scan_due {
            self.scan_platforms();
        }
        let platforms = &self.physics.platforms;
        for (i, &(id, rect)) in platforms.iter().enumerate() {
            let ledge = f64::from(rect.top);
            if id == self.physics.skip_platform || ledge < old_feet || ledge > feet || ledge >= top
            {
                continue;
            }
            let center = old_x
                + f64::from(self.w() / 2)
                + (self.x - old_x) * (ledge - old_feet) / (feet - old_feet);
            if center < f64::from(rect.left) || center >= f64::from(rect.right) {
                continue;
            }
            let hidden = covered(
                platforms[..i].iter().map(|&(_, front)| front),
                center as i32,
                rect.top,
            );
            let fraction = (center - f64::from(rect.left)) / f64::from(rect.right - rect.left);
            if hidden || unsafe { IsZoomed(id) } != 0 || self.seat(rect, fraction).is_none() {
                continue;
            }
            top = ledge;
            result = (id, fraction, top);
        }
        result
    }

    pub fn fly(&mut self, mut elapsed: i64) {
        let foot = f64::from(self.scaled(60));
        let gravity = self.gravity();
        let ceiling = f64::from(self.bounds.top);
        let left = f64::from(self.bounds.left);
        let right = left.max(f64::from(self.bounds.right - self.w()));
        let height = f64::from(self.bounds.bottom - self.bounds.top);
        let terminal = if self.physics.jump_target.is_null() {
            self.terminal()
        } else {
            f64::INFINITY
        };

        // Short steps keep fast throws from skipping narrow ledges.
        while elapsed > 0 && self.flying {
            let step = elapsed.min(8);
            elapsed -= step;
            let dt = step as f64 * 0.001;
            let old_x = self.x;
            let old_feet = self.y + foot;
            self.x += self.physics.vx * dt;
            if self.x < left || self.x > right {
                self.x = self.x.clamp(left, right);
                self.physics.vx = if self.settings.bounce {
                    -0.55 * self.physics.vx
                } else {
                    0.0
                };
            }
            if self.physics.vx.abs() > 5.0 {
                self.dir = self.physics.vx.signum() as i32;
                self.facing = self.dir;
            }
            let next_vy = (self.physics.vy + gravity * dt).min(terminal);
            self.y += (self.physics.vy + next_vy) * 0.5 * dt;
            self.physics.vy = next_vy;
            if self.y < ceiling {
                self.y = ceiling;
                self.physics.vy = if self.settings.bounce {
                    self.physics.vy.abs() * 0.32
                } else {
                    0.0
                };
            }
            self.physics.apex = self.physics.apex.min(self.y);
            if self.physics.vy <= 0.0 {
                continue;
            }
            let (id, fraction, top) = self.crossing(old_x, old_feet, self.y + foot);
            if id.is_null() && self.y < self.floor_y() {
                if self.physics.jump_target.is_null()
                    && !self.physics.sleepy
                    && !self.physics.bounced
                    && self.y - self.physics.apex > (height * 0.13).min(140.0)
                    && self.action != "PANIC"
                {
                    self.play("PANIC", 0, 0);
                }
                continue;
            }
            self.y = top - foot;
            // A ledge bounce ends eligibility even if he rolls off to the floor.
            self.physics.fast_throw &= id.is_null();
            let planned = !id.is_null() && id == self.physics.jump_target;
            self.physics.hard |= !planned
                && (self.y - self.physics.apex >= (height * 0.42).min(480.0)
                    || self.physics.vy > 1650.0);
            if !planned
                && self.settings.bounce
                && !self.physics.bounced
                && self.physics.vy > 420.0
                && self.y > ceiling + 5.0
            {
                self.physics.bounced = true;
                self.physics.vy = -(self.physics.vy * 0.23).min((2.0 * gravity * 45.0).sqrt());
                self.physics.vx *= 0.42;
                continue;
            }
            if !id.is_null() && !self.attach(id, fraction, true) {
                self.physics.scan_due = 0;
                self.y += 0.01;
                continue;
            }
            let fast_throw = self.physics.fast_throw;
            self.stop_flight();
            if self.physics.hard {
                self.hard_landing_mood();
                self.physics.jump_rest_until = self.now + HARD_LANDING_REST_MS;
            }
            self.protect_landing();
            if self.physics.sleepy {
                self.awake_until = self.now + 5000;
                self.play("STARTLE", 0, 0);
            } else if self.physics.hard && self.settings.hard_landing && !self.locked {
                self.suppress_keys();
                if fast_throw && self.now >= self.physics.fake_death_ready_at && !self.quiet() {
                    self.physics.fake_death_ready_at = self.now + FAKE_DEATH_COOLDOWN_MS;
                    self.play("FAKE_DEATH", 0, 0);
                } else {
                    // Timed to the dizzy orbit, so that getting up does not jump.
                    self.play("SIT_D", behavior::HARD_FLOP_MS, 3);
                    self.remember_hard_landing();
                }
            } else {
                self.play("PICKUP", 0, 21);
            }
            self.dirty = true;
        }
        if self.flying && self.now >= self.next {
            self.advance();
        }
    }

    pub fn walk_ledge(&mut self, elapsed: i64) {
        let Some(rect) = self.perch_frame(self.physics.perch) else {
            return;
        };
        let width = f64::from(rect.right - rect.left);
        let center = f64::from(rect.left)
            + width * self.physics.perch_fraction
            + self.dir as f64 * elapsed as f64 * 0.033 * self.scale();
        self.physics.perch_fraction = ((center - f64::from(rect.left)) / width).clamp(0.0, 1.0);
        let Some(seat) = self.seat(rect, self.physics.perch_fraction) else {
            self.drop_window();
            return;
        };
        self.x = f64::from(seat.x);
        self.y = f64::from(seat.y);
        let edge = self.ledge_edge(rect, self.dir);
        if f64::from(self.dir) * (center - f64::from(edge)) < 0.0 {
            return;
        }
        // In quiet mode a nudged walk turns back rather than hopping down.
        if (self.dir < 0 && self.x <= f64::from(self.bounds.left))
            || (self.dir > 0 && self.x + f64::from(self.w()) >= f64::from(self.bounds.right))
            || self.quiet() && !self.locked
        {
            self.dir = -self.dir;
            self.facing = self.dir;
            return;
        }
        if self.locked {
            self.return_pose = "WALK";
        }
        self.play("EDGE", 0, 0);
        self.edge_jump = true;
    }

    /// How far his middle can walk along a ledge in a direction.
    fn ledge_edge(&self, rect: RECT, dir: i32) -> i32 {
        if dir > 0 {
            (rect.right - self.scaled(24)).min(self.bounds.right - self.w() / 2)
        } else {
            (rect.left + self.scaled(24)).max(self.bounds.left + self.w() / 2)
        }
    }

    /// Away from the pointer, unless the ledge ends too close on that side.
    pub(crate) fn nudge_direction(&self, away: i32) -> i32 {
        let Some(rect) = self.perch_frame(self.physics.perch) else {
            return away;
        };
        let center = self.x + f64::from(self.w() / 2);
        let room = |dir| f64::from(dir) * (f64::from(self.ledge_edge(rect, dir)) - center);
        // A little more than the length of the walk, so that it ends on the window.
        roomier(away, room(away), room(-away), f64::from(self.scaled(84)))
    }

    pub fn hop(&mut self) {
        if self.can_window_jump() && self.try_window_jump() {
            return;
        }
        let source = self.physics.perch;
        self.detach(false);
        self.place();
        let vx = f64::from(self.dir * 260.max(self.scaled(120)));
        let vy = -(2.0 * self.gravity() * 48.0).sqrt();
        self.launch_toward(vx, vy, false, source, null_mut());
    }

    pub fn can_window_jump(&self) -> bool {
        self.physics_enabled()
            && self.settings.platforms
            && self.settings.window_jumps
            && self.settings.roam
            && !self.quiet()
            && !self.locked
            && !self.pressed
            && !self.flying
            && !self.menu_open
            && !self.hidden
            && !(self.settings.hard_landing && self.now < self.physics.jump_rest_until)
    }

    pub fn try_window_jump(&mut self) -> bool {
        if !self.can_window_jump() {
            return false;
        }
        self.scan_platforms();
        self.jump_from_scan()
    }

    fn jump_from_scan(&mut self) -> bool {
        if !self.can_window_jump() {
            return false;
        }
        let mut best = f64::INFINITY;
        let mut velocity = (0.0, 0.0);
        let mut target = null_mut();
        let margin = self.scaled(24);
        let half = self.w() / 2;
        let max_distance = f64::from(self.bounds.right - self.bounds.left) * 0.6;
        let max_height = f64::from(self.bounds.bottom - self.bounds.top) * 0.95;
        let gravity = self.gravity();

        for i in 0..self.physics.platforms.len() {
            let (id, rect) = self.physics.platforms[i];
            if id == self.physics.perch || unsafe { IsZoomed(id) } != 0 {
                continue;
            }
            let left = (self.bounds.left + half).max(rect.left + margin);
            let right = (self.bounds.right - half).min(rect.right - margin);
            let dest = f64::from(rect.top - self.scaled(60));
            if left > right
                || dest < f64::from(self.bounds.top + 12)
                || dest >= self.floor_y()
                || (dest - self.y).abs() > max_height
            {
                continue;
            }

            // Match horizontal travel to the time of descent through the target.
            let peak = (self.y.min(dest) - f64::from(self.scaled(58).clamp(85, 200)))
                .max(f64::from(self.bounds.top + 3));
            if peak >= self.y || peak >= dest {
                continue;
            }
            let up = (2.0 * gravity * (self.y - peak)).sqrt();
            let duration = up / gravity + (2.0 * (dest - peak) / gravity).sqrt();
            let samples = ((right - left) / 16.max(margin / 2)).max(1);
            for n in 0..=samples {
                let center = left + (right - left) * n / samples;
                let dx = f64::from(center - half) - self.x;
                if dx.abs() > max_distance || dx.abs() > duration * 1750.0 {
                    continue;
                }
                if self.physics.platforms[..i].iter().any(|&(_, front)| {
                    front.top <= rect.top
                        && front.bottom > rect.top
                        && front.left <= center + margin
                        && front.right > center - margin
                }) {
                    continue;
                }
                let backwards = if f64::from(self.dir) * dx < 0.0 {
                    120.0
                } else {
                    0.0
                };
                let close = if dx.abs() < f64::from(self.w()) * 0.65 {
                    180.0
                } else {
                    0.0
                };
                let score = dx.abs()
                    + 0.7 * (dest - self.y).abs()
                    + backwards
                    + close
                    + f64::from(self.rng(0, 80));
                if score < best {
                    best = score;
                    velocity = (dx / duration, -up);
                    target = id;
                }
            }
        }
        if target.is_null() {
            return false;
        }
        let source = self.physics.perch;
        self.detach(false);
        self.place();
        self.launch_toward(velocity.0, velocity.1, false, source, target);
        true
    }
}

pub struct PhysicsProbe {
    pub hwnd: HWND,
}

impl PhysicsProbe {
    pub fn new(left: i32, top: i32, width: i32, height: i32) -> Result<Self, String> {
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
                windows_sys::w!("STATIC"),
                windows_sys::w!("Kimmix test ledge"),
                WS_POPUP,
                left,
                top,
                width,
                height,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if hwnd.is_null() {
            return Err("Could not create a physics test window".into());
        }
        let probe = Self { hwnd };
        if unsafe { SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA) } == 0 {
            return Err("Could not make the physics test window transparent".into());
        }
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        Ok(probe)
    }

    fn move_to(&self, left: i32, top: i32, width: i32, height: i32) {
        unsafe {
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                left,
                top,
                width,
                height,
                SWP_NOACTIVATE,
            )
        };
    }
}

impl Drop for PhysicsProbe {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}

fn require(ok: bool, message: &str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(format!("Gravity: {message}"))
    }
}

fn monitor_work_areas() -> Vec<RECT> {
    unsafe extern "system" fn visit(monitor: HMONITOR, _: HDC, _: *mut RECT, state: LPARAM) -> i32 {
        let work = unsafe { &mut *(state as *mut Vec<RECT>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            work.push(info.rcWork);
        }
        1
    }

    let mut work = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            std::ptr::null(),
            Some(visit),
            (&mut work as *mut Vec<RECT>) as LPARAM,
        )
    };
    work
}

impl Pet {
    pub fn check_physics(&mut self) -> Result<(), String> {
        // Use a fresh controller so simulated time and scene state cannot reach the pet.
        let mut pet = Self::new();
        pet.hwnd = self.hwnd;
        pet.test = true;
        pet.check_flight()?;
        pet.check_platforms()?;
        pet.check_climbing()
    }

    fn finish_test_flight(&mut self) -> Result<(), String> {
        for _ in 0..300 {
            if !self.flying {
                return Ok(());
            }
            self.now += 16;
            self.fly(16);
        }
        require(!self.flying, "settling")
    }

    fn check_flight(&mut self) -> Result<(), String> {
        self.settings = serde_json::from_str(r#"{"Size":2}"#).map_err(|err| err.to_string())?;
        require(
            self.physics_enabled()
                && self.settings.platforms
                && self.settings.gravity_level == "Normal",
            "physics settings defaults",
        )?;
        self.settings.platforms = false;
        self.settings.sleep = false;
        let work_areas = monitor_work_areas();
        require(!work_areas.is_empty(), "monitor enumeration")?;
        for area in work_areas {
            self.x = f64::from(area.left + (area.right - area.left - self.w()) / 2);
            self.y = f64::from(area.top + 30);
            self.place();
            self.launch(0.0, 0.0, false);
            self.finish_test_flight()?;
            require(
                self.bounds.bottom == area.bottom
                    && self.bounds.left == area.left
                    && self.y + f64::from(self.h()) == f64::from(area.bottom),
                "monitor floor",
            )?;
        }

        self.clear_trail();
        self.sample_drag(10, 100);
        self.now += 50;
        self.sample_drag(70, 50);
        self.now += 10;
        let (vx, vy) = self.release_speed(80, 40);
        require(vx > 0.0 && vy < 0.0, "flick throw")?;
        self.settings.throwing = false;
        require(self.release_speed(80, 40) == (0.0, 0.0), "throw opt-out")?;
        self.settings.throwing = true;
        self.now += 130;
        require(self.release_speed(80, 40) == (0.0, 0.0), "paused release")?;

        let work = work_area(0, 0).ok_or("Monitor information")?;
        for level in ["Moon", "Light", "Normal", "Heavy"] {
            self.settings.gravity_level = level.into();
            self.x = f64::from(work.right - self.w() - 1);
            self.y = f64::from(work.top);
            self.place();
            self.launch(650.0, 0.0, false);
            self.now += 20;
            self.fly(20);
            require(
                self.physics.vx < 0.0 && self.y > f64::from(work.top),
                "wall reflection and acceleration",
            )?;
            let panic_distance = (f64::from(work.bottom - work.top) * 0.13).min(140.0) + 10.0;
            while self.y - f64::from(work.top) < panic_distance && self.flying {
                self.now += 16;
                self.fly(16);
            }
            require(self.action == "PANIC", "panic threshold")?;
            self.finish_test_flight()?;
            require(
                self.physics.bounced
                    && self.y == self.floor_y()
                    && self.action == "SIT_D"
                    && self.frame == self.clips["SIT_D"].0 + 3,
                &format!("hard landing ({level})"),
            )?;
            self.now = self.until;
            self.tick();
            require(self.action == "STAND_D", "hard landing recovery")?;
        }

        self.settings.gravity_level = "Normal".into();
        self.settings.bounce = false;
        self.settings.hard_landing = false;
        self.y = self.floor_y() - 35.0;
        self.launch(0.0, 0.0, false);
        self.finish_test_flight()?;
        require(
            !self.physics.bounced
                && self.action == "PICKUP"
                && self.frame == self.clips["PICKUP"].0 + 21,
            "soft landing",
        )?;
        for _ in 0..3 {
            self.advance();
        }
        require(self.action == "IDLE", "single landing")
    }

    fn check_platforms(&mut self) -> Result<(), String> {
        let work = work_area(0, 0).ok_or("Monitor information")?;
        let left = work.left + 100;
        let top = work.top + self.h() + 120;
        let upper = PhysicsProbe::new(left, top, 410, 140)?;
        self.settings.gravity = false;
        self.x = f64::from(left + 130);
        self.y = self.floor_y();
        let desktop = (self.x, self.y);
        self.perch(upper.hwnd);
        require(
            self.action == "PERCH" && self.physics.perch == upper.hwnd,
            "manual perch",
        )?;
        for size in [1.25, 1.5, 1.75, 2.0] {
            self.settings.size = size;
            self.resize_perch();
            require(
                self.perched()
                    && self.x + f64::from(self.w() / 2) == f64::from(left + 205)
                    && self.y + f64::from(self.scaled(60)) == f64::from(top),
                "perched resize",
            )?;
        }
        upper.move_to(left + 20, top + 10, 480, 140);
        self.follow_window();
        require(
            self.perched()
                && self.x + f64::from(self.w() / 2) == f64::from(left + 260)
                && self.y + f64::from(self.scaled(60)) == f64::from(top + 10),
            "window tracking",
        )?;
        upper.move_to(left, work.top, 410, 140);
        self.follow_window();
        require(
            !self.perched() && self.action == "IDLE" && (self.x, self.y) == desktop,
            "insufficient room restores desktop",
        )?;
        upper.move_to(left, top, 410, 140);
        self.x = f64::from(left + 120);
        self.y = f64::from(top - self.scaled(60) + 4);
        (self.pickup_desk_x, self.pickup_desk_y) = desktop;
        self.snap_to_window(left + 120, top);
        require(
            self.physics.perch == upper.hwnd
                && self.y + f64::from(self.scaled(60)) == f64::from(top),
            "drop on title bar",
        )?;
        self.detach(true);
        self.check_cover(upper.hwnd, left, top)?;

        self.settings.gravity = true;
        self.settings.platforms = true;
        self.settings.window_jumps = false;
        self.x = f64::from(left + 120);
        self.y = f64::from(work.top);
        self.place();
        self.launch(0.0, 0.0, false);
        self.limit_drop_target(upper.hwnd);
        self.physics.platforms.insert(
            0,
            (
                self.hwnd,
                RECT {
                    left,
                    top: work.top,
                    right: left + 410,
                    bottom: top + 20,
                },
            ),
        );
        require(
            self.crossing(self.x, f64::from(top - 10), f64::from(top + 10))
                .0
                .is_null(),
            "covered edge",
        )?;
        self.limit_drop_target(upper.hwnd);
        self.finish_test_flight()?;
        require(self.physics.perch == upper.hwnd, "window landing")?;
        self.check_nudge(&upper, left, top)?;
        self.check_balance(&upper, left, top)?;
        self.dir = 1;
        self.play("WALK", 0, 0);
        for _ in 0..500 {
            if self.action != "WALK" {
                break;
            }
            self.walk_ledge(16);
        }
        require(self.edge_jump && self.action == "EDGE", "edge hesitation")?;
        for _ in 0..8 {
            self.advance();
        }
        require(
            self.flying && !self.perched() && self.physics.vy < 0.0 && self.physics.vx > 0.0,
            "untargeted edge hop",
        )?;
        self.settings.platforms = false;
        self.finish_test_flight()?;
        self.perch(upper.hwnd);

        let lower = PhysicsProbe::new(left + 430, top + 115, 230, 130)?;
        self.settings.platforms = true;
        self.settings.bounce = true;
        self.settings.window_jumps = true;
        self.settings.roam = false;
        require(!self.try_window_jump(), "roam opt-out")?;
        self.settings.roam = true;
        for level in ["Moon", "Light", "Normal", "Heavy"] {
            self.settings.gravity_level = level.into();
            for destination in [lower.hwnd, upper.hwnd] {
                self.limit_test_scene(upper.hwnd, lower.hwnd);
                require(
                    self.jump_from_scan()
                        && self.flying
                        && self.physics.vy < 0.0
                        && self.physics.jump_target == destination,
                    &format!("aimed launch ({level})"),
                )?;
                self.limit_test_scene(upper.hwnd, lower.hwnd);
                self.finish_test_flight()?;
                require(
                    self.physics.perch == destination
                        && !self.physics.bounced
                        && !self.physics.hard,
                    &format!("aimed landing ({level})"),
                )?;
                for _ in 0..3 {
                    self.advance();
                }
                require(self.action == "PERCH", "seated after aimed jump")?;
            }
        }

        self.limit_test_scene(upper.hwnd, lower.hwnd);
        require(self.jump_from_scan(), "launch before target closes")?;
        drop(lower);
        self.limit_drop_target(null_mut());
        self.finish_test_flight()?;
        require(
            !self.perched() && self.y == self.floor_y(),
            "missing target fallback",
        )?;

        self.settings.gravity_level = "Normal".into();
        self.perch(upper.hwnd);
        require(self.perched(), "restore sleep perch")?;
        self.play("LURK", 0, 0);
        let lower = PhysicsProbe::new(left, top + 155, 410, 140)?;
        drop(upper);
        self.follow_window();
        require(self.action == "DOZE" && self.flying, "sleeping fall")?;
        self.limit_drop_target(lower.hwnd);
        self.finish_test_flight()?;
        require(
            self.action == "STARTLE"
                && self.awake_until > self.now
                && self.physics.perch == lower.hwnd,
            "wake on lower window",
        )?;
        self.settings.platforms = false;
        drop(lower);
        self.follow_window();
        self.finish_test_flight()?;
        require(self.y == self.floor_y(), "last platform closed")?;

        let only = PhysicsProbe::new(left, top, 410, 140)?;
        self.perch(only.hwnd);
        require(self.perched(), "perch before closing")?;
        drop(only);
        self.follow_window();
        self.check_pause_falls()
    }

    /// Nudges him along a real window from both sides and beside its end.
    fn check_nudge(&mut self, ledge: &PhysicsProbe, left: i32, top: i32) -> Result<(), String> {
        ledge.move_to(left, top, 660, 140);
        for (fraction, x, dir) in [(0.5, 30.0, 1), (0.5, 50.0, -1), (0.95, 30.0, -1)] {
            self.play("IDLE", 0, 0);
            self.physics.perch_fraction = fraction;
            self.follow_window();
            require(self.action == "PERCH", "seated before a nudge")?;
            let push = if x < 40.0 { x + 9.0 } else { x - 9.0 };
            for x in [x, push, x] {
                self.motion(
                    (self.x + x * f64::from(self.w()) / 80.0).round() as i32,
                    (self.y + 56.0 * f64::from(self.h()) / 68.0).round() as i32,
                );
            }
            let start = self.x;
            require(
                (self.action, self.dir, self.facing) == ("WALK", dir, dir),
                "nudge direction",
            )?;
            for _ in 0..156 {
                self.walk_ledge(16);
            }
            require(
                self.action == "WALK"
                    && self.perched()
                    && f64::from(dir) * (self.x - start) > f64::from(self.scaled(70)),
                "nudged walk along the window",
            )?;
        }
        self.play("IDLE", 0, 0);
        ledge.move_to(left, top, 410, 140);
        self.follow_window();
        require(self.perched(), "seated after the nudges")
    }

    /// Drags a real window under him, pretending that the user holds it.
    fn check_balance(&mut self, ledge: &PhysicsProbe, left: i32, top: i32) -> Result<(), String> {
        let dpi = std::mem::replace(&mut self.dpi, 1.0);
        self.settings.gravity = true;
        self.play("IDLE", 0, 0);
        self.follow_window();
        self.physics.balance.pretend = true;
        let mut at = left;
        for _ in 0..10 {
            self.now += 40;
            at += 16;
            ledge.move_to(at, top, 410, 140);
            self.follow_window();
        }
        require(
            self.action.starts_with("PERCH_LEAN"),
            "lean on a dragged window",
        )?;
        for _ in 0..30 {
            self.now += 40;
            self.follow_window();
            if self.now >= self.next {
                self.advance();
            }
        }
        require(
            self.action == "PERCH" && self.perched(),
            "settle after a drag",
        )?;
        for _ in 0..6 {
            self.now += 40;
            at += 300;
            ledge.move_to(at, top, 410, 140);
            self.follow_window();
        }
        require(
            self.adrift() && self.action.starts_with("PERCH_SLIP"),
            "slip",
        )?;
        while self.adrift() {
            self.now = self.next;
            self.advance();
        }
        require(self.flying && !self.perched(), "fall after the slip")?;
        self.finish_test_flight()?;
        self.dpi = dpi;
        ledge.move_to(left, top, 410, 140);
        self.perch(ledge.hwnd);
        require(self.perched(), "seated after the slip")
    }

    fn wait_perched(&mut self, ms: i64) {
        for _ in 0..ms / 50 {
            self.now += 50;
            if self.perched() {
                self.follow_window();
            }
        }
    }

    fn check_pause_starts(&self, what: &str) -> Result<(), String> {
        require(
            self.adrift() && self.perched() && !self.flying && self.action == "PERCH_COYOTE",
            what,
        )
    }

    /// Plays the pause out and lands the fall that follows it.
    fn check_pause_falls(&mut self) -> Result<(), String> {
        self.check_pause_starts("pause before the fall")?;
        let seat = self.y;
        let first = self.clips["PERCH_COYOTE"].0;
        while self.frame < first + COMMIT_POSE - 1 {
            self.advance();
        }
        require(self.y == seat, "still in the air")?;
        while self.adrift() {
            self.now = self.next;
            self.advance();
        }
        require(self.flying && !self.perched(), "fall after the pause")?;
        self.finish_test_flight()
    }

    fn check_cover(&mut self, ledge: HWND, left: i32, top: i32) -> Result<(), String> {
        self.settings.gravity = true;
        self.settings.platforms = false;
        self.perch(ledge);
        self.wait_perched(500);
        require(self.perched(), "exposed perch")?;
        // Created later, so it is in front of the ledge.
        let cover = PhysicsProbe::new(left, top - 40, 410, 100)?;
        let hide = || cover.move_to(left, top - 40, 410, 100);
        let show = || cover.move_to(left + 600, top - 40, 410, 100);
        self.wait_perched(1000);
        require(self.perched(), "briefly covered perch")?;
        show();
        self.wait_perched(500);
        hide();
        self.wait_perched(1000);
        require(self.perched(), "cover time starts over")?;
        self.wait_perched(600);
        // Uncovered in time he stays, and covered again he looks down once more.
        self.check_pause_starts("covered perch pauses")?;
        show();
        self.wait_perched(300);
        require(
            self.action == "PERCH" && self.perched(),
            "uncovered in time",
        )?;
        hide();
        self.wait_perched(1600);
        self.check_pause_falls()?;

        self.perch(ledge);
        self.wait_perched(3000);
        require(self.perched(), "perch on a covered window")?;
        show();
        self.wait_perched(500);
        hide();
        self.wait_perched(2000);
        self.check_pause_starts("covered again after exposure")?;
        self.check_pause_falls()?;

        self.settings.gravity = false;
        show();
        self.x = f64::from(left + 130);
        self.y = self.floor_y();
        let desktop = (self.x, self.y);
        self.perch(ledge);
        self.wait_perched(500);
        hide();
        self.wait_perched(2000);
        require(
            !self.perched() && !self.flying && (self.x, self.y) == desktop,
            "covered perch without gravity",
        )
    }

    fn limit_test_scene(&mut self, upper: HWND, lower: HWND) {
        self.scan_platforms();
        self.physics
            .platforms
            .retain(|(id, _)| *id == upper || *id == lower);
        self.physics.scan_due = i64::MAX;
    }
}

#[cfg(test)]
mod throw_tests {
    use super::*;

    fn high_flight(pet: &mut Pet) {
        pet.x = 200.0;
        pet.y = f64::from(pet.bounds.top);
    }

    fn scene() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.bounds = RECT {
            left: 0,
            top: 0,
            right: 3000,
            bottom: 900,
        };
        pet.settings.size = 2.0;
        pet.settings.platforms = false;
        high_flight(&mut pet);
        pet
    }

    #[test]
    fn fake_death_waits_for_a_fast_throws_final_hard_landing() {
        let mut pet = scene();
        pet.launch_from_release(1650.0, 0.0);
        for _ in 0..200 {
            pet.fly(8);
            if pet.physics.bounced {
                break;
            }
        }
        assert!(pet.physics.bounced && pet.flying);
        assert_ne!(pet.action, "FAKE_DEATH");
        assert_eq!(pet.physics.fake_death_ready_at, 0);
        pet.fly(3000);
        assert!(!pet.flying && pet.landing && !pet.physics.fast_throw);
        assert_eq!(pet.y, pet.floor_y());
        assert_eq!(pet.action, "FAKE_DEATH");
        assert_eq!(pet.physics.jump_rest_until, pet.now + HARD_LANDING_REST_MS);

        let mut pet = scene();
        pet.launch_from_release(1649.0, 0.0);
        pet.fly(3000);
        assert_eq!(pet.action, "SIT_D");

        let mut pet = scene();
        pet.y = pet.floor_y() - 1.0;
        pet.launch_from_release(1650.0, 0.0);
        pet.fly(3000);
        assert_eq!(pet.action, "PICKUP");
    }

    #[test]
    fn fake_death_can_play_again_sixty_seconds_after_impact() {
        let mut pet = scene();
        pet.settings.bounce = false;
        for (landed_at, expected) in [
            (2000, "FAKE_DEATH"),
            (61_999, "SIT_D"),
            (62_000, "FAKE_DEATH"),
        ] {
            high_flight(&mut pet);
            pet.now = landed_at;
            pet.launch_from_release(1000.0, 1400.0);
            pet.fly(3000);
            assert_eq!(pet.action, expected, "landing at {landed_at} ms");
        }
    }

    #[test]
    fn fake_death_respects_quiet_hard_landing_preferences_and_held_poses() {
        let mut pet = scene();
        pet.settings.quiet = true;
        pet.launch_from_release(1650.0, 0.0);
        pet.fly(3000);
        assert_eq!(pet.action, "SIT_D");

        pet.settings.quiet = false;
        pet.settings.hard_landing = false;
        high_flight(&mut pet);
        pet.launch_from_release(1650.0, 0.0);
        pet.fly(3000);
        assert_eq!(pet.action, "PICKUP");

        pet.settings.hard_landing = true;
        high_flight(&mut pet);
        pet.launch_from_release(1650.0, 0.0);
        pet.hold_after_fall("LAPTOP");
        pet.fly(3000);
        assert_eq!(pet.action, "PICKUP");
        assert_eq!(pet.return_pose, "LAPTOP");
        assert_eq!(pet.physics.fake_death_ready_at, 0);
    }

    #[test]
    fn an_unrelated_launch_cannot_inherit_a_fast_release() {
        let mut pet = scene();
        pet.launch_from_release(1650.0, 0.0);
        pet.launch(0.0, 0.0, false);
        pet.fly(3000);
        assert_eq!(pet.action, "SIT_D");
        assert_eq!(pet.physics.fake_death_ready_at, 0);
    }
}
