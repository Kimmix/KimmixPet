use super::*;
use std::io::Cursor;

/// Nearest-neighbor source pixel of the 80 x 68 sprite for each output pixel.
fn scale_map(map: &mut Vec<usize>, w: i32, h: i32, facing: i32) {
    map.clear();
    for y in 0..h {
        for x in 0..w {
            let sx = (2 * x + 1) * 80 / (2 * w);
            map.push(
                (((2 * y + 1) * 68 / (2 * h)) * 80 + if facing < 0 { 79 - sx } else { sx })
                    as usize,
            );
        }
    }
}

/// The gaze clips, in the order of the frames that combine them with an ear twitch.
pub(crate) const GAZE_CLIPS: [&str; 4] = ["GAZE_LEFT", "GAZE_RIGHT", "GAZE_UP", "GAZE_DOWN"];
/// The same looks while he is seated on a window, in the same order. Each follows
/// PERCH frame for frame.
pub(crate) const PERCH_GAZE_CLIPS: [&str; 4] = [
    "PERCH_GAZE_LEFT",
    "PERCH_GAZE_RIGHT",
    "PERCH_GAZE_UP",
    "PERCH_GAZE_DOWN",
];

/// Index of an in-memory frame that joins a twitching ear with a gaze. They follow
/// the sheet's frames.
pub(crate) fn twitch_gaze_frame(sheet: usize, twitch: usize, gaze: usize, offset: usize) -> usize {
    sheet + gaze * twitch + offset
}

/// Index of an in-memory frame that joins a seated ear twitch with a gaze. They
/// come last, after the dizzy orbit.
pub(crate) fn perch_twitch_frame(sheet: usize, twitch: usize, gaze: usize, offset: usize) -> usize {
    flop_frame(sheet, twitch, 0) + ORBIT.len() + twitch_gaze_frame(0, twitch, gaze, offset)
}

/// The yellow star's centre at each step of the dizzy orbit. The pink star is half
/// a turn ahead.
const ORBIT: [(usize, usize); 16] = [
    (44, 21),
    (49, 21),
    (53, 22),
    (54, 23),
    (53, 23),
    (49, 24),
    (44, 24),
    (39, 24),
    (33, 24),
    (28, 24),
    (24, 23),
    (23, 23),
    (24, 22),
    (28, 21),
    (33, 21),
    (38, 21),
];

/// Index of an in-memory frame of the dizzy orbit. They follow the twitch and gaze
/// frames.
pub(crate) fn flop_frame(sheet: usize, twitch: usize, step: usize) -> usize {
    debug_assert!(step < ORBIT.len());
    twitch_gaze_frame(sheet, twitch, GAZE_CLIPS.len(), step)
}

/// The pixels of the swirl eye, which are red, inside a box around it.
fn swirl(
    frame: &[u32],
    xs: std::ops::RangeInclusive<usize>,
    ys: std::ops::RangeInclusive<usize>,
) -> Vec<(usize, usize, u32)> {
    let mut found = Vec::new();
    for y in ys {
        for x in xs.clone() {
            let c = frame[y * 80 + x];
            if c >> 24 != 0 && (c >> 16 & 0xff) > 220 && (c >> 8 & 0xff) < 140 {
                found.push((x, y, c));
            }
        }
    }
    found
}

