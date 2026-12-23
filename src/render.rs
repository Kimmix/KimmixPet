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

pub struct Renderer {
    frames: Vec<Vec<u32>>,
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
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return Err("Cannot create sprite DC".into());
        }
        Ok(Self {
            frames,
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
    pub unsafe fn draw(&mut self, p: &Pet) -> Result<(), String> {
        let (w, h) = (p.w(), p.h());
        let pos = (p.x.round_ties_even() as i32, p.y.round_ties_even() as i32);
        let key = (p.frame, w, h, p.facing);
        let meter = p.action == "MUSIC_DJ" && p.settings.dj_meter;
        if self.last == Some(key) && !meter {
            if self.pos != Some(pos) {
                SetWindowPos(
                    p.hwnd,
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
        if resized || self.last.is_some_and(|(.., f)| f != p.facing) {
            scale_map(&mut self.map, w, h, p.facing);
        }
        let mut scratch;
        let mut source = &self.frames[p.frame];
        if meter {
            scratch = source.clone();
            p.audio.paint(&mut scratch);
            source = &scratch;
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
            p.hwnd,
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
    pub fn invalidate(&mut self) {
        self.last = None;
    }
}
impl Drop for Renderer {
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
            let dib = std::slice::from_raw_parts(self.bits, 80 * 68);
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
            let dib = std::slice::from_raw_parts(self.bits, (p.w() * p.h()) as usize);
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
        self.draw(p)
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
