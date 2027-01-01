use super::Pet;
use crate::{details::is_nap_dream, gesture::Hover, native};
use windows_sys::Win32::Foundation::POINT;

const MINUTE: i64 = 60_000;
type SpritePoint = (f64, f64);

#[derive(Default)]
pub(super) struct Companion {
    boop: Hover,
    high_five: Hover,
    ears: Hover,
    boop_after: i64,
    boops: u8,
    five_after: i64,
    steal_after: i64,
    usb_after: i64,
    photo_after: i64,
    itch_due: i64,
    hide_after: i64,
    hide_due: Option<i64>,
    fish_due: i64,
    paw_sample: Option<((i32, i32), bool)>,
    story: Option<Story>,
}

struct Story {
    scene: Scene,
    preview: bool,
}

enum Scene {
    Reaction,
    Boop,
    Itch {
        loops_left: u8,
    },
    Steal {
        from: f64,
        travel: f64,
        started: i64,
        run_ms: i64,
        repeat: bool,
        stolen_at: Option<POINT>,
        pause_until: i64,
    },
    Hide {
        until: i64,
    },
    Fish {
        catch: &'static str,
        repeat: bool,
    },
}

fn catch_at(draw: i32) -> &'static str {
    match draw {
        0..45 => "FISH_RAM",
        45..70 => "FISH_RGB",
        70..85 => "FISH_CPU",
        85..95 => "FISH_CABLE",
        _ => "FISH_GOLD",
    }
}

fn perched_idle(action: &str) -> bool {
    matches!(action, "PERCH" | "PERCH_GLITCH" | "PERCH_EAR_TWITCH")
}

impl Companion {
    pub(super) fn reset_pointer(&mut self) {
        self.boop.reset();
        self.high_five.reset();
        self.ears.reset();
        self.paw_sample = None;
    }

    pub(super) fn reset_perch_idle(&mut self) {
        self.hide_due = None;
    }

    pub(super) fn after_play(&mut self, action: &str) {
        if !perched_idle(action) {
            self.hide_due = None;
        }
    }
}

impl Pet {
    fn companion_available(&self) -> bool {
        !self.quiet()
            && !self.audit
            && !self.locked
            && !self.hidden
            && !self.menu_open
            && !self.pressed
            && !self.drag
            && !self.flying
            && !self.landing
            && !self.climbing()
            && !self.adrift()
            && self.fetch.is_none()
            && !self.signal_pending()
            && !self.typing()
            && !self.hears_music()
    }

    fn companion_pose(&self) -> bool {
        perched_idle(self.action) && self.perched()
            || matches!(self.action, "IDLE" | "BLINK" | "EAR_TWITCH" | "GLITCH")
                && !self.perched()
                && (!self.physics_enabled() || self.on_companion_floor())
    }

    fn on_companion_floor(&self) -> bool {
        !self.perched() && (self.y - self.floor_y()).abs() < 1.0
    }

    fn clip_ms(&self, name: &str) -> i64 {
        let (first, last) = self.clips[name];
        self.durations[first..=last].iter().sum()
    }

    fn play_story(&mut self, action: &'static str, story: Story) {
        self.play(action, 0, 0);
        self.behavior.ambient =
            !story.preview && matches!(story.scene, Scene::Fish { .. } | Scene::Itch { .. });
        self.locked = story.preview;
        self.behavior.companion.story = Some(story);
    }

    fn start_story(&mut self, action: &'static str, scene: Scene) {
        self.play_story(
            action,
            Story {
                scene,
                preview: false,
            },
        );
    }

    pub(crate) fn preview_companion(&mut self, action: &'static str) -> bool {
        let scene = match action {
            "STEAL_POUNCE" => self.steal_scene(0.0, None),
            "HIDE_DOWN" => Scene::Hide { until: 0 },
            "ITCH_START" => Scene::Itch { loops_left: 3 },
            "FISH_CAST" => Scene::Fish {
                catch: catch_at(self.rng(0, 100)),
                repeat: true,
            },
            action if is_nap_dream(action) => Scene::Reaction,
            _ => return false,
        };
        self.locked = false;
        self.suppress_keys();
        self.play_story(
            action,
            Story {
                scene,
                preview: true,
            },
        );
        true
    }

    fn companion_preview(&self) -> bool {
        self.behavior
            .companion
            .story
            .as_ref()
            .is_some_and(|story| story.preview)
    }

