use super::*;
use std::cell::Cell;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::{
    Win32::{
        Devices::Usb::GUID_DEVINTERFACE_USB_DEVICE,
        Foundation::*,
        Graphics::Dwm::DwmGetWindowAttribute,
        System::{
            LibraryLoader::{
                GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
            },
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
            Threading::CreateMutexW,
        },
        UI::{
            HiDpi::*,
            Input::{KeyboardAndMouse::*, *},
            Shell::*,
        },
    },
    w,
};

// A menu runs its own message loop that would swallow a posted EXIT.
static CLOSING: AtomicBool = AtomicBool::new(false);

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
const TRAY: u32 = WM_APP + 1;
const SHELL_EVENT: u32 = WM_APP + 4;
const LOST: u32 = WM_APP + 2;
const EXIT: u32 = WM_APP + 3;
const TIP: &str = "Kimmix • Left click to bring home • Right click for options";
type Scene = (*mut Pet, *mut render::Renderer, Instant);
thread_local! {
    // Set only while a menu is open, and taken while a frame is being made.
    static MENU_SCENE: Cell<Option<Scene>> = const { Cell::new(None) };
    static USB_PENDING: Cell<Option<bool>> = const { Cell::new(None) };
    static USB_RECENT: Cell<[Option<Instant>; 2]> = const { Cell::new([None; 2]) };
}

/// Runs a modal loop during which `proc` may animate the scene from timer 1.
///
/// # Safety
/// The scene's pointers must stay valid and unborrowed until `modal` returns.
pub unsafe fn animate_during<T>(scene: Scene, modal: impl FnOnce() -> T) -> T {
    MENU_SCENE.set(Some(scene));
    let result = modal();
    MENU_SCENE.set(None);
    result
}
unsafe fn menu_timer(h: HWND) {
    let Some(scene) = MENU_SCENE.take() else {
        return;
    };
    let (pet, renderer) = (&mut *scene.0, &mut *scene.1);
    pet.now = scene.2.elapsed().as_millis() as i64;
    pet.step();
    pet.present(renderer);
    SetTimer(h, 1, pet.delay(), None);
    MENU_SCENE.set(Some(scene));
}

fn usb_filter() -> DEV_BROADCAST_DEVICEINTERFACE_W {
    DEV_BROADCAST_DEVICEINTERFACE_W {
        dbcc_size: size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32,
        dbcc_devicetype: DBT_DEVTYP_DEVICEINTERFACE,
        dbcc_classguid: GUID_DEVINTERFACE_USB_DEVICE,
        ..Default::default()
    }
}

unsafe fn register_usb(h: HWND) -> HDEVNOTIFY {
    let filter = usb_filter();
    RegisterDeviceNotificationW(h, (&raw const filter).cast(), DEVICE_NOTIFY_WINDOW_HANDLE)
}

// Windows owns the event buffer for the duration of the window procedure.
unsafe fn usb_change(event: usize, payload: isize) -> Option<bool> {
    let connected = match u32::try_from(event).ok()? {
        DBT_DEVICEARRIVAL => true,
        DBT_DEVICEREMOVECOMPLETE => false,
        _ => return None,
    };
    let header = payload as *const DEV_BROADCAST_HDR;
    if header.is_null() || !header.is_aligned() {
        return None;
    }
    let size = (&raw const (*header).dbch_size).read() as usize;
    if size < std::mem::offset_of!(DEV_BROADCAST_DEVICEINTERFACE_W, dbcc_name)
        || (&raw const (*header).dbch_devicetype).read() != DBT_DEVTYP_DEVICEINTERFACE
    {
        return None;
    }
    let interface = header.cast::<DEV_BROADCAST_DEVICEINTERFACE_W>();
    let guid = (&raw const (*interface).dbcc_classguid).read();
    let usb = GUID_DEVINTERFACE_USB_DEVICE;
    (guid.data1 == usb.data1
        && guid.data2 == usb.data2
        && guid.data3 == usb.data3
        && guid.data4 == usb.data4)
        .then_some(connected)
}

