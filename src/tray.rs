//! Snap tap without the window: `rk-driver.exe --tray` sits in the system tray.
//!
//! This is a process of its own, started when the window closes, so that nothing the
//! window needed (graphics, pages, the open keyboard) stays in memory. It sleeps until
//! Windows reports a key press, a click on the icon or a change of connected devices.
use crate::link::{Command, Event, Link};
use crate::prefs::Prefs;
use crate::snap::Rule;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NIN_SELECT,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// The icon was clicked, and the keyboard thread has news.
const ICON: u32 = WM_APP + 1;
const NEWS: u32 = WM_APP + 2;
/// Clicking the icon by keyboard; missing from windows-sys.
const NIN_KEYSELECT: u32 = NIN_SELECT + 1;
const OPEN: usize = 1;
const EXIT: usize = 2;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Marks that a window of this app is open, for as long as this exists.
pub struct WindowOpen(HANDLE);

const WINDOW: &str = "Local\\RKDriverUnofficialWindow";

impl WindowOpen {
    pub fn mark() -> Self {
        // SAFETY: the name outlives the call.
        WindowOpen(unsafe { CreateMutexW(null(), 0, wide(WINDOW).as_ptr()) })
    }

    pub fn any() -> bool {
        // SAFETY: the handle is only used to see that it exists.
        unsafe {
            let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(WINDOW).as_ptr());
            !h.is_null() && CloseHandle(h) != 0
        }
    }
}

impl Drop for WindowOpen {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        unsafe { CloseHandle(self.0) };
    }
}

fn start_self(args: &[&str]) -> std::io::Result<()> {
    std::process::Command::new(std::env::current_exe()?).args(args).spawn().map(drop)
}

/// Called once the window is gone.
pub fn take_over(prefs: &Prefs) {
    if prefs.keeps_running() && !WindowOpen::any() {
        let _ = start_self(&["--tray"]);
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Status {
    Waiting,
    On,
    Refused,
}

impl Status {
    fn text(self) -> &'static str {
        match self {
            Status::Waiting => "Snap tap waits for your keyboard",
            Status::On => "Snap tap is on",
            Status::Refused => "Windows did not allow snap tap to start",
        }
    }
}

struct Tray {
    link: Link,
    status: Status,
    /// Whether it matters which keyboards are plugged in.
    by_keyboard: bool,
    icon: HICON,
    /// Sent by Windows when the taskbar was restarted.
    taskbar: u32,
    stop: u32,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

fn with<R>(f: impl FnOnce(&mut Tray) -> R) -> Option<R> {
    TRAY.with(|t| t.try_borrow_mut().ok()?.as_mut().map(f))
}

/// Runs until the user or another copy of the app ends it.
pub fn run(prefs: &Prefs) {
    // SAFETY: plain call, before any window exists.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    if prefs.keeps_running() && !WindowOpen::any() && !rk_install::tray_runs() {
        run_as(prefs, rk_install::TRAY_CLASS);
    }
}

fn run_as(prefs: &Prefs, class: &str) {
    let class = wide(class);
    let title = wide("RK Driver");
    // SAFETY: all strings outlive the calls; the window and its icon are used on this thread only.
    unsafe {
        let module = GetModuleHandleW(null());
        let c = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(window),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: module,
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: class.as_ptr(),
        };
        RegisterClassW(&c);
        // Never shown, but a normal window: those hear about devices and the taskbar.
        let (ex, style) = (WS_EX_TOOLWINDOW, WS_POPUP);
        let hwnd = CreateWindowExW(
            ex,
            class.as_ptr(),
            title.as_ptr(),
            style,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            module,
            null(),
        );
        if hwnd.is_null() {
            return;
        }
        let taskbar = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        let stop = RegisterWindowMessageW(wide(rk_install::TRAY_STOP).as_ptr());
        for m in [taskbar, stop] {
            // Also from programs with fewer rights, in case this one runs as administrator.
            ChangeWindowMessageFilterEx(hwnd, m, MSGFLT_ALLOW, null_mut());
        }
        let target = hwnd as isize;
        let mut link = Link::on_demand(move || {
            PostMessageW(target as HWND, NEWS, 0, 0);
        });
        let by_keyboard = !prefs.snap_tap;
        let keyboards = if by_keyboard { prefs.snap_keyboards.clone() } else { Default::default() };
        link.send(Command::SnapTap(Rule { always: prefs.snap_tap, keyboards }));
        if by_keyboard {
            link.send(Command::Look);
        }
        let icon = icon();
        TRAY.set(Some(Tray { link, status: Status::Waiting, by_keyboard, icon, taskbar, stop }));
        notify(hwnd, NIM_ADD);
        // The window may have been opened again in the meantime.
        if class == wide(rk_install::TRAY_CLASS) && WindowOpen::any() {
            PostMessageW(hwnd, stop, 0, 0);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnregisterClassW(class.as_ptr(), module);
    }
}

/// Adds, updates or removes the icon.
fn notify(hwnd: HWND, action: u32) {
    let Some((icon, status)) = with(|t| (t.icon, t.status)) else { return };
    // SAFETY: a zeroed structure is valid, and its size is given.
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed();
        d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        d.hWnd = hwnd;
        d.uID = 1;
        d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP;
        d.uCallbackMessage = ICON;
        d.hIcon = icon;
        let tip = wide(&format!("RK Driver: {}", status.text()));
        let n = tip.len().min(d.szTip.len() - 1);
        let mut text = [0; 128];
        text[..n].copy_from_slice(&tip[..n]);
        d.szTip = text;
        Shell_NotifyIconW(action, &d);
        if action == NIM_ADD {
            d.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &d);
        }
    }
}

