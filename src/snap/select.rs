//! The frozen screen on which a part is chosen: one window over all screens, painted from the picture that was taken before it came. What
//! is chosen is as bright as it was, all else is dark.
use super::{choice::{At, Choice, Stage, beside, inside, knobs, meet}, clip, mark::{self, Art, Brush, Item, Kind, STEPS}, occupy, parts::{self, MARK, Sheet, Shot, Tool}, pin, read, recent, tell, Told};
use crate::{frame::Picture, settings::words::T};
use std::cell::RefCell;
use std::ops::ControlFlow;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::*, Gdi::*};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::{HiDpi::*, Input::{Ime::*, KeyboardAndMouse::*}, WindowsAndMessaging::*};
use windows::core::*;

pub const CLASS: PCWSTR = w!("taskbar_lab_shot");
const GAP: f32 = 10.;
const BETWEEN: f32 = 6.; // the two rows
const LEAD: usize = 1; // the timer that keeps it in front

/// What lies on it now, and where.
#[derive(Clone, Default)]
struct Laid {
    chosen: Option<RECT>,
    set: bool,
    knobs: bool,
    size: Option<(String, At, f32)>,
    row: Option<(RECT, Option<Tool>, f32, bool)>, // and whether the second one is open
    more: Option<(RECT, Option<Item>, f32, Brush, bool)>, // the second one, and whether there is anything to undo
    hint: Option<(&'static str, RECT, f32)>,
    tip: Option<(&'static str, RECT, f32)>, // what the pointer is on in the second row
}

struct Select {
    hwnd: HWND,
    from: At, // where its corner is on the screens: what is in here counts from there
    bright: Sheet,
    dark: Sheet,
    back: Sheet, // painted here first, so that nothing flickers
    screens: Vec<(RECT, f32)>, // and their scaling
    choice: Choice,
    before: HWND, // what was in front
    laid: Laid,
    down: Option<Tool>,
    pick: Option<Item>, // the same in the second row
    art: Option<Art>, // since something was to be drawn on it
    ear: Option<(At, i32)>, // where letters are typed, as the input method was told
    twice: bool, // the second click of two is still held
    saving: bool,
    words: bool, // only they are wanted: they are read as soon as something is chosen
}

thread_local! { static OPEN: RefCell<Option<Select>> = const { RefCell::new(None) }; }

/// Does nothing while somebody else has it: Windows sends some messages in the middle of a call.
fn with<R>(f: impl FnOnce(&mut Select) -> R) -> Option<R> {
    OPEN.with(|o| o.try_borrow_mut().ok()?.as_mut().map(f))
}

pub fn is_open() -> bool {
    OPEN.with(|o| o.try_borrow().map_or(true, |o| o.is_some()))
}

fn shift(r: &RECT, (x, y): At) -> RECT {
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

fn grow(r: &RECT, by: i32) -> RECT {
    RECT { left: r.left - by, top: r.top - by, right: r.right + by, bottom: r.bottom + by }
}

unsafe extern "system" fn screen(m: HMONITOR, _: HDC, r: *mut RECT, to: LPARAM) -> BOOL {
    unsafe {
        let (mut x, mut y) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut x, &mut y);
        (*(to.0 as *mut Vec<(RECT, f32)>)).push((*r, x as f32 / 96.));
    }
    true.into()
}

/// All screens, and their scaling.
pub fn screens() -> Vec<(RECT, f32)> {
    let mut all: Vec<(RECT, f32)> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(screen), LPARAM(&mut all as *mut _ as isize)) };
    all
}

/// Whether it is something the user would call a window, and where it is seen. Its name is only shown, never written down.
fn window(h: HWND) -> Option<(RECT, String)> {
    unsafe {
        let (mut cloaked, mut r) = (0u32, RECT::default());
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        let mut class = [0u16; 64];
        let n = GetClassNameW(h, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..n]);
        if !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || cloaked != 0 || GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 || matches!(class.as_str(), "Progman" | "WorkerW" | "taskbar_lab_overlay" | "taskbar_lab_island" | "TaskbarLabDesktop") {
            return None;
        }
        let name = match class.as_str() {
            "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" => T("任务栏", "工作列", "Taskbar").say().into(),
            pin::NAME => T("贴图", "貼圖", "Pinned picture").say().into(),
            _ => {
                let mut t = [0u16; 128];
                let n = GetWindowTextW(h, &mut t) as usize;
                String::from_utf16_lossy(&t[..n])
            }
        };
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?;
        if IsZoomed(h).as_bool() {
            let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m);
            r = meet(&r, &m.rcMonitor)?;
        }
        (!name.is_empty() && r.right - r.left >= 24 && r.bottom - r.top >= 24).then_some((r, name))
    }
}

/// From the front to the back, and the screens themselves behind all.
fn windows(screens: &[(RECT, f32)]) -> Vec<(RECT, String)> {
    let mut all = vec![];
    let mut next = |h: HWND| {
        all.extend(window(h));
        ControlFlow::<()>::Continue(())
    };
    let mut h = unsafe { GetTopWindow(None) }.ok();
    for _ in 0..2000 {
        let Some(w) = h else { break };
        let _ = next(w);
        h = unsafe { GetWindow(w, GW_HWNDNEXT) }.ok();
    }
    all.extend(screens.iter().map(|s| (s.0, T("整个屏幕", "整個螢幕", "The whole screen").say().to_string())));
    all
}

