//! The words in what is chosen. The Snipping Tool of Windows reads them, far better than what Windows offers to other programs, but only the
//! user can ask it: so its keys are pressed here, the same part is dragged over once more, and what it has read is copied. Whenever that does
//! not go as it should nothing more is pressed, and what is on the screen by then is left to the user. What was read is only
//! kept while the island offers to look at it, and never written down.
use super::{KEPT, Told, clip, occupy, parts::Shot, select, tell};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
use windows::Win32::System::DataExchange::{GetClipboardSequenceNumber, IsClipboardFormatAvailable};
use windows::Win32::System::{Ole::CF_UNICODETEXT, Threading::*};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;

/// The first one that surely has it, its first two numbers.
const SINCE: (u32, u32) = (11, 2505);
static CAN: AtomicBool = AtomicBool::new(false);

/// Whether there is something that reads, as it was when the screen was frozen last.
pub fn can() -> bool {
    CAN.load(Relaxed)
}

/// Looks for it: it can be updated or removed at any time.
pub fn look() {
    CAN.store(tool().is_some_and(|n| enough(&n)), Relaxed);
}

/// The full name of the Snipping Tool that is installed.
fn tool() -> Option<String> {
    let of = w!("Microsoft.ScreenSketch_8wekyb3d8bbwe");
    unsafe {
        let (mut n, mut long) = (0, 0);
        let _ = GetPackagesByPackageFamily(of, &mut n, None, &mut long, None);
        if n == 0 || long == 0 {
            return None;
        }
        let (mut names, mut text) = (vec![PWSTR::null(); n as usize], vec![0u16; long as usize]);
        GetPackagesByPackageFamily(of, &mut n, Some(names.as_mut_ptr()), &mut long, Some(PWSTR(text.as_mut_ptr()))).ok().ok()?;
        names.first()?.to_string().ok()
    }
}

/// "Microsoft.ScreenSketch_11.2610.26.0_x64__8wekyb3d8bbwe"
fn enough(name: &str) -> bool {
    let mut n = name.split('_').nth(1).unwrap_or_default().split('.').map(|v| v.parse::<u32>().unwrap_or(0));
    (n.next().unwrap_or(0), n.next().unwrap_or(0)) >= SINCE
}

/// Why it has ended before there were words.
#[derive(Debug, PartialEq)]
enum End {
    Held,  // a key or a button is not let go
    Shut,  // it has not come
    Place, // its own buttons are in the way
    Moved, // the user has taken the mouse
    Left,  // it has gone, or something else has come to the front
    Mute,  // there are no words
}

/// Reads what is at `r` on the screens, and looks like `shot`. Nothing of ours is over it any more. `still`: that shows it, and is closed then.
pub fn read(r: RECT, shot: Shot, still: Option<HWND>) {
    occupy(true);
    let still = still.map(|h| h.0 as isize);
    std::thread::spawn(move || {
        let done = run(r);
        if let Some(h) = still {
            let _ = unsafe { PostMessageW(Some(HWND(h as _)), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        occupy(false);
        match done {
            Ok(()) => tell(match got() {
                Some(text) => {
                    let n = text.chars().filter(|c| !c.is_whitespace()).count() as u32;
                    *KEPT.lock().unwrap() = Some((shot, text));
                    Told::Read(n)
                }
                None => Told::Copied,
            }),
            Err(e) => {
                log!("no words: {e:?}");
                // in all other cases the user sees how far it has come
                match e {
                    End::Held | End::Shut | End::Place => tell(Told::Failed),
                    End::Mute => tell(Told::Blank),
                    _ => {}
                }
            }
        }
    });
}

/// What was copied, when there is an island that can offer it. The tool puts it there twice: before that it is not disturbed.
fn got() -> Option<String> {
    unsafe { FindWindowW(w!("taskbar_lab_island"), None) }.ok()?;
    let (mut last, mut since) = (0, Instant::now());
    until(1500, || {
        let n = unsafe { GetClipboardSequenceNumber() };
        if std::mem::replace(&mut last, n) != n {
            since = Instant::now();
        }
        since.elapsed() > Duration::from_millis(250)
    });
    clip::words().filter(|t| !t.trim().is_empty())
}

fn wait(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn until(ms: u64, mut so: impl FnMut() -> bool) -> bool {
    let t = Instant::now();
    loop {
        if so() {
            return true;
        }
        if t.elapsed() > Duration::from_millis(ms) {
            return false;
        }
        wait(20);
    }
}

fn free() -> bool {
    ![VK_LBUTTON, VK_RBUTTON, VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN, VK_T, VK_RETURN].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0)
}

/// Whether that program is in front, and with a window that covers `r`: it has small ones as well.
fn over(r: &RECT) -> bool {
    unsafe {
        let (h, mut pid, mut at) = (GetForegroundWindow(), 0, RECT::default());
        if GetWindowRect(h, &mut at).is_err() || at.left > r.left || at.top > r.top || at.right < r.right || at.bottom < r.bottom {
            return false;
        }
        GetWindowThreadProcessId(h, Some(&mut pid));
        let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut path, mut n) = ([0u16; 1024], 1024u32);
        let ok = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(p);
        ok && String::from_utf16_lossy(&path[..n as usize]).to_lowercase().ends_with("\\snippingtool.exe")
    }
}

/// Presses them one after the other, and lets them go the other way round.
fn press(keys: &[VIRTUAL_KEY]) {
    let one = |k: &VIRTUAL_KEY, up: bool| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: *k, dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) }, ..Default::default() } } };
    let all: Vec<INPUT> = keys.iter().map(|k| one(k, false)).chain(keys.iter().rev().map(|k| one(k, true))).collect();
    unsafe { SendInput(&all, size_of::<INPUT>() as i32) };
}