/// One step of the stars circling his head. He nods through the middle half of a
/// lap, and his swirl eye turns a quarter every other step.
fn orbit_frame(frames: &[Vec<u32>], sit: usize, step: usize) -> Vec<u32> {
    let high = (4..12).contains(&step);
    let mut pixels = frames[sit + if high { 4 } else { 5 }].clone();
    // The old stars. SIT_D[4] has hair on row 26 next to them, and landing dust.
    pixels[..26 * 80].fill(0);
    let row_26 = if high { 41..46 } else { 0..80 };
    pixels[26 * 80..][row_26].fill(0);
    if high {
        let dust = [
            (11, 59, 1),
            (66, 59, 1),
            (13, 62, 4),
            (64, 62, 4),
            (60, 65, 5),
        ];
        for (x, y, width) in dust {
            pixels[y * 80 + x..][..width].fill(0);
        }
    }
    let low_swirl = swirl(&frames[sit + 5], 40..=46, 43..=48);
    let old = if high {
        swirl(&frames[sit + 4], 39..=46, 40..=46)
    } else {
        low_swirl.clone()
    };
    for (x, y, _) in old {
        pixels[y * 80 + x] = 0xff00_0000;
    }
    // Turned about its centre, then aligned by its lowest row to clear the mouth.
    let turned: Vec<(isize, isize, u32)> = low_swirl
        .into_iter()
        .map(|(x, y, c)| {
            let mut offset = (x as isize - 43, y as isize - 46);
            for _ in 0..step / 2 % 4 {
                offset = (-offset.1, offset.0);
            }
            (offset.0, offset.1, c)
        })
        .collect();
    let lift = 2 - turned.iter().map(|p| p.1).max().unwrap_or(2);
    let (cx, cy) = if high { (42, 44) } else { (43, 46) };
    for (x, y, c) in turned {
        pixels[((cy + y + lift) * 80 + cx + x) as usize] = c;
    }
    let colour = |x: usize, y: usize| frames[sit + 3][y * 80 + x];
    let (yellow, pink, centre) = (colour(24, 19), colour(52, 22), colour(24, 21));
    for (x, y, width) in [(32, 22, 4), (41, 23, 3)] {
        pixels[y * 80 + x..][..width].fill(yellow);
    }
    let mut stars = [(ORBIT[step], yellow), (ORBIT[(step + 8) % 16], pink)];
    // The nearer star, lower on the screen, is drawn last.
    stars.sort_by_key(|&((x, y), _)| (y, x));
    for ((x, y), arm) in stars {
        for d in 0..5 {
            pixels[y * 80 + x + d - 2] = arm;
            pixels[(y + d - 2) * 80 + x] = arm;
        }
        pixels[y * 80 + x] = centre;
    }
    pixels
}

pub struct Renderer {
    frames: Vec<Vec<u32>>,
    pet: Surface,
    ball: Option<BallWindow>,
}

struct BallWindow {
    hwnd: HWND,
    surface: Surface,
}

impl Drop for BallWindow {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    last: Option<(usize, i32, i32, i32)>,
    pos: Option<(i32, i32)>,
    map: Vec<usize>,
}
impl Renderer {
    pub unsafe fn new() -> Result<Self, String> {
        let mut d = png::Decoder::new(Cursor::new(include_bytes!("../assets/sheet.png")));
        d.set_transformations(
            png::Transformations::normalize_to_color8() | png::Transformations::ALPHA,
        );
        let mut reader = d.read_info().map_err(|e| e.to_string())?;
        let mut buf = vec![0; reader.output_buffer_size().unwrap()];
        let info = reader.next_frame(&mut buf).map_err(|e| e.to_string())?;
        if info.color_type != png::ColorType::Rgba {
            return Err("Expected RGBA sprite sheet".into());
        }
        let data = sheet();
        let mut frames = Vec::new();
        for f in data.frames {
            let r = f.frame;
            if (r.w, r.h) != (80, 68)
                || r.x + 80 > info.width as usize
                || r.y + 68 > info.height as usize
            {
                return Err("Invalid sprite rectangle".into());
            }
            let mut pixels = Vec::with_capacity(5440);
            for y in r.y..r.y + 68 {
                let start = 4 * (y * info.width as usize + r.x);
                for p in buf[start..start + 320].as_chunks::<4>().0 {
                    let a = p[3] as u32;
                    let c = |i: usize| (p[i] as u32 * a + 127) / 255;
                    pixels.push(a << 24 | c(0) << 16 | c(1) << 8 | c(2));
                }
            }
            frames.push(pixels);
        }
        // The ear and the visor never share a pixel, so the gaze can stay on
        // through a twitch.
        let clip = |name| {
            let tag = data.meta.tags.iter().find(|tag| tag.name == name);
            tag.map(|tag| (tag.from, tag.to))
                .ok_or_else(|| format!("Missing animation {name}"))
        };
        let idle = clip("IDLE")?.0;
        let (first, last) = clip("EAR_TWITCH")?;
        for gaze in GAZE_CLIPS {
            let look = clip(gaze)?.0;
            for twitch in first..=last {
                let pixels = (0..frames[idle].len())
                    .map(|i| {
                        if frames[look][i] != frames[idle][i] {
                            frames[look][i]
                        } else {
                            frames[twitch][i]
                        }
                    })
                    .collect();
                frames.push(pixels);
            }
        }
        let sit = clip("SIT_D")?.0;
        for step in 0..ORBIT.len() {
            let pixels = orbit_frame(&frames, sit, step);
            frames.push(pixels);
        }
        // The same for the seated twitch, which starts on PERCH's first pose.
        let seat = clip("PERCH")?.0;
        let (first, last) = clip("PERCH_EAR_TWITCH")?;
        for gaze in PERCH_GAZE_CLIPS {
            let look = clip(gaze)?.0;
            for twitch in first..=last {
                let pixels = (0..frames[seat].len())
                    .map(|i| {
                        if frames[look][i] != frames[seat][i] {
                            frames[look][i]
                        } else {
                            frames[twitch][i]
                        }
                    })
                    .collect();
                frames.push(pixels);
            }
        }
        Ok(Self {
            frames,
            pet: Surface::new()?,
            ball: None,
        })
    }