/// Where the taskbar has come above it all the same a click would reach the real one: this one goes in front. Whether it was so. Whatever
/// else is above, the list of an input method or a dialog, stays there.
fn lead(h: HWND) -> bool {
    let mut above = unsafe { GetWindow(h, GW_HWNDPREV) }.ok();
    for _ in 0..500 {
        let Some(w) = above else { break };
        let mut class = [0u16; 64];
        let n = unsafe { GetClassNameW(w, &mut class) } as usize;
        if matches!(String::from_utf16_lossy(&class[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "taskbar_lab_overlay" | "taskbar_lab_island") && unsafe { IsWindowVisible(w) }.as_bool() {
            return unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }.is_ok();
        }
        above = unsafe { GetWindow(w, GW_HWNDPREV) }.ok();
    }
    false
}

/// Whether an input method may take the keys: it would keep those that are orders.
fn letters(h: HWND, on: bool) {
    let _ = unsafe { ImmAssociateContextEx(h, HIMC::default(), if on { IACE_DEFAULT } else { 0 }) };
}

/// Where a few words with their size can be.
fn chip((_, (x, y), s): &(String, At, f32)) -> RECT {
    RECT { left: *x, top: *y, right: x + (424. * s) as i32, bottom: y + (26. * s) as i32 }
}

/// What the line goes around: where it would leave the screen it comes inside.
fn seen(r: &RECT, on: &RECT, wide: i32) -> RECT {
    let near = |v: i32, edge: i32, way: i32| if (edge - v) * way < 0 || (edge - v) * way >= wide { v } else { edge - way * wide };
    RECT { left: near(r.left, on.left, -1), top: near(r.top, on.top, -1), right: near(r.right, on.right, 1), bottom: near(r.bottom, on.bottom, 1) }
}

/// Freezes the screen. `words`: only those in the chosen part are wanted.
pub fn open(words: bool) -> Result<()> {
    read::look();
    unsafe {
        let [x, y, w, h] = [SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN].map(|m| GetSystemMetrics(m));
        let (screens, before) = (screens(), GetForegroundWindow());
        let (mut bright, mut dark, back) = (Sheet::new(w, h)?, Sheet::new(w, h)?, Sheet::new(w, h)?);
        let all = windows(&screens);
        let dc = GetDC(None);
        let got = BitBlt(bright.dc, 0, 0, w, h, Some(dc), x, y, SRCCOPY | CAPTUREBLT);
        ReleaseDC(None, dc);
        got?;
        occupy(true);
        for (d, b) in dark.px().chunks_exact_mut(4).zip(bright.px().chunks_exact_mut(4)) {
            b[3] = 255;
            // a little blue stays: it is dusk, not a fault
            (d[0], d[1], d[2], d[3]) = ((b[0] as u32 * 138 / 255 + 11) as u8, (b[1] as u32 * 138 / 255 + 7) as u8, (b[2] as u32 * 138 / 255 + 5) as u8, 255);
        }
        let off = (-x, -y);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let bounds = RECT { left: 0, top: 0, right: w, bottom: h };
        let slack = GetSystemMetrics(SM_CXDRAG).max(4);
        let choice = Choice::new(bounds, all.into_iter().map(|(r, n)| (shift(&r, off), n)).collect(), (p.x - x, p.y - y), slack);
        let screens = screens.into_iter().map(|(r, s)| (shift(&r, off), s)).collect();

        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(on_select), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() });
        // Windows puts the taskbar in front again twice a second while something lies over it, and what it owns goes along and stays above it
        let made = |owner| CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("taskbar-lab"), WS_POPUP, x, y, w, h, owner, None, Some(inst.into()), None);
        let hwnd = made(FindWindowW(w!("Shell_TrayWnd"), None).ok()).or_else(|_| made(None))?;
        let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _))); // the taskbar does not have to make room for it
        let mut s = Select { hwnd, from: (x, y), bright, dark, back, screens, choice, before, laid: Laid::default(), down: None, pick: None, art: None, ear: None, twice: false, saving: false, words };
        s.laid = s.lay();
        OPEN.set(Some(s));
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_SHOWWINDOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        letters(hwnd, false);
        let _ = UpdateWindow(hwnd);
        SetTimer(Some(hwnd), LEAD, 50, None);
        Ok(())
    }
}

/// The screen goes on, and whoever had the keyboard has it again.
pub fn close() {
    if let Some(s) = OPEN.take() {
        unsafe {
            // while it is still in front it may say who is next: when it is gone Windows gives the keyboard to its owner, the taskbar
            if GetForegroundWindow() == s.hwnd && IsWindow(Some(s.before)).as_bool() {
                let _ = SetForegroundWindow(s.before);
            }
            let _ = DestroyWindow(s.hwnd);
        }
    }
    occupy(false);
}

impl Select {
    fn screen(&self, at: At) -> (RECT, f32) {
        self.screens.iter().find(|s| inside(&s.0, at)).or(self.screens.first()).copied().unwrap_or((RECT { left: 0, top: 0, right: self.back.w, bottom: self.back.h }, 1.))
    }

    fn tool(&self, at: At) -> Option<Tool> {
        let (r, _, scale, _) = self.laid.row.as_ref()?;
        let (x, y) = ((at.0 - r.left) as f32 / scale, (at.1 - r.top) as f32 / scale);
        parts::tools(read::can()).0.iter().zip(parts::offered(read::can())).find(|([l, t, r, b], _)| x >= *l && x < *r && y >= *t && y < *b).map(|t| t.1.0)
    }

