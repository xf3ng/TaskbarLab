//! What was read, beside the picture it was read from: whoever wants to can compare the two, change the words and copy them again. Both are
//! only here, in memory, and gone with this window.
use super::{Told, clip, parts::{self, Sheet, Shot}, select::screens, tell};
use crate::{light, pen::{self, Side}, settings::words::{self, T, wide}};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::{LibraryLoader::*, Ole::CF_UNICODETEXT};
use windows::Win32::UI::Controls::{EM_EMPTYUNDOBUFFER, EM_GETLINECOUNT, RichEdit::*, SetWindowTheme};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;

const CLASS: PCWSTR = w!("taskbar_lab_check");
const WM_MOUSELEAVE: u32 = 0x02A3;
const PAD: f32 = 12.;
const LABEL: f32 = 20.; // above each of the two
const FOOT: f32 = 36.; // the buttons
const INSET: f32 = 8.; // of the words in their box
const LETTERS: f32 = 13.5;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Close,
    Copy,
}
const CLOSE: T = T("关闭", "關閉", "Close");
const COPY: T = T("复制", "複製", "Copy");
const LEGEND: T = T("数字，重点看", "數字，重點看", "Look at these twice");

/// Where everything is, in pixels from its corner.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Laid {
    size: (i32, i32),
    view: RECT, // the part of the picture that is seen
    tall: i32,  // the whole picture would be, as large as it is shown
    text: RECT, // the box around the words
    close: RECT,
    copy: RECT,
}

fn px(v: f32, scale: f32) -> i32 {
    (v * scale).round() as i32
}

/// `words`: how high they are; `room`: what the screen has. The picture is as large as it was as long as there is room, and never larger.
fn lay(shot: (i32, i32), words: i32, room: (i32, i32), s: f32) -> Laid {
    let p = |v| px(v, s);
    let least = p(336.);
    let wide_ = shot.0.clamp(least, p(760.).min(room.0 * 2 / 3).max(least));
    let zoom = (wide_ as f32 / shot.0.max(1) as f32).min(1.);
    let (w, tall) = (((shot.0 as f32 * zoom) as i32).max(1), ((shot.1 as f32 * zoom) as i32).max(1));
    let text = (words + 2 * p(INSET)).clamp(p(56.), p(220.));
    let rest = p(PAD) * 2 + p(LABEL) * 2 + p(8.) + text + p(10.) + p(FOOT);
    let view = tall.min(p(240.)).min((room.1 - rest - p(16.)).max(p(40.)));
    let (l, r) = (p(PAD), p(PAD) + wide_);
    let top = p(PAD) + p(LABEL);
    let below = top + view + p(8.) + p(LABEL);
    let foot = below + text + p(10.);
    let copy = RECT { left: r - p(wide(COPY.say(), 13.) + 44.), top: foot, right: r, bottom: foot + p(FOOT) };
    let close = RECT { left: copy.left - p(6.) - p(wide(CLOSE.say(), 13.) + 28.), right: copy.left - p(6.), ..copy };
    Laid { size: (r + p(PAD), foot + p(FOOT) + p(PAD)), view: RECT { left: l, top, right: l + w, bottom: top + view }, tall, text: RECT { left: l, top: below, right: r, bottom: below + text }, close, copy }
}

/// What has a number in it: that is what is copied for, and where one wrong sign is not seen. From where to where, as Windows counts letters.
fn numbers(s: &str) -> Vec<(i32, i32)> {
    let (mut all, mut at, mut from): (Vec<(i32, i32)>, i32, Option<(i32, i32, bool)>) = (vec![], 0, None);
    // from its first letter to its last, and whether there is a number: a point at the end belongs to the sentence
    for c in s.chars().chain([' ']) {
        let n = c.len_utf16() as i32;
        if c.is_ascii_alphanumeric() || c == '%' && from.is_some() {
            let (a, _, had) = from.unwrap_or((at, at, false));
            from = Some((a, at + n, had || c.is_ascii_digit()));
        } else if !matches!(c, '.' | ':' | '-' | '/' | '_') {
            all.extend(from.take().filter(|f| f.2).map(|f| (f.0, f.1)));
        }
        at += n;
    }
    all
}

