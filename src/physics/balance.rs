//! Keeping his balance while the user drags the window he sits on.
use super::Physics;
use crate::details::is_seated_one_shot;
use crate::*;
use std::collections::VecDeque;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GUI_INMOVESIZE, GUITHREADINFO, GetGUIThreadInfo, GetWindowThreadProcessId,
};

// Speeds are in pixels a second and distances in pixels, both at 100% display
// scaling. Times are in milliseconds.

/// The speed is measured over at least this long, to ride out uneven ticks.
const SPEED_MS: i64 = 90;
/// How long movement is kept, which is also the longest a yank is looked for.
const HISTORY_MS: i64 = 250;
/// A jump this far out of stillness is a window that was placed, not dragged.
const JUMP_PX: f64 = 150.0;
const STILL_MS: i64 = 150;
/// Sideways speed and travel that tip him, and for how long.
const LEAN_SPEED: f64 = 150.0;
const LEAN_PX: f64 = 12.0;
const LEAN_MS: i64 = 80;
/// Below this speed for this long he sits up again.
const LET_GO_SPEED: f64 = 60.0;
const LET_GO_MS: i64 = 150;
/// A speed, or this many turns of a shake, that sets him wobbling.
const WOBBLE_SPEED: f64 = 2200.0;
const REVERSALS: usize = 3;
const REVERSAL_MS: i64 = 1200;
const SWING_PX: f64 = 25.0;
/// He stops wobbling after this long below half that speed without a new turn.
const CALM_MS: i64 = 300;
const TURN_MS: i64 = 200;
/// A yank: this fast, for this long and this far.
const SLIP_SPEED: f64 = 5500.0;
const SLIP_MS: i64 = 50;
const SLIP_PX: f64 = 250.0;
/// The shortest time between two different reactions.
const SWITCH_MS: i64 = 200;
/// The pose of the seated loop he goes back to, which is a blink.
const PERCH_POSE: usize = 6;

/// The clips that last as long as the dragging does.
pub fn is_balance(action: &str) -> bool {
    matches!(
        action,
        "PERCH_LEAN_BACK" | "PERCH_LEAN_FORWARD" | "PERCH_WOBBLE"
    )
}

pub fn is_slip(action: &str) -> bool {
    matches!(action, "PERCH_SLIP_BACK" | "PERCH_SLIP_FORWARD")
}

/// Turning points of the window's path along one axis.
#[derive(Default)]
struct Swing {
    anchor: f64,
    extreme: f64,
    direction: f64,
}

impl Swing {
    /// Whether the window has just turned back after a long enough swing.
    fn turns(&mut self, at: f64) -> bool {
        if self.direction == 0.0 {
            if (at - self.anchor).abs() >= SWING_PX {
                self.direction = (at - self.anchor).signum();
                self.extreme = at;
            }
        } else if (at - self.extreme) * self.direction > 0.0 {
            self.extreme = at;
        } else if (self.extreme - at) * self.direction >= SWING_PX {
            self.anchor = self.extreme;
            self.extreme = at;
            self.direction = -self.direction;
            return true;
        }
        false
    }
}

#[derive(Default)]
pub(super) struct Balance {
    /// Time and window corner, in scaling independent pixels.
    samples: VecDeque<(i64, f64, f64)>,
    size: (i32, i32),
    corner: (i32, i32),
    dpi: f64,
    moved_at: i64,
    swings: [Swing; 2],
    turns: VecDeque<i64>,
    /// Since when he has been pushed one way.
    pushed: Option<(i64, f64)>,
    slow_since: Option<i64>,
    switched: i64,
    /// Whether the clip that is playing follows the window, unlike a preview.
    pub(super) live: bool,
    ending: bool,
    /// Stands in for the user's hand in the native checks.
    pub(super) pretend: bool,
}

impl Balance {
    fn forget(&mut self) {
        self.samples.clear();
        self.turns.clear();
        self.swings = Default::default();
        self.pushed = None;
        self.slow_since = None;
    }

