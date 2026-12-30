//! The settings window: one little picture of the taskbar as it is chosen, the layout and the material with a drawing for each choice, the rest
//! as lines, and what is seldom wanted on a page behind that. Every change works at once and lasts until the program ends, or for every start
//! when that is said at the foot.
//!
//!   rows   what there is to choose, as data
//!   state  what is chosen, and what of that is kept
//!   place  where everything is
//!   scene  the little picture in numbers: how one look turns into another
//!   art    colours, letters and strokes
//!   paint  how it looks
//!   input  what a click and the keyboard do
mod art;
mod input;
mod paint;
mod place;
pub mod rows;
mod scene;
mod state;

pub use place::{BACK, KEEP};
pub use state::{change, config, init, looks, redraw, take};

use super::{menu, words::T};
use crate::{config as settings, light};
use input::{key, mods, press, record, recording, stop};
use paint::paint;
use place::{AROUND, SIZE, hit};
use state::S;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::Common::D2D_RECT_F, Dwm::*, Gdi::*};
use windows::Win32::System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance}, LibraryLoader::GetModuleHandleW};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::{Input::KeyboardAndMouse::{GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_SHIFT, VK_SNAPSHOT}, Shell::{ITaskbarList, TaskbarList}};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

/// The kind of its window, the only one of ours that has a button on the taskbar.
pub const CLASS: &str = "taskbar_lab_settings";
const LEFT: u32 = 0x02A3; // WM_MOUSELEAVE
const LEAST: f32 = 0.7; // how small it can be made, as a share of how it opens on a large screen

/// One step of what moves in the window, with every picture of the taskbar. A timer of its own would keep the thread both share
/// busy, and the taskbar would wait. True while something is on its way: it is wanted with every picture then.
pub fn step(dt: f32) -> bool {
    if S.with_borrow(|s| s.hwnd.is_none()) {
        return false;
    }
    let busy = state::step(light::pace(dt));
    if busy {
        redraw();
    } else if runs() {
        // the rest of the window stays as it is
        if let Some(h) = S.with_borrow(|s| s.hwnd) {
            let _ = unsafe { InvalidateRect(Some(h), Some(&pixels(h, AROUND)), false) };
        }
    }
    busy
}

/// Whether something goes on by itself: what falls in the picture. Thirty pictures a second are enough for that.
pub fn runs() -> bool {
    if !S.with_borrow(|s| s.hwnd).is_some_and(|h| unsafe { !IsIconic(h).as_bool() }) {
        return false;
    }
    S.with_borrow(|s| !s.more && s.config.as_ref().is_some_and(|c| c.shown().falling > 0))
}

/// Pixels per unit of the layout, and how far that is moved to be in the middle.
fn view(h: HWND) -> (f32, f32, f32) {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(h, &mut r) };
    let k = (r.right as f32 / SIZE.0).min(r.bottom as f32 / SIZE.1).max(0.3);
    (k, (r.right as f32 / k - SIZE.0) / 2., (r.bottom as f32 / k - SIZE.1) / 2.)
}

/// Where something in the window is, in its pixels.
fn pixels(h: HWND, r: D2D_RECT_F) -> RECT {
    let (k, x, y) = view(h);
    RECT { left: ((r.left + x) * k).floor() as i32, top: ((r.top + y) * k).floor() as i32, right: ((r.right + x) * k).ceil() as i32, bottom: ((r.bottom + y) * k).ceil() as i32 }
}

/// How much larger the window is than what is in it.
fn border(h: HWND) -> (i32, i32) {
    let (mut all, mut inside) = (RECT::default(), RECT::default());
    unsafe {
        let _ = GetWindowRect(h, &mut all);
        let _ = GetClientRect(h, &mut inside);
    }
    (all.right - all.left - inside.right, all.bottom - all.top - inside.bottom)
}

/// The place the pointer drags the window to, in the proportions it has. `edge`: which one is held, as Windows counts them.
fn shaped(r: RECT, edge: u32, border: (i32, i32), least: f32) -> RECT {
    let (w, h) = ((r.right - r.left - border.0) as f32 / SIZE.0, (r.bottom - r.top - border.1) as f32 / SIZE.1);
    let k = match edge {
        WMSZ_LEFT | WMSZ_RIGHT => w,
        WMSZ_TOP | WMSZ_BOTTOM => h,
        _ => w.max(h),
    }.max(least);
    let (w, h) = ((k * SIZE.0).round() as i32 + border.0, (k * SIZE.1).round() as i32 + border.1);
    let (mut r, left, top) = (r, matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT), matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT));
    if left { r.left = r.right - w } else { r.right = r.left + w }
    if top { r.top = r.bottom - h } else { r.bottom = r.top + h }
    r
}

