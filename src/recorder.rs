//! Reads physical key presses while this app's own window is in front.
//!
//! The toolkit does not report left/right modifiers, the Windows key or Print,
//! which macros need, so this listens to Windows raw input. It exists only while
//! a macro is being recorded or the key test is visible, and ignores everything
//! typed into other programs.
use std::sync::mpsc::{Receiver, channel};
use std::thread::JoinHandle;
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK, RIDEV_REMOVE,
    RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, HWND_MESSAGE, MSG, PostThreadMessageW, RegisterClassW, WM_INPUT, WM_QUIT, WNDCLASSW,
};

#[derive(Clone, Copy, Debug)]
pub struct Stroke {
    pub key: u16,
    pub release: bool,
    pub at: Instant,
}

pub struct Recorder {
    rx: Receiver<Stroke>,
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

const E0: u16 = 2;
const E1: u16 = 4;

fn decode(make: u16, flags: u16, vkey: u16) -> Option<(u16, bool)> {
    // VKey 255 marks half of a multi-byte sequence.
    if vkey == 255 {
        return None;
    }
    crate::keys::from_scancode(make, flags & E0 != 0, flags & E1 != 0).map(|k| (k, flags & 1 != 0))
}

unsafe extern "system" fn window_proc(w: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(w, m, wp, lp) }
}

fn ours_in_front() -> bool {
    let mut pid = 0;
    // SAFETY: plain queries; `pid` outlives the call.
    unsafe {
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == GetCurrentProcessId()
    }
}

fn read(input: HRAWINPUT) -> Option<(u16, bool)> {
    // SAFETY: the buffer is a RAWINPUT, sized and aligned as Windows expects, and
    // the keyboard member is only read when the header says it is one.
    unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let n = GetRawInputData(input, RID_INPUT, (&raw mut raw).cast(), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        if n == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD {
            return None;
        }
        let k = raw.data.keyboard;
        decode(k.MakeCode, k.Flags, k.VKey)
    }
}

impl Recorder {
    /// `wake` is called for each stroke.
    pub fn start(wake: impl Fn() + Send + 'static) -> Option<Self> {
        let (tx, rx) = channel();
        let (ready, started) = channel();
        let thread = std::thread::spawn(move || {
            let class: Vec<u16> = "RkDriverRawInput\0".encode_utf16().collect();
            let device =
                |flags, target| RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: flags, hwndTarget: target };
            // SAFETY: a private message-only window, created, used and destroyed on
            // this thread; all pointers are to locals that outlive the calls.
            unsafe {
                let module = GetModuleHandleW(std::ptr::null());
                let mut wc: WNDCLASSW = std::mem::zeroed();
                wc.lpfnWndProc = Some(window_proc);
                wc.hInstance = module;
                wc.lpszClassName = class.as_ptr();
                RegisterClassW(&wc);
                let window = CreateWindowExW(
                    0,
                    class.as_ptr(),
                    class.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    std::ptr::null_mut(),
                    module,
                    std::ptr::null(),
                );
                let size = size_of::<RAWINPUTDEVICE>() as u32;
                let ok = !window.is_null() && RegisterRawInputDevices(&device(RIDEV_INPUTSINK, window), 1, size) != 0;
                let _ = ready.send(ok.then(|| GetCurrentThreadId()));
                if !ok {
                    return;
                }
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_INPUT
                        && ours_in_front()
                        && let Some((key, release)) = read(msg.lParam as HRAWINPUT)
                    {
                        let _ = tx.send(Stroke { key, release, at: Instant::now() });
                        wake();
                    }
                    DispatchMessageW(&msg);
                }
                RegisterRawInputDevices(&device(RIDEV_REMOVE, std::ptr::null_mut()), 1, size);
                DestroyWindow(window);
            }
        });
        let thread_id = started.recv().ok()??;
        Some(Recorder { rx, thread_id, thread: Some(thread) })
    }

    pub fn poll(&self) -> Option<Stroke> {
        self.rx.try_recv().ok()
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        // SAFETY: posting to a thread id is harmless even if it already ended.
        unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_strokes() {
        assert_eq!(decode(0x1E, 0, 0x41), Some((4, false)));
        assert_eq!(decode(0x1E, 1, 0x41), Some((4, true)));
        assert_eq!(decode(0x1D, E0, 0x11), Some((228, false)));
        assert_eq!(decode(0x1D, E1, 0x13), Some((72, false)));
        assert_eq!(decode(0x2A, E0, 255), None);
    }

    #[test]
    fn starts_and_stops_cleanly() {
        for _ in 0..3 {
            let r = Recorder::start(|| {}).expect("raw input");
            assert!(r.poll().is_none());
        }
    }
}