struct Check {
    hwnd: HWND,
    edit: HWND,
    font: HFONT,
    shot: Sheet,
    back: Sheet,
    laid: Laid,
    scale: f32,
    marked: bool,
    top: i32, // so much of the picture is above what is seen
    hot: Option<Button>,
    down: Option<Button>,
    focus: Option<Button>, // of the keyboard, None = the words
}

impl Drop for Check {
    fn drop(&mut self) {
        let _ = unsafe { DeleteObject(self.font.into()) };
    }
}

thread_local! { static OPEN: RefCell<Option<Check>> = const { RefCell::new(None) }; }

/// Does nothing while somebody else has it: Windows sends some messages in the middle of a call.
fn with<R>(f: impl FnOnce(&mut Check) -> R) -> Option<R> {
    OPEN.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn close() {
    if let Some(c) = OPEN.take() {
        let _ = unsafe { DestroyWindow(c.hwnd) };
    }
}

fn mix([r, g, b]: [u8; 3]) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// What is below everything, the box of the words, the letters and what is behind the numbers.
fn tones(pale: bool) -> [[u8; 3]; 4] {
    if pale { [[240, 244, 241], [255; 3], [27, 28, 31], [255, 231, 173]] } else { [[38, 41, 40], [28, 30, 30], [245, 246, 248], [105, 78, 20]] }
}

/// Beside the island, where it was asked for.
fn place((w, h): (i32, i32), island: &RECT, work: &RECT, gap: i32) -> (i32, i32) {
    let low = (island.top + island.bottom) / 2 > (work.top + work.bottom) / 2;
    let y = if low { island.top.min(work.bottom) - gap - h } else { island.bottom.max(work.top) + gap };
    let into = |v: i32, a: i32, b: i32, n: i32| v.min(b - gap - n).max(a + gap);
    (into((island.left + island.right - w) / 2, work.left, work.right, w), into(y, work.top, work.bottom, h))
}

pub fn open(shot: Shot, text: &str) -> Result<()> {
    close();
    unsafe {
        let mut island = RECT::default();
        if let Ok(h) = FindWindowW(w!("taskbar_lab_island"), None) {
            let _ = GetWindowRect(h, &mut island);
        }
        let middle = POINT { x: (island.left + island.right) / 2, y: (island.top + island.bottom) / 2 };
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(MonitorFromPoint(middle, MONITOR_DEFAULTTOPRIMARY), &mut m);
        let scale = screens().iter().find(|s| s.0 == m.rcMonitor).map_or(1., |s| s.1);
        let work = m.rcWork;
        let room = (work.right - work.left, work.bottom - work.top);
        let pale = light::apps();
        let [_, paper, ink, mark] = tones(pale);

        let first = lay((shot.w, shot.h), 0, room, scale);
        LoadLibraryExW(w!("msftedit.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)?;
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_check), hInstance: inst.into(), lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("taskbar-lab"), WS_POPUP | WS_CLIPCHILDREN, 0, 0, first.size.0, first.size.1, None, None, Some(inst.into()), None)?;
        let made = (|| -> Result<Check> {
            let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
            let round = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
            let t = first.text;
            let by = px(INSET, scale);
            let style = WS_CHILD | WS_VISIBLE | WS_VSCROLL | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL | ES_NOHIDESEL) as u32);
            let edit = CreateWindowExW(WINDOW_EX_STYLE(0), MSFTEDIT_CLASS, None, style, t.left + by, t.top + by, t.right - t.left - by - 2, t.bottom - t.top - 2 * by, Some(hwnd), None, Some(inst.into()), None)?;
            let send = |m: u32, w: usize, l: isize| SendMessageW(edit, m, Some(WPARAM(w)), Some(LPARAM(l))).0;
            if !pale {
                let _ = SetWindowTheme(edit, w!("DarkMode_Explorer"), None);
            }
            let font = CreateFontW(-px(LETTERS, scale), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, words::font().0);
            send(WM_SETFONT, font.0 as usize, 0);
            send(EM_SETBKGNDCOLOR, 0, mix(paper).0 as isize);
            send(EM_EXLIMITTEXT, 0, 1 << 24);
            // it counts the end of a line as one letter
            let text = text.replace("\r\n", "\n").trim_end().replace('\n', "\r");
            let all: Vec<u16> = text.encode_utf16().chain([0]).collect();
            send(WM_SETTEXT, 0, all.as_ptr() as isize);
            let mut f = CHARFORMAT2W::default();
            f.Base.cbSize = size_of::<CHARFORMAT2W>() as u32;
            (f.Base.dwMask, f.Base.crTextColor) = (CFM_COLOR, mix(ink));
            send(EM_SETCHARFORMAT, SCF_ALL as usize, &f as *const _ as isize);
            (f.Base.dwMask, f.crBackColor) = (CFM_BACKCOLOR, mix(mark));
            let marks = numbers(&text);
            for (a, b) in &marks {
                let r = CHARRANGE { cpMin: *a, cpMax: *b };
                send(EM_EXSETSEL, 0, &r as *const _ as isize);
                send(EM_SETCHARFORMAT, SCF_SELECTION as usize, &f as *const _ as isize);
            }
            send(EM_EXSETSEL, 0, &CHARRANGE::default() as *const _ as isize);
            send(EM_EMPTYUNDOBUFFER, 0, 0);
            // how high it is: from the first line to the last one, and that
            let lines = send(EM_GETLINECOUNT, 0, 0).max(1) as i32;
            let line = |n: i32| { let mut p = POINT::default(); let c = send(0xBB, n as usize, 0); send(0xD6, &mut p as *mut _ as usize, c); p.y }; // EM_LINEINDEX, EM_POSFROMCHAR
            let one = if lines > 1 { (line(lines - 1) - line(0)) as f32 / (lines - 1) as f32 } else { LETTERS * 1.45 * scale };
            let laid = lay((shot.w, shot.h), (one * lines as f32).ceil() as i32 + 2, room, scale);
            let t = laid.text;
            MoveWindow(edit, t.left + by, t.top + by, t.right - t.left - by - 2, t.bottom - t.top - 2 * by, false)?;
            send(0xB7, 0, 0); // EM_SCROLLCARET
            Ok(Check { hwnd, edit, font, shot: Sheet::of(&shot)?, back: Sheet::new(laid.size.0, laid.size.1)?, laid, scale, marked: !marks.is_empty(), top: 0, hot: None, down: None, focus: None })
        })();
        let c = match made {
            Ok(c) => c,
            Err(e) => {
                let _ = DestroyWindow(hwnd);
                return Err(e);
            }
        };
        let (size, edit) = (c.laid.size, c.edit);
        let (x, y) = place(size, &island, &work, px(8., scale));
        OPEN.set(Some(c));
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, size.0, size.1, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(edit));
        Ok(())
    }
}

