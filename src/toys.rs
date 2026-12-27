use super::*;

#[derive(PartialEq, Debug)]
enum Phase {
    Bounce,
    Chase,
    Carry,
    Drop,
}

pub struct Fetch {
    phase: Phase,
    origin: f64,
    x: f64,
    y: f64,
    vx: f64,
    vy: f64,
    until: i64,
    area: [i32; 5],
}

impl Pet {
    fn play_area(&self) -> [i32; 5] {
        let r = self.bounds;
        [r.left, r.top, r.right, r.bottom, self.w()]
    }

    pub fn fetch_blocker(&self) -> Option<&'static str> {
        if self.locked {
            Some("Fetch requires Automatic")
        } else if !self.settings.roam || !self.physics_enabled() {
            Some("Enable Roam and gravity for Fetch")
        } else if self.hidden
            || self.pressed
            || self.flying
            || self.landing
            || self.perched()
            || self.climbing()
            || (self.floor_y() - self.y).abs() > 0.1
        {
            Some("Fetch requires standing on the floor")
        } else if self.bounds.right - self.bounds.left < 2 * self.w()
            || self.bounds.bottom - self.bounds.top < self.h()
        {
            Some("More desktop space needed for Fetch")
        } else if self.signal_pending()
            || !(matches!(self.action, "IDLE" | "WALK")
                || crate::details::is_standing_one_shot(self.action))
        {
            Some("Fetch available when idle")
        } else {
            None
        }
    }

    pub fn start_fetch(&mut self) {
        if self.fetch.is_some() || self.fetch_blocker().is_some() {
            return;
        }
        self.suspend_cursor_awareness();
        self.play("IDLE", 0, 0);
        self.facing =
            if self.x * 2. + self.w() as f64 > self.bounds.left as f64 + self.bounds.right as f64 {
                -1
            } else {
                1
            };
        let (x, y) = self.muzzle();
        self.fetch = Some(Fetch {
            phase: Phase::Bounce,
            origin: self.x,
            x,
            y,
            vx: self.facing as f64 * self.scale() * 145.,
            vy: -130. * self.scale(),
            until: self.now + 15000,
            area: self.play_area(),
        });
    }

    fn muzzle(&self) -> (f64, f64) {
        (
            self.x + self.scaled(if self.facing > 0 { 56 } else { 23 }) as f64,
            self.y + self.scaled(47) as f64,
        )
    }

    pub fn stop_fetch(&mut self) {
        if self.fetch.take().is_some() && !self.locked && self.action == "WALK" {
            self.play("IDLE", 0, 0);
        }
    }

    pub fn ball_position(&self) -> Option<(i32, i32)> {
        let b = self.fetch.as_ref()?;
        Some((
            b.x.round() as i32 - self.scaled(40),
            b.y.round() as i32 - self.scaled(34),
        ))
    }

    // Called only after automatic work, typing, music and rest have been considered.
    pub fn tick_fetch(&mut self, elapsed: i64) {
        let Some(mut b) = self.fetch.take() else {
            return;
        };
        if self.now >= b.until || b.area != self.play_area() || self.fetch_blocker().is_some() {
            self.fetch = Some(b);
            self.stop_fetch();
            return;
        }
        let s = self.scale();
        let dt = elapsed.clamp(0, 75) as f64 / 1000.;
        let floor = self.bounds.bottom as f64 - 6. * s;
        let left = self.bounds.left as f64 + 6. * s;
        let right = self.bounds.right as f64 - 6. * s;
        match b.phase {
            Phase::Bounce | Phase::Drop => {
                b.x += b.vx * dt;
                if b.x < left || b.x > right {
                    b.x = b.x.clamp(left, right);
                    b.vx *= -0.6;
                }
                b.vy += 420. * s * dt;
                b.y += b.vy * dt;
                let top = self.bounds.top as f64 + 6. * s;
                if b.y < top {
                    b.y = top;
                    b.vy = b.vy.abs() * 0.5;
                }
                if b.y >= floor {
                    b.y = floor;
                    b.vy *= -0.38;
                    b.vx *= 0.65;
                    if b.vy.abs() < 32. * s {
                        if b.phase == Phase::Drop {
                            self.completed_play();
                            self.play("IDLE", 0, 0);
                            return;
                        }
                        b.phase = Phase::Chase;
                        self.dir = if b.x > self.x + 40. * s { 1 } else { -1 };
                        self.play("WALK", 0, 0);
                    }
                }
            }
            Phase::Chase | Phase::Carry => {
                let target = if b.phase == Phase::Chase {
                    (b.x - if self.dir > 0 { 56. * s } else { 23. * s }).clamp(
                        self.bounds.left as f64,
                        (self.bounds.right - self.w()) as f64,
                    )
                } else {
                    b.origin
                };
                let step = 70. * s * dt;
                self.x += (target - self.x).clamp(-step, step);
                if (target - self.x).abs() < 0.01 {
                    self.x = target;
                    if b.phase == Phase::Chase {
                        b.phase = Phase::Carry;
                        self.dir = if b.origin > self.x { 1 } else { -1 };
                        self.facing = self.dir;
                    } else {
                        b.phase = Phase::Drop;
                        b.vx = 0.;
                        b.vy = 0.;
                        self.play("IDLE", 0, 0);
                    }
                }
                if b.phase != Phase::Chase {
                    (b.x, b.y) = self.muzzle();
                }
            }
        }
        self.fetch = Some(b);
        if self.now >= self.next {
            self.advance();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ready(x: f64, dpi: f64) -> Pet {
        let mut p = Pet::new();
        p.bounds = RECT {
            left: -1920,
            right: 0,
            top: 0,
            bottom: 900,
        };
        p.dpi = dpi;
        p.x = x;
        p.y = p.floor_y();
        p.start_fetch();
        assert!(p.fetch.is_some());
        p
    }
    #[test]
    fn fetch_returns_on_both_sides() {
        for (x, dpi) in [(-1920., 1.5), (-240., 1.)] {
            let mut p = ready(x, dpi);
            let mut carried = false;
            for _ in 0..180 {
                p.now += 75;
                p.tick_fetch(75);
                let Some(b) = &p.fetch else { break };
                assert!(b.x < 0. && b.x >= -1920. && b.y < 900. && b.y >= 0.);
                carried |= b.phase == Phase::Carry;
            }
            assert!(carried && p.fetch.is_none());
            assert_eq!(p.x, x);
            assert_eq!(p.action, "IDLE");
        }
    }
    #[test]
    fn play_yields_to_input_and_work() {
        for action in ["PAT", "LAPTOP", "MUSIC_DJ", "SIT", "AGENT_TYPE", "PICKUP"] {
            let mut p = ready(-700., 1.);
            p.play(action, 0, 0);
            assert!(p.fetch.is_none());
            assert_eq!(p.action, action);
        }
        let mut p = ready(-900., 1.);
        p.press(-850, 800);
        assert!(p.fetch.is_none());
        let mut p = ready(-900., 1.);
        p.settings.sleep = false;
        p.test = true;
        p.refresh_bounds = i64::MAX;
        let initial = p.ball_position();
        p.start_fetch();
        p.menu_opened();
        p.now = 400;
        p.tick();
        assert_eq!(p.ball_position(), initial);
        p.menu_open = false;
        p.music_playing = true;
        p.now += 40;
        p.tick();
        assert!(p.fetch.is_none());
        assert_eq!(p.action, "MUSIC_DJ");
    }

    #[test]
    fn fetch_interrupts_cleanly() {
        for phase in [Phase::Bounce, Phase::Chase, Phase::Carry, Phase::Drop] {
            let mut p = ready(-1000., 1.);
            p.fetch.as_mut().unwrap().phase = phase;
            p.stop_fetch();
            assert!(p.ball_position().is_none());
        }
        let mut p = ready(-800., 1.);
        p.bounds.right = -5;
        p.tick_fetch(40);
        assert!(p.fetch.is_none());
        p.start_fetch();
        p.now = 15001;
        p.tick_fetch(40);
        assert!(p.fetch.is_none());
        p.bounds.right = p.bounds.left + p.w();
        p.start_fetch();
        assert!(p.fetch.is_none());
    }
}