    pub unsafe fn draw(&mut self, p: &Pet) -> Result<(), String> {
        let mut pos = (p.x.round_ties_even() as i32, p.y.round_ties_even() as i32);
        // Hidden artwork ends at row 58, while the window ledge sits at row 60.
        if p.action.starts_with("HIDE_") {
            let step = p.frame - p.clips[p.action].0;
            let clipped = match p.action {
                "HIDE_DOWN" => step >= 3,
                "HIDE_FOUND" => step < 4,
                "HIDE_PEEK" => step < 8,
                _ => true,
            };
            if clipped {
                pos.1 += p.scaled(60) - p.scaled(58);
            }
        }
        let meter = p.action == "MUSIC_DJ" && p.settings.dj_meter;
        let frame = p.drawn_frame();
        let mut scratch;
        let mut source = &self.frames[frame];
        if meter {
            scratch = source.clone();
            p.audio.paint(&mut scratch);
            source = &scratch;
        }
        self.pet
            .draw(p.hwnd, pos, (frame, p.w(), p.h(), p.facing), source, meter)
    }

    pub unsafe fn draw_ball(&mut self, p: &Pet) -> Result<(), String> {
        let Some(pos) = p.ball_position().filter(|_| !p.hidden) else {
            self.ball = None;
            return Ok(());
        };
        if self.ball.is_none() {
            let surface = Surface::new()?;
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED,
                windows_sys::w!("STATIC"),
                std::ptr::null(),
                WS_POPUP,
                0,
                0,
                0,
                0,
                p.hwnd,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if hwnd.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            self.ball = Some(BallWindow { hwnd, surface });
        }
        let ball = self.ball.as_mut().unwrap();
        let frame = p.clips["BALL"].0;
        ball.surface.draw(
            ball.hwnd,
            pos,
            (frame, p.w(), p.h(), 1),
            &self.frames[frame],
            false,
        )?;
        if IsWindowVisible(ball.hwnd) == 0 {
            ShowWindow(ball.hwnd, SW_SHOWNOACTIVATE);
        }
        Ok(())
    }

    pub fn invalidate(&mut self) {
        self.pet.last = None;
        self.ball = None;
    }
}

impl Surface {
    unsafe fn new() -> Result<Self, String> {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err("Cannot create sprite DC".into());
        }
        Ok(Self {
            dc,
            bitmap: null_mut(),
            old: null_mut(),
            bits: null_mut(),
            last: None,
            pos: None,
            map: vec![],
        })
    }
    unsafe fn resize(&mut self, w: i32, h: i32) -> Result<(), String> {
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
        let bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bitmap.is_null() {
            return Err("Cannot allocate sprite bitmap".into());
        }
        let prev = SelectObject(self.dc, bitmap);
        if self.bitmap.is_null() {
            self.old = prev;
        } else {
            DeleteObject(self.bitmap);
        }
        self.bitmap = bitmap;
        self.bits = bits.cast();
        Ok(())
    }
    unsafe fn draw(
        &mut self,
        hwnd: HWND,
        pos: (i32, i32),
        key: (usize, i32, i32, i32),
        source: &[u32],
        dynamic: bool,
    ) -> Result<(), String> {
        let (_, w, h, facing) = key;
        if self.last == Some(key) && !dynamic {
            if self.pos != Some(pos) {
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    pos.0,
                    pos.1,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
                );
            }
            self.pos = Some(pos);
            return Ok(());
        }
        // Display scaling allows sizes that differ in only one dimension.
        let resized = self
            .last
            .is_none_or(|(_, width, height, _)| (width, height) != (w, h));
        if resized {
            self.resize(w, h)?;
        }
        if resized || self.last.is_some_and(|(.., f)| f != facing) {
            scale_map(&mut self.map, w, h, facing);
        }
        GdiFlush();
        let dest = std::slice::from_raw_parts_mut(self.bits, self.map.len());
        for (pixel, &index) in dest.iter_mut().zip(&self.map) {
            *pixel = source[index]
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as _,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as _,
        };
        if UpdateLayeredWindow(
            hwnd,
            null_mut(),
            &POINT { x: pos.0, y: pos.1 },
            &windows_sys::Win32::Foundation::SIZE { cx: w, cy: h },
            self.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) == 0
        {
            return Err(std::io::Error::last_os_error().to_string());
        }
        self.last = Some(key);
        self.pos = Some(pos);
        Ok(())
    }
}
impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            if !self.bitmap.is_null() {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bitmap);
            }
            DeleteDC(self.dc);
        }
    }
}