    fn item(&self, at: At) -> Option<Item> {
        let (r, _, scale, b, _) = self.laid.more.as_ref()?;
        let (x, y) = ((at.0 - r.left) as f32 / scale, (at.1 - r.top) as f32 / scale);
        mark::items(b.kind).0.iter().find(|(_, [l, t, r, b])| x >= *l && x < *r && y >= *t && y < *b).map(|i| i.0)
    }

    fn on_row(&self, at: At) -> bool {
        self.laid.row.as_ref().is_some_and(|r| inside(&r.0, at)) || self.laid.more.as_ref().is_some_and(|r| inside(&r.0, at))
    }

    /// The pointer draws.
    fn marks(&self) -> bool {
        self.art.as_ref().is_some_and(|a| a.on) && self.choice.set().is_some()
    }

    fn typing(&self) -> bool {
        self.art.as_ref().is_some_and(|a| a.typing())
    }

    /// Of the screen the chosen part is on.
    fn scale(&self) -> f32 {
        self.choice.set().map_or(1., |r| self.screen(((r.left + r.right) / 2, (r.top + r.bottom) / 2)).1)
    }

    /// Opens the second row or shuts it. What was drawn stays.
    fn draw(&mut self) {
        match &mut self.art {
            Some(a) => {
                a.settle();
                a.on = !a.on;
            }
            None => match Art::new(&self.bright) {
                Ok(a) => self.art = Some(a),
                Err(e) => log!("ERROR nothing can be drawn on the picture: {e}"),
            },
        }
        self.fresh();
    }

