//! The windows of programs: which belong to a button of the taskbar, and putting one at a place on the screen. That is done the way
//! the user would, with the snapping of Windows itself, so that Windows knows of it and offers something for the other half.
use crate::native::{self, Button};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;

/// A half or a quarter of the screen. For the whole of it a click on the icon is enough.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Zone {
    pub right: bool,
    pub part: Part,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Whole,
    Upper,
    Lower,
}

impl Zone {
    pub const ALL: [Zone; 6] = [
        Zone { right: false, part: Part::Whole }, Zone { right: true, part: Part::Whole },
        Zone { right: false, part: Part::Upper }, Zone { right: true, part: Part::Upper },
        Zone { right: false, part: Part::Lower }, Zone { right: true, part: Part::Lower },
    ];

    /// The one the pointer means on the screen \`m\`.
    pub fn at(p: POINT, m: RECT) -> Self {
        let (u, v) = ((p.x - m.left) as f32 / (m.right - m.left).max(1) as f32, (p.y - m.top) as f32 / (m.bottom - m.top).max(1) as f32);
        Self { right: u >= 0.5, part: if v < 0.3 { Part::Upper } else if v > 0.7 { Part::Lower } else { Part::Whole } }
    }

    /// Where that is in \`area\`, the screen without the taskbar.
    pub fn of(self, area: RECT) -> RECT {
        let (x, y) = ((area.left + area.right) / 2, (area.top + area.bottom) / 2);
        let r = if self.right { RECT { left: x, ..area } } else { RECT { right: x, ..area } };
        match self.part {
            Part::Whole => r,
            Part::Upper => RECT { bottom: y, ..r },
            Part::Lower => RECT { top: y, ..r },
        }
    }
}

/// The screen at a point, and what the taskbar leaves of it.
pub fn screen_at(p: POINT) -> (RECT, RECT) {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), &mut m) };
    (m.rcMonitor, m.rcWork)
}

fn class(h: HWND) -> String {
    let mut c = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut c) } as usize;
    String::from_utf16_lossy(&c[..n])
}

/// Where it is without the invisible frame around it.
fn seen(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32) };
    r
}

/// Whether it is the main window of a program, one that can have any size.
fn main_one(h: HWND) -> bool {
    unsafe {
        let (style, ex) = (GetWindowLongW(h, GWL_STYLE) as u32, GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        IsWindowVisible(h).as_bool() && cloaked == 0 && GetWindow(h, GW_OWNER).is_err() && ex & WS_EX_TOOLWINDOW.0 == 0
            && style & (WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0) == WS_THICKFRAME.0 | WS_MAXIMIZEBOX.0
            && !matches!(class(h).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
    }
}

/// All of them, the one used last first.
fn all() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        if main_one(h) {
            unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
        }
        true.into()
    }
    let mut out: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut out as *mut _ as isize)) };
    out
}

/// What `taskbar-lab windows` prints: how long it takes to tell which button every window belongs to.
pub fn list(apps: &[Button]) {
    let t = Instant::now();
    let all = all();
    println!("{} windows in {} ms", all.len(), t.elapsed().as_millis());
    for h in all {
        let t = Instant::now();
        let id = native::button_of(h, apps.iter());
        println!("{:>5} ms  {:<34} {}", t.elapsed().as_millis(), class(h), id.unwrap_or("-".into()));
    }
}

fn of(id: &str, apps: &[Button]) -> Vec<HWND> {
    all().into_iter().filter(|h| native::button_of(*h, apps.iter()).as_deref() == Some(id)).collect()
}

/// The program file of an app that runs.
pub fn file(id: &str, apps: &[Button]) -> Option<String> {
    use windows::Win32::System::Threading::*;
    unsafe extern "system" fn each(h: HWND, out: LPARAM) -> BOOL {
        if unsafe { IsWindowVisible(h).as_bool() && GetWindow(h, GW_OWNER).is_err() } {
            unsafe { (*(out.0 as *mut Vec<HWND>)).push(h) };
        }
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize)) };
    let h = all.into_iter().find(|h| native::button_of(*h, apps.iter()).as_deref() == Some(id))?;
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut path, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok.then(|| String::from_utf16_lossy(&path[..n as usize]))
    }
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// Waits until something is so, at most this long.
fn until(ms: u64, mut so: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        if so() {
            return true;
        }
        wait(15);
    }
    so()
}

/// Brings a window to the front. Windows does not let every program do that, so there are three ways.
fn front(h: HWND) -> bool {
    let there = || unsafe { GetForegroundWindow() } == h;
    unsafe {
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
            if until(500, there) {
                return true;
            }
        }
        let _ = SetForegroundWindow(h);
        if until(80, there) {
            return true;
        }
        SwitchToThisWindow(h, true);
        if until(150, there) {
            return true;
        }
        // seen at least, though without the keyboard
        for place in [HWND_TOPMOST, HWND_NOTOPMOST] {
            let _ = SetWindowPos(h, Some(place), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
    }
    false
}

/// Windows does not take keys while a program that runs as administrator is in front. A key that is held down then must not stay so:
/// every click would mean something else.
fn let_up(k: VIRTUAL_KEY) {
    let up = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP, ..Default::default() } } };
    let t = Instant::now();
    while unsafe { GetAsyncKeyState(k.0 as i32) } < 0 && t.elapsed() < Duration::from_secs(20) {
        unsafe { SendInput(&[up], size_of::<INPUT>() as i32) };
        wait(30);
    }
}