impl Renderer {
    pub unsafe fn check_frames(&mut self, p: &mut Pet) -> Result<(), String> {
        // At 1x the DIB should contain the exact premultiplied source pixels.
        p.settings.size = 1.;
        for index in 0..self.frames.len() {
            p.frame = index;
            self.draw(p)?;
            GdiFlush();
            let dib = std::slice::from_raw_parts(self.pet.bits, 80 * 68);
            if dib != self.frames[index] || dib.iter().all(|c| c >> 24 == 0) {
                return Err(format!("Invalid sprite frame {index}"));
            }
        }
        p.frame = p.clips["WALK"].0;
        p.facing = -1;
        for scale in [1., 1.25, 1.5, 1.75, 2., 3., 4., 5., 6.] {
            p.settings.size = scale;
            self.draw(p)?;
            GdiFlush();
            let dib = std::slice::from_raw_parts(self.pet.bits, (p.w() * p.h()) as usize);
            for y in 0..68 {
                for x in 0..80 {
                    let sx = ((x as f64 + 0.5) * scale) as usize;
                    let sy = ((y as f64 + 0.5) * scale) as usize;
                    if dib[sy * p.w() as usize + sx] != self.frames[p.frame][y * 80 + 79 - x] {
                        return Err(format!("Mirrored walk at {scale}x"));
                    }
                }
            }
        }
        p.settings.size = 3.;
        p.facing = 1;
        p.play("IDLE", 0, 0);
        self.draw(p)?;
        self.check_fetch_window()
    }

    unsafe fn check_fetch_window(&mut self) -> Result<(), String> {
        let focus = GetForegroundWindow();
        let monitor = monitor(0, 0).ok_or("Monitor information for Fetch")?;
        let mut probe = Pet::new();
        probe.bounds = monitor.rcWork;
        probe.settings.typing = false;
        probe.settings.size = 1.;
        probe.x = f64::from(probe.bounds.left);
        probe.y = probe.floor_y();
        let target =
            physics::PhysicsProbe::new(probe.x as i32, probe.y as i32, probe.w() + 32, probe.h())?;
        // Make the static probe eligible for hit testing with minimal visible alpha.
        if SetWindowLongPtrW(
            target.hwnd,
            GWLP_WNDPROC,
            DefWindowProcW as *const () as isize,
        ) == 0
            || SetLayeredWindowAttributes(target.hwnd, 0, 1, LWA_ALPHA) == 0
        {
            return Err("Could not prepare the Fetch hit-test window".into());
        }
        // The owned prop is above its hit-test target in the window stack.
        probe.hwnd = target.hwnd;

        for fullscreen in [false, true] {
            probe.start_fetch();
            self.draw_ball(&probe)?;
            let first = probe.ball_position().ok_or("Fetch did not start")?;
            let hwnd = self.ball.as_ref().ok_or("Missing Fetch prop")?.hwnd;
            self.check_fetch_hit(&probe, hwnd, first)?;

            probe.now += 75;
            probe.tick_fetch(75);
            let moved = probe.ball_position().ok_or("Fetch stopped during launch")?;
            if moved == first {
                return Err("Fetch prop did not move".into());
            }
            self.draw_ball(&probe)?;
            self.check_fetch_hit(&probe, hwnd, moved)?;
            if GetForegroundWindow() != focus {
                return Err("Fetch prop changed foreground focus".into());
            }

            let cover = if fullscreen {
                let r = monitor.rcMonitor;
                let cover =
                    physics::PhysicsProbe::new(r.left, r.top, r.right - r.left, r.bottom - r.top)?;
                probe.screen(true);
                if !probe.hidden || probe.ball_position().is_some() {
                    return Err("Fullscreen did not hide and stop Fetch".into());
                }
                Some(cover)
            } else {
                probe.stop_fetch();
                None
            };
            self.draw_ball(&probe)?;
            if self.ball.is_some() || IsWindow(hwnd) != 0 {
                return Err("Fetch prop leaked after play ended".into());
            }

            if let Some(cover) = cover {
                drop(cover);
                probe.settings.hide_fullscreen = false;
                probe.screen(true);
                self.draw_ball(&probe)?;
                if probe.hidden || self.ball.is_some() {
                    return Err("Fetch prop returned after fullscreen".into());
                }
            }
            if GetForegroundWindow() != focus {
                return Err("Fetch cleanup changed foreground focus".into());
            }
        }
        Ok(())
    }

