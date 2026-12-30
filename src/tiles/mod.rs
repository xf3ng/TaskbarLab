//! Six tiles that grow out of the dots at the end of the apps: things that are often needed and hard to get at.
//!
//!   facts  what they say and do
//!   face   how they are laid out and drawn
//!
//! There are two windows that take a click, as those of the island and the settings do: one over the dots, which is not seen, and the panel.
//! Mouse, finger and keyboard do the same with it. As long as it is closed nothing is looked up.
mod face;
mod facts;
pub use facts::address;

use crate::canvas::{Canvas, PACE, Sheet, color, soft, step};
use crate::items::spring::Spring;
use crate::{bar::here, desktop::Behind, hue::{self, Tint}, layout, light, native, sense, taskbar::material::milk};
use face::Face;
use facts::{ALL, Facts};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const WM_MOUSELEAVE: u32 = 0x02A3;
const COPIED: Duration = Duration::from_millis(900); // so long it says so before it goes

/// What came to one of the windows. It is seen to with the next step.
#[derive(Clone, Copy, PartialEq)]
enum Word {
    Knob,        // a click on the dots
    Near(bool),  // the pointer is on them, or has left
    Keys,        // the keys that open it
    Down(i32, i32),
    Up(i32, i32),
    Key(u16),
    Left, // something else has come to the front
}

thread_local! {
    static WORDS: RefCell<Vec<Word>> = const { RefCell::new(vec![]) };
    static ON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; // the pointer is on the dots
}

fn tell(w: Word) {
    WORDS.with_borrow_mut(|a| a.push(w));
}

/// Opens or closes it from somewhere else on this thread.
pub fn toggle() {
    tell(Word::Keys);
}

fn at(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32)
}

extern "system" fn on_knob(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_MOUSEMOVE if !ON.replace(true) => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            tell(Word::Near(true));
        }
        WM_MOUSELEAVE => {
            ON.set(false);
            tell(Word::Near(false));
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => tell(Word::Knob),
        WM_RBUTTONUP => crate::settings::menu::show(), // that of Windows cannot be reached there any more
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

extern "system" fn on_panel(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_HOTKEY => tell(Word::Keys),
        WM_LBUTTONDOWN => { let (x, y) = at(l); tell(Word::Down(x, y)) }
        WM_LBUTTONUP => { let (x, y) = at(l); tell(Word::Up(x, y)) }
        WM_KEYDOWN => tell(Word::Key(w.0 as u16)),
        WM_ACTIVATE if w.0 & 0xFFFF == 0 => tell(Word::Left),
        WM_CLOSE => tell(Word::Left),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

/// On something that large the colours of the wallpaper would be too much.
fn calm(mut px: Vec<u8>, light: bool) -> Vec<u8> {
    let (to, k) = if light { ([247., 245., 243.], 0.5) } else { ([40., 35., 33.], 0.35) };
    px.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|c| p[c] = (p[c] as f32 + (to[c] - p[c] as f32) * k) as u8));
    px
}

/// The window over the dots.
struct Knob {
    hwnd: HWND,
    at: Option<RECT>, // on the screen, None = there are none to be seen
    lit: (bool, bool), // the pointer is on it, and it is on something light
    raised: Instant,
}