fn end(hwnd: HWND) {
    notify(hwnd, NIM_DELETE);
    // Snap tap has ended for good before the window goes, which others wait for.
    if let Some(t) = TRAY.take() {
        drop(t.link);
        // SAFETY: our own icon, no longer shown.
        unsafe { DestroyIcon(t.icon) };
    }
    // SAFETY: called on the window's own thread.
    unsafe { DestroyWindow(hwnd) };
}

fn open_window() {
    // The new window takes over snap tap and ends this process.
    let _ = start_self(&[]);
}

fn menu(hwnd: HWND) {
    let Some(status) = with(|t| t.status) else { return };
    // SAFETY: the menu lives until it is destroyed here; strings outlive the calls.
    let picked = unsafe {
        let m = CreatePopupMenu();
        AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(status.text()).as_ptr());
        AppendMenuW(m, MF_SEPARATOR, 0, null());
        AppendMenuW(m, MF_STRING, OPEN, wide("Open RK Driver").as_ptr());
        AppendMenuW(m, MF_STRING, EXIT, wide("Exit and turn off snap tap").as_ptr());
        SetMenuDefaultItem(m, OPEN as u32, 0);
        let mut p = POINT { x: 0, y: 0 };
        GetCursorPos(&mut p);
        // Without this the menu would stay open when the user clicks elsewhere.
        SetForegroundWindow(hwnd);
        let picked = TrackPopupMenuEx(m, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, p.x, p.y, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(m);
        picked as usize
    };
    match picked {
        OPEN => open_window(),
        EXIT => end(hwnd),
        _ => {}
    }
}

fn news(hwnd: HWND) {
    let changed = with(|t| {
        let before = t.status;
        while let Some(e) = t.link.poll() {
            if let Event::SnapTap(on) = e {
                t.status = match on {
                    Some(true) => Status::On,
                    Some(false) => Status::Waiting,
                    None => Status::Refused,
                };
            }
        }
        t.status != before
    });
    if changed == Some(true) {
        notify(hwnd, NIM_MODIFY);
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        ICON => match lp as u32 & 0xFFFF {
            NIN_SELECT | NIN_KEYSELECT => open_window(),
            WM_CONTEXTMENU => menu(hwnd),
            _ => {}
        },
        NEWS => news(hwnd),
        WM_CLOSE => end(hwnd),
        WM_DESTROY => {
            // SAFETY: plain call.
            unsafe { PostQuitMessage(0) };
        }
        // Something was plugged in or out.
        WM_DEVICECHANGE => {
            with(|t| t.by_keyboard.then(|| t.link.send(Command::Look)));
            return 1;
        }
        // Possibly a switch between a light and a dark taskbar.
        WM_SETTINGCHANGE => {
            if let Some(old) = with(|t| std::mem::replace(&mut t.icon, icon())) {
                notify(hwnd, NIM_MODIFY);
                // SAFETY: replaced above, so nothing shows it any more.
                unsafe { DestroyIcon(old) };
            }
        }
        _ => {
            let (stop, taskbar) = with(|t| (t.stop, t.taskbar)).unwrap_or_default();
            if msg != 0 && msg == stop {
                end(hwnd);
            } else if msg != 0 && msg == taskbar {
                notify(hwnd, NIM_ADD);
            } else {
                // SAFETY: passes on what Windows sent.
                return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
            }
        }
    }
    0
}

fn dark_taskbar() -> bool {
    let (mut light, mut size) = (0u32, 4u32);
    let key = wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    // SAFETY: the buffer's size is passed along.
    let r = unsafe {
        let out = (&raw mut light).cast();
        let name = wide("SystemUsesLightTheme");
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr(), RRF_RT_REG_DWORD, null_mut(), out, &mut size)
    };
    r == 0 && light == 0
}