    /// The keyboard writes letters or gives orders, and those of an input method appear where they belong.
    fn listen(&mut self) {
        let to = self.art.as_ref().and_then(|a| a.caret()).map(|((x, y), high)| ((x as i32, y as i32), high as i32));
        let was = std::mem::replace(&mut self.ear, to);
        if was.is_some() != to.is_some() {
            letters(self.hwnd, to.is_some());
        }
        if let Some(((x, y), high)) = to.filter(|_| was != to) {
            unsafe {
                let c = ImmGetContext(self.hwnd);
                let at = POINT { x, y };
                let _ = ImmSetCompositionWindow(c, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: at, ..Default::default() });
                let area = RECT { left: at.x, top: at.y, right: at.x + 1, bottom: at.y + high };
                let _ = ImmSetCandidateWindow(c, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: at, rcArea: area });
                let mut f = LOGFONTW { lfHeight: -high * 3 / 4, lfWeight: 600, lfCharSet: DEFAULT_CHARSET, ..Default::default() };
                "Microsoft YaHei UI".encode_utf16().zip(&mut f.lfFaceName).for_each(|(c, to)| *to = c);
                let _ = ImmSetCompositionFontW(c, &f);
                let _ = ImmReleaseContext(self.hwnd, c);
            }
        }
    }

    /// Where everything belongs now.
    fn lay(&self) -> Laid {
        let mut l = Laid::default();
        let set = self.choice.set();
        let art = self.art.as_ref().filter(|a| a.on && set.is_some());
        let (near, scale) = self.screen(self.choice.at);
        let px = |v: f32, s: f32| (v * s).round() as i32;
        if let Some((r, name)) = self.choice.shown() {
            // the tools are on the screen where the end of it is, or the middle when that lies between two
            let (on, scale) = if set.is_some() { self.screen(((r.left + r.right) / 2, (r.bottom - 1).max(r.top))) } else { (near, scale) };
            let gap = px(GAP, scale);
            let mut above = true;
            if set.is_some() {
                let size = (px(parts::tools(read::can()).1, scale), px(parts::HIGH, scale));
                let both = size.1 + if art.is_some() { px(BETWEEN, scale) + size.1 } else { 0 };
                let ((x, y), free) = beside(&r, &on, (size.0, both), gap);
                above = free;
                // where they lie on the picture they make room while something is drawn
                let first = RECT { left: x, top: y, right: x + size.0, bottom: y + both };
                if !art.is_some_and(|a| a.pulls() && meet(&first, &r).is_some()) {
                    l.row = Some((RECT { bottom: y + size.1, ..first }, self.tool(self.choice.at), scale, art.is_some()));
                    if let Some(a) = art {
                        let at = RECT { left: x, top: y + both - size.1, right: x + px(mark::items(a.brush.kind).1, scale), bottom: y + both };
                        let hot = self.item(self.choice.at).filter(|_| !a.pulls());
                        l.more = Some((at, hot, scale, a.brush, a.any()));
                        if let Some(i) = hot {
                            let (w, h) = (px(crate::settings::words::wide(i.name(), 12.) + 22., scale), px(24., scale));
                            let y = if at.bottom + gap / 2 + h <= on.bottom { at.bottom + gap / 2 } else { y - gap / 2 - h };
                            let left = at.left.min(on.right - w - gap);
                            l.tip = Some((i.name(), RECT { left, top: y, right: left + w, bottom: y + h }, scale));
                        }
                    }
                }
            }
            let words = match name {
                Some(n) => {
                    let short: String = if n.chars().count() > 24 { n.chars().take(23).chain(['…']).collect() } else { n.into() };
                    format!("{short} · {}", T("单击选中", "按一下選取", "click to choose").say())
                }
                None => {
                    let size = format!("{} × {}", r.right - r.left, r.bottom - r.top);
                    art.map_or(size.clone(), |a| format!("{size}　{} {}/{STEPS}", match a.brush.kind {
                        Kind::Text => T("字号", "字級", "Letters"),
                        Kind::Veil => T("颗粒", "顆粒", "Blocks"),
                        _ => T("粗细", "粗細", "Width"),
                    }.say(), a.brush.step() + 1))
                }
            };
            let high = px(24., scale) + gap / 2;
            let y = if above && r.top - high >= on.top { r.top - high } else { r.top.max(on.top) + gap / 2 };
            l.size = Some((words, (r.left.max(on.left) + if y > r.top { gap / 2 } else { 0 }, y), scale));
            (l.chosen, l.set, l.knobs) = (Some(r), set.is_some(), set.is_some() && art.is_none());
        }
        // it goes when something is being pulled: then it would only be in the way
        let hint = match self.choice.stage {
            Stage::Seek if self.words => T("取字：拖动选一块，或单击选窗口，松手就识别　　Esc：取消", "取字：拖曳選一塊，或按一下選視窗，放開就辨識　　Esc：取消", "Text: drag over a part or click a window, it is read at once    Esc: cancel"),
            Stage::Seek => T("单击选窗口，拖动选一块　　回车：直接复制　　Esc：取消", "按一下選視窗，拖曳選一塊　　Enter：直接複製　　Esc：取消", "Click a window or drag over a part    Enter: copy it    Esc: cancel"),
            Stage::Set(_) if self.typing() => T("回车：写完　　Shift+回车：换行　　Esc：不要这段", "Enter：寫完　　Shift+Enter：換行　　Esc：不要這段", "Enter: done    Shift+Enter: new line    Esc: drop it"),
            Stage::Set(_) if art.is_some() => T("滚轮：粗细　　Ctrl+Z：撤销　　回车：复制　　Esc：收起", "滾輪：粗細　　Ctrl+Z：復原　　Enter：複製　　Esc：收起", "Wheel: width    Ctrl+Z: undo    Enter: copy    Esc: back"),
            Stage::Set(_) => T("回车或双击：复制　　Esc：取消", "Enter 或按兩下：複製　　Esc：取消", "Enter or double-click: copy    Esc: cancel"),
            _ => return l,
        }.say();
        let (w, h) = (px(crate::settings::words::wide(hint, 12.) + 22., scale), px(24., scale));
        let (x, y) = ((near.left + near.right - w) / 2, near.top + px(18., scale));
        let at = RECT { left: x, top: y, right: x + w, bottom: y + h };
        if l.row.iter().map(|r| r.0).chain(l.more.iter().map(|r| r.0)).chain(l.tip.iter().map(|r| r.1)).all(|r| meet(&r, &at).is_none()) {
            l.hint = Some((hint, at, scale));
        }
        l
    }

    /// What of it is other than in `was`, and not simply dark.
    fn covers(&self, l: &Laid, was: &Laid) -> Vec<RECT> {
        let mut all = vec![];
        if (l.chosen, l.set, l.knobs) != (was.chosen, was.set, was.knobs) {
            all.extend(l.chosen.map(|r| grow(&r, 16)));
        }
        if l.size != was.size {
            all.extend(l.size.as_ref().map(chip));
        }
        if l.row != was.row {
            all.extend(l.row.as_ref().map(|r| r.0));
        }
        if l.more != was.more {
            all.extend(l.more.as_ref().map(|r| r.0));
        }
        if l.hint != was.hint {
            all.extend(l.hint.as_ref().map(|h| grow(&h.1, 2)));
        }
        if l.tip != was.tip {
            all.extend(l.tip.as_ref().map(|h| grow(&h.1, 2)));
        }
        all
    }

    /// Something has changed: that is painted again, and nothing else.
    fn fresh(&mut self) {
        let next = self.lay();
        let drawn = self.art.as_mut().map_or(vec![], |a| std::mem::take(&mut a.dirty)).into_iter().map(|r| grow(&r, 3));
        for r in self.covers(&self.laid, &next).into_iter().chain(self.covers(&next, &self.laid)).chain(drawn) {
            let _ = unsafe { InvalidateRect(Some(self.hwnd), Some(&r), false) };
        }
        self.laid = next;
        self.listen();
    }

    fn paint(&mut self, part: &RECT) {
        let b = &self.back;
        b.take(&self.dark, part);
        let on = |p: Option<Picture>, (x, y): At| if let Some(p) = p { b.lay(&p, x, y) };
        let within = |r: &RECT| meet(r, part).is_some();
        if let Some(r) = self.laid.chosen {
            let scale = self.screen(((r.left + r.right) / 2, (r.top + r.bottom) / 2)).1;
            if let Some(p) = meet(&r, part) {
                b.take(self.art.as_ref().map_or(&self.bright, |a| &a.sheet), &p);
            }
            if let Some(a) = &mut self.art {
                if let Some((p, (x, y))) = a.show(&r) {
                    b.lay(&p, x, y);
                }
                if let Some(((x, y), high)) = a.caret() {
                    let (x, y, w) = (x as i32, y as i32, (2. * scale).round() as i32);
                    if let Some(at) = meet(&RECT { left: x, top: y, right: x + w, bottom: y + high as i32 }, &r) {
                        b.fill(&at, MARK);
                    }
                }
            }
            // what is only offered has a stronger line: a window that fills the screen has nothing dark around it
            let wide = ((if self.laid.set { 2. } else { 4. }) * scale).round() as i32;
            b.frame(&seen(&r, &self.screen(((r.left + r.right) / 2, (r.top + r.bottom) / 2)).0, wide), wide, MARK);
            if self.laid.knobs && let Some(k) = parts::knob(scale) {
                knobs(&r).for_each(|(_, (x, y))| b.lay(&k, x - k.w / 2, y - k.h / 2));
            }
        }
        if let Some((words, at, scale)) = self.laid.size.as_ref().filter(|s| within(&chip(s))) {
            on(parts::chip(words, *scale), *at);
        }
        for (words, r, scale) in self.laid.hint.iter().chain(&self.laid.tip).filter(|h| within(&h.1)) {
            on(parts::chip(words, *scale), (r.left, r.top));
        }
        if let Some((r, hot, scale, more)) = self.laid.row.as_ref().filter(|r| within(&r.0)) {
            on(parts::row(*scale, *hot, read::can(), *more), (r.left, r.top));
        }
        if let Some((r, hot, scale, brush, any)) = self.laid.more.as_ref().filter(|r| within(&r.0)) {
            on(mark::row(*scale, brush, *hot, *any), (r.left, r.top));
        }
    }

    fn reach(&self) -> i32 {
        (9. * self.screen(self.choice.at).1) as i32
    }

    fn shape(&self) -> PCWSTR {
        let at = self.choice.at;
        if self.on_row(at) {
            return IDC_ARROW;
        }
        if self.marks() {
            let write = self.art.as_ref().is_some_and(|a| a.brush.kind == Kind::Text);
            return if !self.choice.set().is_some_and(|r| inside(&r, at)) { IDC_ARROW } else if write { IDC_IBEAM } else { IDC_CROSS };
        }
        let knob = if let Stage::Size(_, k) = self.choice.stage { Some(k) } else { self.choice.knob(at, self.reach()) };
        match (knob, self.choice.stage) {
            (Some((x, y)), _) if x == y => IDC_SIZENWSE,
            (Some((0, _)), _) => IDC_SIZENS,
            (Some((_, 0)), _) => IDC_SIZEWE,
            (Some(_), _) => IDC_SIZENESW,
            (_, Stage::Move(..)) => IDC_SIZEALL,
            (_, Stage::Set(r)) if inside(&r, at) => IDC_SIZEALL,
            _ => IDC_CROSS,
        }
    }

    /// What is chosen, and where it is on the screens. `drawn`: with all that was drawn on it.
    fn cut(&mut self, drawn: bool) -> Option<(Shot, RECT)> {
        let r = self.choice.set()?;
        let wide = self.bright.w as usize * 4;
        let px = match &mut self.art {
            Some(a) if drawn => {
                a.settle();
                a.sheet.px()
            }
            _ => self.bright.px(),
        };
        let out = (r.top as usize..r.bottom as usize).flat_map(|y| &px[y * wide + r.left as usize * 4..y * wide + r.right as usize * 4]).copied().collect();
        Some((Shot { w: r.right - r.left, h: r.bottom - r.top, px: out }, shift(&r, self.from)))
    }

    /// The same while something is drawn. None = it means what it always does.
    fn key_drawing(&mut self, k: VIRTUAL_KEY, ctrl: bool, shift: bool) -> Option<Option<Tool>> {
        let typing = self.typing();
        let a = self.art.as_mut()?;
        match k {
            VK_ESCAPE if typing => a.drop(),
            VK_ESCAPE => {
                a.settle();
                a.on = false;
            }
            VK_RETURN if typing && shift => a.key(10),
            VK_RETURN if typing => { a.settle(); }
            VK_V if typing && ctrl => a.write(&clip::words().unwrap_or_default()),
            VK_Z if ctrl => a.undo(&self.bright),
            // letters come by themselves, and the part stays as it is
            VK_C | VK_S if ctrl => return None,
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_SPACE => {}
            _ if typing => {}
            _ => return None,
        }
        Some(None)
    }

    /// What a key means. None = nothing.
    fn key(&mut self, k: VIRTUAL_KEY) -> Option<Tool> {
        let held = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) } < 0;
        let (ctrl, by) = (held(VK_CONTROL), if held(VK_CONTROL) { 10 } else { 1 });
        let seek = self.choice.stage == Stage::Seek;
        if self.marks() && let Some(done) = self.key_drawing(k, ctrl, held(VK_SHIFT)) {
            self.fresh();
            return done;
        }
        let mut go = |x, y| { self.choice.nudge(x * by, y * by, held(VK_SHIFT)); None };
        let tool = match k {
            VK_ESCAPE => Some(Tool::Leave),
            VK_SPACE if seek && !self.words => { self.choice.take(); None }
            // what is offered is as good as chosen
            VK_RETURN | VK_SPACE => {
                if seek { self.choice.take() }
                Some(if self.words { Tool::Read } else { Tool::Copy })
            }
            VK_C if ctrl => Some(Tool::Copy),
            VK_S if ctrl => Some(Tool::Save),
            VK_T if !ctrl && read::can() => {
                if seek { self.choice.take() }
                Some(Tool::Read)
            }
            VK_LEFT => go(-1, 0),
            VK_RIGHT => go(1, 0),
            VK_UP => go(0, -1),
            VK_DOWN => go(0, 1),
            _ => None,
        };
        self.fresh();
        tool
    }
}