impl Check {
    fn at(&self, (x, y): (i32, i32)) -> Option<Button> {
        [(Button::Close, self.laid.close), (Button::Copy, self.laid.copy)].into_iter().find(|(_, r)| super::choice::inside(r, (x, y))).map(|b| b.0)
    }

    fn fresh(&self) {
        let _ = unsafe { InvalidateRect(Some(self.hwnd), None, false) };
    }

    /// The other part of a picture that is too tall.
    fn roll(&mut self, by: i32) {
        let v = self.laid.view;
        let top = (self.top + by).clamp(0, (self.laid.tall - (v.bottom - v.top)).max(0));
        if std::mem::replace(&mut self.top, top) != top {
            self.fresh();
        }
    }

    fn paint(&mut self) {
        let (l, s, pale) = (self.laid, self.scale, light::apps());
        let [ground, paper, _, mark] = tones(pale).map(|c| c.map(f32::from));
        let area = |r: &RECT| [r.left, r.top, r.right, r.bottom].map(|v| v as f32 / s);
        let size = (l.size.0 as f32 / s, l.size.1 as f32 / s);
        let p = pen::draw(size, s, |p| {
            let i = p.inks(pale, light::accent(pale))?;
            let line = p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.13)?;
            p.fill([0., 0., size.0, size.1], 0., &p.ink(ground, 1.)?);
            let small = p.letters(false, 11.5, Side::Start)?;
            let (v, t) = (area(&l.view), area(&l.text));
            p.say(T("原图", "原圖", "Picture").say(), &small, [v[0] + 2., v[1] - LABEL, t[2], v[1] - 4.], &i.dim);
            p.say(T("认出的文字，可以直接改", "認出的文字，可以直接改", "The words, change them as you like").say(), &small, [t[0] + 2., t[1] - LABEL, t[2], t[1] - 4.], &i.dim);
            p.fill(t, 6., &p.ink(paper, 1.)?);
            p.frame(t, 6., 1., &line);
            p.fill([t[0] + 5., t[3] - 2., t[2] - 5., t[3]], 0., if self.focus.is_none() { &i.accent } else { &line });
            let (c, k) = (area(&l.close), area(&l.copy));
            if self.marked {
                let m = (c[1] + c[3]) / 2.;
                p.fill([t[0] + 2., m - 7., t[0] + 16., m + 7.], 3., &p.ink(mark, 1.)?);
                p.say(LEGEND.say(), &small, [t[0] + 22., c[1], c[0] - 6., c[3]], &i.dim);
            }
            for (b, at) in [(Button::Close, c), (Button::Copy, k)] {
                let main = b == Button::Copy;
                p.fill(at, 7., if main { &i.accent } else { &i.plate });
                if !main { p.frame(at, 7., 1., &line) }
                if self.hot == Some(b) {
                    p.fill(at, 7., &p.ink(if main || !pale { [255.; 3] } else { [0.; 3] }, 0.1)?);
                }
                if main { parts::write(p, '\u{E8C8}', COPY.say(), at, &i.on)? } else { p.say(CLOSE.say(), &p.letters(true, 13., Side::Middle)?, at, &i.text) }
                if self.focus == Some(b) {
                    p.frame([at[0] - 2., at[1] - 2., at[2] + 2., at[3] + 2.], 9., 2., &i.text);
                }
            }
            Ok(())
        });
        if let Some(p) = p {
            self.back.lay(&p, 0, 0);
        }
        let (v, from) = (l.view, &self.shot);
        let (w, h) = (v.right - v.left, v.bottom - v.top);
        unsafe {
            if l.tall == from.h {
                let _ = BitBlt(self.back.dc, v.left, v.top, w, h, Some(from.dc), 0, self.top, SRCCOPY);
            } else {
                let k = from.h as f32 / l.tall as f32;
                SetStretchBltMode(self.back.dc, HALFTONE);
                let _ = SetBrushOrgEx(self.back.dc, 0, 0, None);
                let top = (self.top as f32 * k) as i32;
                let _ = StretchBlt(self.back.dc, v.left, v.top, w, h, Some(from.dc), 0, top, from.w, ((h as f32 * k) as i32).min(from.h - top), SRCCOPY);
            }
        }
        let tone = if pale { [205., 210., 207.] } else { [70., 74., 73.] };
        self.back.frame(&RECT { left: v.left + 1, top: v.top + 1, right: v.right - 1, bottom: v.bottom - 1 }, 1, tone);
        if l.tall > h {
            // there is more of it
            let (n, wide) = ((h * h / l.tall).max(px(18., s)), px(4., s));
            let y = v.top + (h - n) * self.top / (l.tall - h);
            self.back.frame(&RECT { left: v.right - wide, top: y + wide / 2, right: v.right - wide, bottom: y + n - wide / 2 }, wide / 2, [130.; 3]);
        }
    }
}

