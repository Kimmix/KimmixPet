use super::*;

const SCAN_INTERVAL: i64 = 150;

#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

impl Side {
    fn direction(self) -> i32 {
        match self {
            Self::Left => 1,
            Self::Right => -1,
        }
    }

    fn corner(self, rect: RECT) -> POINT {
        POINT {
            x: match self {
                Self::Left => rect.left,
                Self::Right => rect.right,
            },
            y: rect.top,
        }
    }

    fn paw_x(self) -> i32 {
        match self {
            Self::Left => 56,
            Self::Right => 23,
        }
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Approach,
    Grip(f64),
    Climb(f64),
    PullUp,
}

impl Phase {
    fn action(self) -> &'static str {
        match self {
            Self::Approach => "WALK",
            Self::Grip(_) | Self::Climb(_) => "CLIMB",
            Self::PullUp => "PULL_UP",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Climb {
    window: HWND,
    process: u32,
    display: HMONITOR,
    side: Side,
    corner: POINT,
    phase: Phase,
    desktop: (f64, f64),
}

struct Layout {
    top_grip: (f64, f64),
    seat: POINT,
    fraction: f64,
}

impl Layout {
    fn position(&self, progress: f64) -> (f64, f64) {
        (
            self.top_grip.0 + (f64::from(self.seat.x) - self.top_grip.0) * progress,
            self.top_grip.1 + (f64::from(self.seat.y) - self.top_grip.1) * progress,
        )
    }
}

fn display(point: POINT) -> HMONITOR {
    unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONULL) }
}

fn sweep(from: (f64, f64), to: (f64, f64), width: i32, height: i32) -> RECT {
    RECT {
        left: from.0.min(to.0).floor() as i32,
        top: from.1.min(to.1).floor() as i32,
        right: from.0.max(to.0).ceil() as i32 + width,
        bottom: from.1.max(to.1).ceil() as i32 + height,
    }
}

fn inside(rect: RECT, bounds: RECT) -> bool {
    rect.left >= bounds.left
        && rect.top >= bounds.top
        && rect.right <= bounds.right
        && rect.bottom <= bounds.bottom
}

fn overlaps(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

impl Pet {
    /// Puts him part way through a climb of a window that does not exist.
    #[cfg(test)]
    pub(crate) fn climb_for_test(&mut self) {
        self.physics.climb = Some(Climb {
            window: std::ptr::dangling_mut(),
            process: 0,
            display: std::ptr::null_mut(),
            side: Side::Left,
            corner: Default::default(),
            phase: Phase::PullUp,
            desktop: (self.x, self.y),
        });
    }

    pub fn climbing(&self) -> bool {
        self.physics.climb.is_some()
    }

    /// Still walking up to the window, before he has gripped it.
    pub fn approaching_climb(&self) -> bool {
        matches!(
            self.physics.climb,
            Some(Climb {
                phase: Phase::Approach,
                ..
            })
        )
    }

    pub fn climb_desktop_position(&self) -> Option<(f64, f64)> {
        self.physics.climb.map(|climb| climb.desktop)
    }

    pub fn clear_climb(&mut self) {
        self.physics.climb = None;
    }

    pub fn cancel_climb(&mut self) {
        let Some(climb) = self.physics.climb.take() else {
            return;
        };
        if !self.physics_enabled() {
            (self.x, self.y) = climb.desktop;
        }
        self.place();
        if self.physics_enabled() && self.y < self.floor_y() - 0.01 {
            self.launch_toward(0.0, 0.0, false, climb.window, null_mut());
        } else {
            self.y = self.floor_y();
            self.play("IDLE", 0, 0);
        }
        self.dirty = true;
    }

    pub fn try_window_climb(&mut self) -> bool {
        if !self.settings.window_climbing
            || !self.can_window_jump()
            || self.climbing()
            || self.perched()
            || self.y != self.floor_y()
            || !self.clips.contains_key("CLIMB")
            || !self.clips.contains_key("PULL_UP")
        {
            return false;
        }
        self.scan_climb_windows();
        self.climb_from_scan()
    }

    fn scan_climb_windows(&mut self) {
        self.scan_platforms();
        self.physics.scan_due = self.now + SCAN_INTERVAL;
    }

    fn climb_layout(&self, rect: RECT, side: Side) -> Option<Layout> {
        let corner = side.corner(rect);
        let center = corner.x + side.direction() * self.scaled(24);
        let fraction = f64::from(center - rect.left) / f64::from(rect.right - rect.left);
        let seat = self.seat(rect, fraction)?;
        // Keeping the usual perch margin also keeps the pull-up distance fixed.
        if seat.x + self.w() / 2 != center {
            return None;
        }
        Some(Layout {
            top_grip: (
                f64::from(corner.x - self.scaled(side.paw_x())),
                f64::from(corner.y - self.scaled(40)),
            ),
            seat,
            fraction,
        })
    }

    fn climb_path_clear(&self, layout: &Layout, phase: Phase, front: &[(HWND, RECT)]) -> bool {
        let clear = |from, to| {
            let area = sweep(from, to, self.w(), self.h());
            inside(area, self.bounds) && !front.iter().any(|&(_, rect)| overlaps(area, rect))
        };
        let grip = match phase {
            Phase::Approach => {
                let grip = (layout.top_grip.0, self.floor_y());
                if !clear((self.x, self.floor_y()), grip) {
                    return false;
                }
                grip
            }
            Phase::Grip(offset) | Phase::Climb(offset) => {
                (layout.top_grip.0, layout.top_grip.1 + offset)
            }
            Phase::PullUp => layout.top_grip,
        };
        clear(grip, layout.top_grip) && clear(layout.top_grip, layout.position(1.0))
    }

    fn climb_from_scan(&mut self) -> bool {
        let here = display(POINT {
            x: self.x as i32 + self.w() / 2,
            y: self.y as i32 + self.h() / 2,
        });
        let mut best = None;
        let mut nearest = f64::INFINITY;
        for (i, &(window, rect)) in self.physics.platforms.iter().enumerate() {
            if unsafe { IsZoomed(window) } != 0 {
                continue;
            }
            for side in [Side::Left, Side::Right] {
                let corner = side.corner(rect);
                if here.is_null() || display(corner) != here {
                    continue;
                }
                let Some(layout) = self.climb_layout(rect, side) else {
                    continue;
                };
                let rise = self.floor_y() - layout.top_grip.1;
                let distance = (layout.top_grip.0 - self.x) * f64::from(side.direction());
                let score = distance + rise * 0.5;
                if !(0.0..=f64::from(self.scaled(120))).contains(&distance)
                    || !(f64::from(self.scaled(12))..=f64::from(self.scaled(220))).contains(&rise)
                    || f64::from(corner.y) + rise >= f64::from(rect.bottom)
                    || score >= nearest
                    || !self.climb_path_clear(
                        &layout,
                        Phase::Approach,
                        &self.physics.platforms[..i],
                    )
                {
                    continue;
                }
                let process = process_id(window);
                if process != 0 {
                    nearest = score;
                    best = Some(Climb {
                        window,
                        process,
                        display: here,
                        side,
                        corner,
                        phase: Phase::Approach,
                        desktop: (self.x, self.y),
                    });
                }
            }
        }
        let Some(climb) = best else {
            return false;
        };
        self.physics.climb = Some(climb);
        self.play("WALK", 0, 0);
        self.dir = climb.side.direction();
        self.facing = self.dir;
        true
    }

    fn follow_climb(&mut self, climb: &mut Climb) -> Option<Layout> {
        if self.action != climb.phase.action()
            || !self.settings.window_climbing
            || !self.can_window_jump()
            || process_id(climb.window) != climb.process
        {
            return None;
        }
        let rect = self.perch_frame(climb.window)?;
        let corner = climb.side.corner(rect);
        if display(corner) != climb.display
            || (corner.x - climb.corner.x).abs() > self.scaled(30)
            || (corner.y - climb.corner.y).abs() > self.scaled(30)
        {
            return None;
        }
        self.bounds = work_area(corner.x, corner.y)?;
        let dpi = self.display_factor(corner.x, corner.y);
        if self.dpi != dpi {
            self.rescale(self.settings.size, dpi);
        }
        let layout = self.climb_layout(rect, climb.side)?;
        let grip_offset = match climb.phase {
            Phase::Approach => {
                let rise = self.floor_y() - layout.top_grip.1;
                if rise > f64::from(self.scaled(220))
                    || (self.x - layout.top_grip.0).abs() > f64::from(self.scaled(120))
                {
                    return None;
                }
                rise
            }
            Phase::Grip(offset) | Phase::Climb(offset) => offset,
            Phase::PullUp => 0.0,
        };
        if grip_offset < 0.0 || f64::from(corner.y) + grip_offset >= f64::from(rect.bottom) {
            return None;
        }
        let ending = matches!(climb.phase, Phase::PullUp)
            && self.frame == self.clips["PULL_UP"].1
            && self.now >= self.next;
        if self.now >= self.physics.scan_due || ending {
            self.scan_climb_windows();
        }
        let target = self
            .physics
            .platforms
            .iter()
            .position(|&(id, _)| id == climb.window)?;
        climb.corner = corner;
        self.climb_path_clear(&layout, climb.phase, &self.physics.platforms[..target])
            .then_some(layout)
    }

    pub fn tick_climb(&mut self, elapsed: i64) {
        let Some(mut climb) = self.physics.climb else {
            return;
        };
        let Some(layout) = self.follow_climb(&mut climb) else {
            self.cancel_climb();
            return;
        };
        let elapsed = elapsed as f64;
        match climb.phase {
            Phase::Approach => {
                let dx = layout.top_grip.0 - self.x;
                let step = elapsed * 0.033 * self.scale();
                self.y = self.floor_y();
                if dx.abs() <= step {
                    self.x = layout.top_grip.0;
                    climb.phase = Phase::Grip(self.y - layout.top_grip.1);
                    self.play("CLIMB", 0, 0);
                } else {
                    self.x += step * dx.signum();
                    if self.now >= self.next {
                        self.advance();
                    }
                }
            }
            Phase::Grip(offset) => {
                (self.x, self.y) = (layout.top_grip.0, layout.top_grip.1 + offset);
                if self.now >= self.next {
                    climb.phase = Phase::Climb(offset);
                    self.advance();
                }
            }
            Phase::Climb(offset) => {
                let remaining = (offset - elapsed * 0.060 * self.scale()).max(0.0);
                (self.x, self.y) = (layout.top_grip.0, layout.top_grip.1 + remaining);
                if remaining == 0.0 {
                    climb.phase = Phase::PullUp;
                    self.play("PULL_UP", 0, 0);
                } else {
                    climb.phase = Phase::Climb(remaining);
                    if self.now >= self.next {
                        self.advance();
                    }
                }
            }
            Phase::PullUp => {
                let (first, last) = self.clips["PULL_UP"];
                if self.now >= self.next {
                    if self.frame == last {
                        if self.attach(climb.window, layout.fraction, false) {
                            (self.desk_x, self.desk_y) = climb.desktop;
                            self.clear_climb();
                            self.dirty = true;
                        } else {
                            self.cancel_climb();
                        }
                        return;
                    }
                    self.show_frame(self.frame + 1);
                }
                let progress = (self.frame - first) as f64 / (last - first) as f64;
                (self.x, self.y) = layout.position(progress);
            }
        }
        self.physics.climb = Some(climb);
    }

    pub(super) fn check_climbing(&mut self) -> Result<(), String> {
        require(
            self.clips.contains_key("CLIMB") && self.clips.contains_key("PULL_UP"),
            "climb animations",
        )?;
        let work = work_area(0, 0).ok_or("Monitor information")?;
        self.settings.size = 1.0;
        self.dpi = 1.0;
        self.bounds = work;
        self.settings.gravity = true;
        self.settings.platforms = true;
        self.settings.window_jumps = true;
        self.settings.window_climbing = true;
        self.settings.roam = true;
        let left = work.left + 210;
        let top = work.bottom - 190;
        let width = 260;
        let height = 190;

        for side in [Side::Left, Side::Right] {
            let probe = PhysicsProbe::new(left, top, width, height)?;
            self.start_test_climb(probe.hwnd, side)?;
            let desktop = self.climb_desktop_position();
            self.step_test_climb_until(|phase| matches!(phase, Phase::Climb(_)))?;
            // Allow enough vertical clearance to follow the probe and grow in place.
            for _ in 0..32 {
                self.now += 16;
                self.tick_climb(16);
            }
            let paw_y = self.y + f64::from(self.scaled(40));
            probe.move_to(left + 10, top + 5, width + 5, height);
            self.dpi = 1.25;
            self.tick_climb(0);
            let rect = self.perch_frame(probe.hwnd).ok_or("Moved climb ledge")?;
            require(
                self.climbing()
                    && self.x + f64::from(self.scaled(side.paw_x()))
                        == f64::from(side.corner(rect).x)
                    && self.y + f64::from(self.scaled(40)) == paw_y + 5.0,
                "climb anchor follows resize, motion and DPI changes",
            )?;
            self.step_test_climb_until(|phase| matches!(phase, Phase::PullUp))?;
            for _ in 0..60 {
                if !self.climbing() {
                    break;
                }
                self.now += 16;
                self.tick_climb(16);
            }
            require(
                !self.climbing()
                    && self.physics.perch == probe.hwnd
                    && self.action == "PERCH"
                    && desktop == Some((self.desk_x, self.desk_y)),
                "climb transfers into the seat on either side",
            )?;
            self.detach(false);
            self.dpi = 1.0;
        }

        for phase in [
            Phase::Approach,
            Phase::Grip(0.0),
            Phase::Climb(0.0),
            Phase::PullUp,
        ] {
            let probe = PhysicsProbe::new(left, top, width, height)?;
            self.start_test_climb(probe.hwnd, Side::Left)?;
            self.step_test_climb_until(|current| {
                std::mem::discriminant(&current) == std::mem::discriminant(&phase)
            })?;
            let airborne = self.y < self.floor_y() - 0.01;
            drop(probe);
            self.tick_climb(16);
            require(
                !self.climbing()
                    && self.flying == airborne
                    && self.action != "CLIMB"
                    && self.action != "PULL_UP",
                "lost climbing target releases immediately",
            )?;
        }

        let probe = PhysicsProbe::new(left, top, width, height)?;
        self.start_test_climb(probe.hwnd, Side::Left)?;
        let desktop = self.climb_desktop_position();
        self.step_test_climb_until(|phase| matches!(phase, Phase::PullUp))?;
        self.toggle_gravity();
        self.tick_climb(0);
        require(
            !self.climbing()
                && !self.flying
                && self.action == "IDLE"
                && desktop == Some((self.x, self.y)),
            "gravity opt-out safely restores the desktop position",
        )
    }

    fn start_test_climb(&mut self, id: HWND, side: Side) -> Result<(), String> {
        let rect = self.perch_frame(id).ok_or("Climb ledge")?;
        self.flying = false;
        self.x = f64::from(side.corner(rect).x - self.scaled(side.paw_x()) - side.direction() * 40);
        self.y = self.floor_y();
        self.scan_climb_windows();
        self.physics.platforms.retain(|&(window, _)| window == id);
        self.physics.scan_due = i64::MAX;
        require(self.climb_from_scan(), "select test climb")
    }

    fn step_test_climb_until(&mut self, reached: impl Fn(Phase) -> bool) -> Result<(), String> {
        for _ in 0..300 {
            let Some(climb) = self.physics.climb else {
                break;
            };
            if reached(climb.phase) {
                return Ok(());
            }
            self.now += 16;
            self.tick_climb(16);
        }
        require(false, "climb reaches requested phase")
    }
}

#[test]
fn a_close_pointer_stops_the_approach_but_not_a_climb() {
    for phase in [Phase::Approach, Phase::Grip(40.0)] {
        let mut pet = Pet::new();
        pet.test = true;
        pet.now = 10_000;
        pet.x = f64::from(pet.bounds.left + 300);
        pet.y = pet.floor_y();
        pet.physics.climb = Some(Climb {
            window: null_mut(),
            process: 0,
            display: null_mut(),
            side: Side::Left,
            corner: POINT { x: 0, y: 0 },
            phase,
            desktop: (pet.x, pet.y),
        });
        pet.play(phase.action(), 0, 0);
        let near = POINT {
            x: pet.x as i32 + pet.w() * 3 / 2,
            y: pet.y as i32 + pet.h() * 28 / 68,
        };
        let approach = matches!(phase, Phase::Approach);
        assert_eq!(pet.approaching_climb(), approach);
        assert_eq!(pet.observe_cursor(Some(near)), approach);
        assert_eq!(pet.climbing(), !approach);
        assert_eq!(pet.action, if approach { "IDLE" } else { "CLIMB" });
        assert_eq!((pet.y, pet.flying), (pet.floor_y(), false));
    }
}

#[test]
fn climb_needs_clear_approach_side_and_seat() {
    let mut pet = Pet::new();
    pet.settings.size = 1.0;
    pet.dpi = 2.0;
    pet.bounds = RECT {
        left: -700,
        top: -430,
        right: -100,
        bottom: 200,
    };
    pet.x = -490.0;
    let layout = Layout {
        top_grip: (-346.0, -160.0),
        seat: POINT { x: -266, y: -200 },
        fraction: 0.2,
    };
    assert_eq!(layout.position(0.0), (-346.0, -160.0));
    assert_eq!(layout.position(0.25), (-326.0, -170.0));
    assert_eq!(layout.position(1.0), (-266.0, -200.0));
    assert!(pet.climb_path_clear(&layout, Phase::Approach, &[]));
    for (left, top) in [(-500, 100), (-340, 0), (-125, -195)] {
        let blocker = RECT {
            left,
            top,
            right: left + 20,
            bottom: top + 20,
        };
        assert!(!pet.climb_path_clear(&layout, Phase::Approach, &[(null_mut(), blocker)]));
    }
    pet.bounds.left = -480;
    assert!(!pet.climb_path_clear(&layout, Phase::Approach, &[]));
}
