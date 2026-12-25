//! Where the button of the mouse went down and up. A look now and then comes too late for that: the pointer can be an icon further by
//! then, and Windows takes the place of that very moment. It is told of every movement here, so only while the pointer is near a taskbar.
//! Nothing is held back or changed, and the keyboard is not asked for.
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST};
use windows::Win32::UI::{Input::*, WindowsAndMessaging::*};
use windows::core::*;

/// The last time it went down, and up.
static LAST: Mutex<[Option<(POINT, Instant)>; 2]> = Mutex::new([None; 2]);
static WANTED: AtomicUsize = AtomicUsize::new(0); // how many taskbars the pointer is near to
static THREAD: OnceLock<u32> = OnceLock::new();
const CHANGE: u32 = WM_APP + 1;

/// Asks for it as long as it is there.
pub struct Ear;

impl Ear {
    pub fn new() -> Self {
        WANTED.fetch_add(1, Relaxed);
        change();
        Self
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        WANTED.fetch_sub(1, Relaxed);
        change();
    }
}

/// Where it went down, for somebody who has first seen it down at `seen`.
pub fn press(seen: Instant) -> Option<POINT> {
    LAST.lock().unwrap()[0].filter(|(_, t)| *t + Duration::from_millis(300) > seen).map(|l| l.0)
}

/// Where it went up again after that.
pub fn release(seen: Instant) -> Option<POINT> {
    LAST.lock().unwrap()[1].filter(|(_, t)| *t > seen).map(|l| l.0)
}

fn change() {
    let thread = *THREAD.get_or_init(|| {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            if let Err(e) = listen(tx) {
                log!("ERROR the mouse cannot be listened to: {e}");
            }
        });
        rx.recv().unwrap_or(0)
    });
    if thread != 0 {
        let _ = unsafe { PostThreadMessageW(thread, CHANGE, WPARAM(0), LPARAM(0)) };
    }
}

fn listen(ready: mpsc::Sender<u32>) -> Result<()> {
    unsafe {
        // a window nobody sees, for the messages
        let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None)?;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
        let _ = ready.send(GetCurrentThreadId());
        let (mut m, mut on) = (MSG::default(), false);
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            match m.message {
                CHANGE => {
                    let want = WANTED.load(Relaxed) > 0;
                    if want != on {
                        on = want;
                        ask(h, on)?;
                    }
                }
                WM_INPUT => {
                    note(HRAWINPUT(m.lParam.0 as _));
                    DispatchMessageW(&m); // it cleans up
                }
                _ => {
                    DispatchMessageW(&m);
                }
            }
        }
        Ok(())
    }
}

fn ask(h: HWND, on: bool) -> Result<()> {
    let mouse = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 2, dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE }, hwndTarget: if on { h } else { HWND::default() } };
    unsafe { RegisterRawInputDevices(&[mouse], size_of::<RAWINPUTDEVICE>() as u32) }
}

fn note(input: HRAWINPUT) {
    let (mut r, mut n) = (RAWINPUT::default(), size_of::<RAWINPUT>() as u32);
    let flags = unsafe {
        if GetRawInputData(input, RID_INPUT, Some(&mut r as *mut _ as _), &mut n, size_of::<RAWINPUTHEADER>() as u32) == u32::MAX || r.header.dwType != RIM_TYPEMOUSE.0 {
            return;
        }
        r.data.mouse.Anonymous.Anonymous.usButtonFlags as u32
    };
    for (k, flag) in [RI_MOUSE_LEFT_BUTTON_DOWN, RI_MOUSE_LEFT_BUTTON_UP].into_iter().enumerate() {
        let mut p = POINT::default();
        if flags & flag != 0 && unsafe { GetCursorPos(&mut p) }.is_ok() {
            LAST.lock().unwrap()[k] = Some((p, Instant::now()));
        }
    }
}