    pub(crate) fn cancel_companion_preview(&mut self) {
        if self.companion_preview() {
            self.locked = false;
            self.return_pose = "IDLE";
            self.behavior.companion.story = None;
        }
    }

    pub(super) fn stop_companion_story(&mut self) {
        self.cancel_companion_preview();
        self.behavior.companion.story = None;
    }

    pub(super) fn companion_story_running(&self) -> bool {
        self.behavior.companion.story.is_some() || self.action == "FAKE_DEATH" && self.landing
    }

    pub(super) fn cancel_live_companion(&mut self) {
        self.behavior.companion.hide_due = None;
        if self.companion_story_running() && !self.companion_preview() {
            self.play("IDLE", 0, 0);
        }
    }

    pub(crate) fn cancel_hidden_companion(&mut self) {
        self.cancel_nap_dream();
        if self.hidden && self.companion_preview() {
            self.cancel_companion_preview();
            self.play("IDLE", 0, 0);
        }
        self.cancel_live_companion();
        self.behavior.companion.fish_due = 0;
        self.behavior.companion.itch_due = 0;
    }

    pub(super) fn companion_window_moved(&mut self) {
        self.behavior.companion.hide_due = None;
        if !self.companion_preview()
            && matches!(
                self.action,
                "HIDE_DOWN" | "HIDE_EARS" | "HIDE_FOUND" | "HIDE_PEEK"
            )
        {
            self.play("PERCH", 0, 0);
        }
    }

    pub(super) fn check_companion_priority(&mut self) {
        if self.companion_preview() && self.signal_pending() {
            self.cancel_companion_preview();
            self.play("IDLE", 0, 0);
        } else if self.quiet()
            || !self.physics_enabled()
                && !self.companion_preview()
                && self.behavior.companion.story.as_ref().is_some_and(|story| {
                    matches!(story.scene, Scene::Steal { .. } | Scene::Fish { .. })
                })
        {
            self.cancel_live_companion();
        }
    }

    pub(super) fn linger_on_perch(&mut self) -> bool {
        if let Some(due) = self.behavior.companion.hide_due
            && self.rng(0, 3) == 0
        {
            self.decision = due;
            return true;
        }
        false
    }

    pub(super) fn companion_idle(&mut self) -> bool {
        if !self.companion_available() {
            self.behavior.companion.hide_due = None;
            return false;
        }
        if !self.physics_enabled() {
            self.behavior.companion.fish_due = 0;
        } else if self.behavior.companion.fish_due == 0 {
            self.plan_fish();
        }
        if self.watching_since().is_some() {
            self.behavior.companion.hide_due = None;
            return false;
        }
        if self.perched()
            && perched_idle(self.action)
            && self.now >= self.behavior.companion.hide_after
        {
            let due = match self.behavior.companion.hide_due {
                Some(due) => due,
                None => {
                    let due = self.now + i64::from(self.rng(45_000, 90_001));
                    self.behavior.companion.hide_due = Some(due);
                    due
                }
            };
            if self.now >= due && self.now >= self.decision && self.action == "PERCH" {
                self.behavior.companion.hide_after = self.now + 5 * MINUTE;
                self.start_story("HIDE_DOWN", Scene::Hide { until: 0 });
                return true;
            }
        }
        if self.action == "IDLE"
            && self.physics_enabled()
            && self.on_companion_floor()
            && self.now >= self.behavior.companion.fish_due
        {
            self.plan_fish();
            let catch = catch_at(self.rng(0, 100));
            self.start_story(
                "FISH_CAST",
                Scene::Fish {
                    catch,
                    repeat: true,
                },
            );
            return true;
        }
        if self.settings.idle_details && self.action == "IDLE" && self.on_companion_floor() {
            let due = self.behavior.companion.itch_due;
            if self.now >= due {
                self.behavior.companion.itch_due =
                    self.now + i64::from(self.rng(6 * 60_000, 12 * 60_000 + 1));
                if due != 0 {
                    self.start_story("ITCH_START", Scene::Itch { loops_left: 3 });
                    return true;
                }
            }
        }
        false
    }

    fn plan_fish(&mut self) {
        self.behavior.companion.fish_due =
            self.now + i64::from(self.rng(8 * 60_000, 15 * 60_000 + 1));
    }