/// The keys for pinning, while the screen is frozen: what is chosen, or offered, stays there.
pub fn stay() {
    let some = with(|s| {
        if s.choice.stage == Stage::Seek { s.choice.take() }
        !s.saving && s.choice.set().is_some()
    });
    if some == Some(true) {
        act(Tool::Pin);
    }
}

fn act(t: Tool) {
    match t {
        Tool::Leave => return close(),
        Tool::Mark => {
            with(|s| s.draw());
            return;
        }
        _ => {}
    }
    // the words are read from the screen itself, so what is beside them is that as well
    let Some(Some((shot, at))) = with(|s| s.cut(t != Tool::Read)) else { return };
    let failed = |e: Error| {
        log!("ERROR a picture of the screen is lost: {e}");
        tell(Told::Failed);
    };
    match t {
        Tool::Copy => {
            close();
            match clip::copy(&shot, super::host()) {
                Ok(()) => tell(Told::Copied),
                Err(e) => failed(e),
            }
            recent::keep(shot);
        }
        Tool::Pin => {
            close();
            recent::keep(shot.twin());
            pin::add(shot, Some(at));
        }
        Tool::Read => {
            close();
            recent::keep(shot.twin());
            read::read(at, shot, None);
        }
        Tool::Save => {
            // it stays below until there is a file
            let Some(h) = with(|s| { s.saving = true; s.hwnd }) else { return };
            let done = clip::save(&shot, h);
            with(|s| s.saving = false);
            match done {
                Ok(true) => {
                    close();
                    tell(Told::Saved);
                    recent::keep(shot);
                }
                Ok(false) => _ = unsafe { SetForegroundWindow(h) },
                Err(e) => failed(e),
            }
        }
        Tool::Leave | Tool::Mark => {}
    }
}

