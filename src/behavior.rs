use crate::Pet;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, GetLastInputInfo, LASTINPUTINFO,
};

const IDLE_ACTIONS: [&str; 3] = ["CURIOUS", "SNEEZE", "REBOOT"];
const MUSIC_ACTIONS: [&str; 3] = ["MUSIC_DJ", "MUSIC_CHILL", "MUSIC_DANCE"];

pub(crate) fn is_music(action: &str) -> bool {
    MUSIC_ACTIONS.contains(&action)
}

fn is_agent_activity(action: &str) -> bool {
    matches!(
        action,
        "AGENT_THINK" | "AGENT_TYPE" | "AGENT_BUILD" | "AGENT_SUB1" | "AGENT_SUBS"
    )
}

#[derive(Default)]
pub struct Behavior {
    idle_actions: Vec<&'static str>,
    previous_idle: &'static str,
    last_stroke: Option<i64>,
    stroke_start: f64,
    stroke_extreme: f64,
    stroke_direction: f64,
    last_key: Option<i64>,
    burst_start: i64,
    burst: u8,
    last_event: Option<i64>,
    last_gap: i64,
    /// The configured keyboard auto-repeat interval.
    pub repeat_gap: i64,
    ignore_keys_until: i64,
    down: (i32, i32),
    origin: (f64, f64),
    second_click: bool,
}

impl Pet {
    pub fn show_frame(&mut self, index: usize) {
        self.frame = index;
        let duration = self.durations[index];
        if self.next == 0 || self.now - self.next >= duration {
            self.next = self.now;
        }
        self.next += duration;
        if self.audit {
            self.record_frame();
        }
    }

    pub fn play(&mut self, mut action: &'static str, duration: i64, start_frame: usize) {
        self.edge_jump = false;
        if action == "WALK" && self.perched() && !self.physics_enabled() {
            self.detach(true);
        }
        if action == "IDLE" && self.perched() {
            action = "PERCH";
        }
        self.check_landing_transition(action);
        if self.action != action {
            self.dj_frame = None;
            self.dj_deadline = None;
        }
        self.action = action;
        self.next = 0;
        if action == "WALK" {
            self.last_tick = self.now;
            self.face_travel();
        }
        self.until = if duration == 0 {
            0
        } else {
            self.now + duration
        };
        self.show_frame(self.clips[action].0 + start_frame);
        if matches!(action, "IDLE" | "PERCH") {
            self.decision = self.now + i64::from(self.rng(3500, 9000));
        }
    }

    pub fn react(&mut self, action: &'static str) {
        self.locked = false;
        self.suppress_keys();
        self.play(action, if action == "SIT_D" { 2200 } else { 0 }, 0);
    }

    pub fn advance(&mut self) {
        let (first, last) = self.clips[self.action];
        if self.action == "PICKUP" && self.drag && self.frame >= first + 18 {
            self.show_frame(first + 11);
            return;
        }
        if self.frame < last {
            self.show_frame(self.frame + 1);
            return;
        }
        match self.action {
            "EDGE" if self.edge_jump && self.perched() => self.hop(),
            "FALL" | "PANIC" | "DOZE" if self.flying => self.show_frame(first),
            "PAT" | "PICKUP" => {
                let action = if self.locked {
                    self.return_pose
                } else {
                    "IDLE"
                };
                self.play(action, 0, 0);
            }
            "PERCH" | "IDLE" | "WALK" | "MUSIC_DJ" | "MUSIC_CHILL" | "MUSIC_DANCE" => {
                self.show_frame(first);
            }
            "LAPTOP" => self.show_frame(last - 3),
            "CURIOUS" | "REBOOT" if self.signal_loops() => self.show_frame(first),
            "BOX" | "LURK" | "SIT" | "SIT_D" => self.next = self.now + 350,
            action if is_agent_activity(action) => self.show_frame(first),
            _ => self.play("IDLE", 0, 0),
        }
    }