    pub(crate) fn usb_event(&mut self, connected: bool) {
        if self.companion_available()
            && self.companion_pose()
            && self.now >= self.behavior.companion.usb_after
        {
            self.behavior.companion.usb_after = self.now + 5_000;
            self.start_story(
                if connected { "USB_IN" } else { "USB_OUT" },
                Scene::Reaction,
            );
        }
    }

    pub(crate) fn print_screen_event(&mut self) {
        if self.settings.print_screen
            && self.companion_available()
            && self.companion_pose()
            && self.now >= self.behavior.companion.photo_after
        {
            self.behavior.companion.photo_after = self.now + 5_000;
            self.start_story("PHOTO", Scene::Reaction);
        }
    }

    fn companion_local(&self, point: POINT) -> SpritePoint {
        let x = (f64::from(point.x) - self.x.round_ties_even() + 0.5) * 80.0 / f64::from(self.w())
            - 0.5;
        let y = (f64::from(point.y) - self.y.round_ties_even() + 0.5) * 68.0 / f64::from(self.h())
            - 0.5;
        (if self.facing < 0 { 79.0 - x } else { x }, y)
    }

    fn hover_targets(
        &self,
        local: Option<SpritePoint>,
    ) -> (Option<SpritePoint>, Option<SpritePoint>) {
        let nose_y = if self.perched() { 38.0 } else { 40.0 };
        (
            near(local, (55.0, nose_y), 4.0),
            near(local, (62.0, 25.0), 6.0),
        )
    }

    pub(super) fn keeping_hover_targets(&self) -> bool {
        self.companion_story_running()
            && matches!(
                self.action,
                "BOOP" | "PERCH_BOOP" | "HIGH_FIVE" | "VISOR_CLEAN" | "PERCH_VISOR_CLEAN"
            )
    }

    pub(super) fn track_hover_exits(&mut self, point: Option<POINT>) {
        let (nose, paw_up) = self.hover_targets(point.map(|point| self.companion_local(point)));
        if nose.is_none() {
            self.behavior.companion.boop = Hover::default();
        }
        if paw_up.is_none() {
            self.behavior.companion.high_five = Hover::default();
        }
    }

    pub(super) fn companion_cursor(&mut self, point: Option<POINT>) -> (bool, bool) {
        if !self.companion_available() || !self.companion_pose() || self.stroking() {
            self.behavior.companion.reset_pointer();
            return (false, false);
        }
        let local = point.map(|point| self.companion_local(point));
        let seated = self.perched();
        // Seated Kimmix had to leave his last standing high-five target too.
        let (nose, paw_up) = self.hover_targets(local);
        let state = &mut self.behavior.companion;
        if state.boop.sample(self.now, nose, 600) && self.now >= state.boop_after {
            state.boop.spend();
            state.boop_after = self.now + 3_000;
            self.start_story("BOOP", Scene::Boop);
            return (true, true);
        }
        let high_five = state.high_five.sample(self.now, paw_up, 800);
        if !seated && high_five && self.now >= state.five_after {
            state.high_five.spend();
            state.five_after = self.now + 5_000;
            self.start_story("HIGH_FIVE", Scene::Reaction);
            return (true, true);
        }
        let paw_down = near(local, (64.0, 42.0), 5.0).is_some();
        let fresh_approach = point.is_some_and(|point| {
            state
                .paw_sample
                .is_some_and(|(prev, was_near)| paw_down && !was_near && prev != (point.x, point.y))
        });
        state.paw_sample = point.map(|point| ((point.x, point.y), paw_down));
        if !seated
            && fresh_approach
            && self.now >= state.steal_after
            && self.settings.roam
            && self.physics_enabled()
            && self.on_companion_floor()
        {
            let distance = f64::from(self.facing) * 90.0 * self.scale();
            let target = self.x + distance;
            if (f64::from(self.bounds.left)..=f64::from(self.bounds.right - self.w()))
                .contains(&target)
                && self.rng(0, 10) == 0
            {
                self.behavior.companion.steal_after = self.now + 10 * MINUTE;
                let scene = self.steal_scene(distance, point);
                self.start_story("STEAL_POUNCE", scene);
                return (true, true);
            }
        }
        (false, nose.is_some() || !seated && paw_up.is_some())
    }

    pub(super) fn looking_for_hidden_ears(&self) -> bool {
        self.action == "HIDE_EARS" && self.companion_story_running() && !self.companion_preview()
    }