impl Knob {
    fn new() -> Result<Self> {
        unsafe {
            let inst = GetModuleHandleW(None)?;
            let class = w!("taskbar_lab_knob");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_knob), hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            // with the taskbar as its owner it stays above that
            let hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, w!(""), WS_POPUP, 0, 0, 1, 1, native::hwnd(), None, Some(inst.into()), None)?;
            SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA)?;
            Ok(Self { hwnd, at: None, lit: (false, false), raised: Instant::now() })
        }
    }

    fn put(&mut self, to: Option<RECT>, scale: f32) {
        if self.at != to {
            self.at = to;
            unsafe {
                if let Some(r) = to {
                    let (w, h, round) = (r.right - r.left, r.bottom - r.top, (12. * scale) as i32);
                    let (next, flags) = native::hwnd().map_or((HWND_TOPMOST, SET_WINDOW_POS_FLAGS(0)), |b| crate::canvas::just_above(self.hwnd, b));
                    let _ = SetWindowPos(self.hwnd, Some(next), r.left, r.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER | flags);
                    SetWindowRgn(self.hwnd, Some(CreateRoundRectRgn(0, 0, w + 1, h + 1, round, round)), true);
                } else {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        } else if let (Some(_), Some(bar), true) = (to, native::hwnd(), self.raised.elapsed() > Duration::from_millis(250)) {
            self.raised = Instant::now();
            crate::canvas::above(self.hwnd, bar);
        }
    }

    /// A trace of shade or light when the pointer is on it or the panel is open. What cannot be seen at all gets no clicks.
    fn light(&mut self, on: bool, light: bool) {
        if std::mem::replace(&mut self.lit, (on, light)) != (on, light) {
            unsafe {
                let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), if !on { 1 } else if light { 20 } else { 34 }, LWA_ALPHA);
                let dc = GetDC(Some(self.hwnd));
                let mut r = RECT::default();
                let _ = GetClientRect(self.hwnd, &mut r);
                FillRect(dc, &r, HBRUSH(GetStockObject(if light { BLACK_BRUSH } else { WHITE_BRUSH }).0));
                ReleaseDC(Some(self.hwnd), dc);
            }
        }
    }
}