/// Closes the window and gives back what it was painted with. Direct2D ends the program with an error when that is left to
/// the very end.
pub fn close() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        let _ = unsafe { DestroyWindow(h) };
    }
    S.with_borrow_mut(|s| s.art = None);
}

fn title() -> HSTRING {
    HSTRING::from(format!("{} {}", T("TaskbarLab 设置", "TaskbarLab 設定", "TaskbarLab Settings").say(), env!("CARGO_PKG_VERSION")))
}

/// Another language: the title is that of Windows, all else is painted anew.
fn rename() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        let _ = unsafe { SetWindowTextW(h, &title()) };
    }
}

/// The same with the page for what is no look: that is all the card of the island does not have.
pub fn open_more() {
    open();
    S.with_borrow_mut(|s| (s.more, s.hot, s.focus) = (true, None, None));
    redraw();
}

pub fn open() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let made = || -> Result<HWND> {
        unsafe {
            let inst = GetModuleHandleW(None)?;
            let class = w!("taskbar_lab_settings");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let dpi = GetDpiForSystem();
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default())?;
            let k = (dpi as f32 / 96.).min((area.bottom - area.top - 70) as f32 / SIZE.1).min((area.right - area.left - 40) as f32 / SIZE.0);
            let k = S.with_borrow(|s| s.zoom).unwrap_or(k);
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_THICKFRAME;
            let mut r = RECT { left: 0, top: 0, right: (SIZE.0 * k) as i32, bottom: (SIZE.1 * k) as i32 };
            AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi)?;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            // where the tray is: lower right, but for a taskbar at the top or the left
            let (side, near) = crate::native::edge();
            let x = if side && near { area.left + 24 } else { area.right - w - 24 };
            let y = if !side && near { area.top + 24 } else { (area.bottom - h - 24).max(area.top) };
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, &title(), style, x, y, w, h, None, None, Some(inst.into()), None)?;
            for (n, kind) in [(16usize, ICON_SMALL), (32, ICON_BIG)] {
                if let Ok(i) = menu::hicon(n * 2) {
                    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize)));
                }
            }
            Ok(hwnd)
        }
    };
    match made() {
        Ok(h) => {
            let auto = settings::autostart();
            S.with_borrow_mut(|s| (s.hwnd, s.auto, s.focus) = (Some(h), auto, None));
            state::step(f32::INFINITY);
            let dark = i32::from(!light::apps());
            unsafe {
                let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
                // its title is a part of it
                let tone = COLORREF(art::GROUND[dark as usize].swap_bytes() >> 8);
                let _ = DwmSetWindowAttribute(h, DWMWA_CAPTION_COLOR, &tone as *const _ as _, 4);
                // not seen before it is painted: a window without anything in it is black
                let on = BOOL::from(true);
                let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const _ as _, 4);
                let _ = ShowWindow(h, SW_SHOW);
                let _ = UpdateWindow(h);
                let _ = DwmFlush();
                let off = BOOL::from(false);
                let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &off as *const _ as _, 4);
                let _ = SetForegroundWindow(h);
            }
        }
        Err(e) => eprintln!("settings window: {e}"),
    }
}