    pub(super) fn look_for_hidden_ears(&mut self, point: Option<POINT>) -> bool {
        let point = near(
            point.map(|point| self.companion_local(point)),
            (27.0, 56.0),
            6.0,
        );
        if !self.behavior.companion.ears.sample(self.now, point, 300) {
            return false;
        }
        let story = self.behavior.companion.story.take().unwrap();
        self.play_story("HIDE_FOUND", story);
        true
    }

    fn steal_scene(&self, travel: f64, stolen_at: Option<POINT>) -> Scene {
        Scene::Steal {
            from: self.x,
            travel,
            started: 0,
            run_ms: 2 * self.clip_ms("STEAL_RUN"),
            repeat: true,
            stolen_at,
            pause_until: 0,
        }
    }

    pub(super) fn moving_with_stolen_cursor(&self) -> bool {
        self.action == "STEAL_RUN" && self.companion_story_running() && !self.companion_preview()
    }

    pub(super) fn move_with_stolen_cursor(&mut self) {
        if let Some(Story {
            scene:
                Scene::Steal {
                    from,
                    travel,
                    started,
                    run_ms,
                    ..
                },
            preview: false,
        }) = self.behavior.companion.story.as_ref()
            && self.action == "STEAL_RUN"
        {
            let progress = ((self.now - started) as f64 / *run_ms as f64).clamp(0.0, 1.0);
            self.x = (from + travel * progress).clamp(
                f64::from(self.bounds.left),
                f64::from((self.bounds.right - self.w()).max(self.bounds.left)),
            );
        }
    }

    pub(super) fn waiting_for_stolen_cursor(&mut self) -> bool {
        if self.action != "STEAL_CONFUSED" {
            return false;
        }
        let Some(Story {
            scene:
                Scene::Steal {
                    stolen_at,
                    pause_until,
                    ..
                },
            ..
        }) = self.behavior.companion.story.as_mut()
        else {
            return false;
        };
        if *pause_until == 0 {
            return false;
        }
        let moved = !self.test
            && stolen_at.is_some_and(|point| {
                let cursor = native::cursor();
                (cursor.x, cursor.y) != (point.x, point.y)
            });
        if moved || self.now >= *pause_until {
            *pause_until = 0;
            self.next = self.now + self.durations[self.frame];
        } else {
            self.next = (self.now + 50).min(*pause_until);
        }
        true
    }

    pub(super) fn advance_companion(&mut self) -> bool {
        let Some(mut story) = self.behavior.companion.story.take() else {
            return false;
        };
        let next = match (&mut story.scene, self.action) {
            (Scene::Boop, _) => {
                let count = &mut self.behavior.companion.boops;
                *count += 1;
                if *count < 3 {
                    self.play("IDLE", 0, 0);
                    return true;
                }
                *count = 0;
                story.scene = Scene::Reaction;
                "VISOR_CLEAN"
            }
            (Scene::Itch { .. }, "ITCH_START") => "ITCH_SCRATCH",
            (Scene::Itch { loops_left }, "ITCH_SCRATCH") if *loops_left > 1 => {
                *loops_left -= 1;
                "ITCH_SCRATCH"
            }
            (Scene::Itch { .. }, "ITCH_SCRATCH") => "ITCH_END",
            (Scene::Steal { started, .. }, "STEAL_POUNCE") => {
                *started = self.now;
                self.last_tick = self.now;
                "STEAL_RUN"
            }
            (Scene::Steal { repeat, .. }, "STEAL_RUN") if *repeat => {
                *repeat = false;
                "STEAL_RUN"
            }
            (Scene::Steal { pause_until, .. }, "STEAL_RUN") => {
                if !story.preview {
                    *pause_until = self.now + 2_000;
                }
                "STEAL_CONFUSED"
            }
            (Scene::Steal { .. }, "STEAL_CONFUSED") => "STEAL_DROP",
            (Scene::Hide { until }, "HIDE_DOWN") => {
                *until = self.now + if story.preview { 2_000 } else { 12_000 };
                self.behavior.companion.ears.reset();
                "HIDE_EARS"
            }
            (Scene::Hide { until }, "HIDE_EARS") if self.now < *until => {
                // Continue from the prior deadline so a late tick cannot add a loop.
                self.show_frame(self.clips["HIDE_EARS"].0);
                self.behavior.companion.story = Some(story);
                return true;
            }
            (Scene::Hide { .. }, "HIDE_EARS") => "HIDE_PEEK",
            (Scene::Fish { .. }, "FISH_CAST") => "FISH_WAIT",
            (Scene::Fish { repeat, .. }, "FISH_WAIT") if *repeat => {
                *repeat = false;
                "FISH_WAIT"
            }
            (Scene::Fish { .. }, "FISH_WAIT") => "FISH_BITE",
            (Scene::Fish { .. }, "FISH_BITE") => "FISH_PULL",
            (Scene::Fish { catch, .. }, "FISH_PULL") => catch,
            _ => {
                if story.preview {
                    self.locked = false;
                }
                self.play("IDLE", 0, 0);
                return true;
            }
        };
        self.play_story(next, story);
        true
    }
}