    /// Notes where the window is now.
    fn sample(&mut self, now: i64, x: f64, y: f64) {
        if let Some(&(then, last_x, last_y)) = self.samples.back() {
            let distance = (x - last_x).hypot(y - last_y);
            if distance > 0.0 {
                let placed = distance >= JUMP_PX && now - self.moved_at > STILL_MS;
                self.moved_at = now;
                if placed {
                    self.forget();
                }
            }
            if then == now {
                self.samples.pop_back();
            }
        }
        if self.samples.is_empty() {
            (self.swings[0].anchor, self.swings[1].anchor) = (x, y);
        }
        self.samples.push_back((now, x, y));
        while self.samples.len() > 2 && now - self.samples[1].0 >= HISTORY_MS {
            self.samples.pop_front();
        }
        for (swing, at) in self.swings.iter_mut().zip([x, y]) {
            if swing.turns(at) {
                self.turns.push_back(now);
            }
        }
        while self
            .turns
            .front()
            .is_some_and(|&turn| now - turn > REVERSAL_MS)
        {
            self.turns.pop_front();
        }
    }

    /// Speed and travel on each axis over the last moments.
    fn velocity(&self) -> ((f64, f64), (f64, f64)) {
        let Some(&(now, x, y)) = self.samples.back() else {
            return Default::default();
        };
        let Some(&(then, from_x, from_y)) = self
            .samples
            .iter()
            .rev()
            .find(|sample| now - sample.0 >= SPEED_MS)
            .or(self.samples.front())
        else {
            return Default::default();
        };
        let seconds = (now - then).max(SPEED_MS) as f64 / 1000.0;
        let travel = (x - from_x, y - from_y);
        ((travel.0 / seconds, travel.1 / seconds), travel)
    }

    /// The direction of a yank, sideways or downward. One sudden step is not one.
    fn yank(&self) -> Option<(f64, f64)> {
        let &(now, x, y) = self.samples.back()?;
        [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0)]
            .into_iter()
            .find(|&(dx, dy)| {
                let mut fast = 0;
                let mut after = (now, x * dx + y * dy);
                self.samples.iter().rev().skip(1).any(|&(then, px, py)| {
                    let at = px * dx + py * dy;
                    let speed = |distance: f64, ms: i64| distance * 1000.0 / ms.max(1) as f64;
                    fast += i32::from(speed(after.1 - at, after.0 - then) >= SLIP_SPEED / 2.0);
                    after = (then, at);
                    let (travel, ms) = (x * dx + y * dy - at, now - then);
                    fast >= 2
                        && (SLIP_MS..=HISTORY_MS).contains(&ms)
                        && travel >= SLIP_PX
                        && speed(travel, ms) >= SLIP_SPEED
                })
            })
    }
}

/// Whether the user is moving this window by hand.
fn in_move_loop(window: windows_sys::Win32::Foundation::HWND) -> bool {
    let mut info = GUITHREADINFO {
        cbSize: size_of::<GUITHREADINFO>() as _,
        ..Default::default()
    };
    // SAFETY: the structure carries its size, and a dead window gives thread 0.
    unsafe {
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        thread != 0
            && GetGUIThreadInfo(thread, &mut info) != 0
            && info.flags & GUI_INMOVESIZE != 0
            && info.hwndMoveSize == window
    }
}

impl Pet {
    /// Looks at where his window has got to, asking about the user only when it
    /// matters.
    pub(super) fn watch_window(&mut self, rect: RECT) {
        let balance = &self.physics.balance;
        let moved = balance.corner != (rect.left, rect.top);
        let by_hand = (moved || balance.live)
            && self.settings.balance
            && (balance.pretend || in_move_loop(self.physics.perch));
        self.balance(rect, by_hand);
    }