    pub fn schedule(&self) -> u32 {
        if self.pressed && !self.drag {
            return 100;
        }
        let mut deadline = self.next;
        if self.action == "WALK" {
            deadline = deadline.min(self.last_tick + 40);
        }
        if self.until != 0 {
            deadline = deadline.min(self.until);
        }
        let mut delay = (deadline - self.now).clamp(1, 350);
        if !self.pressed {
            if self.flying {
                delay = delay.min(12);
            }
            if self.perched() {
                delay = delay.min(33);
            }
        }
        if self.action == "MUSIC_DJ" && self.settings.dj_meter && !self.audit && !self.hidden {
            delay = delay.min(33);
        }
        if self.audit {
            delay = delay.min(100);
        }
        delay as u32
    }

    pub fn menu_opened(&mut self) {
        self.menu_open = true;
        // He does not walk away from his own menu.
        if !self.locked && self.action == "WALK" {
            self.play("IDLE", 0, 0);
        }
    }

    pub fn face_travel(&mut self) {
        if self.x <= f64::from(self.bounds.left) {
            self.dir = 1;
        } else if self.x + f64::from(self.w()) >= f64::from(self.bounds.right) {
            self.dir = -1;
        }
        self.facing = self.dir;
    }

    pub fn tick(&mut self) {
        let elapsed = (self.now - self.last_tick).clamp(0, 75);
        self.last_tick = self.now;
        if self.hidden {
            return;
        }
        if self.menu_open {
            self.decision = self.decision.max(self.now + 1000);
        }
        if self.pressed {
            if self.drag && self.now >= self.next {
                self.advance();
            }
            return;
        }

        if self.perched() {
            self.follow_window();
        }
        if !self.perched() && !self.flying && self.now >= self.refresh_bounds {
            // Monitors come and go even while he stands still.
            self.place();
        }
        if self.physics_enabled()
            && !self.perched()
            && !self.flying
            && self.y < self.floor_y() - 0.01
        {
            self.launch(0.0, 0.0, matches!(self.action, "SIT" | "LURK"));
        }
        if self.flying {
            self.fly(elapsed);
            return;
        }
        if !self.locked && self.tick_automatic() {
            return;
        }

        if self.action == "WALK" {
            if self.perched() {
                self.walk_ledge(elapsed);
            } else {
                self.face_travel();
                let left = self.bounds.left;
                let right = (self.bounds.right - self.w()).max(left);
                let distance = f64::from(self.dir) * elapsed as f64 * 0.033 * self.scale();
                self.x = (self.x + distance).clamp(f64::from(left), f64::from(right));
            }
        }
        if self.action == "MUSIC_DJ"
            && let (Some(offset), Some(deadline)) = (self.dj_frame, self.dj_deadline)
        {
            let frame = self.clips["MUSIC_DJ"].0 + offset;
            if frame != self.frame {
                self.show_frame(frame);
            }
            self.next = deadline.max(self.now + 1);
            return;
        }
        if self.now >= self.next {
            self.advance();
        }
    }

