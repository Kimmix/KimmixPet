use super::*;
use physics::PhysicsProbe;
impl Pet {
    pub unsafe fn check(&mut self) -> Result<(), String> {
        for (size, w, h) in [
            (1.25, 100, 85),
            (1.5, 120, 102),
            (1.75, 140, 119),
            (3., 240, 204),
        ] {
            self.settings.size = size;
            if (self.w(), self.h()) != (w, h) {
                return Err("Scale mismatch".into());
            }
        }
        let encoded = serde_json::to_value(&self.settings).unwrap();
        if encoded["Quiet"] != false
            || encoded["Gravity"] != false
            || serde_json::from_value::<Settings>(encoded).unwrap().size != 3.
        {
            return Err("Settings mismatch".into());
        }
        self.settings.typing = false;
        self.keyboard(self.wants_keys());
        if !self.keys {
            return Err("Print Screen registration without typing".into());
        }
        self.settings.print_screen = false;
        self.keyboard(self.wants_keys());
        if self.keys {
            return Err("Keyboard kept with both reactions off".into());
        }
        self.settings.typing = true;
        self.keyboard(self.wants_keys());
        self.settings.print_screen = true;
        if !self.keys {
            return Err("Keyboard registration".into());
        }
        self.start_quiet(crate::quiet::Length::HalfHour);
        self.keyboard(self.wants_keys());
        if self.keys {
            return Err("Keyboard kept in quiet mode".into());
        }
        self.now += 30 * 60_000;
        self.keyboard(self.wants_keys());
        if !self.keys {
            return Err("Keyboard after quiet mode".into());
        }
        self.end_quiet();
        self.now = 0;
        self.check_behavior()?;
        audio::check_audio()?;
        self.check_physics()?;
        let r = monitor(0, 0).ok_or("Monitor information")?.rcMonitor;
        let probe = PhysicsProbe::new(r.left, r.top, r.right - r.left, r.bottom - r.top)?;
        self.protect_landing();
        self.play("SIT_D", 1600, 3);
        self.screen(true);
        self.play("STAND_D", 0, 0);
        self.screen(true);
        self.play("IDLE", 0, 0);
        self.screen(true);
        if self.hidden || self.landing || self.visible_until <= self.now {
            return Err("Landing protection".into());
        }
        self.now = self.visible_until + 500;
        self.screen(false);
        if self.hidden {
            return Err("Transient fullscreen".into());
        }
        self.now += 500;
        self.screen(false);
        if !self.hidden || self.keys {
            return Err("Fullscreen pause".into());
        }
        drop(probe);
        self.settings.hide_fullscreen = false;
        self.screen(true);
        if self.hidden || !self.keys {
            return Err("Fullscreen restore".into());
        }
        Ok(())
    }
    pub unsafe fn visible_drop(
        &mut self,
        renderer: &mut render::Renderer,
        soft: bool,
        seat: bool,
    ) -> Result<(), String> {
        self.settings = Settings {
            size: 1.75,
            platforms: seat,
            throwing: false,
            roam: false,
            sleep: false,
            ..Default::default()
        };
        let area = self.bounds;
        self.x = ((area.left + area.right - self.w()) / 2) as f64;
        self.y = if soft {
            self.floor_y() - 75.
        } else {
            (area.top + 80) as f64
        };
        self.place();
        let ledge = if seat {
            Some(PhysicsProbe::new(
                self.x as i32 - 100,
                self.y as i32 + self.h() + 175,
                400,
                140,
            )?)
        } else {
            None
        };
        let expected = if seat { "PERCH" } else { "IDLE" };
        self.pressed = true;
        self.begin_pickup();
        renderer.draw(self)?;
        ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        let start = Instant::now();
        let mut first = None;
        let mut samples = 0;
        let mut streak = 0;
        loop {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            self.now = start.elapsed().as_millis() as i64;
            if self.now >= 300 && self.drag {
                self.pressed = false;
                self.end_pickup(0, 0);
                if let Some(probe) = &ledge {
                    self.limit_drop_target(probe.hwnd)
                }
            }
            self.screen(false);
            self.tick();
            renderer.draw(self)?;
            if !self.drag {
                let visible = IsWindowVisible(self.hwnd) != 0
                    && (24..56).step_by(6).any(|x| {
                        (26..64).step_by(5).any(|y| {
                            WindowFromPoint(POINT {
                                x: self.x.round() as i32 + self.scaled(x),
                                y: self.y.round() as i32 + self.scaled(y),
                            }) == self.hwnd
                        })
                    });
                streak = if visible { 0 } else { streak + 1 };
                if streak >= 2 {
                    return Err(format!("Missing sprite during {}", self.action));
                }
                if !self.flying {
                    samples += 1;
                    if !red_pixels(self) {
                        return Err(format!("Missing red pixels during {}", self.action));
                    }
                }
                if self.action == expected
                    && self.now - *first.get_or_insert(self.now) >= if seat { 2100 } else { 1050 }
                    && samples > 15
                {
                    return Ok(());
                }
            }
            if self.now > 10000 {
                return Err(format!("Drop timeout at {}", self.action));
            }
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
    }
}
// Sample just the sprite rectangle in memory, never persist screen contents.
unsafe fn red_pixels(p: &Pet) -> bool {
    let screen = GetDC(null_mut());
    let dc = CreateCompatibleDC(screen);
    let (w, h) = (p.w(), p.h());
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as _,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits = null_mut();
    let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    let old = SelectObject(dc, bitmap);
    let ok = !bits.is_null()
        && BitBlt(
            dc,
            0,
            0,
            w,
            h,
            screen,
            p.x as i32,
            p.y as i32,
            SRCCOPY | CAPTUREBLT,
        ) != 0;
    GdiFlush();
    let found = ok
        && std::slice::from_raw_parts(bits.cast::<u32>(), (w * h) as usize)
            .iter()
            .filter(|&&c| {
                let r = (c >> 16) & 255;
                r > 155 && r > ((c >> 8) & 255) + 55 && r > (c & 255) + 35
            })
            .take(24)
            .count()
            == 24;
    SelectObject(dc, old);
    DeleteObject(bitmap);
    DeleteDC(dc);
    ReleaseDC(null_mut(), screen);
    found
}
#[test]
fn clips_and_audio() {
    let p = Pet::new();
    p.check_behavior().unwrap();
    audio::check_audio().unwrap()
}
#[test]
fn settings_use_defaults_for_missing_fields() {
    let s: Settings =
        serde_json::from_str(r#"{"Size":1.25,"Typing":false,"WindowJumps":false}"#).unwrap();
    assert_eq!(s.size, 1.25);
    assert!(!s.typing && s.window_jumps && s.gravity);
}
#[test]
fn settings_keep_valid_fields_beside_invalid_ones() {
    let s = Settings::parse(
        br#"{"Typing":"no","Size":1.25,"X":99999999999,"Y":-40,"Future":[1],"Top":false}"#,
    )
    .unwrap();
    assert!(s.typing && !s.top && s.x.is_none());
    assert_eq!((s.size, s.y), (1.25, Some(-40)));
    assert_eq!(
        Settings::parse(b"\xef\xbb\xbf{\"Size\":2}").unwrap().size,
        2.
    );
    assert!(Settings::parse(b"{\"Size\":2").is_none() && Settings::parse(b"").is_none());
}