    /// Reacts to the window being at this place. `by_hand` is whether the user is
    /// moving it, and only counts when it has moved or he is already reacting.
    pub(super) fn balance(&mut self, rect: RECT, by_hand: bool) {
        let (now, dpi) = (self.now, self.dpi);
        let size = (rect.right - rect.left, rect.bottom - rect.top);
        let balance = &mut self.physics.balance;
        let resized = balance.size != size;
        let moved = balance.corner != (rect.left, rect.top);
        balance.size = size;
        balance.corner = (rect.left, rect.top);
        // Another display scaling makes every place look like a jump.
        if balance.dpi != dpi {
            balance.dpi = dpi;
            balance.forget();
        }
        // Resizing and windows that move themselves are not the user's push.
        if !self.settings.balance || resized || moved && !by_hand {
            balance.forget();
            self.stop_balancing();
        }
        let balance = &mut self.physics.balance;
        balance.sample(now, f64::from(rect.left) / dpi, f64::from(rect.top) / dpi);
        if !self.settings.balance || !self.can_balance() {
            return;
        }
        let balance = &self.physics.balance;
        let ((vx, vy), (travel, _)) = balance.velocity();
        let fastest = vx.abs().max(vy.abs());
        let yank = balance.yank();
        let shaken = fastest >= WOBBLE_SPEED || balance.turns.len() >= REVERSALS;
        let turned = balance
            .turns
            .back()
            .is_some_and(|&turn| now - turn < TURN_MS);
        if let Some((dx, _)) = yank
            && self.physics_enabled()
        {
            self.slip(dx as i32);
            return;
        }
        let live = self.physics.balance.live && !self.physics.balance.ending;
        if live && self.action == "PERCH_WOBBLE" {
            self.settle_after(fastest < WOBBLE_SPEED / 2.0 && !turned, CALM_MS);
            return;
        }
        if shaken {
            self.start_balancing("PERCH_WOBBLE");
            return;
        }
        let balance = &mut self.physics.balance;
        let way = (vx.abs() >= LEAN_SPEED && travel.abs() >= LEAN_PX).then(|| vx.signum());
        balance.pushed = way.map(|way| match balance.pushed {
            Some((since, old)) if old == way => (since, way),
            _ => (now, way),
        });
        if let Some((since, way)) = balance.pushed
            && now - since >= LEAN_MS
        {
            // He tips against the movement and never turns.
            self.start_balancing(if way as i32 == self.facing {
                "PERCH_LEAN_BACK"
            } else {
                "PERCH_LEAN_FORWARD"
            });
        }
        if self.physics.balance.live && !self.physics.balance.ending {
            self.settle_after(vx.abs() < LET_GO_SPEED, LET_GO_MS);
        }
    }

    fn can_balance(&self) -> bool {
        !self.locked
            && !self.pressed
            && !self.flying
            && !self.adrift()
            && !self.climbing()
            && (matches!(self.action, "PERCH" | "WALK")
                || is_seated_one_shot(self.action)
                || is_balance(self.action))
    }

    /// Drops what was built up, so that the drag cannot be read as a gesture.
    fn calm_pointer(&mut self) {
        self.reset_cursor_tracking();
        self.reset_stroke();
        self.reset_nudge();
    }

    fn start_balancing(&mut self, clip: &'static str) {
        let balance = &self.physics.balance;
        if balance.live
            && (self.action == clip && !balance.ending || self.now - balance.switched < SWITCH_MS)
        {
            return;
        }
        self.calm_pointer();
        self.play(clip, 0, 0);
        self.physics.balance.live = true;
        self.physics.balance.switched = self.now;
        self.physics.balance.slow_since = None;
    }

    fn settle_after(&mut self, quiet: bool, ms: i64) {
        let balance = &mut self.physics.balance;
        if !quiet {
            balance.slow_since = None;
        } else if self.now - *balance.slow_since.get_or_insert(self.now) >= ms {
            self.stop_balancing();
        }
    }

    /// A lean passes through its first pose on the way back.
    fn stop_balancing(&mut self) {
        if !self.physics.balance.live || self.physics.balance.ending {
            return;
        }
        if self.action == "PERCH_WOBBLE" {
            self.sit_up();
        } else {
            self.physics.balance.ending = true;
            self.next = 0;
            self.show_frame(self.clips[self.action].0);
        }
    }

    fn sit_up(&mut self) {
        // Old turns of a shake must not set him off again.
        self.physics.balance.turns.clear();
        self.calm_pointer();
        self.play("PERCH", 0, PERCH_POSE);
    }

    /// Whether the playing clip follows the window.
    pub(crate) fn balancing(&self) -> bool {
        self.physics.balance.live && is_balance(self.action)
    }