fn act(b: Button) {
    if b == Button::Copy {
        let Some(edit) = with(|c| c.edit) else { return };
        let mut all = vec![0u16; unsafe { GetWindowTextLengthW(edit) } as usize * 2 + 2];
        let n = unsafe { GetWindowTextW(edit, &mut all) } as usize;
        match clip::text(&String::from_utf16_lossy(&all[..n]), super::host()) {
            Ok(()) => tell(Told::Copied),
            Err(e) => {
                // what was changed is not to be lost
                log!("ERROR the words are not copied: {e}");
                return tell(Told::Failed);
            }
        }
    }
    close();
}

/// A key that is not for the words. True = nobody else is to have it.
pub fn key(m: &MSG) -> bool {
    if m.message != WM_KEYDOWN {
        return false;
    }
    let Some((hwnd, edit, focus)) = with(|c| (c.hwnd, c.edit, c.focus)) else { return false };
    if m.hwnd != hwnd && m.hwnd != edit {
        return false;
    }
    let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
    match (VIRTUAL_KEY(m.wParam.0 as u16), focus) {
        (VK_ESCAPE, _) => close(),
        (VK_RETURN, _) if held(VK_CONTROL) => act(Button::Copy),
        (VK_RETURN | VK_SPACE, Some(b)) => act(b),
        (VK_TAB, _) => {
            let round = [None, Some(Button::Close), Some(Button::Copy)];
            let at = round.iter().position(|b| *b == focus).unwrap_or(0);
            let next = round[(at + if held(VK_SHIFT) { 2 } else { 1 }) % 3];
            with(|c| { c.focus = next; c.fresh() });
            let _ = unsafe { SetFocus(Some(if next.is_none() { edit } else { hwnd })) };
        }
        // only words: what else is on the clipboard with them has its own colours
        (VK_V, None) if held(VK_CONTROL) && !held(VK_MENU) => _ = unsafe { SendMessageW(edit, EM_PASTESPECIAL, Some(WPARAM(CF_UNICODETEXT.0 as usize)), None) },
        (VK_INSERT, None) if held(VK_SHIFT) => _ = unsafe { SendMessageW(edit, EM_PASTESPECIAL, Some(WPARAM(CF_UNICODETEXT.0 as usize)), None) },
        _ => return false,
    }
    true
}

