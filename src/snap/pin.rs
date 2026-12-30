//! A picture that stays above all windows. The shadow and the round corners are those Windows gives to its own windows; what is copied or
//! saved is the whole picture as it was taken.
use super::{clip, counted, occupy, parts::{self, CROSS, MARK, Sheet, Shot}, select::screens, tell, Told};
use crate::settings::words::T;
use std::cell::RefCell;
use std::rc::Rc;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;

pub const NAME: &str = "taskbar_lab_pin";
const CLASS: PCWSTR = w!("taskbar_lab_pin");
const WM_MOUSELEAVE: u32 = 0x02A3;
const SAID: usize = 1; // the timer that ends what is said on it

struct Pin {
    hwnd: HWND,
    shot: Rc<Shot>,
    sheet: Sheet, // the same, to paint with
    zoom: f32,
    seen: u8, // percent
    hot: bool,
    on_cross: bool,
    down: Option<(POINT, POINT, bool)>, // where the pointer and the window were, and whether it is on the cross
    twice: bool,
    says: Option<String>,
}

thread_local! {
    static PINS: RefCell<Vec<Pin>> = const { RefCell::new(vec![]) };
}

fn with<R>(h: HWND, f: impl FnOnce(&mut Pin) -> R) -> Option<R> {
    PINS.with(|p| p.try_borrow_mut().ok()?.iter_mut().find(|p| p.hwnd == h).map(f))
}

/// The next size, one step of the wheel on. It stops at the size it was taken in.
fn zoomed(zoom: f32, steps: f32, (w, h): (i32, i32)) -> f32 {
    let next = zoom * 1.1f32.powf(steps);
    let next = if (zoom - 1.) * (next - 1.) < -1e-6 { 1. } else { next };
    let (small, large) = (w.min(h) as f32, w.max(h) as f32);
    // it can always be taken, and never gets larger than a few screens
    next.clamp((28. / small).min(1.), (9000. / large).clamp(1., 6.))
}

/// Fills a larger picture, each pixel out of the four around its place: Windows only makes steps of them.
fn larger(from: &Shot, to: &mut [u8], (w, h): (usize, usize)) {
    let (fw, fh) = (from.w as usize, from.h as usize);
    // the two next to it, and how much of the second one, of 256
    let place = |i: usize, n: usize, of: usize| {
        let at = ((i as f32 + 0.5) * of as f32 / n as f32 - 0.5).clamp(0., (of - 1) as f32);
        (at as usize, (at as usize + 1).min(of - 1), (at.fract() * 256.) as u32)
    };
    let xs: Vec<_> = (0..w).map(|x| place(x, w, fw)).collect();
    for (y, row) in to.chunks_exact_mut(w * 4).enumerate() {
        let (a, b, k) = place(y, h, fh);
        let (a, b) = (&from.px[a * fw * 4..][..fw * 4], &from.px[b * fw * 4..][..fw * 4]);
        for (p, (l, r, j)) in row.chunks_exact_mut(4).zip(&xs) {
            for c in 0..4 {
                let of = |s: &[u8]| s[l * 4 + c] as u32 * (256 - j) + s[r * 4 + c] as u32 * j;
                p[c] = ((of(a) * (256 - k) + of(b) * k) >> 16) as u8;
            }
        }
    }
}

/// The window with another size, so that what is below the pointer stays there.
fn around(r: &RECT, (w, h): (i32, i32), at: POINT) -> RECT {
    let along = |a: i32, z: i32, p: i32, n: i32| a + ((p - a) as f32 * (1. - n as f32 / (z - a).max(1) as f32)).round() as i32;
    let (left, top) = (along(r.left, r.right, at.x, w), along(r.top, r.bottom, at.y, h));
    RECT { left, top, right: left + w, bottom: top + h }
}

/// In the middle of the screen, a little further for each that is there already, and small enough to be seen as a whole.
fn middle(on: &RECT, (w, h): (i32, i32), nth: usize) -> (RECT, f32) {
    let (sw, sh) = (on.right - on.left, on.bottom - on.top);
    let zoom = (sw as f32 * 0.8 / w as f32).min(sh as f32 * 0.8 / h as f32).min(1.);
    let (w, h) = (((w as f32 * zoom) as i32).max(1), ((h as f32 * zoom) as i32).max(1));
    let by = (nth % 6) as i32 * 28;
    let (left, top) = (on.left + (sw - w) / 2 + by, on.top + (sh - h) / 2 + by);
    (RECT { left, top, right: left + w, bottom: top + h }, zoom)
}