/// The button of the mouse that is held.
struct Button;

impl Button {
    fn send(down: bool) {
        // where the two have changed places the right one is the first
        let how = match (unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0, down) {
            (false, true) => MOUSEEVENTF_LEFTDOWN,
            (false, false) => MOUSEEVENTF_LEFTUP,
            (true, true) => MOUSEEVENTF_RIGHTDOWN,
            (true, false) => MOUSEEVENTF_RIGHTUP,
        };
        let i = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: how, ..Default::default() } } };
        unsafe { SendInput(&[i], size_of::<INPUT>() as i32) };
    }

    fn down() -> Self {
        Self::send(true);
        Self
    }
}

impl Drop for Button {
    fn drop(&mut self) {
        Self::send(false);
    }
}

/// From which corner to which one it is dragged. The buttons of the tool are at the middle of the upper edge of a screen: it cannot begin there.
fn way(r: &RECT, screens: &[(RECT, f32)]) -> Option<((i32, i32), (i32, i32))> {
    let (a, b, c, d) = (r.left, r.top, r.right - 1, r.bottom - 1);
    let clear = |(x, y): (i32, i32)| !screens.iter().any(|(s, k)| ((s.left + s.right) / 2 - x).abs() < (260. * k) as i32 && y >= s.top && y < s.top + (110. * k) as i32);
    [((a, b), (c, d)), ((c, b), (a, d)), ((a, d), (c, b)), ((c, d), (a, b))].into_iter().find(|w| clear(w.0))
}

fn run(r: RECT) -> std::result::Result<(), End> {
    let (from, to) = way(&r, &select::screens()).ok_or(End::Place)?;
    if !until(1500, free) {
        return Err(End::Held);
    }
    // ours has to be gone from the screen, or it would read that
    (0..2).for_each(|_| _ = unsafe { DwmFlush() });
    press(&[VK_LWIN, VK_SHIFT, VK_T]);
    if !until(3000, || over(&r)) {
        return Err(End::Shut);
    }
    // it fades in, and what is dragged before that is lost
    wait(350);
    let mut was = POINT::default();
    let _ = unsafe { GetCursorPos(&mut was) };
    drag(from, to, || over(&r))?;
    let _ = unsafe { SetCursorPos(was.x, was.y) };

    let before = unsafe { GetClipboardSequenceNumber() };
    let copied = || unsafe { GetClipboardSequenceNumber() != before && IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() };
    // nobody tells when it has read: it is asked until it answers
    for _ in 0..10 {
        if until(350, copied) {
            return Ok(());
        }
        if !over(&r) {
            return if until(300, copied) { Ok(()) } else { Err(End::Left) };
        }
        if free() {
            press(&[VK_CONTROL, VK_A]);
            press(&[VK_CONTROL, VK_C]);
        }
    }
    if until(350, copied) {
        return Ok(());
    }
    // without words it waits for another part to be chosen, and says nothing: nobody would know why the screen is dark
    if over(&r) && free() {
        press(&[VK_ESCAPE]);
    }
    Err(End::Mute)
}

/// Drags over it. The hand on the mouse is never quite still, but whoever really moves it wants something else.
fn drag(from: (i32, i32), to: (i32, i32), there: impl Fn() -> bool) -> std::result::Result<(), End> {
    const STEPS: i32 = 10;
    let go = |(x, y): (i32, i32)| {
        let mut p = POINT::default();
        let _ = unsafe { SetCursorPos(x, y) };
        wait(20);
        unsafe { GetCursorPos(&mut p) }.is_ok() && (p.x - x).abs().max((p.y - y).abs()) < 60
    };
    if !free() || !go(from) {
        return Err(End::Moved);
    }
    if !there() {
        return Err(End::Left);
    }
    let _held = Button::down();
    wait(40);
    for k in 1..=STEPS {
        if !go((from.0 + (to.0 - from.0) * k / STEPS, from.1 + (to.1 - from.1) * k / STEPS)) {
            return Err(End::Moved);
        }
    }
    wait(40);
    let _ = unsafe { SetCursorPos(to.0, to.1) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_tool_that_can_read_is_asked() {
        let of = |v: &str| enough(&format!("Microsoft.ScreenSketch_{v}_x64__8wekyb3d8bbwe"));
        assert!(of("11.2610.26.0") && of("11.2505.0.0") && of("12.0.0.0"));
        assert!(!of("11.2409.25.0") && !of("10.2008.2277.0") && !enough("") && !enough("Microsoft.ScreenSketch"));
    }

    #[test]
    fn it_never_begins_on_the_buttons_of_the_tool() {
        let screens = [(RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, 1.5), (RECT { left: -1920, top: 0, right: 0, bottom: 1080 }, 1.)];
        let of = |left, top, right, bottom| way(&RECT { left, top, right, bottom }, &screens);
        assert_eq!(of(300, 400, 900, 600), Some(((300, 400), (899, 599))), "as anybody would");
        assert_eq!(of(1200, 20, 2000, 600), Some(((1999, 20), (1200, 599))));
        assert_eq!(of(1100, 20, 1500, 600), Some(((1100, 599), (1499, 20))));
        assert_eq!(of(1200, 20, 1400, 90), None, "all of it lies there");
        assert_eq!(of(-1000, 10, -900, 80), None, "on the other screen too");
    }
}