    fn tick_automatic(&mut self) -> bool {
        if self.until != 0 && self.now >= self.until {
            let action = match self.action {
                "SIT" => "STAND",
                "SIT_D" => "STAND_D",
                _ => "IDLE",
            };
            self.play(action, 0, 0);
        }

        let agent_activity = is_agent_activity(self.action);
        let interruptible = matches!(
            self.action,
            "IDLE" | "PERCH" | "WALK" | "BOX" | "LAPTOP" | "SIT" | "LURK"
        ) || is_music(self.action)
            || IDLE_ACTIONS.contains(&self.action)
            || agent_activity;
        if interruptible && let Some(action) = self.signal_action() {
            if self.action != action {
                self.play(action, 0, 0);
            }
            return false;
        }

        let music = if self.music_playing {
            MUSIC_ACTIONS
                .iter()
                .copied()
                .find(|action| *action == self.settings.music)
        } else {
            None
        };
        if is_music(self.action) && music.is_none() {
            self.play("IDLE", 0, 0);
        }
        if !interruptible {
            return false;
        }

        let typing = self.typing();
        if let Some(action) = music {
            if self.action != action {
                self.play(action, 0, 0);
            }
        } else if self.now >= self.awake_until && self.settings.sleep && inactive_for_a_minute() {
            let mut local = SYSTEMTIME::default();
            // SAFETY: local is initialized writable storage for the Win32 result.
            unsafe { GetLocalTime(&mut local) };
            let action = if local.wHour >= 22 || local.wHour < 6 {
                "LURK"
            } else {
                "SIT"
            };
            if self.action != action {
                self.play(action, 0, 0);
            }
        } else if self.action == "SIT" && self.until == 0 {
            self.play("STAND", 0, 0);
        } else if typing && self.action != "LAPTOP" {
            self.play("LAPTOP", 0, 0);
        } else if !typing && (matches!(self.action, "LAPTOP" | "LURK") || agent_activity) {
            self.play("IDLE", 0, 0);
        } else if matches!(self.action, "PERCH" | "IDLE") && self.now >= self.decision {
            if self.can_window_jump()
                && (self.perched() || self.rng(0, 3) == 0)
                && self.try_window_jump()
            {
                return true;
            }
            if self.action == "PERCH" {
                if self.physics_enabled() && self.settings.roam {
                    let duration = i64::from(self.rng(4500, 10500));
                    self.play("WALK", duration, 0);
                }
            } else {
                match self.rng(0, 10) {
                    0 => self.play("BOX", 4200, 0),
                    1 => self.play("SIT", 5000, 0),
                    6..=9 if self.settings.roam => {
                        let duration = i64::from(self.rng(2800, 6200));
                        self.play("WALK", duration, 0);
                    }
                    _ => {
                        let action = self.next_idle_action();
                        self.play(action, 0, 0);
                    }
                }
            }
        }
        false
    }