extern "system" fn on_check(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = crate::flyout::at(l);
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut p) };
            with(|c| {
                c.paint();
                let _ = unsafe { BitBlt(dc, 0, 0, c.back.w, c.back.h, Some(c.back.dc), 0, 0, SRCCOPY) };
            });
            let _ = unsafe { EndPaint(h, &p) };
        }
        // it is taken anywhere but at the buttons
        WM_NCHITTEST => {
            let mut p = POINT { x: at.0, y: at.1 };
            let _ = unsafe { ScreenToClient(h, &mut p) };
            let on = with(|c| c.at((p.x, p.y))).flatten().is_some();
            return LRESULT(if on { HTCLIENT } else { HTCAPTION } as isize);
        }
        WM_MOUSEMOVE => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            with(|c| { let now = c.at(at); if std::mem::replace(&mut c.hot, now) != now { c.fresh() } });
        }
        WM_MOUSELEAVE => _ = with(|c| if c.hot.take().is_some() { c.fresh() }),
        WM_LBUTTONDOWN => _ = with(|c| c.down = c.at(at)),
        WM_LBUTTONUP => {
            if let Some(b) = with(|c| c.down.take().filter(|d| c.at(at) == Some(*d))).flatten() {
                act(b);
            }
        }
        WM_MOUSEWHEEL => _ = with(|c| { let by = -((w.0 >> 16 & 0xFFFF) as i16 as i32) * px(60., c.scale) / WHEEL_DELTA as i32; c.roll(by) }),
        // back from another program, or taken: the words have the keyboard again
        WM_SETFOCUS => {
            if let Some(e) = with(|c| c.edit.0 as isize * c.focus.is_none() as isize).filter(|e| *e != 0) {
                let _ = unsafe { SetFocus(Some(HWND(e as _))) };
            }
        }
        WM_CLOSE => close(),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_marked_and_the_sentence_around_them_is_not() {
        let of = |s: &str| { let u: Vec<u16> = s.encode_utf16().collect(); numbers(s).iter().map(|(a, b)| String::from_utf16_lossy(&u[*a as usize..*b as usize])).collect::<Vec<_>>() };
        assert_eq!(of("错误代码:0x80070035\rConnection to 192.0.2.46 timed out after 30 s."), ["0x80070035", "192.0.2.46", "30"]);
        assert_eq!(of("备份VM-Test已完成98%。😀 2026-12-28, 10:45."), ["98%", "2026-12-28", "10:45"]);
        assert!(of("nothing here. 没有").is_empty() && of("").is_empty());
    }

    #[test]
    fn everything_has_its_place_whatever_the_picture_is_like() {
        for lang in 1..4 {
            words::speak(lang);
            for s in [1., 1.5, 2.25] {
                for shot in [(5, 5), (661, 205), (2560, 1440), (300, 4000), (9000, 40)] {
                    for (high, room) in [(0, (1280, 720)), (90, (2560, 1392)), (5000, (3840, 2100))] {
                        let room = ((room.0 as f32 * s / 1.5) as i32, (room.1 as f32 * s / 1.5) as i32);
                        let l = lay(shot, high, room, s);
                        assert!(l.view.bottom < l.text.top && l.text.bottom < l.copy.top && l.copy.bottom < l.size.1, "{l:?}");
                        assert!(l.view.right <= l.text.right && l.copy.right == l.text.right && l.close.right < l.copy.left);
                        assert!(l.text.left + px(22. + wide(LEGEND.say(), 11.5), s) <= l.close.left, "the legend has room");
                        assert!(l.size.0 < room.0 && l.size.1 <= room.1, "{l:?} {room:?}");
                        assert!(l.view.right - l.view.left <= shot.0 && l.tall <= shot.1.max(1));
                    }
                }
            }
        }
        words::speak(1);
    }

    #[test]
    fn it_opens_beside_the_island_and_never_leaves_the_screen() {
        let work = RECT { left: 0, top: 0, right: 2560, bottom: 1368 };
        assert_eq!(place((600, 500), &RECT { left: 1700, top: 1360, right: 1900, bottom: 1440 }, &work, 12), (1500, 848));
        assert_eq!(place((600, 500), &RECT { left: 2400, top: 1360, right: 2540, bottom: 1440 }, &work, 12).0, 1948);
        let work = RECT { top: 72, bottom: 1440, ..work };
        assert_eq!(place((600, 500), &RECT { left: 100, top: 0, right: 200, bottom: 80 }, &work, 12), (12, 92));
    }

    /// Opens a window for a moment: `cargo test see_the_check -- --ignored`, with TBLAB_KEEP as a folder for the pictures.
    #[test]
    #[ignore]
    fn see_the_check() {
        let Ok(to) = std::env::var("TBLAB_CHECK") else { return };
        unsafe {
            let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let t = "无法连接到服务器,请检查网络设置后重试。\r\n错误代码:0x80070035\r\nConnection to 192.0.2.46 timed out after 30 s\r\n备份VM-Test已完成98%";
            for (n, (w, h)) in [(661, 205), (1900, 1500)].into_iter().enumerate() {
                let p = pen::draw((w as f32, h as f32), 1., |p| { p.fill([0., 0., w as f32, h as f32], 0., &p.ink([255.; 3], 1.)?); for (k, l) in t.lines().enumerate() { p.say(l, &p.letters(false, 18., Side::Start)?, [16., 12. + 30. * k as f32, w as f32, 42. + 30. * k as f32], &p.ink([30.; 3], 1.)?) } Ok(()) }).unwrap();
                open(p, t).unwrap();
                let until = std::time::Instant::now();
                let mut m = MSG::default();
                while until.elapsed().as_millis() < 700 {
                    while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                let (hwnd, size) = with(|c| (c.hwnd, c.laid.size)).unwrap();
                let mut s = Sheet::new(size.0, size.1).unwrap();
                let dc = GetDC(None);
                let mut r = RECT::default();
                let _ = GetWindowRect(hwnd, &mut r);
                let _ = BitBlt(s.dc, 0, 0, size.0, size.1, Some(dc), r.left, r.top, SRCCOPY);
                ReleaseDC(None, dc);
                let px = s.px().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
                std::fs::write(format!("{to}/check-{n}.png"), clip::png(&Shot { w: size.0, h: size.1, px }).unwrap()).unwrap();
                close();
            }
        }
    }
}
