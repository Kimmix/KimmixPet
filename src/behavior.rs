use crate::{
    Pet,
    awareness::{Awareness, Gaze, Step},
    details::{is_nap_dream, is_seated_one_shot, is_standing_one_shot, seated_clip},
    gesture::{Gesture, Gestures},
    mood::{Event, IdleChoice, Mood},
    native,
    physics::balance::{is_balance, is_slip},
    render::{GAZE_CLIPS, PERCH_GAZE_CLIPS, flop_frame, perch_twitch_frame, twitch_gaze_frame},
};
use windows_sys::Win32::Foundation::POINT;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint};
use windows_sys::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, GetLastInputInfo, LASTINPUTINFO,
};

#[path = "companion.rs"]
mod companion;

pub(crate) const IDLE_ACTIONS: [&str; 3] = ["CURIOUS", "SNEEZE", "REBOOT"];
const MUSIC_ACTIONS: [&str; 3] = ["MUSIC_DJ", "MUSIC_CHILL", "MUSIC_DANCE"];

pub(crate) fn is_music(action: &str) -> bool {
    MUSIC_ACTIONS.contains(&action)
}

pub(crate) fn is_agent_activity(action: &str) -> bool {
    matches!(
        action,
        "AGENT_THINK" | "AGENT_TYPE" | "AGENT_BUILD" | "AGENT_SUB1" | "AGENT_SUBS"
    )
}

/// How long the flop lasts, from its first pose and from the fourth after a hard
/// landing. STAND_D starts on step 0 of the dizzy orbit, so both must end when
/// that is due: 500 + 800n and 200 + 800n. Change them only in steps of 800. The
/// last step drawn before getting up is then 15.
const FLOP_MS: i64 = 2100;
pub(crate) const HARD_FLOP_MS: i64 = 1800;
/// One of the 16 steps of a lap of the dizzy orbit.
const FLOP_STEP_MS: i64 = 50;

/// How long a nudged walk along a ledge lasts.
const NUDGE_WALK_MS: i64 = 2500;

/// A push against his seat that has not pulled back yet, in sprite pixels.
struct Nudge {
    start: (f64, f64),
    reach: f64,
    at: i64,
}

#[derive(Default)]
pub struct Behavior {
    awareness: Awareness,
    gestures: Gestures,
    companion: companion::Companion,
    cursor_reaction: bool,
    /// An idle decision chose what he is playing, so a close pointer may cut it short.
    ambient: bool,
    /// The activity that an automatic one-shot is a part of and returns to.
    resumes: Option<&'static str>,
    /// Set from a hard landing until he has sprung back up.
    sore: bool,
    /// A key arrived while he dozed over the laptop.
    woken: bool,
    /// The step of the dizzy orbit, once the flop's last pose has had its turn.
    flop: Option<u8>,
    session_start: i64,
    doze_after: i64,
    mood: Mood,
    pat_pending: bool,
    idle_actions: Vec<&'static str>,
    previous_idle: &'static str,
    nudge: Option<Nudge>,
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

impl Behavior {
    /// Forgets what he was in the middle of by himself.
    pub(crate) fn forget_background(&mut self) {
        self.woken = false;
        self.ambient = false;
    }
}

impl Pet {
    pub fn show_frame(&mut self, index: usize) {
        self.show_frame_for(index, self.durations[index]);
        if self.audit {
            self.record_frame();
        }
    }

    /// Shows a frame for a time other than its own, without an audit record.
    fn show_frame_for(&mut self, index: usize, duration: i64) {
        self.frame = index;
        if self.next == 0 || self.now - self.next >= duration {
            self.next = self.now;
        }
        self.next += duration;
    }

    pub fn play(&mut self, mut action: &'static str, duration: i64, start_frame: usize) {
        self.stop_companion_story();
        // The standing clips would not fit a window ledge.
        if self.perched() {
            action = seated_clip(action);
        }
        // Attention carries over between the animations that he can watch from.
        if !matches!(
            action,
            "IDLE"
                | "PERCH"
                | "WALK"
                | "BLINK"
                | "EAR_TWITCH"
                | "PERCH_EAR_TWITCH"
                | "GLITCH"
                | "PERCH_GLITCH"
        ) {
            self.suspend_cursor_awareness();
        }
        if !matches!(action, "WALK" | "IDLE") {
            self.fetch = None;
        }
        self.behavior.cursor_reaction = false;
        self.behavior.ambient = false;
        self.behavior.pat_pending = false;
        self.behavior.resumes = None;
        self.behavior.sore = false;
        self.behavior.woken = false;
        self.behavior.flop = None;
        self.physics.end_balance();
        self.edge_jump = false;
        if action == "WALK" && self.perched() && !self.physics_enabled() {
            self.detach(true);
        }
        if action == "IDLE" && self.perched() {
            action = "PERCH";
        }
        self.behavior.companion.after_play(action);
        self.reset_dream_deadline(action);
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

    /// Plays a reaction to the pointer, which does not end his attention to it.
    fn play_cursor_reaction(&mut self, action: &'static str) {
        let awareness = std::mem::take(&mut self.behavior.awareness);
        self.play(action, 0, 0);
        self.behavior.awareness = awareness;
        self.behavior.cursor_reaction = true;
    }

    /// Since when the pointer has held his attention, if it does.
    pub(crate) fn watching_since(&self) -> Option<i64> {
        self.behavior
            .awareness
            .watching()
            .filter(|_| self.settings.cursor_awareness && !self.locked && !self.quiet())
    }

    /// Plays a one-shot that stays part of an ongoing automatic activity.
    pub(crate) fn play_within(&mut self, action: &'static str, activity: &'static str) {
        self.play(action, 0, 0);
        self.behavior.resumes = Some(activity);
    }

    fn activity(&self) -> &'static str {
        self.behavior.resumes.unwrap_or(self.action)
    }

    pub(crate) fn sleeping(&self) -> bool {
        matches!(self.activity(), "SIT" | "LURK")
    }

    fn settle_nap(&mut self) {
        let pose = self.activity();
        let (first, last) = self.clips[pose];
        self.play(pose, 0, last - first);
    }

    pub(super) fn cancel_nap_dream(&mut self) {
        if is_nap_dream(self.action) && self.behavior.resumes.is_some() {
            self.settle_nap();
        }
    }

    /// Continues the typing loop without opening the laptop again.
    fn resume_laptop(&mut self) {
        let (first, last) = self.clips["LAPTOP"];
        self.play("LAPTOP", 0, last - 1 - first);
    }

    /// Whether a follow-up reaction would leave the current activity alone.
    fn ambient_reaction_allowed(&self) -> bool {
        self.quiet_for_reaction() && !self.perched() && (self.floor_y() - self.y).abs() < 1.0
    }

    /// Whether nothing else asks for him, standing or seated.
    fn quiet_for_reaction(&self) -> bool {
        self.settings.idle_details
            && !self.audit
            && !self.locked
            && !self.menu_open
            && !self.hidden
            && !self.flying
            && !self.signal_pending()
            && !self.typing()
            && !self.hears_music()
    }

    /// Music that he answers.
    fn hears_music(&self) -> bool {
        self.music_playing && is_music(&self.settings.music) && !self.quiet()
    }

    #[cfg(test)]
    pub(crate) fn mark_ambient(&mut self) {
        self.behavior.ambient = true;
    }

    pub(crate) fn remember_hard_landing(&mut self) {
        self.behavior.sore = true;
    }

    /// The frame to draw, which differs from the playing one while the visor follows the pointer.
    pub(crate) fn drawn_frame(&self) -> usize {
        if self.action == "SIT_D" && self.frame == self.clips["SIT_D"].1 {
            return self.flop_drawn_frame();
        }
        let Some(gaze) = self
            .behavior
            .awareness
            .gaze()
            .filter(|_| self.watching_since().is_some())
        else {
            return self.frame;
        };
        // Sprites face right, so mirroring swaps the sides.
        let mirrored = self.facing < 0;
        let index = match gaze {
            Gaze::Left if !mirrored => 0,
            Gaze::Right if mirrored => 0,
            Gaze::Left | Gaze::Right => 1,
            Gaze::Up => 2,
            Gaze::Down => 3,
        };
        let look = self.clips[GAZE_CLIPS[index]].0;
        let (first, last) = self.clips[self.action];
        match self.action {
            "IDLE" => look + self.frame - first,
            // The seated loop plays on; only the eye differs.
            "PERCH" => self.clips[PERCH_GAZE_CLIPS[index]].0 + self.frame - first,
            // The blink ends on the first idle pose.
            "BLINK" if self.frame == last => look,
            "EAR_TWITCH" => twitch_gaze_frame(
                self.durations.len(),
                last - first + 1,
                index,
                self.frame - first,
            ),
            "PERCH_EAR_TWITCH" => perch_twitch_frame(
                self.durations.len(),
                last - first + 1,
                index,
                self.frame - first,
            ),
            _ => self.frame,
        }
    }

    /// He holds the last flop pose while the stars keep circling. That pose stands
    /// in for the first two steps of the orbit.
    fn flop_drawn_frame(&self) -> usize {
        let Some(step) = self.behavior.flop else {
            return self.frame;
        };
        let (first, last) = self.clips["EAR_TWITCH"];
        flop_frame(self.durations.len(), last - first + 1, usize::from(step))
    }

    pub fn react(&mut self, action: &'static str) {
        self.locked = false;
        self.suppress_keys();
        self.play(action, if action == "SIT_D" { FLOP_MS } else { 0 }, 0);
    }

    pub fn advance(&mut self) {
        let (first, last) = self.clips[self.action];
        if self.action == "PICKUP" && self.drag && self.frame >= first + 18 {
            self.show_frame(first + 11);
            return;
        }
        if self.action == "PERCH_COYOTE" && self.adrift() {
            self.advance_adrift();
            return;
        }
        if is_slip(self.action) && self.adrift() {
            self.advance_slip();
            return;
        }
        if self.balancing() {
            self.advance_balance();
            return;
        }
        // The idle loop waits on its first pose while he watches the pointer.
        if self.action == "IDLE" && self.watching_since().is_some() {
            self.show_frame(first);
            return;
        }
        if self.frame < last {
            self.show_frame(self.frame + 1);
            return;
        }
        if self.advance_companion() {
            return;
        }
        match self.action {
            "CLIMB" if self.climbing() => self.show_frame(first),
            action if crate::details::is_detail(action) => {
                let deadline = self.decision;
                self.play("IDLE", 0, 0);
                self.decision = deadline;
            }
            // These end on PERCH's first pose, so the loop goes on from its second.
            // The seated looks follow the whole loop and end where it starts.
            action
                if self.perched()
                    && is_seated_one_shot(action)
                    && !PERCH_GAZE_CLIPS.contains(&action) =>
            {
                let deadline = self.decision;
                let detail = matches!(action, "PERCH_EAR_TWITCH" | "PERCH_GLITCH");
                self.play("PERCH", 0, 1);
                // A preview can outlast the decision, which then starts over.
                if detail && deadline > self.now {
                    self.decision = deadline;
                }
            }
            "EDGE" if self.edge_jump && self.perched() => self.hop(),
            "FALL" | "PANIC" | "DOZE" if self.flying => self.show_frame(first),
            "PAT" | "PERCH_PAT" | "PICKUP" => {
                let patted = self.action != "PICKUP" && self.behavior.pat_pending;
                if patted {
                    self.mood_event(Event::PatCompleted);
                }
                let wags = patted && !(self.settings.mood && self.behavior.mood.annoyed());
                let action = if self.locked {
                    self.return_pose
                } else if wags && self.perched() && self.quiet_for_reaction() {
                    "PERCH_WAG"
                } else if wags && self.ambient_reaction_allowed() {
                    "WAG"
                } else {
                    "IDLE"
                };
                // The seated pat shows PERCH's first pose too.
                if self.action == "PERCH_PAT" && action == "IDLE" && self.perched() {
                    self.play("PERCH", 0, 1);
                } else {
                    self.play(action, 0, 0);
                }
            }
            "STAND_D"
                if self.behavior.sore
                    && (self.ambient_reaction_allowed()
                        || self.perched() && self.quiet_for_reaction()) =>
            {
                let action = if !self.quiet() && self.rng(0, 4) == 0 {
                    "EAR_FIX"
                } else {
                    "EMBARRASSED"
                };
                self.play(action, 0, 0);
            }
            action
                if self.behavior.resumes.is_some()
                    && (action == "PEEK" || is_nap_dream(action)) =>
            {
                self.settle_nap();
            }
            "LAPTOP_DOZE" if self.behavior.resumes.is_some() && self.typing() => {
                self.resume_laptop();
            }
            "PERCH" | "IDLE" | "WALK" | "MUSIC_DJ" | "MUSIC_CHILL" | "MUSIC_DANCE" => {
                self.show_frame(first);
            }
            "LAPTOP" => self.show_frame(last - 3),
            "CURIOUS" | "REBOOT" if self.signal_loops() => self.show_frame(first),
            "BOX" | "LURK" | "SIT" => self.next = self.now + 350,
            "SIT_D" => {
                self.behavior.flop = Some(self.behavior.flop.map_or(2, |step| (step + 1) % 16));
                self.show_frame_for(last, FLOP_STEP_MS);
            }
            action if is_agent_activity(action) => self.show_frame(first),
            _ => self.play("IDLE", 0, 0),
        }
    }