/// `at`: where it was taken. None = it comes from the clipboard.
pub fn add(shot: Shot, at: Option<RECT>) {
    if let Err(e) = make(shot, at) {
        log!("ERROR a picture does not stay: {e}");
        tell(Told::Failed);
    }
}

fn make(shot: Shot, at: Option<RECT>) -> Result<()> {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let (r, zoom) = at.map_or_else(|| {
            let all = screens();
            let on = all.iter().find(|s| super::choice::inside(&s.0, (p.x, p.y))).or(all.first()).map_or(RECT { left: 0, top: 0, right: 1280, bottom: 720 }, |s| s.0);
            middle(&on, (shot.w, shot.h), PINS.with_borrow(|p| p.len()))
        }, |r| (r, 1.));
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(on_pin), hInstance: inst.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let sheet = Sheet::of(&shot)?;
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, CLASS, w!("taskbar-lab"), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, None, None, Some(inst.into()), None)?;
        let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        PINS.with_borrow_mut(|p| p.push(Pin { hwnd, shot: Rc::new(shot), sheet, zoom, seen: 100, hot: false, on_cross: false, down: None, twice: false, says: None }));
        hide(false); // a new one is to be seen, and the others with it
        Ok(())
    }
}

/// All of them.
pub fn hide(on: bool) {
    let all: Vec<HWND> = PINS.with_borrow(|p| p.iter().map(|p| p.hwnd).collect());
    for h in &all {
        let _ = unsafe { ShowWindow(*h, if on { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
    }
    counted(all.len(), on && !all.is_empty());
}

pub fn wipe() {
    let all = PINS.take();
    all.iter().for_each(|p| _ = unsafe { DestroyWindow(p.hwnd) });
    counted(0, false);
}

fn close(h: HWND) {
    let gone = PINS.with(|p| p.try_borrow_mut().ok().and_then(|mut p| p.iter().position(|p| p.hwnd == h).map(|i| p.remove(i))));
    if gone.is_some() {
        let _ = unsafe { DestroyWindow(h) };
        occupy(false);
        counted(PINS.with_borrow(|p| p.len()), false);
    }
}

fn copy(h: HWND) {
    let Some(s) = with(h, |p| p.shot.clone()) else { return };
    match clip::copy(&s, super::host()) {
        Ok(()) => {
            tell(Told::Copied);
            with(h, |p| p.say(T("已复制", "已複製", "Copied").say().into()));
        }
        Err(e) => {
            log!("ERROR a picture is not copied: {e}");
            tell(Told::Failed);
        }
    }
}

fn save(h: HWND) {
    let Some(s) = with(h, |p| p.shot.clone()) else { return };
    match clip::save(&s, h) {
        Ok(true) => tell(Told::Saved),
        Ok(false) => {}
        Err(e) => {
            log!("ERROR a picture is not saved: {e}");
            tell(Told::Failed);
        }
    }
}

fn rect(h: HWND) -> RECT {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h, &mut r) };
    r
}

impl Pin {
    fn scale(&self) -> f32 {
        unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32 / 96.
    }

    fn fresh(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    fn say(&mut self, s: String) {
        self.says = Some(s);
        unsafe { SetTimer(Some(self.hwnd), SAID, 1100, None) };
        self.fresh();
    }

    /// Where the cross is, if there is room for one.
    fn cross(&self, (w, h): (i32, i32)) -> Option<RECT> {
        let (n, gap) = ((CROSS * self.scale()).round() as i32, (7. * self.scale()).round() as i32);
        (w > n * 2 && h > n + 2 * gap).then_some(RECT { left: w - gap - n, top: gap, right: w - gap, bottom: gap + n })
    }

    /// The line around it is that of Windows, in the colour of what is meant while the pointer is there.
    fn warm(&mut self, on: bool) {
        if self.hot != on {
            (self.hot, self.on_cross) = (on, false);
            let c = if on { COLORREF(MARK[0] as u32 | (MARK[1] as u32) << 8 | (MARK[2] as u32) << 16) } else { COLORREF(DWMWA_COLOR_DEFAULT) };
            let _ = unsafe { DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, &c as *const _ as _, 4) };
            self.fresh();
        }
    }

    fn size(&mut self, zoom: f32, at: POINT) {
        self.zoom = zoom;
        let n = |v: i32| ((v as f32 * zoom).round() as i32).max(1);
        let r = around(&rect(self.hwnd), (n(self.shot.w), n(self.shot.h)), at);
        let _ = unsafe { SetWindowPos(self.hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOCOPYBITS) };
        self.say(format!("{:.0}%", zoom * 100.));
    }

    fn wheel(&mut self, steps: f32, ctrl: bool, at: POINT) {
        if ctrl {
            self.seen = (self.seen as f32 + 10. * steps).round().clamp(20., 100.) as u8;
            let _ = unsafe { SetLayeredWindowAttributes(self.hwnd, COLORREF(0), (self.seen as u32 * 255 / 100) as u8, LWA_ALPHA) };
            self.say(format!("{} {}%", T("不透明度", "不透明度", "Opacity").say(), self.seen));
        } else {
            self.size(zoomed(self.zoom, steps, (self.shot.w, self.shot.h)), at);
        }
    }

    fn paint(&self, dc: HDC, w: i32, h: i32) -> Result<()> {
        let mut back = Sheet::new(w, h)?;
        unsafe {
            if (w, h) == (self.sheet.w, self.sheet.h) {
                back.take(&self.sheet, &RECT { left: 0, top: 0, right: w, bottom: h });
            } else if w > self.sheet.w && h > self.sheet.h {
                larger(&self.shot, back.px(), (w as usize, h as usize));
            } else {
                SetStretchBltMode(back.dc, HALFTONE);
                let _ = SetBrushOrgEx(back.dc, 0, 0, None);
                let _ = StretchBlt(back.dc, 0, 0, w, h, Some(self.sheet.dc), 0, 0, self.sheet.w, self.sheet.h, SRCCOPY);
            }
            let (scale, gap) = (self.scale(), (8. * self.scale()).round() as i32);
            if let Some(r) = self.cross((w, h)).filter(|_| self.hot)
                && let Some(p) = parts::cross(scale, self.on_cross)
            {
                back.lay(&p, r.left, r.top);
            }
            if let Some(p) = self.says.as_ref().and_then(|s| parts::chip(s, scale)) {
                back.lay(&p, gap.min((w - p.w).max(0) / 2), (h - gap - p.h).max(0));
            }
            BitBlt(dc, 0, 0, w, h, Some(back.dc), 0, 0, SRCCOPY)
        }
    }
}

fn menu(h: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let add = |id, t: T, keys: &str| _ = AppendMenuW(m, MF_STRING, id, &HSTRING::from(format!("{}\t{keys}", t.say())));
        add(1, T("复制", "複製", "Copy"), "Ctrl+C");
        add(2, T("另存为…", "另存新檔…", "Save as…"), "Ctrl+S");
        add(3, T("恢复原大小", "恢復原大小", "Actual size"), "Ctrl+0");
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        add(4, T("关闭", "關閉", "Close"), "Esc");
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h);
        let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
        let _ = DestroyMenu(m);
        match pick.0 {
            1 => copy(h),
            2 => save(h),
            3 => real(h),
            4 => close(h),
            _ => {}
        }
    }
}