    unsafe fn check_fetch_hit(
        &self,
        probe: &Pet,
        hwnd: HWND,
        (x, y): (i32, i32),
    ) -> Result<(), String> {
        let ball = self.ball.as_ref().ok_or("Missing Fetch prop")?;
        let flags = WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        if ball.hwnd != hwnd
            || GetWindow(hwnd, GW_OWNER) != probe.hwnd
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & flags != flags
            || IsWindowVisible(hwnd) == 0
        {
            return Err("Fetch prop window was replaced, hidden, or given incorrect styles".into());
        }
        let (w, h) = (probe.w(), probe.h());
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0
            || (rect.left, rect.top, rect.right, rect.bottom) != (x, y, x + w, y + h)
        {
            return Err("Fetch window did not follow the ball position".into());
        }
        let center = (h / 2 * w + w / 2) as usize;
        if *ball.surface.bits.add(center) >> 24 != 255 {
            return Err("Fetch hit test needs an opaque ball center".into());
        }
        if WindowFromPoint(POINT {
            x: x + w / 2,
            y: y + h / 2,
        }) != probe.hwnd
        {
            return Err("Fetch prop intercepted the underlying window hit test".into());
        }
        Ok(())
    }
}

#[test]
fn scaled_maps_stay_inside_the_sprite() {
    let mut p = Pet::new();
    let mut map = Vec::new();
    for size in menu::SIZES {
        for dpi in [1., 1.25, 1.5, 1.75, 2., 2.25, 2.5, 3.] {
            (p.settings.size, p.dpi) = (size, dpi);
            let (w, h) = (p.w(), p.h());
            for (facing, first, last) in [(1, 0, 5439), (-1, 79, 5360)] {
                scale_map(&mut map, w, h, facing);
                assert_eq!(map.len(), (w * h) as usize);
                assert!(map.iter().all(|&i| i < 80 * 68));
                assert_eq!((map[0], map[map.len() - 1]), (first, last));
            }
        }
    }
}

#[test]
fn twitch_frames_keep_both_the_ear_and_the_visor() {
    let p = Pet::new();
    // SAFETY: the renderer only creates memory device contexts here.
    let renderer = unsafe { Renderer::new() }.unwrap();
    let frames = &renderer.frames;
    let (first, last) = p.clips["EAR_TWITCH"];
    let count = last - first + 1;
    // The dizzy orbit and the seated twitches follow.
    assert_eq!(
        frames.len(),
        p.durations.len() + 2 * GAZE_CLIPS.len() * count + ORBIT.len()
    );
    let idle = &frames[p.clips["IDLE"].0];
    for (gaze, name) in GAZE_CLIPS.iter().enumerate() {
        let look = &frames[p.clips[name].0];
        for offset in 0..count {
            let composite = &frames[twitch_gaze_frame(p.durations.len(), count, gaze, offset)];
            let twitch = &frames[first + offset];
            for i in 0..idle.len() {
                let (visor, ear) = (look[i] != idle[i], twitch[i] != idle[i]);
                assert!(!(visor && ear), "{name} overlaps the twitch");
                assert_eq!(composite[i], if visor { look[i] } else { twitch[i] });
            }
        }
    }
}