fn near(point: Option<SpritePoint>, (x, y): SpritePoint, radius: f64) -> Option<SpritePoint> {
    point.filter(|&(px, py)| (px - x).hypot(py - y) <= radius)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::RECT;

    fn on_floor() -> Pet {
        let mut pet = Pet::new();
        pet.test = true;
        pet.bounds = RECT {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        };
        pet.settings.size = 1.0;
        pet.settings.sleep = false;
        pet.settings.gravity = true;
        pet.settings.roam = true;
        pet.refresh_bounds = i64::MAX;
        pet.x = 200.0;
        pet.y = pet.floor_y();
        pet.now = 10_000;
        pet.play("IDLE", 0, 0);
        pet
    }

    fn point(pet: &Pet, x: i32, y: i32) -> POINT {
        let x = if pet.facing < 0 { 79 - x } else { x };
        POINT {
            x: pet.x.round_ties_even() as i32 + pet.scaled(x),
            y: pet.y.round_ties_even() as i32 + pet.scaled(y),
        }
    }

    fn aim(pet: &mut Pet, x: i32, y: i32, samples: usize) {
        let point = point(pet, x, y);
        for _ in 0..samples {
            pet.now += 100;
            pet.observe_cursor(Some(point));
        }
    }

    fn finish_clip(pet: &mut Pet, tag: &str) {
        assert_eq!(pet.action, tag);
        let (first, last) = pet.clips[tag];
        for index in first..=last {
            assert_eq!(pet.frame, index);
            pet.now = pet.next;
            pet.move_with_stolen_cursor();
            pet.advance();
        }
    }

    #[test]
    fn impact_finishes_before_a_work_signal_takes_over() {
        let mut pet = on_floor();
        pet.protect_landing();
        pet.play("FAKE_DEATH", 0, 0);
        pet.signal_for_test();
        let start = pet.now;
        for _ in 0..5 {
            pet.now = pet.next;
            pet.tick();
            assert!(pet.landing && pet.action == "FAKE_DEATH");
        }
        assert_eq!(pet.now - start, 400);
        pet.tick();
        assert!(!pet.landing && pet.action == "LAPTOP");
    }

    #[test]
    fn hover_targets_follow_scale_and_facing_on_a_second_display() {
        for size in crate::menu::SIZES {
            for facing in [-1, 1] {
                let mut pet = on_floor();
                pet.settings.size = size;
                pet.dpi = 1.25;
                pet.facing = facing;
                pet.x = -720.0;
                pet.y = pet.floor_y();
                aim(&mut pet, 55, 40, 7);
                finish_clip(&mut pet, "BOOP");
                aim(&mut pet, 62, 25, 9);
                assert_eq!(pet.action, "HIGH_FIVE", "{size}x facing {facing}");
            }
        }
    }

    #[test]
    fn boop_holds_still_and_needs_an_exit_even_after_cooldown() {
        let mut pet = on_floor();
        aim(&mut pet, 53, 40, 4);
        aim(&mut pet, 57, 40, 5);
        assert_eq!(pet.action, "IDLE");
        aim(&mut pet, 57, 40, 2);
        finish_clip(&mut pet, "BOOP");
        pet.now += 3_000;
        aim(&mut pet, 55, 40, 10);
        assert_eq!(pet.action, "IDLE");
        pet.now += 100;
        pet.observe_cursor(None);
        aim(&mut pet, 55, 40, 7);
        assert_eq!(pet.action, "BOOP");
    }

    #[test]
    fn every_third_completed_boop_cleans_the_visor_in_place() {
        for (idle, boop, clean, nose_y) in [
            ("IDLE", "BOOP", "VISOR_CLEAN", 40),
            ("PERCH", "PERCH_BOOP", "PERCH_VISOR_CLEAN", 38),
        ] {
            let mut pet = on_floor();
            if idle == "PERCH" {
                pet.sit_for_test();
            }
            let leave_nose = |pet: &mut Pet| {
                pet.now += 3_000;
                pet.observe_cursor(None);
            };
            aim(&mut pet, 55, nose_y, 7);
            assert_eq!(pet.action, boop);
            pet.play("IDLE", 0, 0);
            leave_nose(&mut pet);
            pet.react("BOOP");
            finish_clip(&mut pet, boop);
            leave_nose(&mut pet);
            for _ in 0..2 {
                aim(&mut pet, 55, nose_y, 7);
                finish_clip(&mut pet, boop);
                assert_eq!(pet.action, idle);
                leave_nose(&mut pet);
            }
            aim(&mut pet, 55, nose_y, 7);
            finish_clip(&mut pet, boop);
            finish_clip(&mut pet, clean);
            assert_eq!(pet.action, idle);
            aim(&mut pet, 55, nose_y, 10);
            assert_eq!(pet.action, idle);
            leave_nose(&mut pet);
            aim(&mut pet, 55, nose_y, 7);
            finish_clip(&mut pet, boop);
            assert_eq!(pet.action, idle);
        }
    }

    #[test]
    fn phantom_itch_stays_on_the_floor_and_scratches_three_times() {
        let mut pet = on_floor();
        assert!(!pet.companion_idle());
        assert!(pet.behavior.companion.itch_due >= pet.now + 6 * MINUTE);
        pet.behavior.companion.itch_due = pet.now;
        pet.settings.gravity = false;
        pet.y -= 20.0;
        assert!(!pet.companion_idle());
        pet.y = pet.floor_y();
        assert!(pet.companion_idle());
        finish_clip(&mut pet, "ITCH_START");
        for _ in 0..3 {
            finish_clip(&mut pet, "ITCH_SCRATCH");
        }
        finish_clip(&mut pet, "ITCH_END");
        assert_eq!(pet.action, "IDLE");

        pet.behavior.companion.itch_due = pet.now;
        assert!(pet.companion_idle());
        pet.signal_for_test();
        pet.tick();
        assert_eq!(pet.action, "LAPTOP");

        let mut pet = on_floor();
        assert!(pet.preview_companion("ITCH_START"));
        assert!(pet.locked);
        finish_clip(&mut pet, "ITCH_START");
        for _ in 0..3 {
            finish_clip(&mut pet, "ITCH_SCRATCH");
        }
        finish_clip(&mut pet, "ITCH_END");
        assert!(!pet.locked && pet.action == "IDLE");
        assert_eq!(pet.behavior.companion.itch_due, 0);
    }

    #[test]
    fn print_screen_respects_settings_availability_and_pose() {
        let mut pet = on_floor();
        for block in [
            |pet: &mut Pet, on| pet.settings.print_screen = !on,
            |pet: &mut Pet, on| pet.settings.quiet = on,
            |pet: &mut Pet, on| pet.hidden = on,
            |pet: &mut Pet, on| pet.locked = on,
        ] {
            block(&mut pet, true);
            pet.print_screen_event();
            assert_eq!(pet.action, "IDLE");
            block(&mut pet, false);
        }
        pet.print_screen_event();
        finish_clip(&mut pet, "PHOTO");
        pet.print_screen_event();
        assert_eq!(pet.action, "IDLE");
        pet.now += 5_000;
        pet.sit_for_test();
        pet.print_screen_event();
        finish_clip(&mut pet, "PERCH_PHOTO");
        assert_eq!(pet.action, "PERCH");
    }

    #[test]
    fn mirrored_high_five_needs_standing_and_boops_work_seated() {
        let mut pet = on_floor();
        pet.facing = -1;
        aim(&mut pet, 62, 25, 8);
        assert_eq!(pet.action, "IDLE");
        aim(&mut pet, 62, 25, 1);
        finish_clip(&mut pet, "HIGH_FIVE");
        pet.now += 5_000;
        pet.observe_cursor(None);
        pet.sit_for_test();
        pet.facing = -1;
        aim(&mut pet, 62, 25, 10);
        assert_eq!(pet.action, "PERCH");
        aim(&mut pet, 55, 38, 7);
        finish_clip(&mut pet, "PERCH_BOOP");
        assert_eq!(pet.action, "PERCH");
    }

    #[test]
    fn usb_ignores_busy_and_quiet_and_shares_its_cooldown() {
        let mut pet = on_floor();
        pet.play("SIT", 0, 0);
        pet.usb_event(true);
        assert_eq!(pet.action, "SIT");
        pet.sit_for_test();
        pet.usb_event(true);
        finish_clip(&mut pet, "PERCH_USB_IN");
        pet.usb_event(false);
        assert_eq!(pet.action, "PERCH");
        pet.now = pet.behavior.companion.usb_after;
        pet.usb_event(false);
        finish_clip(&mut pet, "PERCH_USB_OUT");
        pet.now = pet.behavior.companion.usb_after;
        pet.start_quiet(crate::quiet::Length::Open);
        pet.usb_event(true);
        assert_eq!(pet.action, "PERCH");
    }

    #[test]
    fn steal_needs_room_and_a_fresh_approach_then_runs_two_loops() {
        let mut pet = on_floor();
        pet.x = 700.0;
        aim(&mut pet, 70, 42, 1);
        pet.seed = 0;
        aim(&mut pet, 64, 42, 1);
        assert_eq!(pet.action, "IDLE");
        assert_eq!(pet.seed, 0);

        pet.x = 200.0;
        aim(&mut pet, 70, 42, 1);
        aim(&mut pet, 64, 42, 1);
        let start_x = pet.x;
        finish_clip(&mut pet, "STEAL_POUNCE");
        finish_clip(&mut pet, "STEAL_RUN");
        assert_eq!(pet.x, start_x + 45.0);
        finish_clip(&mut pet, "STEAL_RUN");
        assert_eq!(pet.x, start_x + 90.0);
        assert!(pet.waiting_for_stolen_cursor());
        pet.now += 2_000;
        assert!(pet.waiting_for_stolen_cursor());
        assert!(!pet.waiting_for_stolen_cursor());
        finish_clip(&mut pet, "STEAL_CONFUSED");
        finish_clip(&mut pet, "STEAL_DROP");
        assert_eq!(pet.action, "IDLE");
        assert!(pet.behavior.companion.steal_after > pet.now);
    }

    #[test]
    fn hide_needs_an_uninterrupted_perch_and_ends_on_discovery_or_timeout() {
        let mut pet = on_floor();
        pet.sit_for_test();
        assert!(!pet.companion_idle());
        let due = pet.behavior.companion.hide_due.unwrap();
        assert!((45_000..=90_000).contains(&(due - pet.now)));
        pet.play("PERCH_EAR_TWITCH", 0, 0);
        assert_eq!(pet.behavior.companion.hide_due, Some(due));
        pet.companion_window_moved();
        assert!(pet.behavior.companion.hide_due.is_none());
        pet.play("PERCH", 0, 0);
        pet.behavior.companion.hide_due = Some(due);
        pet.now = due;
        assert!(pet.companion_idle());
        finish_clip(&mut pet, "HIDE_DOWN");
        aim(&mut pet, 27, 56, 3);
        assert_eq!(pet.action, "HIDE_EARS");
        aim(&mut pet, 27, 56, 1);
        finish_clip(&mut pet, "HIDE_FOUND");
        assert_eq!(pet.action, "PERCH");
        assert!(!pet.companion_idle());
        assert!(pet.behavior.companion.hide_due.is_none());

        pet.now = pet.behavior.companion.hide_after;
        pet.behavior.companion.hide_due = Some(pet.now);
        assert!(pet.companion_idle());
        finish_clip(&mut pet, "HIDE_DOWN");
        for _ in 0..6 {
            finish_clip(&mut pet, "HIDE_EARS");
        }
        finish_clip(&mut pet, "HIDE_PEEK");
        assert_eq!(pet.action, "PERCH");
    }

    #[test]
    fn fishing_catches_weighted_items_and_all_three_previews_finish_without_live_effects() {
        let mut pet = on_floor();
        for (draw, catch) in [
            (44, "FISH_RAM"),
            (45, "FISH_RGB"),
            (70, "FISH_CPU"),
            (85, "FISH_CABLE"),
            (95, "FISH_GOLD"),
        ] {
            assert_eq!(catch_at(draw), catch);
        }
        assert!(!pet.companion_idle());
        let due = pet.behavior.companion.fish_due;
        assert!((8 * MINUTE..=15 * MINUTE).contains(&(due - pet.now)));
        pet.now = due;
        assert!(pet.companion_idle());
        finish_clip(&mut pet, "FISH_CAST");
        pet.start_quiet(crate::quiet::Length::Open);
        assert_eq!(pet.action, "IDLE");
        pet.end_quiet();

        let x = pet.x;
        assert!(pet.preview_companion("STEAL_POUNCE"));
        assert!(pet.locked);
        for tag in [
            "STEAL_POUNCE",
            "STEAL_RUN",
            "STEAL_RUN",
            "STEAL_CONFUSED",
            "STEAL_DROP",
        ] {
            finish_clip(&mut pet, tag);
        }
        assert_eq!(
            (pet.action, pet.x, pet.behavior.companion.steal_after),
            ("IDLE", x, 0)
        );
        assert!(!pet.locked);

        assert!(pet.preview_companion("FISH_CAST"));
        for tag in [
            "FISH_CAST",
            "FISH_WAIT",
            "FISH_WAIT",
            "FISH_BITE",
            "FISH_PULL",
        ] {
            finish_clip(&mut pet, tag);
        }
        assert!(matches!(
            pet.action,
            "FISH_RAM" | "FISH_RGB" | "FISH_CPU" | "FISH_CABLE" | "FISH_GOLD"
        ));
        let catch = pet.action;
        finish_clip(&mut pet, catch);
        assert_eq!(pet.behavior.companion.fish_due, 0);
        assert!(!pet.locked);

        pet.sit_for_test();
        assert!(pet.preview_companion("HIDE_DOWN"));
        for tag in ["HIDE_DOWN", "HIDE_EARS", "HIDE_PEEK"] {
            finish_clip(&mut pet, tag);
        }
        assert_eq!(
            (pet.action, pet.behavior.companion.hide_after),
            ("PERCH", 0)
        );
        assert!(!pet.locked);
    }

    #[test]
    fn held_companion_previews_give_way_to_pickup_and_signals() {
        let mut pet = on_floor();
        assert!(pet.preview_companion("FISH_CAST"));
        pet.begin_pickup();
        assert_eq!((pet.action, pet.return_pose), ("PICKUP", "IDLE"));
        assert!(!pet.locked && !pet.companion_story_running());

        let mut pet = on_floor();
        assert!(pet.preview_companion("STEAL_POUNCE"));
        pet.signal_for_test();
        pet.check_companion_priority();
        assert!(!pet.locked && !pet.companion_story_running());
        pet.tick_automatic(|| 0, || 12);
        assert_eq!(pet.action, "LAPTOP");
    }

    #[test]
    fn companion_sheet_timing() {
        let pet = Pet::new();
        for (tag, count, duration) in [
            ("BOOP", 10, 900),
            ("PERCH_BOOP", 10, 900),
            ("HIGH_FIVE", 14, 1_200),
            ("USB_IN", 12, 1_260),
            ("USB_OUT", 12, 1_260),
            ("PERCH_USB_IN", 12, 1_260),
            ("PERCH_USB_OUT", 12, 1_260),
            ("FAKE_DEATH", 24, 4_500),
            ("STEAL_POUNCE", 8, 750),
            ("STEAL_RUN", 8, 600),
            ("STEAL_CONFUSED", 8, 1_670),
            ("STEAL_DROP", 10, 1_280),
            ("HIDE_DOWN", 9, 1_030),
            ("HIDE_EARS", 8, 2_000),
            ("HIDE_FOUND", 12, 1_360),
            ("HIDE_PEEK", 10, 1_820),
            ("FISH_CAST", 12, 1_350),
            ("FISH_WAIT", 8, 2_490),
            ("FISH_BITE", 6, 640),
            ("FISH_PULL", 8, 1_010),
            ("FISH_RAM", 14, 2_440),
            ("FISH_RGB", 14, 2_440),
            ("FISH_CPU", 14, 2_440),
            ("FISH_CABLE", 14, 2_440),
            ("FISH_GOLD", 14, 2_440),
            ("VISOR_CLEAN", 30, 5_000),
            ("PERCH_VISOR_CLEAN", 30, 5_000),
            ("EAR_FIX", 20, 2_500),
            ("PERCH_EAR_FIX", 20, 2_500),
            ("PHOTO", 22, 3_000),
            ("PERCH_PHOTO", 22, 3_000),
            ("ITCH_START", 8, 1_130),
            ("ITCH_SCRATCH", 4, 350),
            ("ITCH_END", 6, 1_010),
        ] {
            let (first, last) = pet.clips[tag];
            assert_eq!(
                (last + 1 - first, pet.clip_ms(tag)),
                (count, duration),
                "{tag}"
            );
        }
    }
}