    fn next_idle_action(&mut self) -> &'static str {
        if self.behavior.idle_actions.is_empty() {
            let mut actions = IDLE_ACTIONS;
            loop {
                actions.swap(2, self.rng(0, 3) as usize);
                actions.swap(1, self.rng(0, 2) as usize);
                if actions[2] != self.behavior.previous_idle {
                    break;
                }
            }
            self.behavior.idle_actions.extend(actions);
        }
        let action = self
            .behavior
            .idle_actions
            .pop()
            .expect("shuffled idle actions");
        self.behavior.previous_idle = action;
        action
    }

    pub fn reset_keys(&mut self) {
        self.behavior.burst = 0;
        self.behavior.last_key = None;
        self.behavior.last_event = None;
        self.behavior.last_gap = 0;
    }

    pub fn suppress_keys(&mut self) {
        self.behavior.ignore_keys_until = self.now + 2500;
        self.behavior.burst = 0;
    }

    pub fn key(&mut self) {
        // A held key is told apart by timing alone, because key data is never read.
        // Driver timers jitter by one 15.6 ms tick.
        let gap = self
            .behavior
            .last_event
            .map_or(i64::MAX, |last| self.now - last);
        let repeats = |gap: i64| (gap - self.behavior.repeat_gap).abs() <= 16;
        let repeat = repeats(gap) && repeats(self.behavior.last_gap);
        self.behavior.last_event = Some(self.now);
        self.behavior.last_gap = gap;
        if repeat
            || self.hidden
            || !self.settings.typing
            || self.locked
            || self.now < self.behavior.ignore_keys_until
        {
            return;
        }
        if self
            .behavior
            .last_key
            .is_none_or(|last| self.now - last >= 850)
        {
            self.behavior.burst = 0;
            self.behavior.burst_start = self.now;
        }
        self.behavior.burst = (self.behavior.burst + 1).min(12);
        self.behavior.last_key = Some(self.now);
    }

    fn typing(&self) -> bool {
        self.settings.typing
            && self.behavior.burst >= 10
            && self.behavior.last_key.is_some_and(|last| {
                last - self.behavior.burst_start >= 250 && self.now - last < 3000
            })
    }

    pub fn reset_stroke(&mut self) {
        self.behavior.stroke_direction = 0.0;
        self.behavior.last_stroke = None;
    }

    pub fn stroke(&mut self, x: f64, y: f64) {
        if self.menu_open
            || self.pressed
            || self.audit
            || !(17.0..=54.0).contains(&x)
            || !(18.0..=38.0).contains(&y)
            || !(matches!(self.action, "IDLE" | "PERCH" | "WALK" | "LAPTOP")
                || is_agent_activity(self.action)
                || IDLE_ACTIONS.contains(&self.action)
                || is_music(self.action))
        {
            self.reset_stroke();
            return;
        }

        let stroke = &mut self.behavior;
        if stroke.last_stroke.is_none_or(|last| self.now - last > 450) {
            stroke.stroke_start = x;
            stroke.stroke_extreme = x;
            stroke.stroke_direction = 0.0;
        }
        stroke.last_stroke = Some(self.now);
        if stroke.stroke_direction == 0.0 {
            let offset = x - stroke.stroke_start;
            if offset.abs() < 6.0 {
                return;
            }
            stroke.stroke_direction = offset.signum();
        }
        if (x - stroke.stroke_extreme) * stroke.stroke_direction > 0.0 {
            stroke.stroke_extreme = x;
        }
        if (stroke.stroke_extreme - x) * stroke.stroke_direction < 5.0 {
            return;
        }
        self.reset_stroke();
        self.return_pose = if self.locked { self.action } else { "IDLE" };
        self.play("PAT", 0, 0);
    }

    pub fn press(&mut self, x: i32, y: i32) {
        if self.menu_open {
            return;
        }
        self.reset_stroke();
        self.pressed = true;
        self.drag = false;
        self.behavior.second_click = self.double_until != 0 && self.now <= self.double_until;
        self.double_until = 0;
        self.behavior.down = (x, y);
        self.behavior.origin = (self.x, self.y);
        self.clear_trail();
        self.sample_drag(x, y);
    }

    pub fn motion(&mut self, x: i32, y: i32) {
        if !self.pressed {
            let local_x = (f64::from(x) - self.x.round_ties_even()) * 80.0 / f64::from(self.w());
            let local_y = (f64::from(y) - self.y.round_ties_even()) * 68.0 / f64::from(self.h());
            self.stroke(
                if self.facing < 0 {
                    80.0 - local_x
                } else {
                    local_x
                },
                local_y,
            );
            return;
        }
        let (dx, dy) = self.drag_offset(x, y);
        if !self.drag {
            if dx.abs() + dy.abs() < 6.0 {
                return;
            }
            self.begin_pickup();
        }
        self.sample_drag(x, y);
        self.x = self.behavior.origin.0 + dx;
        self.y = self.behavior.origin.1 + dy;
    }

    pub fn release(&mut self, x: i32, y: i32) {
        if !self.pressed {
            return;
        }
        self.pressed = false;
        if self.drag {
            let (dx, dy) = self.drag_offset(x, y);
            self.x = self.behavior.origin.0 + dx;
            self.y = self.behavior.origin.1 + dy;
            self.end_pickup(x, y);
        } else if !self.flying {
            self.acknowledge_signal();
            if self.behavior.second_click {
                self.react("SIT_D");
            } else {
                self.react("JUMP");
                // SAFETY: no arguments, and Win32 supplies the configured interval.
                self.double_until = self.now + i64::from(unsafe { GetDoubleClickTime() });
            }
        }
    }

    pub fn lose_capture(&mut self, x: i32, y: i32) {
        if self.pressed {
            self.pressed = false;
            if self.drag {
                self.end_pickup(x, y);
            }
        }
    }

    fn drag_offset(&self, x: i32, y: i32) -> (f64, f64) {
        (
            f64::from(x) - f64::from(self.behavior.down.0),
            f64::from(y) - f64::from(self.behavior.down.1),
        )
    }

    pub fn begin_pickup(&mut self) {
        if !self.flying && self.locked && !matches!(self.action, "PAT" | "PICKUP") {
            self.return_pose = self.action;
        }
        self.flying = false;
        if self.perched() {
            self.pickup_desk_x = self.desk_x;
            self.pickup_desk_y = self.desk_y;
            self.detach(false);
            self.locked = false;
        } else {
            self.pickup_desk_x = self.x;
            self.pickup_desk_y = self.y;
        }
        self.drag = true;
        self.play("PICKUP", 0, 0);
        self.show_frame(self.clips["PICKUP"].0 + 3);
    }

    pub fn end_pickup(&mut self, x: i32, y: i32) {
        self.drag = false;
        self.protect_landing();
        if self.physics_enabled() {
            self.place();
            let (vx, vy) = self.release_speed(x, y);
            if self.settings.platforms && (vx, vy) == (0.0, 0.0) && !self.test {
                self.snap_to_window(x, y);
            }
            if !self.perched() && (self.y < self.floor_y() || (vx, vy) != (0.0, 0.0)) {
                self.launch(vx, vy, false);
                return;
            }
        } else if !self.test && !self.audit {
            self.snap_to_window(x, y);
        }
        if !self.perched() {
            self.place();
        }
        self.dirty = true;
        // Match the pickup height when a drag ends before the held animation.
        let first = self.clips["PICKUP"].0;
        let landing = match self.frame - first {
            3 => 21,
            4 => 20,
            _ => 19,
        };
        self.next = 0;
        self.show_frame(first + landing);
    }

    /// Holds one key down and returns each animation seen.
    fn hold_key(&mut self, repeats: usize) -> Vec<&'static str> {
        let mut seen = vec![self.action];
        for step in 0..=repeats {
            self.now += match step {
                0 => 0,
                1 => 500,
                _ => [31, 47][step % 2],
            };
            self.key();
            self.tick();
            if seen.last() != Some(&self.action) {
                seen.push(self.action);
            }
        }
        seen
    }

    pub fn check_behavior(&self) -> Result<(), String> {
        let mut pet = Self::new();
        pet.test = true;
        pet.now = 10_000;
        pet.settings.gravity = false;
        pet.settings.sleep = false;
        pet.settings.roam = false;
        pet.behavior.repeat_gap = 33;

        require(
            pet.durations.len() == 383 && pet.clips.len() == 29,
            "Animation inventory",
        )?;
        let mut clips: Vec<_> = pet
            .clips
            .iter()
            .map(|(&name, &range)| (name, range))
            .collect();
        clips.sort_unstable_by_key(|(_, (first, _))| *first);
        let mut next = 0;
        for (name, (first, last)) in clips {
            require(
                first == next && first <= last && last < pet.durations.len(),
                name,
            )?;
            pet.play(name, 0, 0);
            for index in first..=last {
                require(pet.frame == index && pet.durations[index] > 0, name)?;
                pet.advance();
            }
            next = last + 1;
        }
        require(next == pet.durations.len(), "Inclusive animation bounds")?;
        pet.play("IDLE", 0, 0);
        require(
            pet.next == pet.now + pet.durations[pet.frame],
            "First frame deadline",
        )?;
        let deadline = pet.next;
        pet.now = deadline + 1;
        pet.advance();
        require(
            pet.next == deadline + pet.durations[pet.frame],
            "Frame deadline drift",
        )?;
        pet.now = pet.next + 1000;
        pet.advance();
        require(
            pet.next == pet.now + pet.durations[pet.frame],
            "Late frame deadline",
        )?;

        pet.music_playing = true;
        for action in MUSIC_ACTIONS {
            let (first, last) = pet.clips[action];
            require(
                pet.durations[first..=last] == [100; 16],
                "Music frame timing",
            )?;
            pet.settings.music = action.into();
            pet.tick();
            require(
                pet.action == action && pet.frame == first,
                "Automatic music selection",
            )?;
            for _ in 0..2 {
                for _ in 0..16 {
                    pet.advance();
                }
                require(pet.action == action && pet.frame == first, "Music loop")?;
            }
        }
        pet.locked = true;
        pet.play("BOX", 0, 0);
        pet.tick();
        require(pet.action == "BOX", "Held pose priority")?;
        pet.locked = false;
        pet.tick();
        require(pet.action == "MUSIC_DANCE", "Release held pose")?;
        pet.music_playing = false;
        pet.tick();
        require(pet.action == "IDLE", "Music pause")?;
        pet.music_playing = true;
        pet.settings.music = "Off".into();
        pet.tick();
        require(pet.action == "IDLE", "Music opt out")?;

        pet.settings.music = "MUSIC_DJ".into();
        pet.press(10, 10);
        pet.release(10, 10);
        require(pet.action == "JUMP", "Single click")?;
        require(pet.double_until > pet.now, "Windows double click time")?;
        pet.tick();
        require(pet.action == "JUMP", "Single click priority")?;
        pet.music_playing = false;
        for _ in 0..7 {
            pet.advance();
        }
        require(pet.action == "IDLE", "Jump completion")?;
        pet.now = pet.double_until + 1;
        pet.press(10, 10);
        pet.release(10, 10);
        require(pet.action == "JUMP", "Slow clicks stay single")?;
        for expected in ["SIT_D", "JUMP", "SIT_D"] {
            pet.now = pet.double_until.max(pet.now);
            pet.press(10, 10);
            pet.release(10, 10);
            require(pet.action == expected, "Double click")?;
        }
        require(pet.double_until == 0, "Double click is consumed")?;
        pet.now = pet.until;
        pet.tick();
        require(pet.action == "STAND_D", "Double click recovery")?;

        pet.play("IDLE", 0, 0);
        pet.stroke(22.0, 26.0);
        pet.now += 50;
        pet.stroke(36.0, 26.0);
        require(pet.action == "IDLE", "Single cursor pass")?;
        pet.now += 50;
        pet.stroke(25.0, 26.0);
        require(pet.action == "PAT", "Head pat")?;
        for _ in 0..24 {
            pet.advance();
        }
        require(pet.action == "IDLE", "Pat completion")?;
        pet.locked = true;
        pet.play("BOX", 0, 0);
        pet.press(10, 10);
        pet.motion(14, 10);
        require(!pet.drag, "Drag threshold")?;
        pet.motion(16, 10);
        require(pet.drag && pet.action == "PICKUP", "Drag pickup")?;
        for _ in 0..45 {
            pet.now = pet.next;
            pet.tick();
        }
        let pickup = pet.clips["PICKUP"].0;
        require(
            pet.action == "PICKUP" && (pickup + 11..=pickup + 18).contains(&pet.frame),
            "Held pickup loop",
        )?;
        pet.lose_capture(16, 10);
        require(!pet.pressed && !pet.drag, "Lost mouse capture")?;
        for _ in 0..5 {
            pet.advance();
        }
        require(pet.action == "BOX" && pet.locked, "Held pose after drop")?;
        pet.locked = false;
        for step in 0..2 {
            pet.press(10, 10);
            pet.motion(16, 10);
            if step == 1 {
                pet.advance();
            }
            pet.release(16, 10);
            require(pet.frame == pickup + 21 - step, "Height-matched drop")?;
            for _ in 0..3 + step {
                pet.advance();
            }
            require(pet.action == "IDLE", "Short drop completion")?;
        }
        let mut last = "";
        for _ in 0..10 {
            let mut seen = [false; 3];
            for _ in 0..3 {
                let action = pet.next_idle_action();
                let index = IDLE_ACTIONS
                    .iter()
                    .position(|&name| name == action)
                    .unwrap();
                require(!seen[index] && action != last, "Idle shuffle")?;
                seen[index] = true;
                last = action;
                pet.play(action, 0, 0);
                for _ in 0..24 {
                    pet.advance();
                }
                require(pet.action == "IDLE", "Idle reaction completion")?;
            }
        }

        pet.behavior.ignore_keys_until = pet.now;
        for _ in 0..10 {
            pet.now += 10;
            pet.key();
        }
        pet.tick();
        require(pet.action == "IDLE", "Short keyboard burst")?;
        pet.now += 850;
        for step in 0..9 {
            pet.now += [70, 55][step % 2];
            pet.key();
        }
        pet.tick();
        require(pet.action == "IDLE", "Keyboard burst gap and count")?;
        pet.now += 55;
        pet.key();
        pet.tick();
        require(pet.action == "LAPTOP", "Typing burst")?;
        for _ in 0..10 {
            pet.advance();
        }
        require(pet.frame == pet.clips["LAPTOP"].1 - 3, "Laptop loop")?;
        pet.now += 3000;
        pet.tick();
        require(pet.action == "IDLE", "Typing timeout")?;

        pet.decision = i64::MAX;
        pet.now += 1000;
        require(pet.hold_key(60) == ["IDLE"], "Held key is not typing")?;
        pet.now += 1000;
        for step in 0..10 {
            pet.now += [70, 55][step % 2];
            pet.key();
        }
        pet.tick();
        require(pet.action == "LAPTOP", "Typing before held key")?;
        pet.now += 100;
        require(
            pet.hold_key(120) == ["LAPTOP", "IDLE"],
            "Held key does not prolong typing",
        )?;

        pet.react("IDLE");
        for step in 0..10 {
            pet.now += [70, 55][step % 2];
            pet.key();
        }
        require(pet.behavior.burst == 0, "Typing suppression after reaction")?;
        pet.now += 2500;
        pet.settings.typing = false;
        pet.reset_keys();
        pet.key();
        require(pet.behavior.last_key.is_none(), "Typing opt out")?;

        pet.x = f64::from(pet.bounds.left);
        pet.dir = -1;
        pet.locked = true;
        pet.play("WALK", 0, 0);
        pet.tick();
        require(
            pet.action == "WALK" && pet.dir == 1 && pet.facing == 1,
            "Manual walk and left edge",
        )?;
        pet.x = f64::from(pet.bounds.right - pet.w());
        pet.tick();
        require(pet.dir == -1 && pet.facing == -1, "Right edge")
    }
}