impl Drop for Knob {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// What a thread has found out for it.
enum News {
    Facts(Facts),
    Glass(Ground, Option<Vec<u8>>),
}

/// For which place, light and wallpaper a piece of glass is.
type Ground = (RECT, bool, u64, Tint);

pub struct Tiles {
    cv: Canvas,
    knob: Knob,
    sheet: Sheet,
    body: ContainerVisual, // all of it, cut to its shape
    cut: CompositionRoundedRectangleGeometry,
    glass: SpriteVisual,
    face: SpriteVisual,
    over: SpriteVisual, // a trace of light on the tile below the pointer
    over_cut: CompositionRoundedRectangleGeometry,
    news: (Sender<News>, Receiver<News>),
    facts: Facts,
    ground: Option<Ground>, // the glass there is
    asked: Option<Ground>,  // and that is on its way
    rect: RECT,
    scale: f32,
    light: bool,
    goal: bool, // open
    wait: Option<Instant>, // it is to open as soon as there is glass
    grown: Spring<1>,
    shown: bool,
    keys: bool,
    at: Option<usize>, // of the keyboard
    hot: (Option<usize>, f32), // of the pointer, and how much of it is seen
    down: Option<usize>,
    done: Option<(usize, Instant)>,
    before: HWND, // what was in front
    stale: bool, // it has to be drawn again
}

impl Tiles {
    pub fn new(cv: &Canvas) -> Result<Self> {
        let sheet = Sheet::live(cv.clone(), w!("taskbar_lab_tiles"), Some(on_panel), None)?;
        let c = &cv.c;
        let body = cv.group(&sheet.root)?;
        let cut = c.CreateRoundedRectangleGeometry()?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&cut)?)?;
        let plain = c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let glass = cv.sprite(&body, &plain.cast()?, 0., 0.)?;
        let over = cv.sprite(&body, &plain.cast()?, 0., 0.)?;
        let over_cut = cv.cut(&over)?;
        over.SetOpacity(0.)?;
        let face = cv.sprite(&body, &plain.cast()?, 0., 0.)?;
        if let Err(e) = unsafe { RegisterHotKey(Some(sheet.hwnd), 1, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_Q.0 as u32) } {
            log!("the keys for the tiles belong to another program: {e}");
        }
        WORDS.with_borrow_mut(|w| w.clear());
        Ok(Self {
            cv: cv.clone(), knob: Knob::new()?, sheet, body, cut, glass, face, over, over_cut, news: channel(), facts: Facts::default(), ground: None, asked: None, rect: RECT::default(), scale: 0., light: false,
            goal: false, wait: None, grown: Spring::new([0.]), shown: false, keys: false, at: None, hot: (None, 0.), down: None, done: None, before: HWND::default(), stale: true,
        })
    }

    /// Where the dots are and how things look now. `knob` None = they are not to be seen, `there`: the taskbar is.
    pub fn follow(&mut self, knob: Option<RECT>, there: bool, scale: f32, light: bool) {
        self.knob.put(knob.filter(|_| there), scale);
        if !there {
            self.close();
        }
        let bar = native::rest(native::bar_rect());
        let middle = knob.map_or(bar.right - (300. * scale) as i32, |r| (r.left + r.right) / 2);
        let rect = face::place(RECT { top: bar.top + (layout::INSET * scale) as i32, bottom: bar.bottom - (layout::INSET * scale) as i32, ..bar }, native::screen(), middle, scale);
        // it does not go along while it is open: a new button would pull it away below the pointer
        if (rect != self.rect || scale != self.scale || light != self.light) && !self.shown {
            (self.rect, self.scale, self.light, self.stale) = (rect, scale, light, true);
        }
    }

    fn wanted(&self) -> Ground {
        (self.rect, self.light, crate::desktop::number(), hue::now())
    }

    /// The glass takes a tenth of a second: it is asked for as soon as the pointer comes to the dots.
    fn prepare(&mut self) {
        let want = self.wanted();
        if self.ground == Some(want) || self.asked == Some(want) {
            return;
        }
        self.asked = Some(want);
        let (tx, dpi, thread) = (self.news.0.clone(), self.scale, here().thread.load(Relaxed));
        crate::bar::spawn(move || {
            let px = Behind::take(want.0, true).map(|b| calm(milk::clear(&milk::spread(&b, dpi), want.1, true, &want.3, 0), want.1));
            let _ = tx.send(News::Glass(want, px));
            sense::wake_up(thread);
        });
    }

    fn open(&mut self, keys: bool) {
        (self.keys, self.at, self.stale) = (keys, keys.then_some(0), true);
        self.done = None;
        self.wait = Some(Instant::now());
        self.prepare();
        let (tx, thread) = (self.news.0.clone(), here().thread.load(Relaxed));
        std::thread::spawn(move || {
            let _ = tx.send(News::Facts(Facts::read()));
            sense::wake_up(thread);
        });
    }

    fn close(&mut self) {
        self.wait = None;
        if std::mem::take(&mut self.goal) {
            // whoever had the keyboard gets it back, unless somebody else has taken it already
            unsafe {
                if GetForegroundWindow() == self.sheet.hwnd && IsWindow(Some(self.before)).as_bool() {
                    let _ = SetForegroundWindow(self.before);
                }
            }
        }
    }

    fn act(&mut self, k: usize) {
        if self.done.is_some() || !self.goal {
            return;
        }
        if ALL[k].act(&self.facts) {
            (self.done, self.stale) = (Some((k, Instant::now())), true);
        } else if ALL[k] != facts::Kind::Address {
            // what opens comes to the front by itself
            self.goal = false;
        }
    }

    fn hear(&mut self) -> Result<()> {
        let hit = |s: &Self, x: i32, y: i32| face::hit(x as f32 / s.scale, y as f32 / s.scale);
        for w in WORDS.take() {
            match w {
                Word::Near(true) => self.prepare(),
                Word::Near(false) => {}
                Word::Knob | Word::Keys if self.goal || self.wait.is_some() => self.close(),
                Word::Knob => self.open(false),
                Word::Keys => self.open(true),
                Word::Left => self.close(),
                Word::Down(x, y) => self.down = hit(self, x, y),
                Word::Up(x, y) => {
                    if let Some(k) = self.down.take().filter(|k| hit(self, x, y) == Some(*k)) {
                        self.act(k);
                    }
                }
                Word::Key(k) => self.key(VIRTUAL_KEY(k)),
            }
        }
        while let Ok(n) = self.news.1.try_recv() {
            match n {
                News::Facts(f) => (self.facts, self.stale) = (f, true),
                News::Glass(g, px) => {
                    self.asked = self.asked.filter(|a| *a != g);
                    if g == self.wanted() {
                        self.pour(g, px)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn key(&mut self, k: VIRTUAL_KEY) {
        let (dx, dy) = match k {
            VK_LEFT => (-1, 0),
            VK_RIGHT => (1, 0),
            VK_UP => (0, -1),
            VK_DOWN => (0, 1),
            VK_TAB => {
                self.at = Some(self.at.map_or(0, |a| (a + 1) % ALL.len()));
                (0, 0)
            }
            VK_ESCAPE => return self.close(),
            VK_RETURN | VK_SPACE => return if let Some(k) = self.at { self.act(k) },
            _ => {
                let n = [VK_1, VK_NUMPAD1].iter().filter_map(|a| k.0.checked_sub(a.0)).map(usize::from).find(|n| *n < ALL.len());
                return if let Some(n) = n { self.act(n) };
            }
        };
        if (dx, dy) != (0, 0) {
            self.at = Some(face::beside(self.at, dx, dy));
        }
        (self.keys, self.stale) = (true, true);
    }

    fn size(&self) -> (f32, f32) {
        ((self.rect.right - self.rect.left) as f32, (self.rect.bottom - self.rect.top) as f32)
    }

    /// The glass is there, or a plain colour in its place.
    fn pour(&mut self, g: Ground, px: Option<Vec<u8>>) -> Result<()> {
        let (w, h) = self.size();
        let brush: CompositionBrush = match px {
            Some(px) => {
                let s = self.cv.surface(w, h)?;
                self.cv.fill(&s, w as i32, h as i32, &px)?;
                self.cv.c.CreateSurfaceBrushWithSurface(&s)?.cast()?
            }
            None => self.cv.c.CreateColorBrushWithColor(if self.light { color(255, 238, 241, 244) } else { color(255, 44, 47, 52) })?.cast()?,
        };
        self.glass.SetSize(Vector2 { X: w, Y: h })?;
        self.glass.SetBrush(&brush)?;
        self.ground = Some(g);
        Ok(())
    }

    fn paint(&mut self) -> Result<()> {
        self.stale = false;
        let f = Face { facts: &self.facts, light: self.light, accent: light::accent(self.light), keys: self.keys, at: self.at, done: self.done.map(|d| d.0) };
        let Some(p) = face::draw(&f, self.scale) else { return Ok(()) };
        let s = self.cv.surface(p.w as f32, p.h as f32)?;
        self.cv.fill(&s, p.w, p.h, &p.px)?;
        self.face.SetSize(Vector2 { X: p.w as f32, Y: p.h as f32 })?;
        self.face.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)
    }

    /// One step. True while something moves.
    pub fn step(&mut self, dt: f32) -> Result<bool> {
        self.hear()?;
        let light = self.light;
        self.knob.light(ON.get() || self.goal, light);
        if self.done.is_some_and(|d| d.1.elapsed() > COPIED) {
            self.close();
        }
        // it does not wait for ever: then it comes without glass
        if self.wait.is_some_and(|t| self.ground == Some(self.wanted()) || t.elapsed() > Duration::from_millis(400)) {
            self.wait = None;
            if self.ground != Some(self.wanted()) {
                self.pour(self.wanted(), None)?;
                self.ground = None;
            }
            self.goal = true;
            self.hot = (None, 0.);
            self.before = unsafe { GetForegroundWindow() };
        }
        if !self.goal && self.grown.at[0] == 0. {
            if std::mem::take(&mut self.shown) {
                let _ = unsafe { ShowWindow(self.sheet.hwnd, SW_HIDE) };
                (self.done, self.down) = (None, None);
            }
            return Ok(self.wait.is_some());
        }
        if self.stale {
            self.paint()?;
        }
        let to = if self.goal { 1. } else { 0. };
        let mut busy = self.grown.step(&[to], if self.goal { 15. } else { 24. }, 1., light::pace(dt * PACE));
        // the last bit of the way down is not seen any more
        if !self.goal && self.grown.at[0] < 0.02 {
            self.grown = Spring::new([0.]);
            busy = true;
        }
        self.grow()?;
        if !std::mem::replace(&mut self.shown, true) {
            self.sheet.place(self.rect)?;
            unsafe {
                let _ = SetForegroundWindow(self.sheet.hwnd);
                let _ = SetFocus(Some(self.sheet.hwnd));
            }
        }
        busy |= self.point(dt)?;
        Ok(busy || self.done.is_some())
    }

    /// It comes out of the dots: a small piece there first, then all of it.
    fn grow(&self) -> Result<()> {
        let (w, h) = self.size();
        let t = self.grown.at[0].clamp(0., 1.);
        let from = self.knob.at.map_or(w / 2., |r| ((r.left + r.right) / 2 - self.rect.left) as f32).clamp(0., w);
        let half = 11. * self.scale;
        let wide = 1. - (1. - t).powi(2); // it is wide before it is high
        let (a, b) = ((from - half) * (1. - wide), from + half + (w - from - half) * wide);
        let tall = h * t;
        let y = if native::edge() == (false, true) { 0. } else { h - tall };
        self.cut.SetOffset(Vector2 { X: a, Y: y })?;
        self.cut.SetSize(Vector2 { X: b - a, Y: tall })?;
        let round = (face::CORNER * self.scale).min(tall / 2.);
        self.cut.SetCornerRadius(Vector2 { X: round, Y: round })?;
        self.face.SetOpacity(soft(((t - 0.35) / 0.5).clamp(0., 1.)))?;
        self.body.SetOpacity((t * 6.).min(1.))
    }

    /// The tile below the pointer is a little lighter, and one that is held gives way.
    fn point(&mut self, dt: f32) -> Result<bool> {
        let mut p = POINT::default();
        let there = unsafe { GetCursorPos(&mut p) }.is_ok() && self.goal;
        let on = face::hit((p.x - self.rect.left) as f32 / self.scale, (p.y - self.rect.top) as f32 / self.scale).filter(|_| there);
        if let Some(k) = on.filter(|_| on != self.hot.0) {
            let [l, t, r, b] = face::tile(k).map(|v| v * self.scale);
            self.over.SetOffset(Vector3 { X: l, Y: t, Z: 0. })?;
            self.over.SetSize(Vector2 { X: r - l, Y: b - t })?;
            self.over_cut.SetSize(Vector2 { X: r - l, Y: b - t })?;
            let round = face::ROUND * self.scale;
            self.over_cut.SetCornerRadius(Vector2 { X: round, Y: round })?;
            self.over.SetBrush(&self.cv.c.CreateColorBrushWithColor(if self.light { color(120, 255, 255, 255) } else { color(26, 255, 255, 255) })?)?;
        }
        if on.is_some() {
            self.hot.0 = on;
        }
        let to = if on.is_none() { 0. } else if self.down.is_some() { 0.45 } else { 1. };
        let was = self.hot.1;
        self.hot.1 = step(was, to, 9. * dt);
        if self.hot.1 != was {
            self.over.SetOpacity(soft(self.hot.1))?;
        }
        if self.hot.1 == 0. {
            self.hot.0 = None;
        }
        // a click somewhere else, should Windows not have let it come to the front
        let held = [VK_LBUTTON, VK_RBUTTON].iter().any(|k| unsafe { GetAsyncKeyState(k.0 as i32) } < 0);
        let inside = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        if held && self.goal && !inside(&self.rect) && !self.knob.at.as_ref().is_some_and(inside) {
            self.close();
        }
        Ok(self.hot.1 != was)
    }

    pub fn is_open(&self) -> bool {
        self.goal || self.wait.is_some()
    }
}

impl Drop for Tiles {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterHotKey(Some(self.sheet.hwnd), 1) };
    }
}