    pub fn schedule(&self) -> u32 {
        if self.pressed && !self.drag {
            return 100;
        }
        let mut deadline = self.next;
        if self.fetch.is_some() && !self.menu_open {
            deadline = deadline.min(self.last_tick + 16);
        }
        if self.climbing() {
            deadline = deadline.min(self.last_tick + 33);
        }
        if self.action == "WALK" {
            deadline = deadline.min(self.last_tick + 40);
        }
        if self.moving_with_stolen_cursor() {
            deadline = deadline.min(self.last_tick + 16);
        }
        if self.until != 0 {
            deadline = deadline.min(self.until);
        }
        if self.cursor_eligible() && !self.test && !self.audit {
            deadline = deadline.min(self.behavior.awareness.deadline(self.now));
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
        self.cancel_climb();
        self.menu_open = true;
        self.cancel_live_companion();
        self.reset_cursor_tracking();
        self.reset_nudge();
        // He does not walk away from his own menu.
        if !self.locked && self.action == "WALK" && self.fetch.is_none() {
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
        self.expire_quiet();
        if self.hidden {
            self.cancel_hidden_companion();
            self.reset_cursor_tracking();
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

        if self.climbing() {
            if self.signal_pending()
                || self.typing()
                || self.hears_music()
                || (self.settings.sleep && self.now >= self.awake_until && inactive_for_a_minute())
            {
                self.cancel_climb();
            } else if !(self.approaching_climb() && self.sample_cursor_attention()) {
                self.tick_climb(elapsed);
            }
            return;
        }
        if self.perched() {
            let origin = (self.x, self.y);
            self.follow_window();
            if origin != (self.x, self.y) {
                self.companion_window_moved();
            }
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
            self.launch(0.0, 0.0, self.sleeping());
        }
        if self.flying {
            self.fly(elapsed);
            return;
        }
        self.check_companion_priority();
        if !self.locked && self.tick_automatic(inactive_ms, local_hour) {
            return;
        }

        if self.fetch.is_some() {
            if !self.menu_open {
                self.tick_fetch(elapsed);
            } else if self.now >= self.next {
                self.advance();
            }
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
        self.move_with_stolen_cursor();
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
        if self.waiting_for_stolen_cursor() {
            return;
        }
        if self.now >= self.next {
            self.advance();
        }
    }

    fn tick_automatic(
        &mut self,
        quiet_time: impl FnOnce() -> i64,
        local_hour: impl FnOnce() -> u16,
    ) -> bool {
        self.behavior
            .mood
            .update(self.now, self.settings.mood, None);
        if self.until != 0 && self.now >= self.until {
            let action = match self.action {
                "SIT" => "STAND",
                "SIT_D" => "STAND_D",
                _ => "IDLE",
            };
            // Only the flop from a hard landing carries over into getting up.
            let sore = self.behavior.sore && self.action == "SIT_D";
            self.play(action, 0, 0);
            self.behavior.sore = sore;
        }
        // Nothing idle is decided while he watches, nor the moment he stops.
        if self.watching_since().is_some() {
            self.decision = self.decision.max(self.now + 1000);
        }

        // The first five frames complete the impact before work or music can take over.
        if self.landing
            && self.action == "FAKE_DEATH"
            && self.frame < self.clips["FAKE_DEATH"].0 + 5
        {
            return false;
        }
        let agent_activity = is_agent_activity(self.action);
        let interruptible = matches!(
            self.action,
            "IDLE" | "PERCH" | "WALK" | "BOX" | "LAPTOP" | "SIT" | "LURK" | "PEEK" | "LAPTOP_DOZE"
        ) || is_music(self.action)
            || is_nap_dream(self.action)
            || IDLE_ACTIONS.contains(&self.action)
            || is_standing_one_shot(self.action)
            || is_balance(self.action)
            || self.companion_story_running()
            || agent_activity;
        if interruptible && let Some(action) = self.signal_action() {
            self.behavior.cursor_reaction = false;
            // Also when the signal shows the animation that is already playing.
            self.behavior.ambient = false;
            self.suspend_cursor_awareness();
            if self.action != action {
                self.play(action, 0, 0);
            }
            return false;
        }

        let music = if self.music_playing && !self.quiet() {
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
            // The hesitation before a hop can still be called off.
            return self.edge_jump && self.sample_cursor_attention();
        }

        let typing = self.typing();
        let rest_enabled = self.now >= self.awake_until && self.settings.sleep;
        let decision_due =
            !self.menu_open && matches!(self.action, "PERCH" | "IDLE") && self.now >= self.decision;
        let quiet_ms = if music.is_none() && (rest_enabled || decision_due && self.settings.mood) {
            quiet_time()
        } else {
            0
        };
        if let Some(action) = music {
            if self.action != action {
                self.play(action, 0, 0);
            }
        } else if rest_enabled && quiet_ms >= 60_000 {
            let hour = local_hour();
            let action = if !(6..22).contains(&hour) {
                "LURK"
            } else {
                "SIT"
            };
            if self.activity() != action {
                self.play(action, 0, 0);
            } else if self.sleepy_peek() || self.sleepy_dream() {
                return true;
            }
        } else if self.activity() == "SIT" && self.until == 0 {
            self.play("STAND", 0, 0);
        } else if self.behavior.woken {
            self.resume_laptop();
        } else if typing && self.activity() != "LAPTOP" {
            self.play("LAPTOP", 0, 0);
        } else if !typing
            && (self.action == "LAPTOP" || self.activity() == "LURK" || agent_activity)
        {
            self.play("IDLE", 0, 0);
        } else if self.fetch.is_some() {
            return false;
        } else if self.quiet() {
            // Nothing idle, only the calm loop and the rest above.
        } else if self.laptop_doze()
            || self.sample_cursor_attention()
            || self.companion_idle()
            || self.idle_detail()
        {
            return true;
        } else if decision_due && self.watching_since().is_none() {
            return self.decide_idle(quiet_ms);
        }
        false
    }

    /// Nods off in a pause after a long stretch of typing.
    fn laptop_doze(&mut self) -> bool {
        let sustained = self
            .behavior
            .last_key
            .is_some_and(|last| last - self.behavior.session_start >= 20_000);
        let paused = self
            .behavior
            .last_event
            .is_some_and(|last| self.now - last >= 1000);
        // The clip starts on this pose of the typing loop.
        if self.action != "LAPTOP"
            || self.frame != self.clips["LAPTOP"].1 - 2
            || !self.settings.idle_details
            || self.menu_open
            || self.audit
            || self.now < self.behavior.doze_after
            || !sustained
            || !paused
            || !self.typing()
        {
            return false;
        }
        self.behavior.doze_after = self.now + 45_000;
        self.play_within("LAPTOP_DOZE", "LAPTOP");
        true
    }

    fn decide_idle(&mut self, quiet_ms: i64) -> bool {
        let perched = self.action == "PERCH";
        let choice = if perched {
            if self.settings.mood && self.behavior.mood.annoyed()
                || !self.physics_enabled()
                || !self.settings.roam
            {
                IdleChoice::Stay
            } else {
                IdleChoice::Walk
            }
        } else {
            let draw = self.rng(0, 10);
            self.behavior.mood.idle_choice(
                self.settings.mood,
                self.settings.roam,
                self.behavior.awareness.attentive(),
                quiet_ms,
                draw,
            )
        };
        if choice == IdleChoice::Stay {
            self.decision = self.now + i64::from(self.rng(3500, 9000));
            return false;
        }
        if perched && self.linger_on_perch() {
            return false;
        }

        let jump_chance = if self.settings.mood && self.behavior.mood.energetic() {
            2
        } else {
            3
        };
        if self.settings.window_climbing && self.rng(0, 3) == 0 && self.try_window_climb()
            || self.can_window_jump()
                && (perched || self.rng(0, jump_chance) == 0)
                && self.try_window_jump()
        {
            return true;
        }
        match choice {
            IdleChoice::Box => self.play("BOX", 4200, 0),
            IdleChoice::Sit => self.play("SIT", 5000, 0),
            IdleChoice::Walk => {
                let duration = if perched {
                    self.rng(4500, 10500)
                } else {
                    self.rng(2800, 6200)
                };
                self.play("WALK", i64::from(duration), 0);
            }
            IdleChoice::Shuffle => {
                let action = self.next_idle_action();
                self.play(action, 0, 0);
            }
            IdleChoice::Stay => unreachable!(),
        }
        self.behavior.ambient = true;
        false
    }

    fn mood_event(&mut self, event: Event) {
        self.behavior
            .mood
            .update(self.now, self.settings.mood, Some(event));
    }

    pub(crate) fn completed_play(&mut self) {
        self.mood_event(Event::PlayCompleted);
    }

    pub(crate) fn hard_landing_mood(&mut self) {
        self.mood_event(Event::HardLanding);
    }

    pub(crate) fn suspend_cursor_awareness(&mut self) {
        self.behavior.awareness.suspend();
    }

    /// Also drops partial gestures and the pointer's last movement, which must
    /// outlast the animation changes that only suspend attention.
    pub(crate) fn reset_cursor_tracking(&mut self) {
        self.suspend_cursor_awareness();
        self.behavior.awareness.forget();
        self.behavior.gestures.reset();
        self.behavior.companion.reset_pointer();
        self.behavior.companion.reset_perch_idle();
    }

    /// Whether he is doing something of his own accord that a close pointer cuts short.
    fn ambient_activity(&self) -> bool {
        self.behavior.ambient || self.edge_jump && self.action == "EDGE" || self.approaching_climb()
    }

    /// Whether the pointer is sampled.
    fn cursor_eligible(&self) -> bool {
        self.settings.cursor_awareness
            && !self.quiet()
            && (matches!(
                self.action,
                "IDLE"
                    | "PERCH"
                    | "BLINK"
                    | "EAR_TWITCH"
                    | "PERCH_EAR_TWITCH"
                    | "GLITCH"
                    | "PERCH_GLITCH"
            ) || matches!(
                self.action,
                "CURIOUS" | "DUCK" | "DIZZY" | "PERCH_DUCK" | "PERCH_DIZZY"
            ) && self.behavior.cursor_reaction
                || self.ambient_activity()
                || self.keeping_hover_targets()
                || self.looking_for_hidden_ears())
            && self.fetch.is_none()
            && !self.locked
            && !self.hidden
            && !self.menu_open
            && !self.pressed
            && !self.drag
            && !self.flying
            && !self.landing
    }

    /// Gestures need him standing still, and carry on through the reaction that
    /// attention itself starts.
    fn gesture_eligible(&self) -> bool {
        !self.ambient_activity()
            && !matches!(
                self.action,
                "WALK" | "DUCK" | "DIZZY" | "PERCH_DUCK" | "PERCH_DIZZY"
            )
    }

    fn sample_cursor_attention(&mut self) -> bool {
        if !self.cursor_eligible() {
            self.behavior.gestures.reset();
            self.behavior.companion.reset_pointer();
            return false;
        }
        if self.test || self.audit || !self.behavior.awareness.due(self.now) {
            return false;
        }
        let pt = native::cursor();
        let center = POINT {
            x: self.x.round_ties_even() as i32 + self.w() / 2,
            y: self.y.round_ties_even() as i32 + self.h() / 2,
        };
        let same_display = unsafe {
            let display = MonitorFromPoint(center, MONITOR_DEFAULTTONULL);
            !display.is_null() && display == MonitorFromPoint(pt, MONITOR_DEFAULTTONULL)
        };
        self.observe_cursor(same_display.then_some(pt))
    }

    fn cursor_offset(&self, point: POINT) -> (f64, f64) {
        let width = f64::from(self.w());
        let visor_x = if self.facing < 0 { 44.5 } else { 35.5 };
        let x = f64::from(point.x) - self.x.round_ties_even() - visor_x * width / 80.0;
        let y = f64::from(point.y) - self.y.round_ties_even() - 28.0 * f64::from(self.h()) / 68.0;
        (x / width, y / width)
    }

    pub(crate) fn observe_cursor(&mut self, point: Option<POINT>) -> bool {
        if !self.cursor_eligible() {
            self.suspend_cursor_awareness();
            self.behavior.gestures.reset();
            self.behavior.companion.reset_pointer();
            return false;
        }
        if !self.behavior.awareness.due(self.now) {
            return false;
        }
        if self.looking_for_hidden_ears() {
            self.behavior.awareness.sample(self.now, None, Step::Follow);
            return self.look_for_hidden_ears(point);
        }
        if let Some(point) = point {
            let width = f64::from(self.w());
            let screen = (f64::from(point.x) / width, f64::from(point.y) / width);
            self.behavior.awareness.track(self.now, screen);
        }
        let offset = point.map(|point| self.cursor_offset(point));
        if !self.gesture_eligible() {
            self.behavior.gestures.reset();
        } else if let Some(action) = self.observe_gesture(offset) {
            self.behavior
                .awareness
                .sample(self.now, offset, Step::Follow);
            self.play_cursor_reaction(action);
            return true;
        }
        if self.keeping_hover_targets() {
            self.track_hover_exits(point);
            self.behavior.awareness.sample(self.now, None, Step::Follow);
            return false;
        }
        let (reacted, hovering) = self.companion_cursor(point);
        if reacted {
            self.behavior.awareness.sample(self.now, None, Step::Follow);
            return true;
        }
        let step = match self.action {
            "IDLE" if !self.perched() && !hovering => Step::React,
            "IDLE" | "PERCH" => Step::Dwell,
            _ if self.ambient_activity() => Step::Dwell,
            _ => Step::Follow,
        };
        let attention = self.behavior.awareness.sample(self.now, offset, step);
        let annoyed = self.settings.mood && self.behavior.mood.annoyed();
        if annoyed {
            self.behavior.awareness.look_away();
        }
        let watching = self.watching_since().is_some();
        // Coming close cuts short whatever he took up by himself.
        let interrupted = watching && self.ambient_activity();
        if interrupted {
            if self.approaching_climb() {
                self.cancel_climb();
            } else if self.action == "SIT" {
                // Gets up first, and notices the pointer again once standing.
                self.play("STAND", 0, 0);
            } else {
                self.play("IDLE", 0, 0);
            }
        }
        if self.action != "IDLE" {
            return interrupted;
        }
        let (first, _) = self.clips["IDLE"];
        if watching && self.frame != first {
            self.next = 0;
            self.show_frame(first);
        }
        if let Some(facing) = attention.facing {
            self.face_cursor(if annoyed { -facing } else { facing });
        }
        if attention.curious && !annoyed {
            self.play_cursor_reaction("CURIOUS");
            return true;
        }
        interrupted
    }

    fn observe_gesture(&mut self, offset: Option<(f64, f64)>) -> Option<&'static str> {
        if self.stroking() {
            self.behavior.gestures.reset();
            return None;
        }
        // Measure from the middle of the sprite. The visor changes sides when he
        // turns, which would break a circle drawn around him.
        let shift = if self.facing < 0 { 4.5 } else { -4.5 } / 80.0;
        let offset = offset.map(|(x, y)| (x + shift, y));
        Some(match self.behavior.gestures.observe(self.now, offset)? {
            Gesture::Duck => "DUCK",
            Gesture::Dizzy => "DIZZY",
        })
    }

    fn stroking(&self) -> bool {
        self.behavior
            .last_stroke
            .is_some_and(|last| self.now - last <= 450)
    }

    fn face_cursor(&mut self, facing: i32) {
        if facing == self.facing || self.stroking() {
            return;
        }
        // The standing idle and curious feet occupy pixels 35 through 47 on the
        // bottom row. Compute the corresponding displayed edges using the same
        // nearest-neighbor sample centers as the renderer.
        let w = self.w();
        let edge = |source| (w * source + 39) / 80;
        let offset = edge(35) + edge(48) - w;
        let x = self.x.round_ties_even() + f64::from(-facing * offset);
        if x >= f64::from(self.bounds.left) && x + f64::from(w) <= f64::from(self.bounds.right) {
            self.x = x;
            self.facing = facing;
        }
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
        // A held key is told apart by timing alone, without using key values for typing.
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
            || self.quiet()
            || self.locked
            || self.now < self.behavior.ignore_keys_until
        {
            return;
        }
        // Waking him from a doze continues the burst that the pause interrupted.
        let dozing =
            self.action == "LAPTOP_DOZE" && self.behavior.resumes.is_some() && self.typing();
        self.behavior.woken |= dozing;
        if self
            .behavior
            .last_key
            .is_none_or(|last| self.now - last >= 3000)
        {
            self.behavior.session_start = self.now;
        }
        if !dozing
            && self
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
            && !self.quiet()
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
                || is_standing_one_shot(self.action)
                || self.action == "LAPTOP_DOZE"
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
        if self.climbing() {
            // Only the floor-level approach uses a pat-compatible pose.
            self.clear_climb();
        }
        self.return_pose = if self.locked { self.action } else { "IDLE" };
        self.play("PAT", 0, 0);
        self.behavior.pat_pending = true;
    }

    pub fn reset_nudge(&mut self) {
        self.behavior.nudge = None;
    }

    /// Follows the pointer around his seat. A push of 6 pixels and a pull back of
    /// 5, in any direction, gets him up. The position faces right, as in `stroke`.
    fn nudge(&mut self, x: f64, y: f64) {
        if self.menu_open
            || self.pressed
            || self.audit
            || self.hidden
            || self.flying
            || self.locked
            || self.fetch.is_some()
            || self.climbing()
            || !(14.0..=58.0).contains(&x)
            || !(48.0..=68.0).contains(&y)
        {
            self.reset_nudge();
            return;
        }
        let now = self.now;
        let nudge = self
            .behavior
            .nudge
            .take()
            .filter(|nudge| now - nudge.at <= 450);
        let mut nudge = nudge.unwrap_or(Nudge {
            start: (x, y),
            reach: 0.0,
            at: now,
        });
        let distance = (x - nudge.start.0).hypot(y - nudge.start.1);
        nudge.reach = nudge.reach.max(distance);
        nudge.at = now;
        if nudge.reach < 6.0 || nudge.reach - distance < 5.0 {
            self.behavior.nudge = Some(nudge);
            return;
        }
        // Which side of his middle the pointer is on, as seen on the screen.
        let right = (x > 40.0) == (self.facing > 0);
        self.get_up_from_nudge(if right { -1 } else { 1 });
    }

    fn get_up_from_nudge(&mut self, away: i32) {
        if !self.perched() {
            if matches!(self.action, "SIT" | "PEEK") {
                self.play("STAND", 0, 0);
            }
            return;
        }
        // Without gravity a walk would take him off the window.
        let seated = self.action == "PERCH" || is_seated_one_shot(self.action);
        if !seated || !self.physics_enabled() {
            return;
        }
        let dir = self.nudge_direction(away);
        self.dir = dir;
        self.play("WALK", NUDGE_WALK_MS, 0);
        // Starting a walk turns him from a screen edge, not from this one.
        (self.dir, self.facing) = (dir, dir);
    }

    pub fn press(&mut self, x: i32, y: i32) {
        if self.menu_open {
            return;
        }
        self.reset_stroke();
        self.reset_nudge();
        self.reset_cursor_tracking();
        self.stop_fetch();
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
            let x = if self.facing < 0 {
                80.0 - local_x
            } else {
                local_x
            };
            self.stroke(x, local_y);
            self.nudge(x, local_y);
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
            if self.finish_pickup(x, y, true) {
                self.mood_event(Event::ThrowReleased);
            }
        } else if !self.flying {
            self.clear_climb();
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
        self.cancel_companion_preview();
        let passing = matches!(self.action, "PAT" | "PERCH_PAT" | "PERCH_COYOTE" | "PICKUP");
        if !self.flying && self.locked && !passing {
            self.return_pose = self.action;
        }
        self.stop_flight();
        if let Some((x, y)) = self.climb_desktop_position() {
            self.clear_climb();
            (self.pickup_desk_x, self.pickup_desk_y) = (x, y);
        } else if self.perched() {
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

    pub fn end_pickup(&mut self, x: i32, y: i32) -> bool {
        self.finish_pickup(x, y, false)
    }

    /// Returns whether release velocity launched a throw rather than a drop.
    fn finish_pickup(&mut self, x: i32, y: i32, released: bool) -> bool {
        self.drag = false;
        self.protect_landing();
        if self.physics_enabled() {
            self.place();
            let (vx, vy) = self.release_speed(x, y);
            if self.settings.platforms && (vx, vy) == (0.0, 0.0) && !self.test {
                self.snap_to_window(x, y);
            }
            if !self.perched() && (self.y < self.floor_y() || (vx, vy) != (0.0, 0.0)) {
                if released {
                    self.launch_from_release(vx, vy);
                } else {
                    self.launch(vx, vy, false);
                }
                return (vx, vy) != (0.0, 0.0);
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
        false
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
        // This fixture asserts exact keyboard transitions across simulated idle time.
        // Blink and twitch deadlines are exercised separately in details.rs.
        pet.settings.idle_details = false;

        require(
            pet.durations.len() == 1255 && pet.clips.len() == 104,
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

fn local_hour() -> u16 {
    let mut local = SYSTEMTIME::default();
    // SAFETY: local is initialized writable storage for the Win32 result.
    unsafe { GetLocalTime(&mut local) };
    local.wHour
}

fn inactive_for_a_minute() -> bool {
    inactive_ms() >= 60_000
}

fn inactive_ms() -> i64 {
    let mut input = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: input is initialized writable storage and advertises its correct size.
    unsafe {
        if GetLastInputInfo(&mut input) == 0 {
            return 0;
        }
        i64::from((GetTickCount64() as u32).wrapping_sub(input.dwTime))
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

#[cfg(test)]
fn cursor_test_pet() -> Pet {
    let mut pet = Pet::new();
    pet.test = true;
    pet.bounds = windows_sys::Win32::Foundation::RECT {
        left: -1920,
        top: -320,
        right: 0,
        bottom: 760,
    };
    (pet.x, pet.y) = (-1100.0, -155.0);
    pet
}

#[test]
fn nearby_pointer_turns_without_shifting_feet_at_either_dpi() {
    let mut pet = cursor_test_pet();
    pet.settings.size = 1.25;
    for dpi in [1., 1.75] {
        pet.rescale(pet.settings.size, dpi);
        let width = pet.w();
        let (start_x, start_y) = (pet.x, pet.y);
        let pt = POINT {
            x: pet.x as i32 - width / 2,
            y: pet.y as i32 + pet.h() / 2,
        };
        assert!((-1.0..-0.8).contains(&pet.cursor_offset(pt).0));
        let feet = |pet: &Pet| {
            let row = (0..width).filter(|&x| {
                let source = (2 * x + 1) * 80 / (2 * width);
                let source = if pet.facing < 0 { 79 - source } else { source };
                (35..48).contains(&source)
            });
            row.map(|x| x + pet.x as i32).sum::<i32>()
        };
        let feet_before = feet(&pet);
        pet.face_cursor(-1);
        assert_eq!(pet.facing, -1);
        assert_eq!(feet(&pet), feet_before);
        pet.face_cursor(1);
        assert_eq!((pet.facing, pet.x, pet.y), (1, start_x, start_y));
    }
    pet.x = f64::from(pet.bounds.right - pet.w());
    pet.face_cursor(-1);
    assert_eq!(pet.facing, 1);
}

#[test]
fn cursor_reaction_yields_to_pat_and_stationary_pointer_allows_rest() {
    let mut pet = cursor_test_pet();
    let pt = POINT { x: -1000, y: -70 };
    assert!(!pet.observe_cursor(Some(pt)));
    pet.now = 300;
    assert!(pet.observe_cursor(Some(pt)));
    assert_eq!(pet.action, "CURIOUS");
    let wake_deadline = pet.awake_until;

    for x in [24.0, 34.0, 24.0] {
        pet.now += 50;
        pet.stroke(x, 27.0);
    }
    assert_eq!(pet.action, "PAT");
    pet.frame = pet.clips["PAT"].1;
    pet.advance();
    assert_eq!(pet.action, "IDLE");

    pet.now = 60_000;
    assert!(!pet.observe_cursor(Some(pt)));
    pet.now += 300;
    assert!(!pet.observe_cursor(Some(pt)));
    assert_eq!(pet.awake_until, wake_deadline);
    pet.tick_automatic(|| 60_000, || 12);
    assert!(matches!(pet.action, "SIT" | "LURK"));
}

#[test]
fn disabled_awareness_clears_dwell_and_stops_its_reaction() {
    let mut pet = cursor_test_pet();
    let pt = POINT { x: -1000, y: -70 };
    assert!(!pet.observe_cursor(Some(pt)));
    pet.settings.cursor_awareness = false;
    pet.reset_cursor_tracking();
    pet.now = 300;
    assert!(!pet.observe_cursor(Some(pt)));
    assert_eq!(pet.action, "IDLE");
    pet.settings.cursor_awareness = true;
    assert!(!pet.observe_cursor(Some(pt)));
    pet.now += 300;
    assert!(pet.observe_cursor(Some(pt)));
    pet.start_quiet(crate::quiet::Length::Open);
    assert_eq!(pet.action, "IDLE");
}

#[test]
fn mood_credits_completed_pats_and_play_only_while_enabled() {
    let mut pet = cursor_test_pet();
    let likes_company =
        |pet: &Pet| pet.behavior.mood.idle_choice(true, true, true, 0, 8) == IdleChoice::Stay;
    // A preview and an interrupted gesture do not count as completed pats.
    pet.react("PAT");
    pet.frame = pet.clips["PAT"].1;
    pet.advance();
    for (time, complete) in [(1_000, false), (7_000, true), (13_000, true)] {
        pet.now = time;
        for x in [24.0, 34.0, 24.0] {
            pet.now += 50;
            pet.stroke(x, 27.0);
        }
        assert_eq!(pet.action, "PAT");
        assert!(!likes_company(&pet));
        if complete {
            pet.frame = pet.clips["PAT"].1;
            pet.advance();
        } else {
            pet.play("IDLE", 0, 0);
        }
    }
    assert!(likes_company(&pet));
    pet.completed_play();
    assert!(pet.behavior.mood.energetic());
    pet.settings.mood = false;
    pet.completed_play();
    assert!(!likes_company(&pet) && !pet.behavior.mood.energetic());
}

#[test]
fn energetic_idle_does_not_roam_when_disabled_and_annoyance_yields_to_input() {
    let mut pet = cursor_test_pet();
    pet.settings.roam = false;
    pet.settings.window_climbing = true;
    pet.completed_play();
    for seed in 0..20 {
        pet.seed = seed;
        pet.play("IDLE", 0, 0);
        let x = pet.x;
        assert!(!pet.decide_idle(30_000));
        assert_ne!(pet.action, "WALK");
        assert_eq!(pet.x, x);
    }
    for time in [0, 1_500, 3_000] {
        pet.now = time;
        pet.mood_event(Event::ThrowReleased);
    }
    pet.now = 7_000;
    pet.play("IDLE", 0, 0);
    pet.tick_automatic(|| 0, || 12);
    assert!(pet.behavior.mood.annoyed());
    let point = POINT { x: -900, y: -70 };
    assert!(!pet.observe_cursor(Some(point)));
    pet.now += 300;
    assert!(!pet.observe_cursor(Some(point)));
    assert_eq!((pet.action, pet.facing), ("IDLE", -1));
    for x in [24.0, 34.0, 24.0] {
        pet.now += 50;
        pet.stroke(x, 27.0);
    }
    assert_eq!(pet.action, "PAT");
}

#[cfg(test)]
mod reaction_tests {
    use super::*;

    fn standing() -> Pet {
        let mut pet = cursor_test_pet();
        pet.y = pet.floor_y();
        pet.now = 10_000;
        pet.play("IDLE", 0, 0);
        pet.decision = i64::MAX;
        pet
    }

    /// One automatic update with recent input, by day.
    fn tick(pet: &mut Pet) {
        pet.tick_automatic(|| 0, || 12);
    }

    /// Runs the automatic behavior in 100 ms steps.
    fn run(pet: &mut Pet, ms: i64, quiet: i64, hour: u16) {
        for _ in 0..ms / 100 {
            pet.now += 100;
            pet.tick_automatic(|| quiet, || hour);
            if pet.now >= pet.next {
                pet.advance();
            }
        }
    }

    fn finish(pet: &mut Pet) {
        let action = pet.action;
        for _ in 0..40 {
            pet.advance();
            if pet.action != action {
                return;
            }
        }
        panic!("{action} does not end");
    }

    /// A screen point measured in widths from the middle of his head.
    fn pointer(pet: &Pet, dx: f64, dy: f64) -> POINT {
        let width = f64::from(pet.w());
        POINT {
            x: (pet.x + width * (0.5 + dx)).round() as i32,
            y: (pet.y + f64::from(pet.h()) * 28.0 / 68.0 + width * dy).round() as i32,
        }
    }

    fn look(pet: &mut Pet, dx: f64, dy: f64) -> bool {
        pet.now += 100;
        let point = pointer(pet, dx, dy);
        pet.observe_cursor(Some(point))
    }

    fn pat(pet: &mut Pet) {
        for x in [24.0, 34.0, 24.0] {
            pet.now += 50;
            pet.stroke(x, 27.0);
        }
        let shown = if pet.perched() { "PERCH_PAT" } else { "PAT" };
        assert_eq!(pet.action, shown);
    }

    fn click(pet: &mut Pet) {
        pet.press(10, 10);
        pet.release(10, 10);
    }

    fn annoy(pet: &mut Pet) {
        for _ in 0..3 {
            pet.now += 10;
            pet.mood_event(Event::ThrowReleased);
        }
        assert!(pet.behavior.mood.annoyed());
    }

    /// Types a key every 100 ms.
    fn type_for(pet: &mut Pet, ms: i64) {
        for _ in 0..ms / 100 {
            pet.key();
            run(pet, 100, 0, 12);
        }
    }

    #[test]
    fn gaze_mirrors_the_held_idle_frame() {
        let mut pet = standing();
        let (first, _) = pet.clips["IDLE"];
        for (facing, clip) in [(1, "GAZE_LEFT"), (-1, "GAZE_RIGHT")] {
            pet.suspend_cursor_awareness();
            pet.facing = facing;
            assert!(!look(&mut pet, -1.0, 0.0));
            assert_eq!(pet.drawn_frame(), pet.clips[clip].0);
            assert_eq!((pet.action, pet.frame), ("IDLE", first));
        }
        look(&mut pet, 0.0, -1.0);
        assert_eq!(pet.drawn_frame(), pet.clips["GAZE_UP"].0);
        look(&mut pet, 0.0, 1.0);
        assert_eq!(pet.drawn_frame(), pet.clips["GAZE_DOWN"].0);

        pet.settings.cursor_awareness = false;
        pet.reset_cursor_tracking();
        assert_eq!(pet.drawn_frame(), pet.frame);
        assert!(!look(&mut pet, -1.0, 0.0));
        assert_eq!(pet.drawn_frame(), pet.frame);
        pet.settings.cursor_awareness = true;

        annoy(&mut pet);
        look(&mut pet, -1.0, 0.0);
        assert_eq!(pet.drawn_frame(), pet.frame);
    }

    #[test]
    fn rushing_pointer_ducks_once_and_returns_to_idle() {
        let mut pet = standing();
        // A slow approach and a sideways pass.
        for dx in [1.6, 1.3, 1.0, 0.7] {
            look(&mut pet, dx, 0.0);
            assert_eq!(pet.action, "IDLE");
        }
        pet.reset_cursor_tracking();
        look(&mut pet, 1.4, 0.7);
        look(&mut pet, 0.3, 0.7);
        assert_eq!(pet.action, "IDLE");

        let rush = |pet: &mut Pet| {
            pet.reset_cursor_tracking();
            look(pet, 1.6, 0.0);
            look(pet, 0.6, 0.0)
        };
        assert!(rush(&mut pet));
        assert_eq!(pet.action, "DUCK");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
        rush(&mut pet);
        assert_ne!(pet.action, "DUCK");

        pet.now += 10_000;
        pet.play("IDLE", 0, 0);
        assert!(rush(&mut pet));
        pet.start_quiet(crate::quiet::Length::Open);
        assert_eq!(pet.action, "IDLE");
        assert!(!rush(&mut pet));
        pet.end_quiet();

        // Petting is not a rush, and a press forgets the approach.
        pet.now += 10_000;
        pet.reset_cursor_tracking();
        look(&mut pet, 1.6, 0.0);
        pet.stroke(30.0, 27.0);
        look(&mut pet, 0.6, 0.0);
        assert_ne!(pet.action, "DUCK");
        pet.reset_stroke();
        pet.play("IDLE", 0, 0);
        look(&mut pet, 1.6, 0.0);
        pet.press(10, 10);
        pet.lose_capture(10, 10);
        look(&mut pet, 0.6, 0.0);
        assert_ne!(pet.action, "DUCK");
    }

    #[test]
    fn circling_continues_through_the_curious_reaction() {
        for step in [30.0_f64, -30.0] {
            let mut pet = standing();
            let center = pointer(&pet, 0.0, 0.0);
            let radius = 0.6 * f64::from(pet.w());
            let (mut curious, mut turned) = (false, false);
            for i in 0..60 {
                pet.now += 100;
                let angle = (step * f64::from(i)).to_radians();
                pet.observe_cursor(Some(POINT {
                    x: center.x + (radius * angle.cos()).round() as i32,
                    y: center.y + (radius * angle.sin()).round() as i32,
                }));
                curious |= pet.action == "CURIOUS";
                turned |= pet.facing == -1;
                if pet.action == "DIZZY" {
                    break;
                }
                if pet.now >= pet.next {
                    pet.advance();
                }
            }
            assert!(curious && turned && pet.action == "DIZZY", "{step}");
            finish(&mut pet);
            assert_eq!(pet.action, "IDLE");
        }
    }

    #[test]
    fn completed_pat_earns_one_wag() {
        let mut pet = standing();
        pat(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "WAG");
        pat(&mut pet);
        finish(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        pet.react("PAT");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
        pat(&mut pet);
        click(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        type Block = fn(&mut Pet);
        let blocks: [(&str, Block); 6] = [
            ("setting", |p| p.settings.idle_details = false),
            ("annoyed", annoy),
            ("menu", |p| p.menu_open = true),
            ("off the floor", |p| p.y -= 10.0),
            ("music", |p| p.music_playing = true),
            ("typing", |p| {
                p.now += 2500;
                for _ in 0..10 {
                    p.now += 60;
                    p.key();
                }
            }),
        ];
        for (name, block) in blocks {
            let mut pet = standing();
            pat(&mut pet);
            block(&mut pet);
            finish(&mut pet);
            assert_eq!(pet.action, "IDLE", "{name}");
        }
        // The standing wag would not fit a window ledge, which has its own.
        let mut pet = standing();
        pat(&mut pet);
        pet.physics.perch = std::ptr::dangling_mut();
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH_WAG");
        let mut pet = standing();
        // A held pose takes him back without wagging.
        pet.locked = true;
        pet.play("LAPTOP", 0, 0);
        pat(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "LAPTOP");
    }

    /// Drops him from the top of the screen, or only a little way.
    fn land(pet: &mut Pet, high: bool) {
        let height = if high {
            pet.floor_y() - f64::from(pet.bounds.top)
        } else {
            35.0
        };
        pet.settings.platforms = false;
        pet.y = pet.floor_y() - height;
        pet.launch(0.0, 0.0, false);
        for _ in 0..500 {
            pet.now += 16;
            if pet.flying {
                pet.fly(16);
            }
        }
        assert!(!pet.flying);
    }

    fn get_up(pet: &mut Pet) {
        assert_eq!(pet.action, "SIT_D");
        pet.now = pet.until;
        tick(pet);
        assert_eq!(pet.action, "STAND_D");
    }

    #[test]
    fn only_a_hard_landing_is_embarrassing() {
        let mut pet = standing();
        land(&mut pet, true);
        assert!(pet.landing);
        get_up(&mut pet);
        assert!(pet.landing);
        pet.seed = 1;
        finish(&mut pet);
        assert_eq!(pet.action, "EMBARRASSED");
        assert!(!pet.landing && pet.visible_until > pet.now);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        land(&mut pet, true);
        get_up(&mut pet);
        click(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        land(&mut pet, true);
        pet.settings.idle_details = false;
        get_up(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        let mut pet = standing();
        click(&mut pet);
        click(&mut pet);
        get_up(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
        pet.react("SIT_D");
        get_up(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
        land(&mut pet, false);
        assert_eq!(pet.action, "PICKUP");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
    }

    #[test]
    fn hard_landing_rests_window_jumps_for_thirty_minutes() {
        const REST: i64 = 30 * 60_000;
        let ready = |pet: &mut Pet| {
            pet.settings.gravity = true;
            pet.settings.platforms = true;
            pet.settings.window_jumps = true;
            pet.settings.roam = true;
            pet.settings.hard_landing = true;
            pet.locked = false;
            pet.can_window_jump()
        };
        // Returns the time he touched down.
        let drop = |pet: &mut Pet, high: bool| {
            pet.settings.hard_landing = true;
            pet.settings.platforms = false;
            let height = if high {
                pet.floor_y() - f64::from(pet.bounds.top)
            } else {
                35.0
            };
            pet.y = pet.floor_y() - height;
            pet.launch(0.0, 0.0, false);
            while pet.flying {
                pet.now += 16;
                pet.fly(16);
            }
            pet.now
        };

        let mut pet = standing();
        assert!(ready(&mut pet));
        land(&mut pet, false);
        assert!(ready(&mut pet));

        let first = drop(&mut pet, true);
        assert!(!ready(&mut pet));
        pet.now = first + REST - 1;
        assert!(!ready(&mut pet));
        pet.now = first + REST;
        assert!(ready(&mut pet));

        let first = drop(&mut pet, true);
        pet.now += REST / 2;
        let second = drop(&mut pet, true);
        pet.now = first + REST;
        assert!(!ready(&mut pet));
        pet.settings.hard_landing = false;
        assert!(pet.can_window_jump());
        pet.settings.hard_landing = true;
        pet.now = second + REST;
        assert!(ready(&mut pet));
    }

    /// What he shows in one step of the dizzy orbit.
    fn orbit(pet: &Pet, step: usize) -> usize {
        let (first, last) = pet.clips["EAR_TWITCH"];
        flop_frame(pet.durations.len(), last - first + 1, step % 16)
    }

    fn step_frame(pet: &mut Pet) {
        pet.now = pet.next;
        pet.advance();
    }

    /// Plays the flop up to its last pose.
    fn flop(pet: &mut Pet) {
        let (first, last) = pet.clips["SIT_D"];
        while pet.frame < last {
            assert!((first..last).contains(&pet.drawn_frame()));
            step_frame(pet);
        }
    }

    /// The last pose and two laps from step 2, which leave him about to draw it again.
    fn check_cycles(pet: &mut Pet) {
        let last = pet.clips["SIT_D"].1;
        if pet.drawn_frame() == last {
            assert_eq!(pet.next - pet.now, 100);
            step_frame(pet);
        }
        for i in 0..32 {
            assert_eq!((pet.action, pet.frame), ("SIT_D", last));
            assert_eq!(pet.drawn_frame(), orbit(pet, 2 + i), "step {i}");
            assert_eq!(pet.next - pet.now, 50);
            // A flop that ends wakes him for that too.
            if pet.until == 0 || pet.next <= pet.until {
                assert_eq!(pet.schedule(), 50);
            }
            step_frame(pet);
        }
    }

    /// Runs a flop with every frame on time and returns the drawn frames up to
    /// getting up.
    fn until_up(pet: &mut Pet) -> Vec<usize> {
        let mut drawn = vec![pet.drawn_frame()];
        while pet.action == "SIT_D" {
            pet.now = pet.next.min(pet.until);
            tick(pet);
            if pet.action == "SIT_D" {
                if pet.now >= pet.next {
                    pet.advance();
                }
                drawn.push(pet.drawn_frame());
            }
        }
        assert_eq!(pet.action, "STAND_D");
        assert_eq!(pet.drawn_frame(), pet.clips["STAND_D"].0);
        drawn
    }

    #[test]
    fn dizzy_flop_gets_up_in_step_with_the_orbit() {
        let mut pet = standing();
        pet.settings.platforms = false;
        pet.y = f64::from(pet.bounds.top);
        pet.launch(0.0, 0.0, false);
        while pet.flying {
            pet.now += 16;
            pet.fly(16);
        }
        let sit = pet.clips["SIT_D"].0;
        let drawn = until_up(&mut pet);
        // 1800 ms from the fourth pose. The sixth stands in for steps 0 and 1.
        assert_eq!(drawn.len(), 33);
        assert_eq!(drawn[..3], [sit + 3, sit + 4, sit + 5]);
        for (i, &frame) in drawn.iter().enumerate().skip(3) {
            assert_eq!(frame, orbit(&pet, i - 1), "step {i}");
        }
        assert_eq!(drawn.last(), Some(&orbit(&pet, 15)));
        pet.seed = 1;
        finish(&mut pet);
        assert_eq!(pet.action, "EMBARRASSED");

        let mut pet = standing();
        click(&mut pet);
        click(&mut pet);
        let drawn = until_up(&mut pet);
        // 2100 ms from the first pose.
        assert_eq!(drawn.len(), 36);
        assert_eq!(drawn[..6], std::array::from_fn::<_, 6, _>(|i| sit + i));
        for (i, &frame) in drawn.iter().enumerate().skip(6) {
            assert_eq!(frame, orbit(&pet, i - 4), "step {i}");
        }
        assert_eq!(drawn.last(), Some(&orbit(&pet, 15)));
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
    }

    #[test]
    fn dizzy_flop_keeps_orbiting_until_interrupted() {
        let mut pet = standing();
        pet.react("SIT_D");
        flop(&mut pet);
        step_frame(&mut pet);
        step_frame(&mut pet);
        step_frame(&mut pet);
        // A second flop starts over.
        pet.react("SIT_D");
        assert_eq!(pet.drawn_frame(), pet.clips["SIT_D"].0);
        flop(&mut pet);
        check_cycles(&mut pet);

        // A late tick keeps its beat, and a stall does not make it hurry.
        for (late, wait) in [(20, 30), (500, 50)] {
            let before = pet.drawn_frame();
            pet.now = pet.next + late;
            pet.advance();
            assert_eq!(pet.drawn_frame(), before + 1);
            assert_eq!(pet.next - pet.now, wait);
        }

        // A held pose has no end, and input still interrupts it.
        pet.locked = true;
        pet.play("SIT_D", 0, 0);
        flop(&mut pet);
        check_cycles(&mut pet);
        check_cycles(&mut pet);
        click(&mut pet);
        assert_eq!(pet.action, "JUMP");
        assert_eq!(pet.drawn_frame(), pet.frame);

        pet.react("SIT_D");
        flop(&mut pet);
        step_frame(&mut pet);
        pet.press(10, 10);
        pet.motion(30, 10);
        assert_eq!(pet.action, "PICKUP");
        assert_eq!(pet.drawn_frame(), pet.frame);
    }

    fn peeking() -> Pet {
        let mut pet = standing();
        for _ in 0..620 {
            run(&mut pet, 100, 60_000, 12);
            if pet.action == "PEEK" {
                // Not before 25 seconds of rest.
                assert!(pet.now >= 35_000);
                return pet;
            }
        }
        panic!("No peek");
    }

    #[test]
    fn daytime_nap_peeks_and_settles_back() {
        let mut pet = peeking();
        assert!(pet.sleeping());
        run(&mut pet, 300, 60_000, 12);
        assert_eq!(pet.action, "PEEK");
        finish(&mut pet);
        let (first, last) = pet.clips["SIT"];
        assert_eq!((pet.action, pet.frame, pet.until), ("SIT", last, 0));
        assert!(last > first);
        run(&mut pet, 1000, 60_000, 12);
        assert_eq!((pet.action, pet.frame), ("SIT", last));

        for (quiet, hour, action) in [(0, 12, "STAND"), (60_000, 23, "LURK")] {
            let mut pet = peeking();
            pet.tick_automatic(|| quiet, || hour);
            assert_eq!(pet.action, action);
        }
        let mut pet = peeking();
        click(&mut pet);
        assert_eq!(pet.action, "JUMP");
        let mut pet = peeking();
        pet.y -= 100.0;
        pet.tick();
        assert_eq!(pet.action, "DOZE");
    }

    #[test]
    fn blanket_naps_previews_and_switches_do_not_peek() {
        let never = |mut pet: Pet, quiet, hour| {
            for _ in 0..700 {
                run(&mut pet, 100, quiet, hour);
                assert_ne!(pet.action, "PEEK");
            }
        };
        never(standing(), 60_000, 23);
        let mut pet = standing();
        pet.settings.idle_details = false;
        never(pet, 60_000, 12);
        let mut pet = standing();
        pet.menu_open = true;
        never(pet, 60_000, 12);
        // The short nap between idle decisions has an end of its own.
        let mut pet = standing();
        pet.play("SIT", 100_000, 0);
        never(pet, 0, 12);

        let mut pet = standing();
        pet.react("PEEK");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
    }

    #[test]
    fn dreams_use_each_nap_pose_and_yield_to_input() {
        for (hour, pose, dream_prefix, wake) in [
            (12, "SIT", "SIT_DREAM_", "STAND"),
            (23, "LURK", "LURK_DREAM_", "IDLE"),
        ] {
            let mut pet = standing();
            pet.seed = 1;
            run(&mut pet, 60_000, 60_000, hour);
            assert!(!is_nap_dream(pet.action));
            for _ in 0..730 {
                run(&mut pet, 100, 60_000, hour);
                if is_nap_dream(pet.action) {
                    break;
                }
            }
            let dream = pet.action;
            assert!(dream.starts_with(dream_prefix));
            assert!(pet.sleeping());
            finish(&mut pet);
            assert_eq!((pet.action, pet.frame), (pose, pet.clips[pose].1));

            pet.play_within(dream, pose);
            tick(&mut pet);
            assert_eq!(pet.action, wake);
            pet.play_within(dream, pose);
            pet.start_quiet(crate::quiet::Length::Open);
            assert_eq!((pet.action, pet.frame), (pose, pet.clips[pose].1));
        }
    }

    fn dozing() -> Pet {
        let mut pet = standing();
        type_for(&mut pet, 21_000);
        assert_eq!(pet.action, "LAPTOP");
        run(&mut pet, 1500, 0, 12);
        assert_eq!(pet.action, "LAPTOP_DOZE");
        pet
    }

    #[test]
    fn doze_wakes_into_the_typing_loop() {
        let mut pet = dozing();
        let (_, last) = pet.clips["LAPTOP"];
        pet.now += 100;
        pet.key();
        assert!(pet.typing());
        tick(&mut pet);
        assert_eq!((pet.action, pet.frame), ("LAPTOP", last - 1));
        type_for(&mut pet, 1000);
        assert_eq!(pet.action, "LAPTOP");

        // Without a key it ends on the loop while the typing response lasts.
        let mut pet = dozing();
        finish(&mut pet);
        assert_eq!((pet.action, pet.frame), ("LAPTOP", last - 1));

        let mut pet = dozing();
        pet.now += 3000;
        tick(&mut pet);
        assert_eq!(pet.action, "LAPTOP_DOZE");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        let mut pet = dozing();
        pat(&mut pet);

        let mut pet = standing();
        pet.react("LAPTOP_DOZE");
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");
    }

    #[test]
    fn doze_needs_long_typing_a_quiet_keyboard_and_a_rest_between() {
        let dozes = |pet: &mut Pet| {
            let mut seen = false;
            for _ in 0..25 {
                run(pet, 100, 0, 12);
                seen |= pet.action == "LAPTOP_DOZE";
            }
            seen
        };
        let mut pet = standing();
        type_for(&mut pet, 19_000);
        assert!(!dozes(&mut pet));

        let mut pet = standing();
        pet.settings.idle_details = false;
        type_for(&mut pet, 21_000);
        assert!(!dozes(&mut pet));

        // A held key is still keyboard activity.
        let mut pet = standing();
        pet.behavior.repeat_gap = 33;
        type_for(&mut pet, 21_000);
        for _ in 0..80 {
            pet.now += 33;
            pet.key();
            tick(&mut pet);
            if pet.now >= pet.next {
                pet.advance();
            }
            assert_ne!(pet.action, "LAPTOP_DOZE");
        }

        let mut pet = standing();
        type_for(&mut pet, 21_000);
        assert!(dozes(&mut pet));
        type_for(&mut pet, 21_000);
        assert!(!dozes(&mut pet));
        type_for(&mut pet, 25_000);
        assert!(dozes(&mut pet));
    }

    #[test]
    fn new_one_shots_give_way() {
        for action in [
            "GAZE_UP",
            "DUCK",
            "DIZZY",
            "WAG",
            "PEEK",
            "LAPTOP_DOZE",
            "EMBARRASSED",
            "GLITCH",
            "PERCH_WAG",
            "PERCH_EAR_TWITCH",
            "PERCH_EMBARRASSED",
            "PERCH_DUCK",
            "PERCH_DIZZY",
            "PERCH_GLITCH",
        ] {
            let mut pet = standing();
            pet.react(action);
            click(&mut pet);
            assert_eq!(pet.action, "JUMP", "{action}");
            pet.react(action);
            pet.press(10, 10);
            pet.motion(30, 10);
            assert_eq!(pet.action, "PICKUP", "{action}");
            pet.release(30, 10);

            let mut pet = standing();
            pet.react(action);
            pet.tick_automatic(|| 60_000, || 12);
            assert_eq!(pet.action, "SIT", "{action}");
            pet.react(action);
            pet.music_playing = true;
            tick(&mut pet);
            assert_eq!(pet.action, "MUSIC_DJ", "{action}");
            pet.music_playing = false;
            pet.react(action);
            pet.now += 2500;
            for _ in 0..10 {
                pet.now += 60;
                pet.key();
            }
            tick(&mut pet);
            assert_eq!(pet.action, "LAPTOP", "{action}");
        }
    }

    /// One 100 ms step with the pointer at a point on the screen.
    fn step(pet: &mut Pet, point: POINT) {
        pet.now += 100;
        if !pet.observe_cursor(Some(point))
            && !pet.tick_automatic(|| 0, || 12)
            && pet.now >= pet.next
        {
            pet.advance();
        }
    }

    /// A pointer that keeps moving beside him.
    struct Wiggle(POINT, POINT, bool);

    impl Wiggle {
        fn new(pet: &Pet) -> Self {
            Self(pointer(pet, 1.0, 0.0), pointer(pet, 1.2, 0.0), false)
        }

        fn step(&mut self, pet: &mut Pet) {
            self.2 = !self.2;
            step(pet, if self.2 { self.0 } else { self.1 });
        }

        fn run(&mut self, pet: &mut Pet, ms: i64) {
            for _ in 0..ms / 100 {
                self.step(pet);
            }
        }
    }

    fn perched_pet() -> Pet {
        let mut pet = standing();
        pet.physics.perch = std::ptr::dangling_mut();
        pet.play("IDLE", 0, 0);
        pet
    }

    #[test]
    fn watching_holds_the_first_pose_and_releases_it_to_the_loop() {
        let mut pet = standing();
        let (first, _) = pet.clips["IDLE"];
        for _ in 0..4 {
            pet.advance();
        }
        let near = pointer(&pet, 1.0, 0.0);
        step(&mut pet, near);
        assert_eq!(pet.frame, first);
        assert_eq!(pet.drawn_frame(), pet.clips["GAZE_RIGHT"].0);
        for _ in 0..20 {
            step(&mut pet, near);
            if pet.action == "IDLE" {
                assert_eq!(pet.frame, first);
            }
        }
        pet.play("IDLE", 0, 0);
        // Over his visor he looks ahead and still holds still.
        let over = pointer(&pet, -0.05, 0.0);
        step(&mut pet, over);
        step(&mut pet, over);
        assert_eq!((pet.frame, pet.drawn_frame()), (first, first));

        let away = pointer(&pet, 3.0, 0.0);
        step(&mut pet, near);
        for _ in 0..10 {
            step(&mut pet, away);
            assert!(pet.watching_since().is_some());
            assert_eq!(pet.drawn_frame(), pet.clips["GAZE_RIGHT"].0);
        }
        assert_eq!(pet.frame, first);
        // The loop restarts from the pose it was held on.
        step(&mut pet, away);
        assert!(pet.watching_since().is_none());
        assert_eq!((pet.frame, pet.drawn_frame()), (first + 1, first + 1));
    }

    #[test]
    fn nothing_idle_is_decided_while_he_watches_or_as_he_stops() {
        for seed in 0..40 {
            let mut pet = standing();
            pet.seed = seed;
            pet.decision = pet.now;
            let mut wiggle = Wiggle::new(&pet);
            for _ in 0..140 {
                wiggle.step(&mut pet);
                assert!(
                    matches!(pet.action, "IDLE" | "CURIOUS" | "BLINK" | "EAR_TWITCH"),
                    "{seed}: {}",
                    pet.action
                );
            }
            let away = pointer(&pet, 3.0, 0.0);
            for _ in 0..19 {
                step(&mut pet, away);
                assert!(matches!(pet.action, "IDLE" | "BLINK"), "{seed}");
            }
            assert!(pet.watching_since().is_none());
        }
    }

    #[test]
    fn he_blinks_and_twitches_while_watching() {
        for (seed, details) in (0..20).flat_map(|seed| [(seed, true), (seed, false)]) {
            let mut pet = standing();
            pet.seed = seed;
            pet.settings.idle_details = details;
            let mut wiggle = Wiggle::new(&pet);
            wiggle.step(&mut pet);
            let since = pet.watching_since().unwrap();
            let (mut blinks, mut twitches) = (vec![since], vec![since]);
            let mut previous = pet.action;
            for _ in 0..1200 {
                wiggle.step(&mut pet);
                assert_ne!(pet.action, "GLITCH");
                let gaze = pet.clips["GAZE_RIGHT"].0;
                match pet.action {
                    "IDLE" => assert_eq!(pet.drawn_frame(), gaze),
                    "BLINK" if pet.frame == pet.clips["BLINK"].1 => {
                        assert_eq!(pet.drawn_frame(), gaze);
                    }
                    "BLINK" => assert_eq!(pet.drawn_frame(), pet.frame),
                    "EAR_TWITCH" => {
                        let offset = pet.frame - pet.clips["EAR_TWITCH"].0;
                        assert_eq!(pet.drawn_frame(), pet.durations.len() + 4 + offset);
                    }
                    _ => (),
                }
                if pet.action != previous {
                    match pet.action {
                        "BLINK" => blinks.push(pet.now),
                        "EAR_TWITCH" => twitches.push(pet.now),
                        _ => (),
                    }
                    previous = pet.action;
                }
            }
            // A blink can wait for a twitch to end, and the other way round.
            let spaced = |times: &[i64], low, high| {
                times
                    .windows(2)
                    .all(|pair| (low..=high).contains(&(pair[1] - pair[0])))
            };
            assert!(
                blinks.len() > 10 && spaced(&blinks, 4000, 8600),
                "{blinks:?}"
            );
            if details {
                assert!(twitches.len() > 3 && spaced(&twitches, 15_000, 30_600));
            } else {
                assert_eq!(twitches.len(), 1);
            }
        }
    }

    #[test]
    fn parked_pointer_is_forgotten_until_it_moves() {
        let mut pet = standing();
        let near = pointer(&pet, 1.0, 0.0);
        for _ in 0..150 {
            step(&mut pet, near);
        }
        assert!(pet.watching_since().is_some());
        step(&mut pet, near);
        assert!(pet.watching_since().is_none());

        // Decisions and the loop come back.
        pet.play("IDLE", 0, 0);
        pet.decision = pet.now;
        step(&mut pet, near);
        assert!(pet.decision > pet.now + 1000 || pet.action != "IDLE");
        decided(&mut pet, "WALK", 3000);
        for _ in 0..20 {
            pet.x += 2.0;
            step(&mut pet, near);
            assert_eq!(pet.action, "WALK");
        }
        for action in ["IDLE", "BLINK", "SNEEZE"] {
            pet.play(action, 0, 0);
            pet.decision = i64::MAX;
            for _ in 0..20 {
                step(&mut pet, near);
            }
            assert!(pet.watching_since().is_none(), "{action}");
        }
        pet.play("IDLE", 0, 0);
        let moved = POINT {
            x: near.x + pet.w() / 5,
            y: near.y,
        };
        step(&mut pet, moved);
        assert!(pet.watching_since().is_some());

        // A menu or press makes him look again.
        for _ in 0..160 {
            step(&mut pet, moved);
        }
        assert!(pet.watching_since().is_none());
        pet.play("IDLE", 0, 0);
        pet.menu_opened();
        pet.menu_open = false;
        step(&mut pet, moved);
        assert!(pet.watching_since().is_some());

        // Rest still comes with the pointer beside him.
        pet.tick_automatic(|| 60_000, || 12);
        assert_eq!((pet.action, pet.watching_since()), ("SIT", None));
    }

    /// Starts an activity the way an idle decision does.
    fn decided(pet: &mut Pet, action: &'static str, duration: i64) {
        pet.play(action, duration, 0);
        pet.mark_ambient();
    }

    /// A point a number of widths to the right of the visor, at its height.
    fn from_visor(pet: &Pet, widths: f64) -> POINT {
        let width = f64::from(pet.w());
        let visor = if pet.facing < 0 { 44.5 } else { 35.5 };
        POINT {
            x: (pet.x + width * (visor / 80.0 + widths)).round() as i32,
            y: (pet.y + f64::from(pet.h()) * 28.0 / 68.0).round() as i32,
        }
    }

    const AMBIENT: [(&str, i64); 6] = [
        ("WALK", 60_000),
        ("BOX", 4200),
        ("SIT", 5000),
        ("SNEEZE", 0),
        ("REBOOT", 0),
        ("CURIOUS", 0),
    ];

    #[test]
    fn idle_decisions_are_marked_for_interruption() {
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200 {
            let mut pet = standing();
            pet.seed = seed;
            pet.settings.window_jumps = false;
            pet.decide_idle(0);
            if pet.action != "IDLE" {
                assert!(pet.behavior.ambient && pet.cursor_eligible());
                seen.insert(pet.action);
            }
        }
        assert!(AMBIENT.iter().all(|(action, _)| seen.contains(action)));
    }

    #[test]
    fn a_close_pointer_interrupts_idle_activities_at_once() {
        for (action, duration) in AMBIENT {
            let mut pet = standing();
            decided(&mut pet, action, duration);
            let far = from_visor(&pet, 1.51);
            for _ in 0..4 {
                pet.now += 100;
                assert!(!pet.observe_cursor(Some(far)));
                assert_eq!(pet.action, action);
            }
            let near = from_visor(&pet, 1.49);
            let facing = pet.facing;
            pet.now += 100;
            assert!(pet.observe_cursor(Some(near)), "{action}");
            // He turns and reacts only after the usual dwell.
            assert_eq!(pet.facing, facing);
            if action == "SIT" {
                assert_eq!((pet.action, pet.watching_since()), ("STAND", None));
                finish(&mut pet);
                step(&mut pet, near);
            }
            assert_eq!(pet.action, "IDLE", "{action}");
            assert!(pet.watching_since().is_some());
            assert_eq!(pet.frame, pet.clips["IDLE"].0);
            assert_ne!(pet.drawn_frame(), pet.frame);
            for _ in 0..3 {
                step(&mut pet, near);
            }
            assert_eq!(pet.action, "CURIOUS", "{action}");
        }
    }

    #[test]
    fn parked_pointer_annoyance_and_setting_off_interrupt_nothing() {
        for (action, duration) in AMBIENT {
            let unmoved = |mut pet: Pet, near| {
                decided(&mut pet, action, duration);
                for _ in 0..4 {
                    pet.now += 100;
                    assert!(!pet.observe_cursor(Some(near)));
                    assert_eq!((pet.action, pet.watching_since()), (action, None));
                }
            };
            let mut pet = standing();
            let near = from_visor(&pet, 1.0);
            for _ in 0..160 {
                step(&mut pet, near);
            }
            assert!(pet.watching_since().is_none());
            unmoved(pet, near);
            let mut pet = standing();
            annoy(&mut pet);
            unmoved(pet, near);
            let mut pet = standing();
            pet.settings.cursor_awareness = false;
            unmoved(pet, near);
        }
    }

    #[test]
    fn previews_and_held_poses_play_on() {
        for action in ["SNEEZE", "REBOOT", "CURIOUS", "WAG", "EMBARRASSED"] {
            let mut pet = standing();
            let near = from_visor(&pet, 1.0);
            pet.react(action);
            for _ in 0..3 {
                step(&mut pet, near);
                assert_eq!((pet.action, pet.watching_since()), (action, None));
            }
        }
        for action in ["BOX", "WALK", "SIT", "SNEEZE"] {
            let mut pet = standing();
            let near = from_visor(&pet, 1.0);
            pet.locked = true;
            pet.play(action, 0, 0);
            for _ in 0..4 {
                pet.now += 100;
                assert!(!pet.observe_cursor(Some(near)));
                assert_eq!(pet.action, action);
            }
        }
    }

    #[test]
    fn hesitating_at_an_edge_is_called_off() {
        let mut pet = perched_pet();
        let near = from_visor(&pet, -1.0);
        let edge = |pet: &mut Pet| {
            pet.play("EDGE", 0, 0);
            pet.edge_jump = true;
        };
        edge(&mut pet);
        pet.now += 100;
        assert!(pet.observe_cursor(Some(near)));
        assert_eq!((pet.action, pet.edge_jump), ("PERCH", false));
        for _ in 0..30 {
            pet.now += 100;
            pet.observe_cursor(Some(near));
            pet.advance();
            assert!(pet.perched() && !pet.flying);
            assert_eq!(pet.action, "PERCH");
        }
        // The preview of the same clip has no hop to call off.
        let mut pet = standing();
        pet.react("EDGE");
        step(&mut pet, near);
        assert_eq!(pet.action, "EDGE");
    }

    #[test]
    fn a_walk_stops_as_soon_as_he_notices() {
        let mut pet = standing();
        decided(&mut pet, "WALK", 60_000);
        let near = from_visor(&pet, 1.0);
        step(&mut pet, near);
        assert_eq!(pet.action, "IDLE");
        assert_eq!(pet.frame, pet.clips["IDLE"].0);
        assert!(pet.watching_since().is_some());
        assert_ne!(pet.drawn_frame(), pet.frame);
    }

    #[test]
    fn on_a_ledge_he_stays_put_without_turning() {
        let mut pet = perched_pet();
        let near = pointer(&pet, -1.0, 0.0);
        let other = pointer(&pet, -1.2, 0.0);
        decided(&mut pet, "WALK", 60_000);
        // The pointer is on his left of the screen, which mirroring swaps.
        for (facing, clip) in [(1, "PERCH_GAZE_LEFT"), (-1, "PERCH_GAZE_RIGHT")] {
            let mut pet = perched_pet();
            (pet.facing, pet.dir) = (facing, facing);
            decided(&mut pet, "WALK", 60_000);
            step(&mut pet, near);
            assert_eq!((pet.action, pet.facing), ("PERCH", facing));
            pet.decision = pet.now;
            let (first, _) = pet.clips["PERCH"];
            let look = pet.clips[clip].0;
            let mut frames = std::collections::HashSet::new();
            for i in 0..140 {
                step(&mut pet, if i % 2 == 0 { other } else { near });
                assert_eq!((pet.action, pet.facing), ("PERCH", facing));
                assert_eq!(pet.drawn_frame(), look + pet.frame - first);
                frames.insert(pet.frame);
            }
            assert!(frames.len() > 8);
            assert!(pet.decision > pet.now);
        }
    }

    /// A point a number of widths right of and below the visor.
    fn around_visor(pet: &Pet, dx: f64, dy: f64) -> POINT {
        let mut point = from_visor(pet, dx);
        point.y += (f64::from(pet.w()) * dy).round() as i32;
        point
    }

    #[test]
    fn on_a_ledge_his_eye_follows_the_pointer() {
        let mut pet = perched_pet();
        // No idle walk of his own while the pointer is away.
        pet.decision = i64::MAX;
        pet.facing = 1;
        let (first, _) = pet.clips["PERCH"];
        for (dx, dy, clip) in [
            (0.0, -1.0, "PERCH_GAZE_UP"),
            (0.0, 1.0, "PERCH_GAZE_DOWN"),
            (-1.0, 0.0, "PERCH_GAZE_LEFT"),
            (1.0, 0.0, "PERCH_GAZE_RIGHT"),
        ] {
            let point = around_visor(&pet, dx, dy);
            step(&mut pet, point);
            step(&mut pet, point);
            let expected = pet.clips[clip].0 + pet.frame - first;
            assert_eq!(pet.drawn_frame(), expected, "{clip}");
        }

        // Over the visor he looks ahead.
        let over = around_visor(&pet, 0.1, 0.1);
        step(&mut pet, over);
        assert_eq!(pet.drawn_frame(), pet.frame);

        // Moving away keeps the look a moment, then returns to the loop where it is.
        let near = around_visor(&pet, 1.0, 0.0);
        step(&mut pet, near);
        let far = around_visor(&pet, 5.0, 0.0);
        step(&mut pet, far);
        assert_ne!(pet.drawn_frame(), pet.frame);
        let mut offsets = std::collections::HashSet::new();
        for _ in 0..30 {
            step(&mut pet, far);
            offsets.insert(pet.frame);
        }
        assert!(pet.watching_since().is_none() && offsets.len() > 1);
        assert_eq!((pet.action, pet.drawn_frame()), ("PERCH", pet.frame));

        type Block = fn(&mut Pet);
        let blocks: [Block; 3] = [
            annoy,
            |p| p.start_quiet(crate::quiet::Length::Open),
            |p| p.locked = true,
        ];
        for block in blocks {
            let mut pet = perched_pet();
            let near = around_visor(&pet, -1.0, 0.0);
            step(&mut pet, near);
            assert_ne!(pet.drawn_frame(), pet.frame);
            block(&mut pet);
            for _ in 0..5 {
                step(&mut pet, near);
                assert_eq!((pet.action, pet.drawn_frame()), ("PERCH", pet.frame));
            }
        }
    }

    /// Moves the pointer over points given in sprite pixels, as seen on screen.
    fn brush(pet: &mut Pet, gap: i64, points: &[(f64, f64)]) {
        for &(x, y) in points {
            pet.now += gap;
            let screen_x = pet.x + x * f64::from(pet.w()) / 80.0;
            let screen_y = pet.y + y * f64::from(pet.h()) / 68.0;
            pet.motion(screen_x.round() as i32, screen_y.round() as i32);
        }
    }

    fn nudge(pet: &mut Pet, x: f64) {
        // Toward his middle, which keeps the push on his seat.
        let push = if x < 40.0 { x + 9.0 } else { x - 9.0 };
        brush(pet, 50, &[(x, 56.0), (push, 56.0), (x, 56.0)]);
    }

    #[test]
    fn a_nudge_needs_a_push_and_a_pull_back() {
        for points in [
            [(14.0, 58.0), (30.0, 58.0), (46.0, 58.0), (58.0, 58.0)],
            [(40.0, 48.0), (40.0, 54.0), (40.0, 60.0), (40.0, 68.0)],
            [(20.0, 48.0), (30.0, 54.0), (40.0, 60.0), (52.0, 68.0)],
        ] {
            let mut pet = perched_pet();
            brush(&mut pet, 50, &points);
            assert_eq!(pet.action, "PERCH");
        }
        for points in [
            [(30.0, 56.0), (39.0, 56.0), (30.0, 56.0)],
            [(30.0, 50.0), (30.0, 62.0), (30.0, 52.0)],
        ] {
            let mut pet = perched_pet();
            brush(&mut pet, 50, &points);
            assert_eq!(pet.action, "WALK");
            let mut pet = perched_pet();
            brush(&mut pet, 500, &points);
            assert_eq!(pet.action, "PERCH");
            // A press forgets a push.
            brush(&mut pet, 50, &points[..2]);
            pet.press(10, 10);
            pet.lose_capture(10, 10);
            brush(&mut pet, 50, &points[2..]);
            assert_eq!(pet.action, "PERCH");
        }
        let mut pet = perched_pet();
        brush(&mut pet, 50, &[(30.0, 27.0), (40.0, 27.0), (30.0, 27.0)]);
        assert_eq!(pet.action, "PERCH_PAT");
        // A stray push does not cut the petting short.
        nudge(&mut pet, 30.0);
        assert_eq!(pet.action, "PERCH_PAT");
    }

    #[test]
    fn a_nudge_walks_him_away_along_the_ledge() {
        for facing in [1, -1] {
            for (x, dir) in [(24.0, 1), (50.0, -1)] {
                let mut pet = perched_pet();
                pet.settings.roam = false;
                (pet.facing, pet.dir) = (facing, facing);
                nudge(&mut pet, x);
                assert_eq!((pet.action, pet.dir, pet.facing), ("WALK", dir, dir));
                // The pointer stays close, and he still walks the whole time.
                let start = pet.now;
                let near = pointer(&pet, 0.5, 0.0);
                while pet.now + 100 < start + 2500 {
                    step(&mut pet, near);
                    assert_eq!(pet.action, "WALK");
                }
                step(&mut pet, near);
                step(&mut pet, near);
                assert_eq!(pet.action, "PERCH");
                assert!(pet.perched() && pet.watching_since().is_some());
                assert_ne!(pet.drawn_frame(), pet.frame);
            }
        }
    }

    #[test]
    fn a_nudge_leaves_him_be_when_he_should_stay() {
        type Block = fn(&mut Pet);
        let blocks: [Block; 3] = [
            |p| p.settings.gravity = false,
            |p| p.locked = true,
            |p| p.menu_open = true,
        ];
        for block in blocks {
            let mut pet = perched_pet();
            block(&mut pet);
            nudge(&mut pet, 30.0);
            assert_eq!(pet.action, "PERCH");
            assert!(pet.perched());
        }
        for (action, held, expected) in [
            ("SIT", false, "STAND"),
            ("PEEK", false, "STAND"),
            ("SIT", true, "SIT"),
            ("BOX", false, "BOX"),
            ("IDLE", false, "IDLE"),
        ] {
            let mut pet = standing();
            pet.locked = held;
            pet.play(action, 0, 0);
            nudge(&mut pet, 30.0);
            assert_eq!(pet.action, expected, "{action} {held}");
        }
        let mut pet = perched_pet();
        pet.react("PERCH_GAZE_UP");
        nudge(&mut pet, 30.0);
        assert_eq!(pet.action, "WALK");
        click(&mut pet);
        assert_eq!(pet.action, "JUMP");
    }

    #[test]
    fn a_pat_on_a_window_earns_a_seated_wag() {
        let mut pet = perched_pet();
        let first = pet.clips["PERCH"].0;
        pat(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH_WAG");
        finish(&mut pet);
        assert_eq!((pet.action, pet.frame), ("PERCH", first + 1));

        type Block = fn(&mut Pet);
        let blocks: [Block; 3] = [
            annoy,
            |p| p.settings.idle_details = false,
            |p| p.locked = true,
        ];
        for block in blocks {
            let mut pet = perched_pet();
            block(&mut pet);
            pat(&mut pet);
            finish(&mut pet);
            assert!(!matches!(pet.action, "PERCH_WAG" | "WAG"));
        }
    }

    #[test]
    fn a_hard_landing_on_a_window_is_embarrassing_too() {
        let land_on_ledge = |pet: &mut Pet, seed| {
            pet.play("SIT_D", 1600, 3);
            pet.remember_hard_landing();
            get_up(pet);
            pet.seed = seed;
            finish(pet);
        };
        let mut pet = perched_pet();
        land_on_ledge(&mut pet, 1);
        assert_eq!(pet.action, "PERCH_EMBARRASSED");
        finish(&mut pet);
        assert_eq!((pet.action, pet.frame), ("PERCH", pet.clips["PERCH"].0 + 1));

        let mut pet = perched_pet();
        pet.settings.idle_details = false;
        land_on_ledge(&mut pet, 1);
        assert_eq!(pet.action, "PERCH");
        let mut pet = perched_pet();
        pet.locked = true;
        pet.play("SIT_D", 1600, 3);
        pet.remember_hard_landing();
        pet.play("STAND_D", 0, 0);
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH");
        let mut pet = perched_pet();
        click(&mut pet);
        click(&mut pet);
        get_up(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH");
    }

    #[test]
    fn ear_fix_can_follow_a_hard_landing_in_either_pose() {
        let mut pet = standing();
        land(&mut pet, true);
        get_up(&mut pet);
        pet.seed = 0;
        finish(&mut pet);
        assert_eq!(pet.action, "EAR_FIX");
        assert!(!pet.landing);
        finish(&mut pet);
        assert_eq!(pet.action, "IDLE");

        let mut pet = perched_pet();
        pet.play("SIT_D", 1600, 3);
        pet.remember_hard_landing();
        get_up(&mut pet);
        pet.seed = 0;
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH_EAR_FIX");
        finish(&mut pet);
        assert_eq!((pet.action, pet.frame), ("PERCH", pet.clips["PERCH"].0 + 1));
    }

    #[test]
    fn he_ducks_and_gets_dizzy_on_a_window() {
        for facing in [1, -1] {
            let mut pet = perched_pet();
            pet.facing = facing;
            let rush = |pet: &mut Pet| {
                pet.reset_cursor_tracking();
                look(pet, 1.6, 0.0);
                look(pet, 0.6, 0.0)
            };
            assert!(rush(&mut pet));
            assert_eq!((pet.action, pet.facing), ("PERCH_DUCK", facing));
            finish(&mut pet);
            assert_eq!(pet.action, "PERCH");
            // Attention carries on, and the cooldown holds.
            let near = pointer(&pet, 1.0, 0.0);
            step(&mut pet, near);
            assert!(pet.watching_since().is_some());
            assert_ne!(pet.drawn_frame(), pet.frame);
            rush(&mut pet);
            assert_eq!((pet.action, pet.facing), ("PERCH", facing));
            pet.now += 10_000;
            pet.play("PERCH", 0, 0);
            pet.settings.cursor_awareness = false;
            assert!(!rush(&mut pet));
        }
    }

    /// Moves the pointer three and a half times round him, telling him what Windows would, and
    /// returns everything he played.
    fn circle(pet: &mut Pet, radius: f64, lap: i64, turn: f64) -> Vec<&'static str> {
        let (mut played, mut over) = (vec![pet.action], false);
        for i in 0..lap * 7 / 2 / 20 {
            pet.now += 20;
            let angle = turn * std::f64::consts::TAU * (i * 20) as f64 / lap as f64;
            let point = pointer(pet, radius * angle.cos(), radius * angle.sin());
            let (x, y) = (f64::from(point.x) - pet.x, f64::from(point.y) - pet.y);
            let inside =
                (0.0..f64::from(pet.w())).contains(&x) && (0.0..f64::from(pet.h())).contains(&y);
            if inside {
                pet.motion(point.x, point.y);
            } else if over {
                pet.reset_stroke();
            }
            over = inside;
            if !pet.observe_cursor(Some(point))
                && !pet.tick_automatic(|| 0, || 12)
                && pet.now >= pet.next
            {
                pet.advance();
            }
            if played.last() != Some(&pet.action) {
                played.push(pet.action);
            }
        }
        played
    }

    #[test]
    fn circling_him_is_neither_a_nudge_nor_a_pat() {
        for seated in [false, true] {
            for facing in [1, -1] {
                for radius in [0.6, 0.8, 1.0] {
                    for lap in [1000, 1400, 1800] {
                        for turn in [1.0, -1.0] {
                            let mut pet = if seated { perched_pet() } else { standing() };
                            pet.facing = facing;
                            pet.decision = i64::MAX;
                            let played = circle(&mut pet, radius, lap, turn);
                            let case = (seated, facing, radius, lap, turn, &played);
                            let dizzy = if seated { "PERCH_DIZZY" } else { "DIZZY" };
                            assert!(played.contains(&dizzy), "{case:?}");
                            assert!(
                                !played
                                    .iter()
                                    .any(|&a| matches!(a, "PAT" | "PERCH_PAT" | "WALK" | "STAND")),
                                "{case:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn rushing_his_head_is_not_a_nudge() {
        for facing in [1.0, -1.0] {
            let mut pet = perched_pet();
            pet.facing = facing as i32;
            for dx in [1.6, 1.0, 0.5, 0.3, 0.1] {
                let point = pointer(&pet, dx * facing, 0.0);
                pet.now += 40;
                pet.motion(point.x, point.y);
                pet.observe_cursor(Some(point));
                assert!(matches!(pet.action, "PERCH" | "PERCH_DUCK"));
            }
        }
    }

    #[test]
    fn he_glitches_on_a_window_only_unwatched_from_a_still_pose() {
        let count = |watched| {
            let mut pet = perched_pet();
            pet.decision = i64::MAX;
            let points = [pointer(&pet, 1.0, 0.0), pointer(&pet, 1.2, 0.0)];
            let first = pet.clips["PERCH"].0;
            let mut glitches = 0;
            for i in 0..1_800_000 / 33 {
                pet.now += 33;
                if watched {
                    pet.observe_cursor(Some(points[usize::from(i % 8 < 4)]));
                }
                let (action, offset) = (pet.action, pet.frame.wrapping_sub(first));
                tick(&mut pet);
                if pet.action == "PERCH_GLITCH" && action != "PERCH_GLITCH" {
                    assert!(offset == 0 || offset == 8, "{offset}");
                    glitches += 1;
                }
                if pet.now >= pet.next {
                    pet.advance();
                }
                assert_eq!(pet.decision, i64::MAX);
            }
            glitches
        };
        assert!(count(false) >= 2);
        assert_eq!(count(true), 0);
    }

    #[test]
    fn petting_on_a_window_stays_seated() {
        // Every action that takes a stroke, then one preview from the menu.
        for action in [
            "IDLE",
            "PERCH_GAZE_UP",
            "PERCH_WAG",
            "PERCH_EAR_TWITCH",
            "WALK",
            "LAPTOP",
            "LAPTOP_DOZE",
            "MUSIC_DJ",
            "AGENT_TYPE",
            "SNEEZE",
        ] {
            let mut pet = perched_pet();
            pet.play(action, 0, 0);
            pat(&mut pet);
        }
        let mut pet = perched_pet();
        pet.react("PAT");
        assert_eq!(pet.action, "PERCH_PAT");
        // A preview is not a pat.
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH");
        assert_eq!(pet.behavior.mood, Default::default());

        // A real pat counts once, as it ends.
        let mut pet = perched_pet();
        let first = pet.clips["PERCH"].0;
        pat(&mut pet);
        assert_eq!(pet.behavior.mood, Default::default());
        finish(&mut pet);
        assert_eq!(pet.action, "PERCH_WAG");
        let mut expected = crate::mood::Mood::default();
        expected.update(pet.now, true, Some(Event::PatCompleted));
        assert_eq!(pet.behavior.mood, expected);

        // Without a wag he goes on with the loop, and a held pose comes back.
        let mut pet = perched_pet();
        pet.settings.idle_details = false;
        pat(&mut pet);
        finish(&mut pet);
        assert_eq!((pet.action, pet.frame), ("PERCH", first + 1));
        pet.locked = true;
        pet.play("LAPTOP", 0, 0);
        pat(&mut pet);
        finish(&mut pet);
        assert_eq!(pet.action, "LAPTOP");

        let mut pet = perched_pet();
        pat(&mut pet);
        pet.detach(true);
        assert_eq!((pet.action, pet.perched()), ("IDLE", false));
        finish_loop(&mut pet);
        assert_eq!(pet.action, "IDLE");
        let mut pet = perched_pet();
        pet.locked = true;
        pet.play("LAPTOP", 0, 0);
        pat(&mut pet);
        pet.detach(true);
        assert_eq!(pet.action, "LAPTOP");
        let mut pet = perched_pet();
        pat(&mut pet);
        click(&mut pet);
        assert_eq!(pet.action, "JUMP");
    }

    /// Plays a standing loop round once.
    fn finish_loop(pet: &mut Pet) {
        for _ in 0..20 {
            pet.advance();
        }
    }

    /// Runs a seated pet, in view of a moving pointer or not, and returns when each
    /// twitch started.
    fn seated_twitches(pet: &mut Pet, ms: i64, watched: bool) -> Vec<i64> {
        let points = [pointer(pet, 1.0, 0.0), pointer(pet, 1.2, 0.0)];
        let first = pet.clips["PERCH"].0;
        let mut times = Vec::new();
        for i in 0..ms / 33 {
            pet.now += 33;
            if watched {
                pet.observe_cursor(Some(points[usize::from(i % 8 < 4)]));
            }
            let (action, offset) = (pet.action, pet.frame.wrapping_sub(first));
            tick(pet);
            if pet.action == "PERCH_EAR_TWITCH" && action == "PERCH" {
                assert!(offset == 0 || offset == 8, "{offset}");
                times.push(pet.now);
            }
            if pet.now >= pet.next {
                pet.advance();
            }
            // No standing clip ever plays on a window.
            assert!(matches!(
                pet.action,
                "PERCH" | "PERCH_EAR_TWITCH" | "PERCH_GLITCH"
            ));
            assert_eq!(pet.decision, i64::MAX);
        }
        times
    }

    #[test]
    fn he_twitches_an_ear_on_a_window() {
        for seed in 0..5 {
            for (watched, low, high) in [(false, 45_000, 91_500), (true, 15_000, 31_500)] {
                let mut pet = perched_pet();
                pet.seed = seed;
                pet.decision = i64::MAX;
                let times = seated_twitches(&mut pet, 600_000, watched);
                assert!(times.len() > 4, "{times:?}");
                assert!(
                    times
                        .windows(2)
                        .all(|pair| (low..=high).contains(&(pair[1] - pair[0]))),
                    "{times:?}"
                );
            }
        }
        let mut pet = perched_pet();
        pet.decision = i64::MAX;
        pet.settings.idle_details = false;
        assert!(seated_twitches(&mut pet, 200_000, false).is_empty());
        assert!(seated_twitches(&mut pet, 100_000, true).is_empty());
    }

    #[test]
    fn his_eye_follows_the_pointer_through_a_seated_twitch() {
        for (facing, gaze) in [(1, 0), (-1, 1)] {
            let mut pet = perched_pet();
            pet.facing = facing;
            let near = pointer(&pet, -1.0, 0.0);
            step(&mut pet, near);
            pet.play("PERCH_EAR_TWITCH", 0, 0);
            let first = pet.frame;
            for offset in 0..4 {
                assert_eq!(
                    (pet.action, pet.frame),
                    ("PERCH_EAR_TWITCH", first + offset)
                );
                assert_eq!(
                    pet.drawn_frame(),
                    perch_twitch_frame(pet.durations.len(), 4, gaze, offset)
                );
                assert_eq!(pet.facing, facing);
                pet.now = pet.next;
                pet.observe_cursor(Some(near));
                pet.advance();
            }
            assert_eq!(pet.action, "PERCH");
            assert!(pet.watching_since().is_some());
        }
    }

    #[test]
    fn seated_clips_give_way_on_a_window() {
        for action in [
            "PERCH_WAG",
            "PERCH_EAR_TWITCH",
            "PERCH_EMBARRASSED",
            "PERCH_DUCK",
            "PERCH_DIZZY",
            "PERCH_GLITCH",
        ] {
            let mut pet = perched_pet();
            pet.react(action);
            pet.detach(true);
            assert_eq!((pet.action, pet.perched()), ("IDLE", false));
            let mut pet = perched_pet();
            pet.react(action);
            click(&mut pet);
            assert_eq!(pet.action, "JUMP");
            let mut pet = perched_pet();
            pet.react(action);
            nudge(&mut pet, 30.0);
            assert_eq!(pet.action, "WALK");
        }
    }

    /// Seats him on a window that is not there, and lets him notice.
    fn lose_window(pet: &mut Pet) {
        pet.settings.platforms = false;
        pet.follow_window();
    }

    /// Plays poses of the pause on time, up to the given one.
    fn pause_until(pet: &mut Pet, pose: usize) {
        let first = pet.clips["PERCH_COYOTE"].0;
        while pet.frame < first + pose {
            step_frame(pet);
        }
    }

    #[test]
    fn he_looks_down_before_he_falls() {
        let mut pet = perched_pet();
        pet.y = f64::from(pet.bounds.top) + 40.0;
        let (seat, start) = (pet.y, pet.now);
        lose_window(&mut pet);
        assert!(pet.adrift() && pet.perched() && !pet.flying);
        assert_eq!(pet.action, "PERCH_COYOTE");
        let first = pet.clips["PERCH_COYOTE"].0;
        for pose in 0..13 {
            assert_eq!(pet.frame, first + pose);
            let sink = match pose {
                11 => pet.scaled(3),
                12 => pet.scaled(7),
                _ => 0,
            };
            assert_eq!(pet.y, seat + f64::from(sink), "{pose}");
            pet.follow_window();
            pet.now = pet.next;
            if pose < 12 {
                pet.advance();
            }
        }
        assert_eq!(pet.now - start, 2100);
        pet.advance();
        assert!(pet.flying && !pet.perched() && !pet.adrift());
        assert_eq!(pet.action, "FALL");
        pet.now += 1;
        pet.fly(1);
        // He is already moving as he leaves the pose.
        assert!(pet.y - seat - f64::from(pet.scaled(7)) > 0.15);
        for _ in 0..500 {
            pet.now += 16;
            if pet.flying {
                pet.fly(16);
            }
        }
        assert!(!pet.flying);
    }

    #[test]
    fn a_window_that_returns_in_time_keeps_him() {
        for (pose, locked, held) in [(0, false, "PERCH"), (10, false, "PERCH"), (10, true, "BOX")] {
            let mut pet = perched_pet();
            if locked {
                pet.locked = true;
                pet.play(held, 0, 0);
            }
            lose_window(&mut pet);
            pause_until(&mut pet, pose);
            let seat = POINT {
                x: pet.x as i32,
                y: pet.y as i32,
            };
            pet.drift(Some(seat));
            assert!(!pet.adrift() && pet.perched());
            assert_eq!(pet.action, held);
            // A later loss plays it again.
            lose_window(&mut pet);
            assert!(pet.adrift());
        }
        let mut pet = perched_pet();
        lose_window(&mut pet);
        pause_until(&mut pet, 11);
        let seat = POINT {
            x: pet.x as i32,
            y: pet.y as i32,
        };
        pet.drift(Some(seat));
        assert!(pet.adrift());
    }

    #[test]
    fn he_drops_at_once_when_he_is_not_sitting_calmly() {
        for (action, pauses) in [
            ("PERCH_GAZE_UP", true),
            ("PERCH_PAT", true),
            ("LAPTOP", true),
            ("MUSIC_DJ", true),
            ("AGENT_BUILD", true),
            ("LURK", false),
            ("SIT_D", false),
            ("STAND_D", false),
            ("STARTLE", false),
            ("PICKUP", false),
            ("WALK", false),
            ("EDGE", false),
            ("JUMP", false),
        ] {
            let mut pet = perched_pet();
            pet.play(action, 0, 0);
            lose_window(&mut pet);
            assert_eq!(pet.adrift(), pauses, "{action}");
            assert_eq!(pet.flying, !pauses, "{action}");
        }
        let mut pet = perched_pet();
        pet.settings.gravity = false;
        lose_window(&mut pet);
        assert!(!pet.adrift() && !pet.flying && !pet.perched());
    }

    #[test]
    fn nothing_automatic_ends_the_pause() {
        let mut pet = perched_pet();
        lose_window(&mut pet);
        pet.decision = pet.now;
        pet.music_playing = true;
        pet.signal_for_test();
        for _ in 0..8 {
            pet.now += 60;
            pet.key();
        }
        pat_points(&mut pet);
        nudge(&mut pet, 30.0);
        let near = pointer(&pet, 0.5, 0.0);
        for _ in 0..10 {
            step(&mut pet, near);
            pet.follow_window();
            assert!(pet.adrift());
            assert_eq!(pet.action, "PERCH_COYOTE");
        }
    }

    fn pat_points(pet: &mut Pet) {
        brush(pet, 50, &[(30.0, 27.0), (40.0, 27.0), (30.0, 27.0)]);
    }

    #[test]
    fn doing_something_with_him_ends_the_pause() {
        type Act = fn(&mut Pet);
        let acts: [Act; 4] = [
            click,
            |p| p.react("DUCK"),
            |p| p.react("IDLE"),
            |p| {
                p.locked = true;
                p.play("BOX", 0, 0);
            },
        ];
        for act in acts {
            let mut pet = perched_pet();
            lose_window(&mut pet);
            act(&mut pet);
            pet.follow_window();
            assert!(pet.flying && !pet.adrift() && !pet.perched());
        }
        let mut pet = perched_pet();
        lose_window(&mut pet);
        pet.press(10, 10);
        pet.motion(30, 10);
        assert_eq!(pet.action, "PICKUP");
        assert!(!pet.adrift() && !pet.perched() && !pet.flying);
    }

    #[test]
    fn a_held_pose_survives_the_pause_and_the_fall() {
        for (held, back) in [("BOX", "BOX"), ("IDLE", "IDLE")] {
            let mut pet = perched_pet();
            pet.locked = true;
            pet.play(held, 0, 0);
            lose_window(&mut pet);
            assert_eq!(pet.return_pose, back);
            pause_until(&mut pet, 12);
            step_frame(&mut pet);
            assert!(pet.flying && pet.locked);
            assert_eq!(pet.return_pose, back);
        }
    }

    #[test]
    fn a_seated_preview_ends_with_the_window() {
        let mut pet = perched_pet();
        pet.react("PERCH_GAZE_UP");
        click(&mut pet);
        assert_eq!(pet.action, "JUMP");
        let mut pet = perched_pet();
        pet.react("PERCH_GAZE_UP");
        pet.detach(true);
        assert_eq!(pet.action, "IDLE");
    }

    #[test]
    fn annoyance_setting_and_held_pose_keep_the_full_loop() {
        let loops = |mut pet: Pet, facing| {
            let near = pointer(&pet, 1.0, 0.0);
            let first = pet.frame;
            for i in 1..=5 {
                step(&mut pet, near);
                assert_eq!(pet.drawn_frame(), first + i);
                assert!(pet.watching_since().is_none());
            }
            assert_eq!(pet.facing, facing);
        };
        let mut pet = standing();
        annoy(&mut pet);
        loops(pet, -1);
        let mut pet = standing();
        pet.settings.cursor_awareness = false;
        loops(pet, 1);
        let mut pet = standing();
        pet.locked = true;
        loops(pet, 1);
    }

    #[test]
    fn everything_else_still_interrupts_watching() {
        let watching = || {
            let mut pet = standing();
            Wiggle::new(&pet).run(&mut pet, 2000);
            pet.play("IDLE", 0, 0);
            assert!(pet.watching_since().is_some());
            pet
        };
        let mut pet = watching();
        pet.music_playing = true;
        tick(&mut pet);
        assert_eq!((pet.action, pet.watching_since()), ("MUSIC_DJ", None));
        let mut pet = watching();
        for _ in 0..10 {
            pet.now += 60;
            pet.key();
        }
        tick(&mut pet);
        assert_eq!((pet.action, pet.watching_since()), ("LAPTOP", None));
        let mut pet = watching();
        pat(&mut pet);
        assert!(pet.watching_since().is_none());
        let mut pet = watching();
        click(&mut pet);
        assert_eq!((pet.action, pet.watching_since()), ("JUMP", None));
        let mut pet = watching();
        pet.press(10, 10);
        pet.motion(30, 10);
        assert_eq!((pet.action, pet.watching_since()), ("PICKUP", None));
        let mut pet = watching();
        pet.menu_opened();
        assert!(pet.watching_since().is_none());
        pet.advance();
        assert_eq!(pet.frame, pet.clips["IDLE"].0 + 1);
    }

    #[test]
    fn circling_is_not_cut_off_by_a_decision() {
        for seed in 0..20 {
            let mut pet = standing();
            pet.seed = seed;
            pet.decision = pet.now + 500;
            let center = pointer(&pet, 0.0, 0.0);
            let radius = 0.6 * f64::from(pet.w());
            for i in 0..60 {
                let angle = (30.0 * f64::from(i)).to_radians();
                step(
                    &mut pet,
                    POINT {
                        x: center.x + (radius * angle.cos()).round() as i32,
                        y: center.y + (radius * angle.sin()).round() as i32,
                    },
                );
                if pet.action == "DIZZY" {
                    break;
                }
            }
            assert_eq!(pet.action, "DIZZY", "{seed}");
        }
    }
}