fn queue_usb_change(connected: bool, now: Instant) {
    let mut recent = USB_RECENT.get();
    let last = &mut recent[usize::from(connected)];
    if last.is_some_and(|last| now.duration_since(last) < Duration::from_secs(1)) {
        return;
    }
    *last = Some(now);
    USB_RECENT.set(recent);
    USB_PENDING.set(Some(connected));
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        SHELL_EVENT => {
            if l as u32 == WM_LBUTTONUP || l as u32 == WM_RBUTTONUP {
                PostMessageW(h, TRAY, w, l);
            }
            0
        }
        WM_CLOSE => {
            CLOSING.store(true, Ordering::Relaxed);
            EndMenu();
            PostMessageW(h, EXIT, 0, 0);
            0
        }
        signal::MESSAGE => {
            signal::receive(w, l);
            0
        }
        signal::AGENT_MESSAGE => {
            signal::receive_agent(w, l);
            0
        }
        WM_DEVICECHANGE => {
            if let Some(connected) = usb_change(w, l) {
                queue_usb_change(connected, Instant::now());
                return 1;
            }
            DefWindowProcW(h, m, w, l)
        }
        // The main loop takes its own timers, so these arrive from a menu's loop.
        WM_TIMER => {
            menu_timer(h);
            0
        }
        // Clicks and drags leave the keyboard with the app the user is typing in.
        WM_MOUSEACTIVATE => MA_NOACTIVATE as _,
        WM_CAPTURECHANGED => {
            PostMessageW(h, LOST, 0, 0);
            0
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}
/// The calls of uxtheme.dll that decide whether menus are light or dark.
struct MenuTheme {
    allow_dark: unsafe extern "system" fn(i32) -> i32,
    refresh_policy: unsafe extern "system" fn(),
    flush: unsafe extern "system" fn(),
}

// These are undocumented and only exported by ordinal. If any is missing, nothing
// is called and the menu stays light.
fn menu_theme() -> Option<&'static MenuTheme> {
    static THEME: OnceLock<Option<MenuTheme>> = OnceLock::new();
    let load = || {
        // SAFETY: a system library loaded by name from System32, never freed, and
        // each address is used with the signature Windows gives that ordinal.
        unsafe {
            let library =
                LoadLibraryExW(w!("uxtheme.dll"), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if library.is_null() {
                return None;
            }
            // An ordinal is passed in place of the name's address.
            let find = |ordinal: usize| GetProcAddress(library, ordinal as *const u8);
            // Before build 18362, 135 is AllowDarkModeForApp(bool), which takes
            // either of our modes as yes.
            let (allow_dark, refresh_policy, flush) = (find(135)?, find(104)?, find(136)?);
            type Entry = unsafe extern "system" fn() -> isize;
            Some(MenuTheme {
                allow_dark: std::mem::transmute::<Entry, unsafe extern "system" fn(i32) -> i32>(
                    allow_dark,
                ),
                refresh_policy: std::mem::transmute::<Entry, unsafe extern "system" fn()>(
                    refresh_policy,
                ),
                flush: std::mem::transmute::<Entry, unsafe extern "system" fn()>(flush),
            })
        }
    };
    THEME.get_or_init(load).as_ref()
}

/// SetPreferredAppMode's value for the "apps use light theme" setting. Dark unless
/// Windows clearly says light.
fn menu_mode(apps_use_light: Option<u32>) -> i32 {
    match apps_use_light {
        Some(1..) => 3, // ForceLight
        _ => 2,         // ForceDark
    }
}

/// None when the value is missing, unreadable or not a DWORD.
fn apps_use_light() -> Option<u32> {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: the buffer holds the DWORD that the type flag asks for, and the key
    // is only read.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

/// Makes the next menu dark, or light if the Windows app mode is light now.
pub fn match_menu_theme() {
    if let Some(theme) = menu_theme() {
        // SAFETY: resolved above, and they only change how this process draws menus.
        unsafe {
            (theme.allow_dark)(menu_mode(apps_use_light()));
            (theme.refresh_policy)();
            (theme.flush)();
        }
    }
}

#[test]
fn menus_are_dark_unless_windows_says_light() {
    assert_eq!([Some(1), Some(0), None].map(menu_mode), [3, 2, 2]);
}

#[test]
fn menu_theme_calls_resolve_and_repeat() {
    assert!(menu_theme().is_some());
    match_menu_theme();
    match_menu_theme();
}

#[test]
fn usb_change_checks_event_type_size_and_interface_class() {
    let mut device = usb_filter();
    let arrival = DBT_DEVICEARRIVAL as usize;
    let remove = DBT_DEVICEREMOVECOMPLETE as usize;
    let check = |event, packet: &DEV_BROADCAST_DEVICEINTERFACE_W| unsafe {
        usb_change(event, std::ptr::from_ref(packet) as isize)
    };
    assert_eq!(check(arrival, &device), Some(true));
    assert_eq!(check(remove, &device), Some(false));
    assert_eq!(check(DBT_DEVICEQUERYREMOVE as usize, &device), None);
    assert_eq!(unsafe { usb_change(arrival, 0) }, None);
    device.dbcc_size = size_of::<DEV_BROADCAST_HDR>() as u32;
    assert_eq!(check(arrival, &device), None);
    device.dbcc_size = size_of::<DEV_BROADCAST_DEVICEINTERFACE_W>() as u32;
    device.dbcc_devicetype = DBT_DEVTYP_VOLUME;
    assert_eq!(check(arrival, &device), None);
    device.dbcc_devicetype = DBT_DEVTYP_DEVICEINTERFACE;
    device.dbcc_classguid = Default::default();
    assert_eq!(check(arrival, &device), None);
}

#[test]
fn usb_changes_coalesce_each_direction_for_one_second() {
    let now = Instant::now();
    queue_usb_change(true, now);
    assert_eq!(USB_PENDING.take(), Some(true));
    queue_usb_change(false, now + Duration::from_millis(200));
    assert_eq!(USB_PENDING.take(), Some(false));
    queue_usb_change(true, now + Duration::from_millis(999));
    assert_eq!(USB_PENDING.take(), None);
    queue_usb_change(true, now + Duration::from_secs(1));
    assert_eq!(USB_PENDING.take(), Some(true));
}

pub unsafe fn tray(h: HWND, op: u32, tip: &str) {
    let mut n = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as _,
        hWnd: h,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: SHELL_EVENT,
        hIcon: LoadIconW(GetModuleHandleW(null_mut()), 1usize as _),
        ..Default::default()
    };
    for (t, c) in n.szTip.iter_mut().zip(tip.encode_utf16()) {
        *t = c;
    }
    Shell_NotifyIconW(op, &n);
}
pub fn cursor() -> POINT {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        pt
    }
}
struct Scan {
    screen: RECT,
    pet: HWND,
    found: bool,
}
unsafe extern "system" fn visit(h: HWND, param: isize) -> i32 {
    let scan = &mut *(param as *mut Scan);
    let s = scan.screen;
    // Click-through overlays can span the screen without being a fullscreen app.
    if h == scan.pet
        || IsWindowVisible(h) == 0
        || IsIconic(h) != 0
        || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT != 0
    {
        return 1;
    }
    let mut c = RECT::default();
    let mut o = POINT::default();
    if GetClientRect(h, &mut c) == 0
        || c.right < 80
        || c.bottom < 60
        || ClientToScreen(h, &mut o) == 0
    {
        return 1;
    }
    let (r, b) = (o.x + c.right, o.y + c.bottom);
    let width = r.min(s.right) - o.x.max(s.left);
    let height = b.min(s.bottom) - o.y.max(s.top);
    if width <= 0 || height <= 0 {
        return 1;
    }
    let mut cloaked = 0i32;
    if DwmGetWindowAttribute(h, 14, (&raw mut cloaked).cast(), 4) == 0 && cloaked != 0 {
        return 1;
    }
    let mut name = [0; 128];
    let n = GetClassNameW(h, name.as_mut_ptr(), 128);
    if matches!(
        String::from_utf16_lossy(&name[..n as usize]).as_str(),
        "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "#32768"
    ) {
        return 1;
    }
    if o.x <= s.left + 2 && o.y <= s.top + 2 && r >= s.right - 2 && b >= s.bottom - 2 {
        scan.found = true;
        return 0;
    }
    let focused = h == GetForegroundWindow()
        && (s.left..s.right).contains(&(o.x + c.right / 2))
        && (s.top..s.bottom).contains(&(o.y + c.bottom / 2));
    (!focused && width * height < (s.right - s.left) * (s.bottom - s.top) / 2) as i32
}
// Only the optional photo reaction inspects the keyboard packet. Respond on
// release so auto-repeat cannot retrigger the pose or get ahead of capture.
unsafe fn snapshot_key(handle: LPARAM) -> Option<bool> {
    let mut packet = RAWINPUT::default();
    let mut size = size_of::<RAWINPUT>() as u32;
    let header = size_of::<RAWINPUTHEADER>() as u32;
    let read = GetRawInputData(
        handle as _,
        RID_INPUT,
        (&raw mut packet).cast(),
        &mut size,
        header,
    );
    if read == u32::MAX
        || read < header + size_of::<RAWKEYBOARD>() as u32
        || packet.header.dwType != RIM_TYPEKEYBOARD
    {
        return None;
    }
    snapshot_release(packet.data.keyboard)
}