#[test]
fn dizzy_orbit_matches_the_chosen_preview() {
    let p = Pet::new();
    // SAFETY: the renderer only creates memory device contexts here.
    let renderer = unsafe { Renderer::new() }.unwrap();
    let frames = &renderer.frames;
    let (ear_first, ear_last) = p.clips["EAR_TWITCH"];
    let count = ear_last - ear_first + 1;
    // FNV-1a of each step of the preview.
    let expected: [u64; 16] = [
        0xd994a8aecca2ebc2,
        0xb8b1ba7b01a1a029,
        0xf0ba98eadbbd4357,
        0x9fa86a8f5f4196e7,
        0xf045882781e7ce1f,
        0x90df77e579e19c1b,
        0x170226a44fb038d2,
        0xc70a87987acbec9a,
        0x21937bd80adcd8c4,
        0xe26949a1351e1f67,
        0x30a41862f3268551,
        0x80761b6625480519,
        0xfdc8b135fed0e7f9,
        0xe71fe4dfde359615,
        0xdf175a301db55230,
        0x727f00c47944bb47,
    ];
    for (step, expected) in expected.into_iter().enumerate() {
        let frame = &frames[flop_frame(p.durations.len(), count, step)];
        let hash = frame.iter().fold(0xcbf29ce484222325_u64, |h, &v| {
            (h ^ u64::from(v)).wrapping_mul(0x100000001b3)
        });
        assert_eq!(hash, expected, "step {step}");
    }
    // Getting up starts on step 0 as the sheet draws it, which is STAND_D[0]. Only
    // the front star differs, being one pixel further on there.
    let first = &frames[flop_frame(p.durations.len(), count, 0)];
    let sit = &frames[p.clips["SIT_D"].0 + 5];
    assert!(*sit == frames[p.clips["STAND_D"].0]);
    for i in (0..first.len()).filter(|&i| first[i] != sit[i]) {
        let (x, y) = (i % 80, i / 80);
        assert!((30..=35).contains(&x) && (22..=26).contains(&y), "{x}, {y}");
    }

    // No star jumps or turns back, the last step to the first included.
    for step in 0..16 {
        for half in [0, 8] {
            let (a, b) = (ORBIT[(step + half) % 16], ORBIT[(step + half + 1) % 16]);
            assert!(a.0.abs_diff(b.0) <= 6 && a.1.abs_diff(b.1) <= 1, "{step}");
            // Always the same way round the middle of the orbit, doubled.
            let from = (2 * a.0 as i32 - 77, 2 * a.1 as i32 - 45);
            let to = (2 * b.0 as i32 - 77, 2 * b.1 as i32 - 45);
            assert!(from.0 * to.1 - from.1 * to.0 > 0, "{step}");
        }
    }
}

#[test]
fn seated_gaze_frames_change_only_the_eye() {
    let p = Pet::new();
    // SAFETY: the renderer only creates memory device contexts here.
    let renderer = unsafe { Renderer::new() }.unwrap();
    let frames = &renderer.frames;
    let (first, last) = p.clips["PERCH"];
    for name in PERCH_GAZE_CLIPS {
        let (start, end) = p.clips[name];
        assert_eq!(end - start, last - first, "{name}");
        for offset in 0..=last - first {
            let (seat, look) = (&frames[first + offset], &frames[start + offset]);
            let changed: Vec<_> = (0..seat.len()).filter(|&i| seat[i] != look[i]).collect();
            assert!(!changed.is_empty(), "{name} {offset}");
            for i in changed {
                let (x, y) = (i % 80, i / 80);
                assert!(
                    (37..=50).contains(&x) && (30..=39).contains(&y),
                    "{name} {offset} at {x}, {y}"
                );
            }
        }
    }
}

#[test]
fn seated_twitch_frames_keep_both_the_ear_and_the_visor() {
    let p = Pet::new();
    // SAFETY: the renderer only creates memory device contexts here.
    let renderer = unsafe { Renderer::new() }.unwrap();
    let frames = &renderer.frames;
    let (first, last) = p.clips["PERCH_EAR_TWITCH"];
    let count = last - first + 1;
    let (ear_first, ear_last) = p.clips["EAR_TWITCH"];
    assert_eq!(count, ear_last - ear_first + 1);
    let seat = &frames[p.clips["PERCH"].0];
    assert!(*seat == frames[last]);
    for (gaze, name) in PERCH_GAZE_CLIPS.iter().enumerate() {
        let look = &frames[p.clips[name].0];
        for offset in 0..count {
            let composite = &frames[perch_twitch_frame(p.durations.len(), count, gaze, offset)];
            let twitch = &frames[first + offset];
            for i in 0..seat.len() {
                let (visor, ear) = (look[i] != seat[i], twitch[i] != seat[i]);
                assert!(!(visor && ear), "{name} overlaps the twitch");
                assert_eq!(composite[i], if visor { look[i] } else { twitch[i] });
            }
        }
    }
}