extern "system" fn on_select(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = crate::flyout::at(l);
    let tool = match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut p = PAINTSTRUCT::default();
            let dc = unsafe { BeginPaint(h, &mut p) };
            with(|s| {
                let r = p.rcPaint;
                s.paint(&r);
                let _ = unsafe { BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(s.back.dc), r.left, r.top, SRCCOPY) };
            });
            let _ = unsafe { EndPaint(h, &p) };
            None
        }
        WM_SETCURSOR => {
            if let Some(c) = with(|s| s.shape()) {
                let _ = unsafe { LoadCursorW(None, c).map(|c| SetCursor(Some(c))) };
            }
            return LRESULT(1);
        }
        WM_MOUSEMOVE => {
            with(|s| {
                if s.choice.at != at {
                    s.choice.at = at;
                    let on = s.choice.set();
                    if let (Some(a), Some(r)) = (s.art.as_mut().filter(|a| a.pulls()), on) {
                        a.pull(at, &r, unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0);
                    }
                    s.fresh();
                }
            });
            None
        }
        // for a pen two quick strokes are only two strokes
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK if m == WM_LBUTTONDOWN || with(|s| s.marks()) == Some(true) => {
            unsafe { SetCapture(h) };
            with(|s| {
                s.choice.at = at;
                let (scale, on) = (s.scale(), s.choice.set());
                if s.on_row(at) {
                    (s.down, s.pick) = (s.tool(at), s.item(at));
                } else if let (true, Some(r), Some(a)) = (s.marks(), on, &mut s.art) {
                    a.press(at, &r, scale);
                } else {
                    let reach = s.reach();
                    s.choice.press(at, reach);
                }
                s.fresh();
            });
            None
        }
        // what it means is done when the button is up again, or that would reach the window below
        WM_LBUTTONDBLCLK => {
            with(|s| {
                if s.on_row(at) { s.down = s.tool(at) } else { s.twice = s.choice.set().is_some_and(|r| inside(&r, at)) }
            });
            None
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            with(|s| {
                s.choice.at = at;
                let (down, twice, pick) = (s.down.take(), std::mem::take(&mut s.twice), s.pick.take());
                if s.marks() && down.is_none() {
                    let (scale, hit) = (s.scale(), s.item(at));
                    if let Some(a) = &mut s.art {
                        match pick.filter(|p| hit == Some(*p)) {
                            Some(Item::Undo) => a.undo(&s.bright),
                            Some(i) => a.pick(i, scale),
                            None if a.pulls() => { a.settle(); }
                            None => {}
                        }
                    }
                    s.fresh();
                    return None;
                }
                if down.is_none() && !twice {
                    s.choice.lift();
                    if s.words && s.choice.set().is_some() {
                        return Some(Tool::Read);
                    }
                }
                s.fresh();
                if twice { Some(Tool::Copy) } else { down.filter(|d| s.tool(at) == Some(*d)) }
            }).flatten()
        }
        // one step back
        WM_RBUTTONUP => with(|s| {
            if s.choice.stage == Stage::Seek {
                return Some(Tool::Leave);
            }
            if s.marks() {
                s.draw();
                return None;
            }
            s.art = None;
            s.choice.stage = Stage::Seek;
            s.fresh();
            None
        }).flatten(),
        WM_KEYDOWN => with(|s| s.key(VIRTUAL_KEY(w.0 as u16))).flatten(),
        WM_TIMER if w.0 == LEAD => {
            if with(|s| s.saving) == Some(false) {
                lead(h);
            }
            None
        }
        WM_CHAR => {
            with(|s| if s.typing() {
                if let Some(a) = s.art.as_mut().filter(|_| !matches!(w.0, 10 | 13)) { a.key(w.0 as u16) }
                s.fresh();
            });
            None
        }
        WM_MOUSEWHEEL => {
            with(|s| if s.marks() {
                let scale = s.scale();
                if let Some(a) = &mut s.art { a.wheel((w.0 >> 16) as i16 > 0, scale) }
                s.fresh();
            });
            None
        }
        // something else has come to the front, or the screens are others now
        WM_ACTIVATE if w.0 & 0xFFFF == 0 => with(|s| (!s.saving).then_some(Tool::Leave)).flatten(),
        WM_DISPLAYCHANGE | WM_CLOSE => Some(Tool::Leave),
        // the taskbar has ended and has taken it along
        WM_DESTROY => {
            if OPEN.with(|o| o.try_borrow_mut().ok().and_then(|mut o| o.take())).is_some() {
                occupy(false);
            }
            None
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    };
    if let Some(t) = tool {
        act(t);
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_seen_also_around_what_fills_the_screen() {
        let on = RECT { left: -100, top: 0, right: 900, bottom: 700 };
        assert_eq!(seen(&on, &on, 4), RECT { left: -96, top: 4, right: 896, bottom: 696 });
        let r = RECT { left: 200, top: 2, right: 500, bottom: 696 };
        assert_eq!(seen(&r, &on, 4), RECT { top: 4, ..r }, "elsewhere it stays outside");
        let two = RECT { left: -400, right: 1200, ..on };
        assert_eq!(seen(&two, &on, 4), RECT { top: 4, bottom: 696, ..two }, "it goes on to the next screen");
    }

    /// A frozen screen nobody sees: the messages of the mouse and the keys go to it as they would.
    fn frozen(w: i32, h: i32, scale: f32, chosen: RECT) -> HWND {
        let mut bright = Sheet::new(w, h).unwrap();
        let page = crate::pen::draw((w as f32, h as f32), 1., |p| {
            p.fill([0., 0., w as f32, h as f32], 0., &p.ink([255.; 3], 1.)?);
            for (i, row) in ["主机　　　　VM-Backup", "地址　　　　192.0.2.46", "备份　　　　失败，0x80070035", "管理员　　　zhang.wei　138 0013 8000", "上次成功　　12 月 27 日 02:00"].iter().cycle().take(h as usize / 44).enumerate() {
                p.say(row, &p.letters(false, 20., crate::pen::Side::Start)?, [120., i as f32 * 44., w as f32, i as f32 * 44. + 44.], &p.ink([40.; 3], 1.)?);
            }
            Ok(())
        }).unwrap();
        bright.px().copy_from_slice(&page.px);
        let (mut dark, back) = (Sheet::of(&page).unwrap(), Sheet::new(w, h).unwrap());
        dark.px().chunks_exact_mut(4).for_each(|p| (0..3).for_each(|c| p[c] = (p[c] as u32 * 138 / 255) as u8));
        let all = RECT { left: 0, top: 0, right: w, bottom: h };
        let mut choice = Choice::new(all, vec![], (chosen.left + 5, chosen.top + 5), 4);
        choice.stage = Stage::Set(chosen);
        unsafe {
            let inst = GetModuleHandleW(None).unwrap();
            RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(on_select), hInstance: inst.into(), lpszClassName: w!("taskbar_lab_shot_test"), ..Default::default() });
            let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, w!("taskbar_lab_shot_test"), None, WS_POPUP, 0, 0, w, h, None, None, Some(inst.into()), None).unwrap();
            let mut s = Select { hwnd, from: (0, 0), bright, dark, back, screens: vec![(all, scale)], choice, before: HWND::default(), laid: Laid::default(), down: None, pick: None, art: None, ear: None, twice: false, saving: false, words: false };
            s.laid = s.lay();
            OPEN.set(Some(s));
            hwnd
        }
    }

    fn send(h: HWND, m: u32, w: usize, (x, y): At) {
        unsafe { SendMessageW(h, m, Some(WPARAM(w)), Some(LPARAM((x as u16 as u32 | (y as u32) << 16) as isize))) };
    }

    fn drag(h: HWND, way: &[At]) {
        send(h, WM_MOUSEMOVE, 0, way[0]);
        send(h, WM_LBUTTONDOWN, 1, way[0]);
        way[1..].iter().for_each(|p| send(h, WM_MOUSEMOVE, 1, *p));
        send(h, WM_LBUTTONUP, 0, way[way.len() - 1]);
    }

    fn middle(r: RECT, [l, t, a, b]: [f32; 4], s: f32) -> At {
        (r.left + ((l + a) / 2. * s) as i32, r.top + ((t + b) / 2. * s) as i32)
    }

    fn click(h: HWND, t: Tool) {
        let p = with(|s| { let r = s.laid.row.clone().unwrap(); let i = parts::offered(read::can()).position(|o| o.0 == t).unwrap(); middle(r.0, parts::tools(read::can()).0[i], r.2) }).unwrap();
        drag(h, &[p]);
    }

    fn pick(h: HWND, i: Item) {
        let p = with(|s| { let r = s.laid.more.clone().unwrap(); middle(r.0, mark::items(r.3.kind).0.iter().find(|o| o.0 == i).unwrap().1, r.2) }).unwrap();
        drag(h, &[p]);
    }

    fn keep(name: &str) {
        let Some(dir) = std::env::var_os("BARALLAX_FACES") else { return };
        with(|s| {
            let (w, h) = (s.back.w, s.back.h);
            s.paint(&RECT { left: 0, top: 0, right: w, bottom: h });
            let mut out = vec![b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0];
            out.extend(w.to_le_bytes());
            out.extend((-h).to_le_bytes());
            out.extend([1, 0, 32, 0]);
            out.resize(54, 0);
            out.extend(s.back.px().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2], 255]));
            std::fs::write(std::path::Path::new(&dir).join(format!("{name}.bmp")), out).unwrap();
        });
    }

    #[test]
    fn all_kinds_are_drawn_with_the_mouse_and_the_keys() {
        let r = RECT { left: 100, top: 90, right: 900, bottom: 400 };
        let h = frozen(1100, 640, 1.25, r);
        let count = || with(|s| s.art.as_ref().map_or(0, |a| a.any() as i32)).unwrap();
        keep("draw-0");
        let plain = with(|s| s.cut(true).unwrap().0.px).unwrap();
        click(h, Tool::Mark);
        assert!(with(|s| s.marks() && s.laid.more.is_some() && !s.laid.knobs) == Some(true));
        pick(h, Item::Kind(Kind::Box));
        drag(h, &[(225, 92), (300, 120), (480, 130)]);
        assert_eq!(with(|s| s.choice.set()), Some(Some(r)), "the part stays where it is");
        pick(h, Item::Kind(Kind::Arrow));
        drag(h, &[(700, 200), (600, 150), (500, 118)]);
        pick(h, Item::Kind(Kind::Glow));
        drag(h, &[(235, 155), (300, 156), (370, 155)]);
        pick(h, Item::Kind(Kind::Pen));
        pick(h, Item::Color(2));
        drag(h, &(0..60).map(|i| (560 + i * 4, 330 + ((i as f32 * 0.4).sin() * 18.) as i32)).collect::<Vec<_>>());
        pick(h, Item::Kind(Kind::Veil));
        drag(h, &[(235, 198), (400, 210), (560, 222)]);
        keep("draw-1");
        pick(h, Item::Kind(Kind::Text));
        drag(h, &[(705, 200)]);
        "先看这里 T1".encode_utf16().for_each(|u| send(h, WM_CHAR, u as usize, (0, 0)));
        // what is an order at other times is only a letter now
        send(h, WM_KEYDOWN, VK_T.0 as usize, (0, 0));
        send(h, WM_KEYDOWN, VK_SPACE.0 as usize, (0, 0));
        assert!(is_open() && with(|s| s.typing()) == Some(true));
        keep("draw-2");
        send(h, WM_KEYDOWN, VK_RETURN.0 as usize, (0, 0));
        assert!(is_open() && with(|s| s.typing()) == Some(false), "Enter ends the words and does not copy yet");
        let full = with(|s| s.cut(true).unwrap().0.px).unwrap();
        assert!(full != plain && with(|s| s.cut(false).unwrap().0.px).unwrap() == plain, "the words are read from what was there");
        // shut, the part can be sized again, and what was drawn is still there
        send(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
        assert!(is_open() && with(|s| !s.marks() && s.laid.knobs && s.laid.more.is_none()) == Some(true) && count() == 1);
        assert!(with(|s| s.cut(true).unwrap().0.px).unwrap() == full);
        keep("draw-3");
        click(h, Tool::Mark);
        for _ in 0..6 {
            assert_eq!(count(), 1);
            pick(h, Item::Undo);
        }
        assert!(count() == 0 && with(|s| s.cut(true).unwrap().0.px).unwrap() == plain, "all six are gone");
        send(h, WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
        send(h, WM_RBUTTONUP, 0, (300, 300));
        assert!(with(|s| s.art.is_none() && s.choice.stage == Stage::Seek) == Some(true));
        OPEN.take();
        let _ = unsafe { DestroyWindow(h) };
    }

    #[test]
    fn on_a_part_that_fills_the_screen_the_rows_make_room_for_the_pen() {
        let h = frozen(1600, 900, 1.5, RECT { left: 0, top: 0, right: 1600, bottom: 900 });
        click(h, Tool::Mark);
        pick(h, Item::Kind(Kind::Box));
        let on = || with(|s| (s.laid.row.is_some(), s.laid.more.is_some())).unwrap();
        assert_eq!(on(), (true, true));
        keep("draw-4");
        for k in [Kind::Box, Kind::Veil, Kind::Glow, Kind::Pen] {
            pick(h, Item::Kind(k));
            send(h, WM_LBUTTONDOWN, 1, (300, 300));
            let mut took = [std::time::Duration::ZERO; 2];
            for i in 0..40 {
                let began = std::time::Instant::now();
                send(h, WM_MOUSEMOVE, 1, (300 + i * 30, 300 + i * 12));
                took[0] += began.elapsed();
                // as much as Windows asks for then
                with(|s| s.paint(&RECT { left: 290, top: 290, right: 330 + i * 30, bottom: 330 + i * 12 }));
                took[1] += began.elapsed();
            }
            println!("{k:?} over most of the screen, one step: {:?}, with the picture {:?}", took[0] / 40, took[1] / 40);
            assert_eq!(on(), (false, false));
            send(h, WM_LBUTTONUP, 0, (1470, 768));
            assert_eq!(on(), (true, true));
        }
        OPEN.take();
        let _ = unsafe { DestroyWindow(h) };
    }
}