    pub(crate) fn advance_balance(&mut self) {
        let (first, last) = self.clips[self.action];
        if self.physics.balance.ending {
            self.sit_up();
        } else if self.frame < last {
            self.show_frame(self.frame + 1);
        } else {
            // A lean goes down once and then sways.
            self.show_frame(first + usize::from(self.action != "PERCH_WOBBLE"));
        }
    }

    /// Lets go of a yanked window. He stays where he is until the clip ends.
    fn slip(&mut self, way: i32) {
        let back = way == 0 || way == self.facing;
        self.calm_pointer();
        self.physics.adrift = Some(self.y);
        self.physics.slip = Some(way);
        self.play(
            if back {
                "PERCH_SLIP_BACK"
            } else {
                "PERCH_SLIP_FORWARD"
            },
            0,
            0,
        );
    }

    /// Shows the next pose of the slip, or lets him fall after the last.
    pub(crate) fn advance_slip(&mut self) {
        if self.frame == self.clips[self.action].1 {
            self.drop_window();
            return;
        }
        self.show_frame(self.frame + 1);
        self.x += f64::from(self.physics.slip.unwrap_or(0) * self.scaled(1));
        self.dirty = true;
    }
}

impl Physics {
    /// Called whenever his clip changes or he leaves the seat.
    pub(crate) fn end_balance(&mut self) {
        self.balance.live = false;
        self.balance.ending = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::dangling_mut;

    fn seated() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.now = 10_000;
        pet.sit_for_test();
        pet.decision = i64::MAX;
        pet.balance(rect(0, 0), false);
        pet
    }

    fn rect(x: i32, y: i32) -> RECT {
        RECT {
            left: 500 + x,
            top: 300 + y,
            right: 900 + x,
            bottom: 600 + y,
        }
    }