/// Gives the window a new button. After it was dragged to another screen Windows leaves the old one on the taskbar it came from.
fn anew(h: HWND) -> Result<()> {
    unsafe {
        let list: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        list.HrInit()?;
        list.DeleteTab(h)?;
        list.AddTab(h)?;
        list.ActivateTab(h)
    }
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || {
        let (k, x, y) = view(h);
        ((l.0 & 0xFFFF) as i16 as f32 / k - x, (l.0 >> 16 & 0xFFFF) as i16 as f32 / k - y)
    };
    match m {
        WM_PAINT => {
            // only what falls has moved: then it is enough to paint the picture
            let (mut now, all) = (RECT::default(), pixels(h, AROUND));
            let _ = unsafe { GetUpdateRect(h, Some(&mut now), false) };
            let part = now.left >= all.left && now.top >= all.top && now.right <= all.right && now.bottom <= all.bottom;
            if let Err(e) = paint(h, part) {
                eprintln!("settings: {e}");
                S.with_borrow_mut(|s| s.art = None);
            }
            let _ = unsafe { ValidateRect(Some(h), None) };
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => {
            S.with_borrow_mut(|s| s.focus = None);
            match hit(at()) {
                Some(s) => press(s),
                None => _ = stop(),
            }
        }
        WM_MOUSEMOVE => {
            let hot = hit(at());
            let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut leave) };
            if S.with_borrow_mut(|s| std::mem::replace(&mut s.hot, hot) != hot) {
                redraw();
            }
        }
        // nothing is tried on any more
        LEFT => {
            S.with_borrow_mut(|s| s.hot = None);
            redraw();
        }
        WM_SETCURSOR if l.0 as u32 & 0xFFFF == HTCLIENT => unsafe {
            let hand = S.with_borrow(|s| s.hot.is_some());
            SetCursor(LoadCursorW(None, if hand { IDC_HAND } else { IDC_ARROW }).ok());
            return LRESULT(1);
        },
        // while keys are being chosen every one is meant for that. The one for a picture of the screen is only told when it goes up
        WM_KEYDOWN | WM_SYSKEYDOWN if recording() => if l.0 >> 30 & 1 == 0 { record(w.0 as u16, mods()) },
        WM_KEYUP | WM_SYSKEYUP if recording() => if w.0 as u16 == VK_SNAPSHOT.0 { record(VK_SNAPSHOT.0, mods()) } else { redraw() },
        WM_SYSCHAR if w.0 != 32 => {} // Windows would only make a sound
        WM_KILLFOCUS => _ = stop(),
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => _ = unsafe { DestroyWindow(h) },
        WM_KEYDOWN if key(w.0 as u16, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0) => {}
        // another scaling: Windows tells how big it is to be on that screen
        WM_DPICHANGED => unsafe {
            let r = &*(l.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        },
        WM_SIZE => {
            let art = S.with_borrow(|s| s.art.clone());
            if art.is_some_and(|a| a.resize(l.0 as u32 & 0xFFFF, l.0 as u32 >> 16 & 0xFFFF).is_err()) {
                S.with_borrow_mut(|s| s.art = None);
            }
            redraw();
        }
        WM_SIZING => unsafe {
            let r = &mut *(l.0 as *mut RECT);
            *r = shaped(*r, w.0 as u32, border(h), LEAST * GetDpiForWindow(h) as f32 / 96.);
            return LRESULT(1);
        },
        WM_ENTERSIZEMOVE => S.with_borrow_mut(|s| s.screen = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize),
        WM_EXITSIZEMOVE => {
            S.with_borrow_mut(|s| s.zoom = Some(view(h).0));
            let now = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize;
            if S.with_borrow_mut(|s| std::mem::replace(&mut s.screen, now)) != now {
                if let Err(e) = anew(h) {
                    log!("ERROR the button of the settings stays where it was: {e}");
                }
            }
        }
        WM_DESTROY => {
            stop();
            S.with_borrow_mut(|s| (s.hwnd, s.art, s.hot, s.focus, s.error) = (None, None, None, None, String::new()));
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dragged_at_any_edge_it_keeps_its_proportions_and_the_other_edge_stays() {
        let (start, border) = (RECT { left: 100, top: 100, right: 100 + 400 + 16, bottom: 100 + SIZE.1 as i32 + 39 }, (16, 39));
        for edge in [WMSZ_LEFT, WMSZ_RIGHT, WMSZ_TOP, WMSZ_BOTTOM, WMSZ_TOPLEFT, WMSZ_TOPRIGHT, WMSZ_BOTTOMLEFT, WMSZ_BOTTOMRIGHT] {
            for by in [-400, -50, 0, 90, 300] {
                let mut r = start;
                if matches!(edge, WMSZ_LEFT | WMSZ_TOPLEFT | WMSZ_BOTTOMLEFT) { r.left -= by }
                if matches!(edge, WMSZ_RIGHT | WMSZ_TOPRIGHT | WMSZ_BOTTOMRIGHT) { r.right += by }
                if matches!(edge, WMSZ_TOP | WMSZ_TOPLEFT | WMSZ_TOPRIGHT) { r.top -= by }
                if matches!(edge, WMSZ_BOTTOM | WMSZ_BOTTOMLEFT | WMSZ_BOTTOMRIGHT) { r.bottom += by }
                let n = shaped(r, edge, border, LEAST);
                let (w, h) = ((n.right - n.left - 16) as f32 / SIZE.0, (n.bottom - n.top - 39) as f32 / SIZE.1);
                assert!((w - h).abs() < 0.003 && w >= LEAST - 0.002 && (by >= 0) == (w >= 0.999), "{edge} {by}: {w} {h}");
                assert!(n.left == start.left || n.right == start.right);
                assert!(n.top == start.top || n.bottom == start.bottom);
            }
        }
    }
}