/// The keys for snapping. Windows has to have done the first step before the second one comes, and offers something for the other
/// half only when the Windows key is up again.
fn keys(then: &[VIRTUAL_KEY]) {
    let send = |k: VIRTUAL_KEY, up: bool| {
        let key = INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: k, dwFlags: KEYEVENTF_EXTENDEDKEY | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
        unsafe { SendInput(&[key], size_of::<INPUT>() as i32) };
    };
    send(VK_LWIN, false);
    for (i, k) in then.iter().enumerate() {
        if i > 0 {
            wait(180);
        }
        send(*k, false);
        send(*k, true);
    }
    send(VK_LWIN, true);
    wait(10);
    let_up(VK_LWIN);
}

/// Puts a window at a place of the screen \`area\` is from. False when it does not let itself be moved: one that runs as administrator.
fn put(h: HWND, zone: Zone, area: RECT) -> bool {
    let goal = zone.of(area);
    let near = |a: RECT| [a.left - goal.left, a.top - goal.top, a.right - goal.right, a.bottom - goal.bottom].iter().all(|d| d.abs() < 24);
    let first = front(h);
    unsafe {
        // from its own size, on the right screen: what the keys do depends on where it is
        if IsZoomed(h).as_bool() || IsWindowArranged(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
            wait(60);
        }
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let (w, t) = ((r.right - r.left).min(area.right - area.left), (r.bottom - r.top).min(area.bottom - area.top));
        if SetWindowPos(h, None, (area.left + area.right - w) / 2, (area.top + area.bottom - t) / 2, w, t, SWP_NOACTIVATE | SWP_NOZORDER).is_err() {
            log!("a window does not let itself be moved");
            return false;
        }
        let free = [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_LBUTTON].iter().all(|k| GetAsyncKeyState(k.0 as i32) >= 0);
        if first && free && GetForegroundWindow() == h {
            let side = if zone.right { VK_RIGHT } else { VK_LEFT };
            keys(&match zone.part { Part::Whole => vec![side], Part::Upper => vec![side, VK_UP], Part::Lower => vec![side, VK_DOWN] });
            if until(700, || IsWindowArranged(h).as_bool() && near(seen(h))) {
                return true;
            }
            log!("the snapping of Windows did not do it: {:?} instead of {goal:?}, placed by hand", seen(h));
        }
        if IsZoomed(h).as_bool() || IsIconic(h).as_bool() || IsWindowArranged(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
            wait(60);
        }
        // the frame that is not seen lies outside
        let mut r = RECT::default();
        let _ = GetWindowRect(h, &mut r);
        let s = seen(h);
        SetWindowPos(h, None, goal.left - (s.left - r.left), goal.top - (s.top - r.top), goal.right - goal.left + (s.left - r.left) + (r.right - s.right), goal.bottom - goal.top + (s.top - r.top) + (r.bottom - s.bottom), SWP_NOACTIVATE | SWP_NOZORDER | SWP_ASYNCWINDOWPOS).is_ok()
    }
}


static COUNT: AtomicU32 = AtomicU32::new(0);

/// Brings the app of a button to a place of the screen, and starts it before when it does not run. That takes a while: it is for a
/// thread of its own. False when nothing came of it.
pub fn land(id: &str, apps: &[Button], zone: Zone, area: RECT) -> bool {
    let (began, turn) = (Instant::now(), COUNT.fetch_add(1, Relaxed) + 1);
    let ms = || began.elapsed().as_millis();
    if let Some(h) = of(id, apps).first() {
        let (found, done) = (ms(), put(*h, zone, area));
        log!("a window that was open is placed: {done}, found after {found} ms, there after {} ms", ms());
        return done;
    }
    let old = all();
    let mut strange = vec![]; // new ones that belong to something else
    let started = start(id);
    let mut new = None;
    // some show a picture first and their window later. Another one that is pulled out meanwhile ends the wait
    while started && new.is_none() && began.elapsed() < Duration::from_secs(12) && COUNT.load(Relaxed) == turn {
        wait(50);
        for h in all().into_iter().filter(|h| !old.contains(h)) {
            if strange.iter().filter(|s| **s == h).count() < 6 {
                match native::button_of(h, apps.iter()) {
                    Some(b) if b == id => new = Some(h),
                    _ => strange.push(h),
                }
            }
        }
    }
    let found = ms();
    let done = new.is_some_and(|h| {
        wait(150); // it takes the size it had the last time
        put(h, zone, area)
    });
    log!("an app that was started is placed: {done}, started {started}, its window after {found} ms, there after {} ms", ms());
    done
}

/// Starts an app the way the Start menu does: the buttons of the taskbar cannot be clicked by a program.
fn start(id: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    let Some(app) = id.strip_prefix("Appid: ") else { return false };
    let open = |app: &str| {
        let what = if app.contains(":\\") { app.to_string() } else { format!("shell:AppsFolder\\{app}") };
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL) }.0 as isize > 32
    };
    // a browser profile has a button of its own, but nothing in the Start menu
    open(app) || app.split_once(".UserData").is_some_and(|(base, _)| open(base))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_goes_with_the_pointer_and_leaves_no_gap() {
        let screen = RECT { left: -1280, top: 0, right: 0, bottom: 1000 };
        let at = |x, y| Zone::at(POINT { x, y }, screen);
        assert_eq!((at(-1200, 500), at(-100, 500)), (Zone::ALL[0], Zone::ALL[1]));
        assert_eq!((at(-1200, 10), at(-10, 10), at(-1200, 990), at(-10, 990)), (Zone::ALL[2], Zone::ALL[3], Zone::ALL[4], Zone::ALL[5]));
        let area = RECT { bottom: 951, ..screen };
        let size = |r: RECT| (r.right - r.left) * (r.bottom - r.top);
        assert_eq!(Zone::ALL[..2].iter().map(|z| size(z.of(area))).sum::<i32>(), size(area));
        assert_eq!(Zone::ALL[2..].iter().map(|z| size(z.of(area))).sum::<i32>(), size(area));
    }
}