/// As it was taken, and all of it seen.
fn real(h: HWND) {
    let r = rect(h);
    with(h, |p| {
        p.wheel(10., true, POINT::default());
        p.size(1., POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
    });
}

fn key(h: HWND, k: VIRTUAL_KEY) {
    let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    let by = if held(VK_CONTROL) { 10 } else { 1 };
    let go = |x: i32, y: i32| {
        let r = rect(h);
        let _ = unsafe { SetWindowPos(h, None, r.left + x * by, r.top + y * by, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
    };
    match k {
        VK_ESCAPE | VK_DELETE => close(h),
        VK_C if held(VK_CONTROL) => copy(h),
        VK_S if held(VK_CONTROL) => save(h),
        VK_0 | VK_NUMPAD0 if held(VK_CONTROL) => real(h),
        VK_LEFT => go(-1, 0),
        VK_RIGHT => go(1, 0),
        VK_UP => go(0, -1),
        VK_DOWN => go(0, 1),
        VK_APPS => menu(h),
        _ => {}
    }
}

extern "system" fn on_pin(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = crate::flyout::at(l);
    // where that is on the screen: the window may have moved since
    let place = || { let mut p = POINT { x: at.0, y: at.1 }; let _ = unsafe { ClientToScreen(h, &mut p) }; p };
    let size = || { let r = rect(h); (r.right - r.left, r.bottom - r.top) };
    let crossed = |p: &Pin| p.cross(size()).is_some_and(|r| super::choice::inside(&r, at));
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut p) };
            let (w, height) = size();
            with(h, |p| if let Err(e) = p.paint(dc, w, height) { log!("ERROR a picture is not painted: {e}") });
            let _ = unsafe { EndPaint(h, &p) };
        }
        WM_MOUSEMOVE => {
            let p = place();
            let to = with(h, |s| {
                if !s.hot {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    let _ = unsafe { TrackMouseEvent(&mut t) };
                    s.warm(true);
                }
                let on = crossed(s);
                if std::mem::replace(&mut s.on_cross, on) != on {
                    s.fresh();
                }
                s.down.filter(|d| !d.2).map(|(from, was, _)| (was.x + p.x - from.x, was.y + p.y - from.y))
            }).flatten();
            if let Some((x, y)) = to {
                let _ = unsafe { SetWindowPos(h, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE) };
            }
        }
        WM_MOUSELEAVE => _ = with(h, |s| s.warm(false)),
        WM_LBUTTONDOWN => {
            let (p, r) = (place(), rect(h));
            occupy(true); // below it may be the taskbar
            unsafe { SetCapture(h) };
            with(h, |s| s.down = Some((p, POINT { x: r.left, y: r.top }, crossed(s))));
            // the one that is touched comes above the others
            let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE) };
        }
        WM_LBUTTONDBLCLK => _ = with(h, |s| if crossed(s) { s.down = Some((POINT::default(), POINT::default(), true)) } else { s.twice = true }),
        WM_LBUTTONUP => {
            // first of all: letting go of the pointer comes back here at once as WM_CAPTURECHANGED, which forgets where it was pressed
            let gone = with(h, |s| {
                let down = s.down.take();
                std::mem::take(&mut s.twice) || down.is_some_and(|d| d.2) && crossed(s)
            });
            let _ = unsafe { ReleaseCapture() };
            occupy(false);
            if gone == Some(true) {
                close(h);
            }
        }
        // Windows has taken the pointer away in the middle of it
        WM_CAPTURECHANGED => if with(h, |s| s.down.take()).flatten().is_some() { occupy(false) },
        WM_MOUSEWHEEL => {
            let steps = (w.0 >> 16 & 0xFFFF) as i16 as f32 / WHEEL_DELTA as f32;
            // here the place is one on the screen already
            with(h, |s| s.wheel(steps, w.0 & 0x8 != 0, POINT { x: at.0, y: at.1 }));
        }
        WM_TIMER if w.0 == SAID => {
            let _ = unsafe { KillTimer(Some(h), SAID) };
            with(h, |s| { s.says = None; s.fresh() });
        }
        WM_RBUTTONUP => menu(h),
        WM_KEYDOWN => key(h, VIRTUAL_KEY(w.0 as u16)),
        WM_CLOSE => close(h),
        // its screen may be gone
        WM_DISPLAYCHANGE => unsafe {
            let r = rect(h);
            if MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_invalid() {
                let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
                let _ = GetMonitorInfoW(MonitorFromRect(&r, MONITOR_DEFAULTTONEAREST), &mut i);
                let _ = SetWindowPos(h, None, i.rcWork.left + 40, i.rcWork.top + 40, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
        },
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_makes_it_larger_and_smaller_and_stops_at_its_own_size() {
        let size = (400, 200);
        let mut z = 0.8;
        (0..3).for_each(|_| z = zoomed(z, 1., size));
        assert_eq!(z, 1., "it does not go past it");
        assert!((zoomed(z, 1., size) - 1.1).abs() < 1e-5 && zoomed(z, -1., size) < 0.92);
        assert!(zoomed(1., 100., size) == 6. && (zoomed(1., -100., size) * 200. - 28.).abs() < 0.01);
        assert!(zoomed(1., 5., (8000, 5000)) * 8000. <= 9000.5);
        assert_eq!(zoomed(1., -5., (10, 10)), 1., "what is small already stays");
    }

    #[test]
    fn a_larger_picture_has_no_steps() {
        let from = Shot { w: 2, h: 1, px: vec![0, 0, 0, 255, 200, 100, 40, 255] };
        let mut to = vec![0; 8 * 2 * 4];
        larger(&from, &mut to, (8, 2));
        let row: Vec<u8> = to[..32].chunks(4).map(|p| p[0]).collect();
        assert!(row[0] == 0 && row[7] == 200 && row.windows(2).all(|p| p[1] >= p[0] && p[1] - p[0] <= 50) && to[..32] == to[32..], "{row:?}");
        assert!(to.chunks(4).all(|p| p[3] == 255));
    }

    #[test]
    fn the_cross_is_only_there_while_the_pointer_is() {
        let shot = Shot { w: 200, h: 100, px: vec![255; 200 * 100 * 4] };
        let mut p = Pin { hwnd: HWND::default(), sheet: Sheet::of(&shot).unwrap(), shot: Rc::new(shot), zoom: 1., seen: 100, hot: false, on_cross: false, down: None, twice: false, says: None };
        let mut out = Sheet::new(200, 100).unwrap();
        p.paint(out.dc, 200, 100).unwrap();
        assert!(out.px().iter().all(|v| *v == 255));
        p.hot = true;
        p.paint(out.dc, 200, 100).unwrap();
        let r = p.cross((200, 100)).unwrap();
        let at = |s: &mut Sheet, x: i32, y: i32| s.px()[((y * 200 + x) * 4) as usize];
        assert!(at(&mut out, r.left + 5, (r.top + r.bottom) / 2) < 90 && at(&mut out, r.left - 4, 20) == 255);
        assert!(p.cross((40, 100)).is_none(), "on something small there is no room");
    }

    /// With a real window, far off the screen: what Windows sends in the middle of a call is a part of it.
    #[test]
    fn one_click_on_the_cross_closes_it_and_one_beside_it_does_not() {
        let shot = Shot { w: 300, h: 200, px: vec![255; 300 * 200 * 4] };
        make(shot, Some(RECT { left: -31000, top: -31000, right: -30700, bottom: -30800 })).unwrap();
        let h = PINS.with_borrow(|p| p[0].hwnd);
        let r = with(h, |p| p.cross((300, 200)).unwrap()).unwrap();
        let send = |m, x: i32, y: i32| unsafe { SendMessageW(h, m, None, Some(LPARAM((y << 16 | x) as isize))) };
        let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        for (down, up) in [((60, 150), (60, 150)), ((x, y), (60, 150)), ((60, 150), (x, y))] {
            send(WM_LBUTTONDOWN, down.0, down.1);
            send(WM_LBUTTONUP, up.0, up.1);
            assert!(with(h, |p| p.down.is_none()).unwrap(), "it is still there");
        }
        send(WM_LBUTTONDOWN, x, y);
        send(WM_LBUTTONUP, x, y);
        assert!(PINS.with_borrow(|p| p.is_empty()) && !unsafe { IsWindow(Some(h)) }.as_bool());
    }

    #[test]
    fn what_is_below_the_pointer_stays_there() {
        let r = RECT { left: 100, top: 100, right: 300, bottom: 200 };
        assert_eq!(around(&r, (400, 200), POINT { x: 200, y: 200 }), RECT { left: 0, top: 0, right: 400, bottom: 200 });
        assert_eq!(around(&r, (400, 200), POINT { x: 100, y: 100 }), RECT { left: 100, top: 100, right: 500, bottom: 300 });
    }

    #[test]
    fn one_from_the_clipboard_is_seen_as_a_whole() {
        let on = RECT { left: -1000, top: 0, right: 0, bottom: 1000 };
        assert_eq!(middle(&on, (200, 100), 0), (RECT { left: -600, top: 450, right: -400, bottom: 550 }, 1.));
        let (r, z) = middle(&on, (4000, 1000), 0);
        assert!(z == 0.2 && r.right - r.left == 800 && r.left == -900);
        assert_eq!(middle(&on, (200, 100), 1).0.left, -572);
    }
}