/// The logo without its empty edges as `size` x `size` BGRA pixels, white or black.
fn logo(size: usize, white: bool) -> Vec<u8> {
    let i = crate::icon();
    let (w, h) = (i.width as usize, i.height as usize);
    let alpha = |x: usize, y: usize| i.rgba[(y * w + x) * 4 + 3] as f32;
    let used = |n: usize, f: &dyn Fn(usize) -> bool| {
        let first = (0..n).find(|v| f(*v)).unwrap_or(0);
        (first, (0..n).rev().find(|v| f(*v)).unwrap_or(n - 1) + 1)
    };
    let (x0, x1) = used(w, &|x| (0..h).any(|y| alpha(x, y) > 20.0));
    let (y0, y1) = used(h, &|y| (0..w).any(|x| alpha(x, y) > 20.0));
    let side = (x1 - x0).max(y1 - y0) as f32;
    let (left, top) = ((x0 + x1) as f32 / 2.0 - side / 2.0, (y0 + y1) as f32 / 2.0 - side / 2.0);
    // Averages the area under each pixel, 8 x 8 samples.
    let step = side / size as f32;
    let mut out = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let mut sum = 0.0;
            for n in 0..64 {
                let at = |v: usize, from: f32, s: usize| from + (v as f32 + (s as f32 + 0.5) / 8.0) * step;
                let (sx, sy) = (at(x, left, n % 8), at(y, top, n / 8));
                if sx >= 0.0 && sy >= 0.0 && (sx as usize) < w && (sy as usize) < h {
                    sum += alpha(sx as usize, sy as usize);
                }
            }
            let c = if white { 255 } else { 0 };
            out.extend([c, c, c, (sum / 64.0).round() as u8]);
        }
    }
    out
}

fn icon() -> HICON {
    // SAFETY: the pixel buffers hold as many bytes as the bitmaps read; the bitmaps are
    // copied by CreateIconIndirect and freed here.
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).clamp(16, 64);
        let color = logo(size as usize, dark_taskbar());
        let mask = vec![0u8; (size as usize).div_ceil(16) * 2 * size as usize];
        let color = CreateBitmap(size, size, 1, 32, color.as_ptr().cast());
        let mask = CreateBitmap(size, size, 1, 1, mask.as_ptr().cast());
        let i = CreateIconIndirect(&ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color });
        DeleteObject(color);
        DeleteObject(mask);
        i
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn until(what: &str, f: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(5);
        while !f() {
            assert!(Instant::now() < end, "timed out waiting for {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// The whole tray process but for the process: icon, snap tap, being asked to stop.
    #[test]
    fn runs_snap_tap_until_asked_to_stop() {
        let class = format!("RKDriverTest{}", std::process::id());
        let find = |c: &str| unsafe { FindWindowW(wide(c).as_ptr(), null()) } as isize;
        for snap_tap in [true, false] {
            let name = class.clone();
            let prefs = move || {
                let mut p = Prefs::load(None);
                (p.tray, p.snap_tap) = (true, snap_tap);
                p.snap_keyboards.insert("a keyboard that is not here".into());
                p
            };
            let (tell, told) = std::sync::mpsc::channel();
            let t = std::thread::spawn(move || {
                run_as(&prefs(), &name);
                tell.send(TRAY.take().is_none()).unwrap();
            });
            until("the tray", || find(&class) != 0);
            let hwnd = find(&class) as HWND;
            unsafe {
                PostMessageW(hwnd, WM_DEVICECHANGE, 7, 0);
                PostMessageW(hwnd, WM_SETTINGCHANGE, 0, 0);
            }
            std::thread::sleep(Duration::from_millis(400));
            assert!(told.try_recv().is_err(), "keeps running");
            unsafe { PostMessageW(hwnd, RegisterWindowMessageW(wide(rk_install::TRAY_STOP).as_ptr()), 0, 0) };
            assert!(told.recv_timeout(Duration::from_secs(5)).unwrap(), "everything was let go");
            assert_eq!(find(&class), 0);
            t.join().unwrap();
        }
    }

    #[test]
    fn icon_fills_its_space_in_both_colours() {
        for size in [16, 20, 24, 32] {
            for white in [false, true] {
                let p = logo(size, white);
                assert_eq!(p.len(), size * size * 4);
                assert!(p.chunks(4).all(|c| c[0] == if white { 255 } else { 0 }));
                let solid = |x: usize| (0..size).any(|y| p[(y * size + x) * 4 + 3] > 60);
                assert!(solid(1) && solid(size - 2), "reaches both sides at {size}");
            }
        }
        assert!(!icon().is_null());
        if let Some(dir) = std::env::var_os("RK_SHOTS") {
            let mut sheet = image::RgbaImage::new(320, 160);
            for (n, white) in [true, false].into_iter().enumerate() {
                let p = logo(16, white);
                for (x, y, c) in sheet.enumerate_pixels_mut().filter(|(x, ..)| *x as usize / 160 == n) {
                    let at = (y as usize / 10 * 16 + (x as usize % 160) / 10) * 4;
                    let (a, back) = (p[at + 3] as f32 / 255.0, if white { 32.0 } else { 238.0 });
                    let v = (p[at] as f32 * a + back * (1.0 - a)) as u8;
                    *c = image::Rgba([v, v, v, 255]);
                }
            }
            sheet.save(std::path::Path::new(&dir).join("tray-icon.png")).unwrap();
        }
    }
}