fn inactive_for_a_minute() -> bool {
    let mut input = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: input is initialized writable storage and advertises its correct size.
    unsafe {
        GetLastInputInfo(&mut input) != 0
            && (GetTickCount64() as u32).wrapping_sub(input.dwTime) >= 60_000
    }
}

fn require(condition: bool, check: &str) -> Result<(), String> {
    if condition {
        Ok(())
    } else {
        Err(format!("Behavior self-test failed: {check}"))
    }
}

#[test]
fn stranded_pet_returns() {
    let mut pet = Pet::new();
    pet.test = true;
    pet.settings.gravity = false;
    pet.settings.roam = false;
    pet.settings.sleep = false;
    pet.play("IDLE", 0, 0);
    let free = (
        f64::from(pet.bounds.left + 200),
        f64::from(pet.bounds.top + 200),
    );
    (pet.x, pet.y) = free;
    pet.now = 10_000;
    pet.tick();
    assert_eq!((pet.x, pet.y), free);
    // As if his monitor was unplugged.
    (pet.x, pet.y) = (-100_000.0, 100_000.0);
    pet.now = pet.refresh_bounds;
    pet.tick();
    assert!(pet.x >= f64::from(pet.bounds.left));
    assert!(pet.x + f64::from(pet.w()) <= f64::from(pet.bounds.right));
    assert!(pet.y >= f64::from(pet.bounds.top));
    assert!(pet.y + f64::from(pet.h()) <= f64::from(pet.bounds.bottom));
}

#[test]
fn menu_keeps_him_animated_in_place() {
    let mut pet = Pet::new();
    pet.test = true;
    pet.settings.sleep = false;
    pet.settings.platforms = false;
    pet.now = 10_000;
    pet.x = f64::from(pet.bounds.left + 200);
    pet.y = pet.floor_y();
    pet.play("WALK", 5000, 0);
    pet.menu_opened();
    assert_eq!(pet.action, "IDLE");
    let (first, x) = (pet.frame, pet.x);
    let mut moved = false;
    for _ in 0..3000 {
        pet.now += 10;
        pet.tick();
        moved |= pet.frame != first;
        assert_eq!((pet.action, pet.x), ("IDLE", x));
    }
    assert!(moved);
    pet.y = pet.floor_y() - 100.0;
    for _ in 0..200 {
        pet.now += 16;
        pet.tick();
    }
    assert!(pet.menu_open && !pet.flying && pet.y == pet.floor_y());
}