fn snapshot_release(key: RAWKEYBOARD) -> Option<bool> {
    (key.VKey == VK_SNAPSHOT).then_some(matches!(key.Message, WM_KEYUP | WM_SYSKEYUP))
}

#[test]
fn photo_only_on_print_screen_release() {
    let key = |vkey, message| {
        snapshot_release(RAWKEYBOARD {
            VKey: vkey,
            Message: message,
            ..Default::default()
        })
    };
    assert_eq!(key(VK_SPACE, WM_KEYUP), None);
    assert_eq!(key(VK_SNAPSHOT, WM_KEYDOWN), Some(false));
    assert_eq!(key(VK_SNAPSHOT, WM_KEYUP), Some(true));
    assert_eq!(key(VK_SNAPSHOT, WM_SYSKEYUP), Some(true));
}

impl Pet {
    pub unsafe fn keyboard(&mut self, on: bool) {
        if self.keys == on {
            return;
        }
        if on {
            // Speeds 0 to 31 span about 2.5 to 30 repeats a second.
            let mut speed = 0u32;
            self.behavior.repeat_gap = if SystemParametersInfoW(
                SPI_GETKEYBOARDSPEED,
                0,
                (&raw mut speed).cast(),
                0,
            ) != 0
            {
                (1000.0 / (2.5 + 27.5 * f64::from(speed) / 31.0)).round() as i64
            } else {
                33
            };
        }
        let device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
            hwndTarget: if on { self.hwnd } else { null_mut() },
        };
        if RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as _) != 0 {
            self.keys = on
        }
        self.reset_keys()
    }
    pub unsafe fn screen(&mut self, immediate: bool) {
        if self.now < self.screen_due && !immediate {
            return;
        }
        self.screen_due = self.now + 400;
        if self.settings.hide_fullscreen
            && (self.pressed
                || self.drag
                || self.flying
                || self.landing
                || self.now < self.visible_until)
        {
            self.pending = false;
            return;
        }
        let Some(m) = monitor(self.x as i32 + self.w() / 2, self.y as i32 + self.h() / 2) else {
            return;
        };
        let mut scan = Scan {
            screen: m.rcMonitor,
            pet: self.hwnd,
            found: false,
        };
        if self.settings.hide_fullscreen && GetForegroundWindow() != self.hwnd {
            EnumWindows(Some(visit), (&raw mut scan) as _);
        }
        let change = scan.found != self.hidden && (!scan.found || immediate || self.pending);
        self.pending = scan.found;
        if !change {
            return;
        }
        USB_PENDING.set(None);
        self.hidden = scan.found;
        if self.hidden {
            self.cancel_hidden_companion();
            self.reset_cursor_tracking();
            self.stop_fetch();
            self.cancel_climb();
            self.details = Default::default();
            self.reset_stroke();
            self.reset_nudge();
            self.keyboard(false);
            self.update_audio();
            ShowWindow(self.hwnd, SW_HIDE);
        } else {
            self.place();
            self.keyboard(self.wants_keys());
            self.last_tick = self.now;
            self.next = self.now + 100;
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        }
    }
    /// Advances everything by one timer tick.
    fn step(&mut self) {
        let usb = USB_PENDING.take();
        // Signals of a quiet time are dropped even while he is hidden.
        if self.quiet() {
            self.read_signals();
        }
        if self.hidden {
            return;
        }
        if !self.audit {
            self.read_signals();
        }
        self.update_audio();
        if let Some(connected) = usb {
            self.usb_event(connected);
        }
        self.tick();
        // Quiet mode can end with no menu open.
        if !self.audit && !self.test {
            // SAFETY: registers or removes this window for raw keyboard input.
            unsafe { self.keyboard(self.wants_keys()) }
        }
    }
    unsafe fn present(&self, renderer: &mut render::Renderer) {
        // A failed draw is retried on the next timer, because display changes
        // and locked sessions can reject updates for a while.
        if (!self.hidden && renderer.draw(self).is_err()) || renderer.draw_ball(self).is_err() {
            renderer.invalidate();
        }
    }
    fn delay(&self) -> u32 {
        if self.hidden {
            return 400;
        }
        let delay = self.schedule().clamp(1, 350);
        if self.action == "MUSIC_DJ" && self.settings.beat_sync {
            delay.min(33)
        } else {
            delay
        }
    }
    unsafe fn run_loop(
        &mut self,
        renderer: &mut render::Renderer,
        start: Instant,
    ) -> Result<(), String> {
        let h = self.hwnd;
        let taskbar = RegisterWindowMessageW(w!("TaskbarCreated"));
        let mut msg = MSG::default();
        if self.audit {
            self.start_audit();
            self.audit_tick()?;
        } else {
            tray(h, NIM_ADD, TIP);
            self.keyboard(self.wants_keys());
            self.screen(true);
        }
        loop {
            self.present(renderer);
            if self.dirty {
                self.save();
            }
            SetTimer(h, 1, self.delay(), None);
            loop {
                let status = GetMessageW(&mut msg, null_mut(), 0, 0);
                if status <= 0 {
                    return if status == 0 {
                        Ok(())
                    } else {
                        Err("Message pump failed".into())
                    };
                }
                self.now = start.elapsed().as_millis() as i64;
                let m = msg.message;
                if m == WM_TIMER && msg.hwnd == h {
                    KillTimer(h, 1);
                    if !self.audit {
                        self.screen(false);
                    }
                    self.step();
                    if self.audit && self.audit_tick()? {
                        return Ok(());
                    }
                    break;
                }
                if m == EXIT || m == WM_QUIT {
                    return Ok(());
                }
                if !self.audit && msg.hwnd == h {
                    if m == taskbar {
                        tray(h, NIM_ADD, TIP);
                    }
                    match m {
                        WM_INPUT if self.keys && self.wants_keys() => {
                            let snapshot = if self.settings.print_screen {
                                snapshot_key(msg.lParam)
                            } else {
                                None
                            };
                            match snapshot {
                                Some(true) => {
                                    self.print_screen_event();
                                    SetTimer(h, 1, 12, None);
                                }
                                None if self.settings.typing => self.key(),
                                _ => (),
                            }
                        }
                        WM_LBUTTONDOWN => {
                            let pt = cursor();
                            self.press(pt.x, pt.y);
                            SetCapture(h);
                        }
                        WM_LBUTTONUP => {
                            let pt = cursor();
                            self.release(pt.x, pt.y);
                            ReleaseCapture();
                        }
                        LOST => {
                            if self.pressed && GetCapture() != h {
                                let pt = cursor();
                                self.lose_capture(pt.x, pt.y)
                            }
                        }
                        WM_MOUSEMOVE => {
                            let pt = cursor();
                            if self.pressed {
                                let was = self.drag;
                                self.motion(pt.x, pt.y);
                                if !was && self.drag {
                                    SetTimer(h, 1, 12, None);
                                }
                            } else {
                                let mut track = TRACKMOUSEEVENT {
                                    cbSize: size_of::<TRACKMOUSEEVENT>() as _,
                                    dwFlags: TME_LEAVE,
                                    hwndTrack: h,
                                    dwHoverTime: 0,
                                };
                                TrackMouseEvent(&mut track);
                                self.motion(pt.x, pt.y)
                            }
                        }
                        0x02a3 => self.reset_stroke(),
                        TRAY if msg.lParam as u32 == WM_LBUTTONUP => self.home(),
                        WM_RBUTTONUP | TRAY
                            if !self.pressed
                                && (m == WM_RBUTTONUP || msg.lParam as u32 == WM_RBUTTONUP) =>
                        {
                            menu::open(&raw mut *self, &raw mut *renderer, start);
                            USB_PENDING.set(None);
                            if self.quit || CLOSING.load(Ordering::Relaxed) {
                                return Ok(());
                            }
                            self.keyboard(self.wants_keys());
                            self.screen(true);
                            renderer.invalidate();
                        }
                        _ => (),
                    }
                    if matches!(
                        m,
                        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | TRAY | LOST
                    ) {
                        self.present(renderer);
                        if self.dirty {
                            self.save();
                        }
                        // Keep the current timer deadline so mouse movement cannot starve animation.
                        if m == WM_LBUTTONUP || m == TRAY || m == WM_RBUTTONUP {
                            SetTimer(h, 1, 12, None);
                        }
                    }
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}
unsafe fn app(args: &[String]) -> Result<bool, String> {
    let has = |s: &str| args.iter().any(|a| a == s);
    let test = has("--test");
    let audit = has("--audit");
    let instance = GetModuleHandleW(null_mut());
    let class = signal::WINDOW_CLASS;
    let wc = WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        lpszClassName: class,
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hIcon: LoadIconW(instance, 1usize as _),
        ..Default::default()
    };
    if RegisterClassW(&wc) == 0 {
        return Err("Window registration failed".into());
    }
    let mut p = Pet::new();
    p.test = test;
    p.audit = audit;
    if !test && !audit {
        p.settings = Settings::load()
    }
    if audit {
        p.settings.size = 2.;
        p.settings.roam = false;
        p.settings.sleep = false;
        p.settings.typing = false;
        p.settings.print_screen = false;
    }
    if test {
        p.settings.gravity = false
    }
    let mut renderer = render::Renderer::new()?;
    // The saved position is the top left corner on its monitor, whose scaling
    // decides his size.
    p.dpi = p.display_factor(p.settings.x.unwrap_or(0), p.settings.y.unwrap_or(0));
    let h = CreateWindowExW(
        // MA_NOACTIVATE alone still strips focus from the current app on a click.
        WS_EX_TOOLWINDOW
            | WS_EX_LAYERED
            | WS_EX_NOACTIVATE
            | if p.settings.top { WS_EX_TOPMOST } else { 0 },
        class,
        w!("Kimmix Desktop Pet"),
        WS_POPUP,
        0,
        0,
        p.w(),
        p.h(),
        null_mut(),
        null_mut(),
        instance,
        null_mut(),
    );
    if h.is_null() {
        return Err(std::io::Error::last_os_error().to_string());
    }
    p.hwnd = h;
    p.x = p.settings.x.unwrap_or(p.bounds.right - p.w() - 40) as _;
    p.y = p.settings.y.unwrap_or(p.bounds.bottom - p.h()) as _;
    p.place();
    p.play("IDLE", 0, 0);
    p.decision = 4000;
    renderer.draw(&p)?;
    let start = Instant::now();
    let result = if test {
        p.restart = has("--test-restart");
        if has("--test-endpoint") {
            audio::check_endpoint()
        } else if has("--test-drop") {
            p.visible_drop(&mut renderer, has("--soft"), has("--seat"))
        } else {
            let notification = register_usb(h);
            if notification.is_null() || UnregisterDeviceNotification(notification) == 0 {
                return Err(format!(
                    "USB notifications: {}",
                    std::io::Error::last_os_error()
                ));
            }
            let event = usb_filter();
            for (code, connected) in [(DBT_DEVICEARRIVAL, true), (DBT_DEVICEREMOVECOMPLETE, false)]
            {
                SendMessageW(
                    h,
                    WM_DEVICECHANGE,
                    code as usize,
                    (&raw const event) as isize,
                );
                if USB_PENDING.take() != Some(connected) {
                    return Err("USB window message".into());
                }
            }
            renderer.check_frames(&mut p)?;
            p.check()
        }
    } else {
        ShowWindow(h, SW_SHOWNOACTIVATE);
        let notification = if audit { null_mut() } else { register_usb(h) };
        let result = p.run_loop(&mut renderer, start);
        if !notification.is_null() {
            UnregisterDeviceNotification(notification);
        }
        result
    };
    if !test && !audit {
        p.save();
        tray(h, NIM_DELETE, "");
    }
    p.keyboard(false);
    drop(renderer);
    DestroyWindow(h);
    result.map(|_| p.restart)
}
pub unsafe fn run(args: &[String]) -> Result<bool, String> {
    if args.iter().any(|a| a == "--signal") {
        return signal::send(args, std::io::stdin().lock()).map(|_| false);
    }
    if args.iter().any(|a| a == "--agent-hook") {
        signal::send_agent(args, std::io::stdin().lock());
        return Ok(false);
    }
    let suffix = if args.iter().any(|a| a == "--test") {
        "Test"
    } else if args.iter().any(|a| a == "--audit") {
        "Audit"
    } else {
        ""
    };
    let guard = CreateMutexW(
        null_mut(),
        0,
        wide(&format!("Local\\KimmixPetRust{suffix}")).as_ptr(),
    );
    if guard.is_null() {
        return Err("Cannot create instance guard".into());
    }
    if GetLastError() == ERROR_ALREADY_EXISTS {
        CloseHandle(guard);
        return Ok(false);
    }
    SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    CoInitializeEx(None, COINIT_APARTMENTTHREADED)
        .ok()
        .map_err(|e| e.to_string())?;
    let result = app(args);
    CoUninitialize();
    CloseHandle(guard);
    result
}