    /// Drags the window for a time, `path` giving its offset after so many ms, and
    /// returns the clips he played.
    fn drag(
        pet: &mut Pet,
        dt: i64,
        ms: i64,
        path: impl Fn(i64) -> (i64, i64),
    ) -> Vec<&'static str> {
        let origin = (
            pet.physics.balance.corner.0 - 500,
            pet.physics.balance.corner.1 - 300,
        );
        let mut played = vec![pet.action];
        for i in 1..=ms / dt {
            pet.now += dt;
            let (x, y) = path(i * dt);
            if pet.adrift() {
                break;
            }
            pet.balance(rect(origin.0 + x as i32, origin.1 + y as i32), true);
            if pet.now >= pet.next && !pet.adrift() {
                pet.advance();
            }
            if played.last() != Some(&pet.action) {
                played.push(pet.action);
            }
        }
        played
    }

    fn still(pet: &mut Pet, ms: i64) -> Vec<&'static str> {
        drag(pet, 16, ms, |_| (0, 0))
    }

    const TICKS: [i64; 3] = [12, 33, 100];

    #[test]
    fn a_gentle_drag_tips_him_against_it_and_he_settles() {
        for dt in TICKS {
            for (facing, way, clip) in [
                (1, 1, "PERCH_LEAN_BACK"),
                (1, -1, "PERCH_LEAN_FORWARD"),
                (-1, -1, "PERCH_LEAN_BACK"),
                (-1, 1, "PERCH_LEAN_FORWARD"),
            ] {
                let mut pet = seated();
                pet.facing = facing;
                let played = drag(&mut pet, dt, 800, |t| (way * t * 400 / 1000, 0));
                assert_eq!(played, ["PERCH", clip], "{dt}");
                assert_eq!(pet.facing, facing);
                let (first, last) = pet.clips[clip];
                assert!((first + 1..=last).contains(&pet.frame));
                let played = still(&mut pet, 800);
                assert_eq!(played, [clip, "PERCH"]);
                assert!(pet.decision >= pet.now + 1000);
            }
        }
    }

    #[test]
    fn a_lean_returns_through_its_first_pose_to_the_blink() {
        let mut pet = seated();
        drag(&mut pet, 16, 500, |t| (t * 400 / 1000, 0));
        let first = pet.clips["PERCH_LEAN_BACK"].0;
        while !pet.physics.balance.ending {
            still(&mut pet, 16);
        }
        assert_eq!(pet.frame, first);
        pet.now = pet.next;
        pet.advance();
        assert_eq!(
            (pet.action, pet.frame),
            ("PERCH", pet.clips["PERCH"].0 + PERCH_POSE)
        );
    }

    #[test]
    fn small_slow_and_vertical_moves_do_nothing() {
        for dt in TICKS {
            let mut pet = seated();
            assert_eq!(drag(&mut pet, dt, 600, |t| (t.min(10), 0)), ["PERCH"]);
            assert_eq!(drag(&mut pet, dt, 3000, |t| (t * 100 / 1000, 0)), ["PERCH"]);
            assert_eq!(drag(&mut pet, dt, 800, |t| (0, t * 600 / 1000)), ["PERCH"]);
        }
    }

    #[test]
    fn shaking_and_fast_drags_make_him_wobble() {
        for dt in [12, 33] {
            let mut pet = seated();
            let shake = |t: i64| (((t % 400) - 200).abs() / 2 - 100, 0);
            let played = drag(&mut pet, dt, 2400, shake);
            assert_eq!(played.last(), Some(&"PERCH_WOBBLE"), "{dt} {played:?}");
            assert_eq!(still(&mut pet, 900), ["PERCH_WOBBLE", "PERCH"]);
            assert!(pet.frame - pet.clips["PERCH"].0 >= PERCH_POSE);
        }
        for dt in TICKS {
            let mut pet = seated();
            let played = drag(&mut pet, dt, 700, |t| (t * 3, 0));
            assert_eq!(played.last(), Some(&"PERCH_WOBBLE"), "{dt} {played:?}");
            assert!(!pet.adrift());
        }
    }

    #[test]
    fn a_yank_throws_him_off_but_a_placed_window_does_not() {
        for dt in TICKS {
            for (way, clip) in [(1, "PERCH_SLIP_BACK"), (-1, "PERCH_SLIP_FORWARD")] {
                let mut pet = seated();
                let played = drag(&mut pet, dt, 500, |t| (way * t * 7, 0));
                assert_eq!(played.last(), Some(&clip), "{dt} {played:?}");
            }
            let mut pet = seated();
            assert_eq!(
                drag(&mut pet, dt, 500, |t| (0, t * 7)).last(),
                Some(&"PERCH_SLIP_BACK")
            );
            let mut pet = seated();
            still(&mut pet, 400);
            assert_eq!(drag(&mut pet, dt, 700, |_| (900, 0)), ["PERCH"]);
            // Upward yanks only shake him.
            let mut pet = seated();
            drag(&mut pet, dt, 500, |t| (0, -t * 7));
            assert!(!pet.adrift());
        }
    }

    #[test]
    fn only_the_users_hand_counts() {
        let mut pet = seated();
        for i in 1..40 {
            pet.now += 16;
            pet.balance(rect(i * 8, 0), false);
            assert_eq!(pet.action, "PERCH");
        }
        for i in 1..40 {
            pet.now += 16;
            let mut grown = rect(0, 0);
            grown.left += i * 8;
            pet.balance(grown, true);
            assert_eq!(pet.action, "PERCH");
        }
    }

    #[test]
    fn he_rides_along_when_busy_or_when_it_is_off() {
        type Setup = fn(&mut Pet);
        let setups: [Setup; 6] = [
            |p| p.settings.balance = false,
            |p| p.locked = true,
            |p| p.play("LURK", 0, 0),
            |p| p.play("PERCH_PAT", 0, 0),
            |p| p.play("LAPTOP", 0, 0),
            |p| p.play("CURIOUS", 0, 0),
        ];
        for setup in setups {
            let mut pet = seated();
            setup(&mut pet);
            let action = pet.action;
            for i in 1..30 {
                pet.now += 16;
                pet.balance(rect(i * 112, 0), true);
                assert_eq!(pet.action, action);
            }
            assert!(!pet.adrift());
        }
        let mut pet = seated();
        pet.settings.gravity = false;
        assert_eq!(
            drag(&mut pet, 16, 500, |t| (t * 7, 0)).last(),
            Some(&"PERCH_WOBBLE")
        );
        let mut pet = seated();
        pet.play("WALK", 0, 0);
        assert_eq!(
            drag(&mut pet, 16, 500, |t| (t * 400 / 1000, 0)).last(),
            Some(&"PERCH_LEAN_BACK")
        );
    }

    #[test]
    fn the_pointer_is_ignored_while_he_balances() {
        let mut pet = seated();
        drag(&mut pet, 16, 500, |t| (t * 400 / 1000, 0));
        for x in [24.0, 34.0, 24.0] {
            pet.now += 30;
            pet.stroke(x, 27.0);
        }
        assert_eq!(pet.action, "PERCH_LEAN_BACK");
        assert_eq!(pet.drawn_frame(), pet.frame);
        assert!(pet.watching_since().is_none());
    }

    #[test]
    fn losing_the_window_mid_lean_gives_the_pause() {
        let mut pet = seated();
        drag(&mut pet, 16, 500, |t| (t * 400 / 1000, 0));
        // The dangling window has no frame.
        pet.follow_window();
        assert_eq!(pet.action, "PERCH_COYOTE");
    }

    #[test]
    fn he_slips_past_the_window_he_was_on() {
        let mut pet = seated();
        drag(&mut pet, 16, 500, |t| (t * 7, 0));
        let (x, y) = (pet.x, pet.y);
        // Neither the window nor its closing moves him.
        pet.follow_window();
        assert!(pet.adrift() && pet.action == "PERCH_SLIP_BACK");
        while pet.adrift() {
            assert_eq!(pet.y, y);
            assert!((pet.x - x).abs() <= f64::from(pet.scaled(4)));
            pet.now = pet.next;
            pet.advance();
        }
        assert!(pet.flying && !pet.perched());
        assert_eq!((pet.action, pet.physics.vx), ("FALL", 0.0));
        assert_eq!(pet.physics.skip_platform, dangling_mut());
        assert!(pet.physics.apex <= y);

        // The same ledge is passed over for the one below.
        let ledge = |top| RECT {
            left: pet.bounds.left,
            top,
            right: pet.bounds.right,
            bottom: top + 30,
        };
        let top = pet.bounds.top + pet.h() * 2;
        let lower = 2 as windows_sys::Win32::Foundation::HWND;
        pet.physics.platforms = vec![(dangling_mut(), ledge(top)), (lower, ledge(top + 50))];
        pet.physics.scan_due = i64::MAX;
        pet.x = f64::from(pet.bounds.left + 10);
        let under = pet.crossing(pet.x, f64::from(top - 5), f64::from(top + 80));
        assert_eq!(under.0, lower);
    }

    #[test]
    fn another_display_scaling_is_not_a_jump() {
        let mut pet = seated();
        pet.dpi = 1.0;
        for i in 0..20 {
            pet.now += 33;
            pet.balance(rect(3000 + i, 100), true);
        }
        pet.dpi = 1.5;
        for i in 20..40 {
            pet.now += 33;
            pet.balance(rect(3000 + i, 100), true);
            assert_eq!(pet.action, "PERCH");
        }
    }

    #[test]
    fn a_preview_plays_once() {
        for clip in [
            "PERCH_LEAN_BACK",
            "PERCH_LEAN_FORWARD",
            "PERCH_WOBBLE",
            "PERCH_SLIP_BACK",
            "PERCH_SLIP_FORWARD",
        ] {
            let mut pet = seated();
            pet.react(clip);
            let (first, last) = pet.clips[clip];
            for _ in first..=last {
                pet.advance();
            }
            assert_eq!((pet.action, pet.flying), ("PERCH", false), "{clip}");
        }
    }

    #[test]
    fn the_setting_is_saved_and_old_files_have_it_on() {
        assert!(Settings::parse(b"{}").unwrap().balance);
        let settings = Settings {
            balance: false,
            ..Default::default()
        };
        let saved = serde_json::to_vec(&settings).unwrap();
        assert!(!Settings::parse(&saved).unwrap().balance);
    }
}
