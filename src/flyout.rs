//! A panel of glass that grows out of something on the bar and goes back into it: the card of the island. What is on it
//! and what a click there does is up to the island. As long as it is closed it does nothing.
use crate::canvas::{Canvas, PACE, Sheet, color, soft, step};
use crate::items::spring::Spring;
use crate::island::edge;
use crate::{bar::here, desktop::{self, Behind}, frame::Picture, hue::{self, Tint}, layout, light, native, sense, taskbar::material::{clear as pane, milk}};
use crate::theme::{Theme, dress::Trim};
use std::cell::RefCell;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{CreateRectRgn, SetWindowRgn};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub const CORNER: f32 = 12.; // of the panel, logical pixels
pub const ROUND: f32 = 8.; // of what lies on it

/// What came to a panel. It is seen to with the next step.
#[derive(Clone, Copy, PartialEq)]
pub enum Word {
    Keys, // the keys that open it
    Down(i32, i32),
    Up(i32, i32),
    Key(u16),
    Left, // something else has come to the front
}

thread_local! { static WORDS: RefCell<Vec<(isize, Word)>> = const { RefCell::new(vec![]) }; }

pub fn at(l: LPARAM) -> (i32, i32) {
    ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16 & 0xFFFF) as i16 as i32)
}

extern "system" fn on_panel(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let ((x, y), tell) = (at(l), |w: Word| WORDS.with_borrow_mut(|a| a.push((h.0 as isize, w))));
    match m {
        // Windows tells the thread for pictures, which has all keys, and that passes them on
        WM_HOTKEY => tell(Word::Keys),
        WM_LBUTTONDOWN => tell(Word::Down(x, y)),
        WM_LBUTTONUP => tell(Word::Up(x, y)),
        WM_KEYDOWN => tell(Word::Key(w.0 as u16)),
        WM_ACTIVATE if w.0 & 0xFFFF == 0 => tell(Word::Left),
        WM_CLOSE => tell(Word::Left),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

// ---------------------------------------------------------------- the glass

/// For which place, light, wallpaper and, at the end, colour a piece of glass is. A number: clear glass whose edge ends there, as the bar has it, else frosted.
pub type Ground = (RECT, bool, u64, Option<i32>, Tint);

/// The ground of something at this place as things are now.
pub fn ground(at: RECT, light: bool) -> Ground {
    (at, light, desktop::number(), None, hue::now())
}

/// On something large the colours of the wallpaper would be too much.
fn calm(mut px: Vec<u8>, light: bool) -> Vec<u8> {
    let (to, k) = if light { ([247., 245., 243.], 0.5) } else { ([40., 35., 33.], 0.35) };
    px.chunks_exact_mut(4).for_each(|p| (0..3).for_each(|c| p[c] = (p[c] as f32 + (to[c] - p[c] as f32) * k) as u8));
    px
}

/// What it looks like, and whether what lies on it has to be dark. That is only said of clear glass: there it depends on the wallpaper.
type Pane = (Vec<u8>, Option<bool>);

/// The pane is as wide as `at`, its edge ends at `long`: what grows beyond that has glass to show until the next one comes.
fn clear(b: Behind, at: RECT, light: bool, long: i32, scale: f32, tint: &Tint) -> Pane {
    let r = RECT { left: 0, top: 0, right: long, bottom: at.bottom - at.top };
    let pale = pane::pale(&b, r, light);
    let b = b.through(light);
    let mut px = b.clear(tint);
    b.pane(&mut px, b.size().0, r, CORNER * scale, scale, tint);
    (px, Some(pale))
}

/// Glass over the wallpaper. It takes a tenth of a second, on another thread.
pub struct Glass {
    cv: Canvas,
    v: SpriteVisual,
    calm: bool, // for something large, else just like a piece of the bar
    news: (Sender<(Ground, Option<Pane>)>, Receiver<(Ground, Option<Pane>)>),
    pale: Option<bool>, // see `Pane`
    have: Option<Ground>,
    asked: Option<Ground>, // on its way
    again: Option<Instant>, // the desktop could not be seen: not before then
}

impl Glass {
    /// On top of all that is in `to`.
    pub fn new(cv: &Canvas, to: &ContainerVisual, calm: bool) -> Result<Self> {
        let plain = cv.c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        Ok(Self { cv: cv.clone(), v: cv.sprite(to, &plain.cast()?, 0., 0.)?, calm, news: channel(), pale: None, have: None, asked: None, again: None })
    }

    pub fn ready(&self, want: &Ground) -> bool {
        self.have.as_ref() == Some(want)
    }

    /// Whether there is any, be it of another wallpaper.
    pub fn any(&self) -> bool {
        self.have.is_some()
    }

    /// `desk`: the wallpaper behind all of the bar and where the pane lies in it, for one that has to look like the bar. Else it is taken from the
    /// desktop.
    pub fn ask(&mut self, want: Ground, desk: Option<(&Behind, RECT)>, dpi: f32) {
        if self.ready(&want) || self.asked == Some(want) || self.again.is_some_and(|t| t > Instant::now()) {
            return;
        }
        self.asked = Some(want);
        let (tx, thread, large) = (self.news.0.clone(), here().thread.load(Relaxed), self.calm);
        let desk = desk.map(|(b, r)| (b.clone(), r));
        crate::bar::spawn(move || {
            let (b, part) = match desk {
                Some((b, r)) => (Some(b), Some(r)),
                // black twice: so it is
                None => (Behind::take(want.0, false).or_else(|| Behind::take(want.0, true)), None),
            };
            let of = |b: Behind| match part { Some(r) => b.part(r), None => b };
            let px = b.map(|b| match want.3 {
                Some(long) => clear(of(b), want.0, want.1, long, dpi, &want.4),
                None => {
                    // all of it is made soft, as the bar does it: what is beside the piece counts too
                    let px = milk::clear(&of(milk::spread(&b, dpi)), want.1, true, &want.4, 0);
                    (if large { calm(px, want.1) } else { px }, None)
                }
            });
            let _ = tx.send((want, px));
            sense::wake_up(thread);
        });
    }

    /// Whether what lies on it has to be dark, where the glass itself decides that.
    pub fn pale(&self) -> Option<bool> {
        self.pale
    }

    /// Takes what has come. Something that is wanted no more is thrown away.
    pub fn hear(&mut self, want: Ground) -> Result<()> {
        while let Ok((g, px)) = self.news.1.try_recv() {
            self.asked = self.asked.filter(|a| *a != g);
            if px.is_none() {
                self.again = Some(Instant::now() + Duration::from_secs(3));
            } else if g == want || (g.0, g.1, g.2, g.3) == (want.0, want.1, want.2, want.3) {
                // a colour on the way to the one that is wanted is shown as well, and that asked for again
                self.pour(g, px)?;
            }
        }
        Ok(())
    }

    /// None = a plain colour in its place, until there is better.
    pub fn pour(&mut self, g: Ground, px: Option<Pane>) -> Result<()> {
        let (w, h) = ((g.0.right - g.0.left) as f32, (g.0.bottom - g.0.top) as f32);
        self.have = px.is_some().then_some(g);
        let brush: CompositionBrush = match px {
            Some((px, pale)) => {
                self.pale = pale;
                let s = self.cv.surface(w, h)?;
                self.cv.fill(&s, w as i32, h as i32, &px)?;
                self.cv.c.CreateSurfaceBrushWithSurface(&s)?.cast()?
            }
            None => self.cv.c.CreateColorBrushWithColor(if g.1 { color(255, 238, 241, 244) } else { color(255, 44, 47, 52) })?.cast()?,
        };
        self.v.SetSize(Vector2 { X: w, Y: h })?;
        self.v.SetBrush(&brush)
    }
}

/// Shows a picture at its own size.
pub fn show(cv: &Canvas, v: &SpriteVisual, p: &Picture) -> Result<()> {
    let s = cv.surface(p.w as f32, p.h as f32)?;
    cv.fill(&s, p.w, p.h, &p.px)?;
    v.SetSize(Vector2 { X: p.w as f32, Y: p.h as f32 })?;
    v.SetBrush(&cv.c.CreateSurfaceBrushWithSurface(&s)?)
}

// ---------------------------------------------------------------- the panel

/// Where a panel of this size is on the screen: above the bar, below one at the upper edge or beside one at a side, around `middle` as far as
/// there is room.
pub fn place(size: (f32, f32), bar: RECT, screen: RECT, middle: (i32, i32), scale: f32) -> RECT {
    let px = |v: f32| (v * scale).round() as i32;
    let (w, h, side, gap) = (px(size.0), px(size.1), px(8.), px(4.));
    if bar.bottom - bar.top > bar.right - bar.left {
        // beside a bar at the left or the right
        let left = if bar.right < (screen.left + screen.right) / 2 { bar.right + gap } else { bar.left - gap - w };
        let top = (middle.1 - h / 2).min(screen.bottom - side - h).max(screen.top + side);
        return RECT { left, top, right: left + w, bottom: top + h };
    }
    let left = (middle.0 - w / 2).min(screen.right - side - w).max(screen.left + side);
    // the bar comes without its margins, so it is never quite at the edge
    let top = if bar.bottom < (screen.top + screen.bottom) / 2 { bar.bottom + gap } else { bar.top - gap - h };
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Another size for a panel that is open.
#[derive(Clone, Copy)]
struct Next {
    size: (f32, f32),
    rect: RECT, // where that is
    since: Instant, // it is wanted
    slow: bool, // when it is lower it sinks to that, else it is so at once
}

pub struct Flyout {
    cv: Canvas,
    sheet: Sheet,
    body: ContainerVisual, // all of it, cut to its shape
    cut: CompositionRoundedRectangleGeometry,
    glass: Glass,
    faces: [SpriteVisual; 2], // its pages, the second one at the right of the first
    tall: [f32; 2], // how high each of them is, pixels
    page: bool, // the second one is wanted
    turn: Spring<1>, // on the way there: 1 = it is there
    edge: SpriteVisual, // the line around all of it
    edged: Option<(f32, bool)>, // for which scale and light it is
    over: SpriteVisual, // a trace of light on what is below the pointer
    over_cut: CompositionRoundedRectangleGeometry,
    trim: Trim, // of the theme
    size: (f32, f32),
    most: f32, // the highest it can become, logical pixels
    rooted: Option<(i32, i32)>, // how far down in its window it begins, and how high it is there
    next: Option<Next>, // while it is open
    from: Option<RECT>, // what it comes out of
    high: Spring<1>, // how high it is when it is open, pixels: it grows when there is more to show
    rect: RECT,
    scale: f32,
    light: bool,
    goal: bool, // open
    wait: Option<Instant>, // it is to open as soon as there is glass
    grown: Spring<1>,
    shown: bool,
    hot: (Option<[f32; 4]>, f32), // what the pointer is on, and how much of the light is seen
    before: HWND, // what was in front
}

impl Flyout {
    /// `size` in logical pixels, `most`: how high it can become.
    pub fn new(cv: &Canvas, class: PCWSTR, size: (f32, f32), most: f32) -> Result<Self> {
        let sheet = Sheet::live(cv.clone(), class, Some(on_panel), None)?;
        let c = &cv.c;
        let body = cv.group(&sheet.root)?;
        let cut = c.CreateRoundedRectangleGeometry()?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&cut)?)?;
        let glass = Glass::new(cv, &body, true)?;
        let under = cv.group(&body)?;
        let plain: CompositionBrush = c.CreateColorBrushWithColor(color(0, 0, 0, 0))?.cast()?;
        let over = cv.sprite(&body, &plain, 0., 0.)?;
        let over_cut = cv.cut(&over)?;
        over.SetOpacity(0.)?;
        let faces = [cv.sprite(&body, &plain, 0., 0.)?, cv.sprite(&body, &plain, 0., 0.)?];
        let edge = cv.sprite(&body, &plain, 0., 0.)?;
        let trim = Trim::new(cv.group(&sheet.root)?, under);
        Ok(Self {
            cv: cv.clone(), sheet, body, cut, glass, faces, tall: [0.; 2], page: false, turn: Spring::new([0.]), edge, edged: None, over, over_cut, trim, size, most, rooted: None, next: None, from: None, high: Spring::new([0.]), rect: RECT::default(), scale: 0., light: false,
            goal: false, wait: None, grown: Spring::new([0.]), shown: false, hot: (None, 0.), before: HWND::default(),
        })
    }

    fn seat(&self, size: (f32, f32), scale: f32) -> RECT {
        let bar = native::rest(native::bar_rect());
        let far = (300. * scale) as i32;
        let middle = self.from.map_or((bar.right - far, bar.bottom - far), |r| ((r.left + r.right) / 2, (r.top + r.bottom) / 2));
        let inset = (layout::INSET * scale) as i32;
        let slim = if bar.bottom - bar.top > bar.right - bar.left { RECT { left: bar.left + inset, right: bar.right - inset, ..bar } } else { RECT { top: bar.top + inset, bottom: bar.bottom - inset, ..bar } };
        place(size, slim, native::screen(), middle, scale)
    }

    /// The size it is to have. While it is open it gets that as soon as there is glass for it, until then `size` tells the old one.
    pub fn fit(&mut self, size: (f32, f32), slow: bool) {
        if !self.shown && !self.goal {
            (self.size, self.next) = (size, None);
        } else if size == self.size {
            self.next = None;
        } else if self.next.is_none_or(|n| n.size != size) {
            self.next = Some(Next { size, rect: self.seat(size, self.scale), since: Instant::now(), slow });
            self.prepare();
        }
    }

    /// How high it is to be, pixels, when it sinks to that. Until it is there it keeps its place, and only less of it is seen.
    fn sinks(&self) -> Option<f32> {
        let high = |r: RECT| (r.bottom - r.top) as f32;
        self.next.filter(|n| n.slow && self.goal && !light::still() && !native::edge().0 && high(n.rect) < high(self.rect)).map(|n| high(n.rect))
    }

    /// The glass is for the highest it can be: then it is there already when the page is turned.
    fn pane(&self, r: RECT) -> RECT {
        let high = (self.most * self.scale).round() as i32;
        match native::edge() {
            (true, _) => r,
            (_, true) => RECT { bottom: r.top + high, ..r },
            _ => RECT { top: r.bottom - high, ..r },
        }
    }

    /// The page that is wanted. It comes as soon as the panel has the size for it.
    pub fn page(&mut self, second: bool) {
        self.page = second;
    }

    /// Whether that page is there and can be clicked.
    pub fn settled(&self) -> bool {
        (self.turn.at[0] - self.page as u8 as f32).abs() < 0.02 && !(self.page && self.next.is_some())
    }

    /// How far down a page begins, pixels. All of them stand on the edge that is next to the bar.
    fn down(&self, k: usize) -> f32 {
        let (side, first) = native::edge();
        if side || first || self.tall[k] == 0. { 0. } else { (self.rect.bottom - self.rect.top) as f32 - self.tall[k] }
    }

    pub fn size(&self) -> (f32, f32) {
        self.size
    }

    /// Where it would open and how things look now. `from`: what it comes out of. True when it has to be drawn anew.
    pub fn follow(&mut self, from: Option<RECT>, scale: f32, light: bool) -> bool {
        if !self.shown {
            self.from = from;
        }
        let rect = self.seat(self.size, scale);
        // it does not go along while it is open: a new button would pull it away below the pointer
        if self.shown || (rect, scale, light) == (self.rect, self.scale, self.light) {
            return false;
        }
        (self.rect, self.scale, self.light) = (rect, scale, light);
        true
    }

    fn wanted(&self) -> Ground {
        ground(self.pane(self.next.map_or(self.rect, |n| n.rect)), self.light)
    }

    /// Wears what the pieces of the bar do. Only before it is seen, or when that changes.
    pub fn wear(&mut self, theme: Option<&Theme>) -> Result<()> {
        self.trim.wear(&self.cv, theme, (self.rect.right - self.rect.left, self.rect.bottom - self.rect.top), self.scale, self.light)?;
        self.root()
    }

    /// How much of its window above it is empty. What stands on a bar grows upwards, and a window that did the same would show for a moment
    /// what is on it at the old place in the new window: Windows moves the window at once, and what is on it with the next picture. So the
    /// window has the room from the start, and only what is on it moves.
    fn room(&self) -> i32 {
        let (side, first) = native::edge();
        if side || first { 0 } else { ((self.most * self.scale).round() as i32 - (self.rect.bottom - self.rect.top)).max(0) }
    }

    /// Puts all of it where it belongs in its window, and leaves the clicks above it to whoever is there.
    fn root(&mut self) -> Result<()> {
        let (room, seen) = (self.room(), self.window());
        let now = (room + self.trim.lift(), seen.bottom - seen.top);
        if self.rooted == Some(now) {
            return Ok(());
        }
        self.sheet.root.SetOffset(Vector3 { X: 0., Y: now.0 as f32, Z: 0. })?;
        self.glass.v.SetOffset(Vector3 { X: 0., Y: -room as f32, Z: 0. })?;
        if self.shown {
            self.settle()?;
        }
        self.rooted = Some(now);
        Ok(())
    }

    fn settle(&self) -> Result<()> {
        let (room, seen) = (self.room(), self.window());
        let _ = unsafe { SetWindowRgn(self.sheet.hwnd, Some(CreateRectRgn(0, room, seen.right - seen.left, room + seen.bottom - seen.top)), false) };
        self.sheet.place(RECT { top: seen.top - room, ..seen })
    }

    /// Where it is, with what stands above its edge.
    pub fn window(&self) -> RECT {
        RECT { top: self.rect.top - self.trim.lift(), ..self.rect }
    }

    /// The glass takes a moment: it is asked for as soon as the pointer comes near.
    pub fn prepare(&mut self) {
        self.glass.ask(self.wanted(), None, self.scale);
    }

    pub fn open(&mut self) {
        self.wait = Some(Instant::now());
        self.prepare();
    }

    pub fn close(&mut self) {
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

    pub fn hwnd(&self) -> HWND {
        self.sheet.hwnd
    }

    /// Open, or about to be.
    pub fn is_open(&self) -> bool {
        self.goal || self.wait.is_some()
    }

    /// It is there and takes clicks.
    pub fn is_up(&self) -> bool {
        self.goal
    }

    pub fn light(&self) -> bool {
        self.light
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// Takes the size that is waited for. There is always as much of it at the bar as before: what is new comes at the far end.
    fn resize(&mut self) -> Result<()> {
        if self.sinks().is_some_and(|h| self.high.at[0] > h + 0.5) {
            self.next = self.next.map(|n| Next { since: Instant::now(), ..n });
            return Ok(());
        }
        let Some(Next { size, rect, since, .. }) = self.next else { return Ok(()) };
        let ready = self.glass.ready(&self.wanted());
        if !ready && since.elapsed() < Duration::from_millis(400) {
            self.prepare();
            return Ok(());
        }
        if !ready {
            self.glass.pour(self.wanted(), None)?;
        }
        (self.size, self.rect, self.next) = (size, rect, None);
        self.hot.0 = None; // the light lies where it was in the old one
        let high = (rect.bottom - rect.top) as f32;
        if high < self.high.at[0] || light::still() {
            self.high = Spring::new([high]);
        }
        self.root()
    }

    /// What has come to it since the last time.
    pub fn hear(&mut self) -> Result<Vec<Word>> {
        self.glass.hear(self.wanted())?;
        // the colour of the glass can be chosen on the panel itself. One pane at a time: on the way to a colour there are many of them
        if self.goal && self.glass.asked.is_none() {
            self.prepare();
        }
        self.resize()?;
        let own = self.sheet.hwnd.0 as isize;
        Ok(WORDS.with_borrow_mut(|a| a.extract_if(.., |w| w.0 == own).map(|w| w.1).collect()))
    }

    /// A place in its window, in logical pixels of the page.
    pub fn logical(&self, x: i32, y: i32) -> (f32, f32) {
        (x as f32 / self.scale, ((y - self.trim.lift() - self.room()) as f32 - self.down(self.page as usize)) / self.scale)
    }

    /// Where the pointer is on it, the same way, while it takes clicks.
    pub fn under(&self) -> Option<(f32, f32)> {
        let mut p = POINT::default();
        (self.goal && unsafe { GetCursorPos(&mut p) }.is_ok()).then(|| ((p.x - self.rect.left) as f32 / self.scale, ((p.y - self.rect.top) as f32 - self.down(self.page as usize)) / self.scale))
    }

    /// Opens it when the glass has come. False = it is closed, and nothing has to be drawn.
    pub fn rise(&mut self) -> Result<bool> {
        // the wallpaper may have become another one while it waits
        if self.wait.is_some() {
            self.prepare();
        }
        // it does not wait for ever: then it comes without glass
        if self.wait.is_some_and(|t| self.glass.ready(&self.wanted()) || t.elapsed() > Duration::from_millis(400)) {
            self.wait = None;
            if !self.glass.ready(&self.wanted()) {
                self.glass.pour(self.wanted(), None)?;
            }
            self.goal = true;
            self.high = Spring::new([(self.rect.bottom - self.rect.top) as f32]);
            self.hot = (None, 0.);
            self.before = unsafe { GetForegroundWindow() };
        }
        if self.goal || self.grown.at[0] != 0. {
            return Ok(true);
        }
        if std::mem::take(&mut self.shown) {
            let _ = unsafe { ShowWindow(self.sheet.hwnd, SW_HIDE) };
        }
        Ok(false)
    }

    pub fn draw(&mut self, page: usize, p: &Picture) -> Result<()> {
        self.tall[page] = p.h as f32;
        show(&self.cv, &self.faces[page], p)
    }

    /// The line around it.
    fn line(&mut self) -> Result<()> {
        if self.edged == Some((self.scale, self.light)) {
            return Ok(());
        }
        self.edged = Some((self.scale, self.light));
        let Some(p) = edge::draw(self.light, self.scale) else { return Ok(()) };
        let s = self.cv.surface(p.w as f32, p.h as f32)?;
        self.cv.fill(&s, p.w, p.h, &p.px)?;
        let (grid, b) = (self.cv.c.CreateNineGridBrush()?, self.cv.c.CreateSurfaceBrushWithSurface(&s)?);
        b.SetStretch(CompositionStretch::Fill)?;
        grid.SetInsets((edge::KEPT * self.scale).floor())?;
        grid.SetSource(&b)?;
        self.edge.SetBrush(&grid)
    }

    /// One step of the way. `from`: what it comes out of, on the screen; `on`: what can be clicked, in logical pixels; `held`: the button is
    /// down on it. True while something moves.
    pub fn step(&mut self, from: Option<RECT>, on: impl Fn(f32, f32) -> Option<[f32; 4]>, held: bool, dt: f32) -> Result<bool> {
        let to = if self.goal { 1. } else { 0. };
        let mut busy = self.grown.step(&[to], if self.goal { 15. } else { 24. }, 1., light::pace(dt * PACE));
        busy |= self.high.step(&[self.sinks().unwrap_or((self.rect.bottom - self.rect.top) as f32)], 15., 1., light::pace(dt * PACE));
        // the last bit of the way down is not seen any more
        if !self.goal && self.grown.at[0] < 0.02 {
            self.grown = Spring::new([0.]);
            busy = true;
        }
        let to = self.page as u8 as f32;
        if !self.shown || native::edge().0 && self.next.is_none() {
            self.turn = Spring::new([to]);
        } else if !(self.page && self.next.is_some()) && !native::edge().0 {
            busy |= self.turn.step(&[to], 15., 1., light::pace(dt * PACE));
        }
        self.line()?;
        self.grow(from)?;
        if !std::mem::replace(&mut self.shown, true) {
            self.settle()?;
            unsafe {
                let _ = SetForegroundWindow(self.sheet.hwnd);
                let _ = SetFocus(Some(self.sheet.hwnd));
            }
        }
        Ok(busy | self.point(from, on, held, dt)?)
    }

    /// It comes out of what is below it: a small piece there first, then all of it.
    fn grow(&mut self, from: Option<RECT>) -> Result<()> {
        let (w, h) = ((self.rect.right - self.rect.left) as f32, (self.rect.bottom - self.rect.top) as f32);
        let t = self.grown.at[0].clamp(0., 1.);
        let (side, first) = native::edge();
        // along the bar and away from it
        let (long, deep) = if side { (h, w) } else { (w, h) };
        let from = from.map_or(long / 2., |r| if side { (r.top + r.bottom) / 2 - self.rect.top } else { (r.left + r.right) / 2 - self.rect.left } as f32).clamp(0., long);
        let half = 11. * self.scale;
        let wide = 1. - (1. - t).powi(2); // it is wide before it is high
        let (a, b) = ((from - half) * (1. - wide), from + half + (long - from - half) * wide);
        let tall = if side { deep } else { self.high.at[0].min(deep) } * t;
        let y = if first { 0. } else { deep - tall };
        let put = |along: f32, away: f32| if side { Vector2 { X: away, Y: along } } else { Vector2 { X: along, Y: away } };
        self.cut.SetOffset(put(a, y))?;
        self.cut.SetSize(put(b - a, tall))?;
        let round = (CORNER * self.scale).min(tall / 2.);
        self.cut.SetCornerRadius(Vector2 { X: round, Y: round })?;
        let seen = soft(((t - 0.35) / 0.5).clamp(0., 1.));
        let turn = self.turn.at[0].clamp(0., 1.);
        for (k, away) in [(0, turn), (1, 1. - turn)] {
            let v = &self.faces[k];
            v.SetIsVisible(away < 1.)?;
            v.SetOffset(Vector3 { X: (if k == 0 { -away } else { away } * w).round(), Y: self.down(k), Z: 0. })?;
            v.SetOpacity(seen * (1. - 0.6 * away))?;
        }
        let at = put(a, y);
        self.edge.SetOffset(Vector3 { X: at.X, Y: at.Y, Z: 0. })?;
        self.edge.SetSize(put(b - a, tall))?;
        self.edge.SetOpacity(seen)?;
        // what lies on the edge comes when the edge is there, and goes along with it while it is open
        let (top, there) = if t >= 1. { (y.round() as i32, 1.) } else { (0, ((tall / deep - 0.8) / 0.2).clamp(0., 1.)) };
        self.trim.put(RECT { left: 0, top, right: w as i32, bottom: h as i32 }, there)?;
        self.body.SetOpacity((t * 6.).min(1.))
    }

    /// What is below the pointer is a little lighter, and gives way when it is held.
    fn point(&mut self, from: Option<RECT>, on: impl Fn(f32, f32) -> Option<[f32; 4]>, down: bool, dt: f32) -> Result<bool> {
        let mut p = POINT::default();
        let there = unsafe { GetCursorPos(&mut p) }.is_ok() && self.goal && self.settled();
        let down_by = self.down(self.page as usize);
        let (x, y) = ((p.x - self.rect.left) as f32 / self.scale, ((p.y - self.rect.top) as f32 - down_by) / self.scale);
        let on = on(x, y).filter(|_| there);
        if let Some(r) = on.filter(|_| on != self.hot.0) {
            let [l, t, r, b] = r.map(|v| v * self.scale);
            self.over.SetOffset(Vector3 { X: l, Y: t + down_by, Z: 0. })?;
            self.over.SetSize(Vector2 { X: r - l, Y: b - t })?;
            self.over_cut.SetSize(Vector2 { X: r - l, Y: b - t })?;
            let round = ROUND * self.scale;
            self.over_cut.SetCornerRadius(Vector2 { X: round, Y: round })?;
            self.over.SetBrush(&self.cv.c.CreateColorBrushWithColor(if self.light { color(120, 255, 255, 255) } else { color(26, 255, 255, 255) })?)?;
        }
        if on.is_some() {
            self.hot.0 = on;
        }
        let to = if on.is_none() { 0. } else if down { 0.45 } else { 1. };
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
        if held && self.goal && !inside(&self.rect) && !from.as_ref().is_some_and(inside) {
            self.close();
        }
        Ok(self.hot.1 != was)
    }
}

impl Drop for Flyout {
    fn drop(&mut self) {
        let _ = unsafe { UnregisterHotKey(Some(self.sheet.hwnd), 1) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_glass_reaches_further_than_its_edge_and_says_what_can_be_read_on_it() {
        let pad = crate::desktop::PAD;
        let of = |v: u8, light| clear(Behind { w: 200 + 2 * pad, h: 40 + 2 * pad, px: vec![[v; 3]; ((200 + 2 * pad) * (40 + 2 * pad)) as usize] }, RECT { left: 0, top: 0, right: 200, bottom: 40 }, light, 60, 1., &Tint::default());
        for light in [true, false] {
            let (px, dark) = of(12, light);
            assert_eq!((px.len(), dark), (200 * 40 * 4, Some(false)), "white on something dark");
            assert!(px.chunks(4).all(|p| p[3] == 255), "no hole while it grows");
            assert_eq!(of(250, light).1, Some(true));
        }
    }

    #[test]
    fn it_stays_on_the_screen_and_off_the_bar() {
        for size in crate::island::sizes() {
            let place = |bar, middle| place(size, bar, RECT { left: 0, top: 0, right: 2560, bottom: 1440 }, middle, 1.5);
            let low = RECT { left: 0, top: 1368, right: 2560, bottom: 1440 };
            let r = place(low, (1800, 1400));
            assert!(r.bottom < low.top && (r.left + r.right) / 2 == 1800);
            assert_eq!(place(low, (2550, 1400)).right, 2560 - 12);
            assert_eq!(place(low, (3, 1400)).left, 12);
            assert!(place(RECT { left: 0, top: 0, right: 2560, bottom: 72 }, (1800, 36)).top > 72);
            let left = place(RECT { left: 6, top: 0, right: 66, bottom: 1440 }, (36, 1200));
            let right = place(RECT { left: 2494, top: 0, right: 2554, bottom: 1440 }, (2524, 1200));
            assert!(left.left >= 72 && left.bottom <= 1440 && left.top > 0 && right.right <= 2488 && right.bottom <= 1440, "{left:?} {right:?}");
        }
    }
}
