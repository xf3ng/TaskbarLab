//! The island: a small piece in a free place of the bar that says the one thing that counts most now, and a card that comes out of it.
//!
//!   life   what there is to say, and where there is room
//!   media  what is being played, as Windows tells it
//!   face   how both are laid out and drawn
//!   looks  the other page of the card: how the taskbar looks
//!   view   one of the last pictures, larger
//!   lighthouse  its sign, whose lamp has a colour for each thing there is to say
//!
//! It never lies over a window while it is small. What is played is told by Windows; the processor and the memory are looked at
//! every few seconds, for the lighthouse, and more often while the card is open.
//! The wheel above it lets night fall: one star is five minutes, and when it is day the time is over.
mod face;
mod life;
mod looks;
mod lighthouse;
mod media;
mod net;
mod view;

use crate::canvas::{Canvas, Look, PACE, Sheet, above, color, soft, step};
use crate::flyout::{self, CORNER, Flyout, Glass, Word};
use crate::icons::state::{peek::Peek, tab::{Tab, Whose}};
use crate::items::spring::Spring;
use crate::theme::{Suit, Theme, dress::Trim};
use crate::settings::{panel, words};
use crate::tiles::address;
use crate::{config::{MERGED, MILK}, desktop::Behind, frame, hue::Tint, layout, light, native, snap::{self, Kept, Order}, state::State, taskbar::material::milk};
use face::{Card, Rows, Small, Spot, size};
use life::{DAWN, Load, Note, Power, Sky, Timer, Topic, Tide, Track};
use lighthouse::Part;
use media::{Ask, Media};
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// All a card can have.
#[cfg(test)]
pub fn sizes() -> Vec<(f32, f32)> {
    Rows::ALL.map(size).into_iter().chain([looks::SIZE]).collect()
}

/// The line around a card, for the panel it is on.
pub mod edge {
    pub use super::looks::{EDGE as KEPT, edge as draw};
}

const WM_MOUSELEAVE: u32 = 0x02A3;
/// How long the beam takes to go round, seconds.
const ROUND: f32 = 1.8;
/// How long it takes to sway to one side and the other and back, seconds.
const SWAY: f32 = 2.6;
/// The wheel stands still that long, seconds: that is how many stars are wanted.
const CHOSEN: f32 = 1.2;
/// The pointer has to rest on it that long, seconds, before it says how much is left, and before it says how it is used.
const REST: (f32, f32) = (0.25, 0.9);
/// After that many seconds without music the card gets smaller: between two songs there is often none for a moment.
const SILENT: f32 = 1.5;

/// What the small one is made of: as the bar is where it stands.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Floor {
    Bare,           // nothing: the long bar of Windows has nothing below what stands on it
    Plain([u8; 3]), // the bar of Windows cut in pieces: its colour there, blue, green, red
    Milk,
    Clear,
}

impl Floor {
    /// `parts`: the bar is cut in pieces, which have this colour as Windows makes them.
    pub fn of(glass: usize, parts: bool, tone: [u8; 3]) -> Self {
        match (glass, parts) {
            (0, false) => Self::Bare,
            (0, true) => Self::Plain(tone),
            (MILK, _) => Self::Milk,
            _ => Self::Clear,
        }
    }

    fn glass(self) -> bool {
        matches!(self, Self::Milk | Self::Clear)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Call {
    Near,
    Click(i32), // so far from the left edge of the window
    Middle,
    Wheel(i32), // so many steps up
}

thread_local! {
    static CALLS: RefCell<Vec<Call>> = const { RefCell::new(vec![]) };
    static WHEEL: Cell<i32> = const { Cell::new(0) }; // less than a step
    static USED: Cell<bool> = const { Cell::new(false) }; // the wheel: whoever has done it knows how
    static ON: Cell<bool> = const { Cell::new(false) }; // the pointer is on it
    // not a part of the island itself: that is made anew with every change of the bar, and the time goes on
    static TIMER: Cell<Option<Timer>> = const { Cell::new(None) };
    static TIDE: RefCell<Tide> = RefCell::default();
}

/// It was switched off: nothing goes on without it.
pub fn forget() {
    TIMER.set(None);
    TIDE.take();
    snap::forget();
    snap::discard();
}

extern "system" fn on_pill(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let call = |c: Call| CALLS.with_borrow_mut(|a| a.push(c));
    match m {
        WM_MOUSEMOVE if !ON.replace(true) => {
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            call(Call::Near);
        }
        WM_MOUSELEAVE => {
            ON.set(false);
            WHEEL.set(0);
        }
        // a pad sends many small ones
        WM_MOUSEWHEEL => {
            let all = WHEEL.get() + (w.0 >> 16 & 0xFFFF) as i16 as i32;
            let step = WHEEL_DELTA as i32;
            WHEEL.set(all % step);
            if all / step != 0 {
                call(Call::Wheel(all / step));
            }
        }
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONUP => call(Call::Click(flyout::at(l).0)),
        WM_MBUTTONUP => call(Call::Middle),
        WM_RBUTTONUP => crate::settings::menu::show(),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

/// The small one. Its window begins where the free place does, so that only its end moves when there is more or less to say.
struct Pill {
    cv: Canvas,
    sheet: Sheet,
    cut: CompositionRoundedRectangleGeometry,
    floor: ContainerVisual, // what it is made of
    glass: Glass,
    plain: SpriteVisual, // above it, the colour of the bar of Windows
    tone: Option<[u8; 3]>,
    laid: (f32, f32), // how much is seen of all of that, and of the plain one
    over: SpriteVisual,
    mast: ContainerVisual, // what sways: the tower and its beam
    tower: SpriteVisual,
    before: SpriteVisual, // the water and the ship before it
    pace: CompositionPropertySet, // of the swaying: "far", degrees, and "at", which goes round and round
    lean: f32, // how far it sways now, degrees
    beam: SpriteVisual, // of the lighthouse, above it: it begins at the lamp, and there can be a sky behind
    beamed: Option<([f32; 3], [f32; 4], f32, u8)>, // for which lamp, place, scale and distance it is drawn
    round: Option<f32>, // it goes round since so many seconds
    glow: f32, // how much of it is seen
    sign: ContainerVisual, // the next one and the lighthouse
    face: SpriteVisual,
    edge: SpriteVisual, // the line that every piece of the bar has
    edged: Option<(f32, bool, Tint, i32)>, // for which scale, light, colour and height it is
    trim: Trim, // of the theme
    tabs: ContainerVisual, // above all of that, in the coordinates of the bar: they reach from the edge of the bar over the piece
    tab: Tab, // while its card is open, as below the app in front
    peek: Peek, // while the pointer is on it
    long: Spring<1>, // its length, pixels
    lit: f32,
    seen: f32, // of what is on it: something else fades in
    drawn: Option<Small>,
    window: Option<RECT>, // None = hidden
    pad: i32, // so far from the edge of its window it begins
    raised: Instant,
}

impl Pill {
    /// `over`: our window over the bar. It owns this one, so that Windows itself keeps the pill above it: that window is raised whenever the
    /// pointer comes to an icon, and a pill that is only put back afterwards is gone for a moment each time.
    fn new(cv: &Canvas, over: HWND) -> Result<Self> {
        let sheet = Sheet::live(cv.clone(), w!("taskbar_lab_island"), Some(on_pill), Some(over))?;
        let c = &cv.c;
        let body = cv.group(&sheet.root)?;
        let cut = c.CreateRoundedRectangleGeometry()?;
        body.SetClip(&c.CreateGeometricClipWithGeometry(&cut)?)?;
        let floor = cv.group(&body)?;
        let glass = Glass::new(cv, &floor, false)?;
        let plain = cv.sprite(&floor, &c.CreateColorBrushWithColor(color(0, 0, 0, 0))?.cast()?, 0., 0.)?;
        let under = cv.group(&body)?;
        let over = cv.sprite(&body, &c.CreateColorBrushWithColor(color(0, 0, 0, 0))?.cast()?, 0., 0.)?;
        over.SetOpacity(0.)?;
        // the sign and the words, above the tab
        let front = cv.c.CreateContainerVisual()?;
        front.SetClip(&c.CreateGeometricClipWithGeometry(&cut)?)?;
        let sign = cv.group(&front)?;
        let none = || c.CreateColorBrushWithColor(color(0, 0, 0, 0))?.cast::<CompositionBrush>();
        let face = cv.sprite(&sign, &none()?, 0., 0.)?;
        let mast = cv.group(&sign)?;
        let tower = cv.sprite(&mast, &none()?, 0., 0.)?;
        let beam = cv.sprite(&mast, &none()?, 0., 0.)?;
        let before = cv.sprite(&sign, &none()?, 0., 0.)?;
        let pace = c.CreatePropertySet()?;
        pace.InsertScalar(h!("far"), 0.)?;
        pace.InsertScalar(h!("at"), 0.)?;
        beam.SetOpacity(0.)?;
        let edge = cv.c.CreateSpriteVisual()?;
        sheet.root.Children()?.InsertAtTop(&edge)?;
        let trim = Trim::new(cv.group(&sheet.root)?, under);
        let tabs = cv.group(&sheet.root)?;
        let (tab, peek) = (Tab::new(cv, &tabs, Whose::Island)?, Peek::new(cv, &tabs)?);
        sheet.root.Children()?.InsertAtTop(&front)?;
        Ok(Self { cv: cv.clone(), sheet, cut, floor, glass, plain, tone: None, laid: (1., 1.), over, mast, tower, before, pace, lean: 0., beam, beamed: None, round: None, glow: 0., sign, face, edge, edged: None, trim, tabs, tab, peek, long: Spring::new([0.]), lit: 0., seen: 1., drawn: None, window: None, pad: 0, raised: Instant::now() })
    }

    fn hide(&mut self) {
        if self.window.take().is_some() {
            let _ = unsafe { ShowWindow(self.sheet.hwnd, SW_HIDE) };
            ON.set(false);
            let _ = self.rock(0.);
        }
        self.tab.drop_back();
    }

    /// The tab below the sign, made and moved like those of the apps. True while it moves.
    fn hang(&mut self, want: &Small, at: RECT, bar: RECT, open: bool, look: &Look, dt: f32) -> Result<bool> {
        let merged = look.config.mark == MERGED && !look.labels;
        self.tabs.SetOffset(Vector3 { X: (bar.left - at.left) as f32, Y: (bar.top - at.top) as f32, Z: 0. })?;
        let side = !look.wide();
        let middle = want.sign(side) * want.scale + if side { at.top - bar.top } else { at.left - bar.left } as f32;
        let mut busy = self.tab.step((merged && open).then_some(("island", middle)), look, dt * PACE)?;
        busy |= self.peek.step((merged && ON.get()).then_some(("island", middle, open, false)), look, dt)?;
        Ok(busy)
    }

    /// One step. `at`: the free place, all of it; `below`: the window it has to stay above.
    fn step(&mut self, at: RECT, mut want: Small, (mode, made): (bool, Floor), theme: Option<&Theme>, art: Option<&crate::image::Image>, (below, look, desk): (HWND, &Look, Option<(&Behind, u32)>), open: bool, dt: f32) -> Result<bool> {
        let clear = made == Floor::Clear;
        // the glass is for all of the place, where the bar stands when it is out
        let bar = native::bar_rect();
        let rest = native::rest(bar);
        let (dx, dy) = (rest.left - bar.left, rest.top - bar.top);
        let ground = flyout::ground(RECT { left: at.left + dx, top: at.top + dy, right: at.right + dx, bottom: at.bottom + dy }, mode);
        // the very wallpaper the bar has: with a look of its own the island was too early for another one, and stayed as the old one was
        let ground = (ground.0, ground.1, desk.map_or(0, |d| d.1 as u64), ground.3, ground.4);
        let ground = if clear { (ground.0, ground.1, ground.2, Some((want.size.0 * want.scale).round() as i32), ground.4) } else { ground };
        self.glass.hear(ground)?;
        if made.glass() && !self.glass.ready(&ground) {
            if let Some((b, _)) = desk {
                let r = ground.0;
                self.glass.ask(ground, Some((b, RECT { left: r.left - rest.left, top: r.top - rest.top, right: r.right - rest.left, bottom: r.bottom - rest.top })), if clear { want.scale } else { frame::dpi() });
            }
            if !self.glass.any() && self.window.is_none() {
                self.glass.pour(ground, None)?;
            }
        }
        // at a side the pieces of the bar wear nothing either
        let (bar_wide, lift) = (bar.right - bar.left > bar.bottom - bar.top, self.trim.lift());
        self.trim.wear(&self.cv, theme.filter(|_| bar_wide && made != Floor::Bare), ((face::WIDEST * want.scale).ceil() as i32, at.bottom - at.top), want.scale, mode)?;
        // the line lies around it, and what stands on it above that
        let out = milk::out(want.scale);
        // the tab begins at the edge of the bar, and is a little wider than the piece when there are no words
        let by = ((layout::INSET * want.scale).round() as i32).max(out);
        let (pad, up) = ((11. * want.scale).ceil() as i32, self.trim.lift().max((11. * want.scale).ceil() as i32 * !bar_wide as i32).max(by));
        self.pad = pad;
        let edged = Some((want.scale, mode, ground.4, at.bottom - at.top));
        if self.trim.lift() != lift || self.edged != edged {
            self.edge.SetBrush(&milk::rim(&self.cv, want.scale, mode, &ground.4, at.bottom - at.top)?)?;
            self.edge.SetOffset(Vector3 { X: -out as f32, Y: -out as f32, Z: 0. })?;
            self.edged = edged;
            self.sheet.root.SetOffset(Vector3 { X: pad as f32, Y: up as f32, Z: 0. })?;
            self.window = None;
        }
        self.edge.SetOpacity(if made == Floor::Milk { 1. } else { 0. })?; // clear glass is lit at its own edge, and Windows has none
        self.trim.on_glass(made.glass());
        let mut busy = self.lay(made, at, dt)?;
        let (goal, high) = (want.size.0 * want.scale, (at.bottom - at.top) as f32);
        if let Some(d) = self.drawn.as_ref().filter(|_| self.window.is_some() && !light::still()) {
            let other = |a: &Small, b: &Small| a.track.as_ref().zip(b.track.as_ref()).is_some_and(|(a, b)| a.0 != b.0);
            if want.topic.new_since(d.topic) || other(d, &want) {
                self.round = Some(0.);
            }
        }
        self.round = self.round.map(|r| r + dt).filter(|r| *r < ROUND && want.topic != Topic::Rest);
        want.fresh = self.round.is_some();
        if want.tower(art.is_some()).is_none() {
            want.sea = Default::default(); // nobody sees it
        }
        if self.drawn.as_ref() != Some(&want) {
            if self.drawn.as_ref().is_some_and(|d| std::mem::discriminant(&d.topic) != std::mem::discriminant(&want.topic)) {
                self.seen = 0.;
            } else if art.is_some() && self.drawn.as_ref().is_some_and(|d| d.fresh != want.fresh) {
                self.seen = 0.4; // the lighthouse and the cover take turns
            }
            if self.drawn.as_ref().is_none_or(|d| d.light != want.light) {
                self.over.SetBrush(&self.cv.c.CreateColorBrushWithColor(if want.light { color(110, 255, 255, 255) } else { color(30, 255, 255, 255) })?)?;
            }
            if let Some(p) = face::small(&want, art, Some(Part::Behind)) {
                flyout::show(&self.cv, &self.face, &p)?;
            }
            for (part, v) in [(Part::Tower, &self.tower), (Part::Before, &self.before)] {
                let p = face::small(&want, art, Some(part));
                v.SetIsVisible(p.is_some())?;
                if let Some(p) = p {
                    flyout::show(&self.cv, v, &p)?;
                }
            }
            if let Some(at) = want.tower(art.is_some()) {
                let foot = lighthouse::foot(at[2] - at[0], if want.sky.is_some() { 0 } else { want.sea.level });
                self.mast.SetCenterPoint(Vector3 { X: (at[0] + foot.0) * want.scale, Y: (at[1] + foot.1) * want.scale, Z: 0. })?;
            }
            self.drawn = Some(want.clone());
        }
        if self.window.is_none() {
            self.long = Spring::new([goal]); // it was not seen: no way to go
        }
        busy |= self.long.step(&[goal], 18., 0.85, light::pace(dt * PACE));
        let long = self.long.at[0].clamp(1., (at.right - at.left) as f32);
        self.cut.SetSize(Vector2 { X: long, Y: high })?;
        self.edge.SetSize(Vector2 { X: long + 2. * out as f32, Y: high + 2. * out as f32 })?;
        let round = (CORNER * want.scale).min(high / 2.);
        self.cut.SetCornerRadius(Vector2 { X: round, Y: round })?;
        self.trim.put(RECT { left: 0, top: 0, right: long.round() as i32, bottom: high as i32 }, 1.)?;

        busy |= self.hang(&want, at, bar, open, look, dt)?;
        let merged = look.config.mark == MERGED && !look.labels;
        busy |= self.shine(&want, art.is_some(), dt)?;
        // at night it tells of nothing but the time
        let far = if want.tower(art.is_some()).is_none() || want.sky.is_some() || light::still() { 0. } else { lighthouse::LEANS[TIDE.with_borrow(Tide::work) as usize] };
        self.rock(step(self.lean, far, 4. * dt))?;
        busy |= self.lean != far;
        let (lit, seen) = (self.lit, self.seen);
        self.lit = step(lit, if !merged && (ON.get() || open) { 1. } else { 0. }, 9. * dt);
        self.seen = step(seen, 1., 6. * dt);
        if self.lit != lit {
            self.over.SetOpacity(soft(self.lit))?;
        }
        if self.seen != seen {
            self.sign.SetOpacity(soft(self.seen))?;
        }
        busy |= self.lit != lit || self.seen != seen;

        let window = RECT { right: at.left + long.max(goal).ceil() as i32, ..at };
        if self.window != Some(window) {
            self.over.SetSize(Vector2 { X: (at.right - at.left) as f32, Y: high })?;
            self.sheet.place(RECT { left: window.left - pad, top: window.top - up, right: window.right.max(at.left + high as i32 + pad) + out, bottom: window.bottom + if bar_wide { by } else { pad } })?;
            self.window = Some(window);
        }
        if self.raised.elapsed() > Duration::from_millis(250) {
            self.raised = Instant::now();
            above(self.sheet.hwnd, below);
        }
        Ok(busy)
    }

    /// Shows what it is made of, one fading into the other. True while it does.
    fn lay(&mut self, made: Floor, at: RECT, dt: f32) -> Result<bool> {
        if let Floor::Plain(c) = made
            && self.tone != Some(c)
        {
            self.plain.SetBrush(&self.cv.c.CreateColorBrushWithColor(color(255, c[2], c[1], c[0]))?)?;
            self.tone = Some(c);
        }
        let was = self.laid;
        let goal = match made {
            Floor::Bare => (0., was.1), // it goes as what it was
            Floor::Plain(_) => (1., 1.),
            // until there is glass
            _ => (1., (self.tone.is_some() && !self.glass.any()) as u8 as f32),
        };
        let go = |a: f32, b: f32| if self.window.is_none() || light::still() { b } else { step(a, b, 6. * dt) };
        // out of nothing it comes as what it will be
        self.laid = (go(was.0, goal.0), if was.0 == 0. { goal.1 } else { go(was.1, goal.1) });
        self.plain.SetSize(Vector2 { X: (at.right - at.left) as f32, Y: (at.bottom - at.top) as f32 })?;
        self.floor.SetOpacity(soft(self.laid.0))?;
        self.plain.SetOpacity(soft(self.laid.1))?;
        Ok(self.laid != goal)
    }

    /// It sways so far to each side, degrees. Windows does it by itself: nothing here has to stay awake for it, and at 0 there is nothing to do for Windows either.
    fn rock(&mut self, far: f32) -> Result<()> {
        let was = std::mem::replace(&mut self.lean, far);
        if was == far {
            return Ok(());
        }
        self.pace.InsertScalar(h!("far"), far)?;
        if was == 0. {
            let c = &self.cv.c;
            let at = c.CreateScalarKeyFrameAnimation()?;
            at.InsertKeyFrameWithEasingFunction(0., 0., &c.CreateLinearEasingFunction()?)?;
            at.InsertKeyFrameWithEasingFunction(1., std::f32::consts::TAU, &c.CreateLinearEasingFunction()?)?;
            at.SetDuration(TimeSpan { Duration: (SWAY * 1e7) as i64 })?;
            at.SetIterationBehavior(AnimationIterationBehavior::Forever)?;
            self.pace.StartAnimation(h!("at"), &at)?;
            let lean = c.CreateExpressionAnimationWithExpression(h!("p.far * Sin(p.at)"))?;
            lean.SetReferenceParameter(h!("p"), &self.pace)?;
            self.mast.StartAnimation(h!("RotationAngleInDegrees"), &lean)?;
        } else if far == 0. {
            self.mast.StopAnimation(h!("RotationAngleInDegrees"))?;
            self.pace.StopAnimation(h!("at"))?;
            self.mast.SetRotationAngleInDegrees(0.)?;
        }
        Ok(())
    }

    /// The beam of the lighthouse. True while it goes round, comes or goes.
    fn shine(&mut self, want: &Small, art: bool, dt: f32) -> Result<bool> {
        let tower = want.tower(art);
        if let Some(at) = tower.filter(|_| want.lit()) {
            let now = (want.topic.lamp(), at, want.scale, if want.sky.is_some() { 0 } else { want.sea.level });
            if self.beamed != Some(now) && let Some((p, axis)) = lighthouse::beam(at[2] - at[0], want.scale, now.0, now.3) {
                flyout::show(&self.cv, &self.beam, &p)?;
                self.beam.SetCenterPoint(Vector3 { X: axis, Y: 0., Z: 0. })?;
                self.beam.SetOffset(Vector3 { X: (at[0] * want.scale).round(), Y: (at[1] * want.scale).round(), Z: 0. })?;
                self.beamed = Some(now);
            }
        }
        self.beam.SetScale(Vector3 { X: self.round.map_or(1., |r| lighthouse::turn(r / ROUND)), Y: 1., Z: 1. })?;
        let glow = self.glow;
        // where there is no lighthouse any more there is no beam at once
        self.glow = if tower.is_none() { 0. } else { step(glow, want.lit() as u8 as f32, 7. * dt) };
        if self.glow != glow {
            self.beam.SetOpacity(soft(self.glow))?;
        }
        Ok(self.round.is_some() || self.glow != glow)
    }
}

pub struct Island {
    pill: Pill,
    fly: Flyout,
    at: Option<RECT>, // the free place on the screen
    there: bool,
    scale: f32, // of the bar
    light: bool,
    made: Floor,
    theme: Option<&'static Theme>,
    media: Media,
    track: Option<Track>,
    count: u32, // of the tracks
    load: Load,
    power: Power,
    snap: snap::Now,
    asked: Instant, // when that was last looked at
    note: Option<(Note, f32)>, // and for how many seconds more
    held: bool, // it offers to look at what was read
    focus: Option<Spot>, // of the keyboard
    down: Option<Spot>,
    address: Option<String>, // of this computer, as the card shows it
    copied: Option<(bool, Instant)>, // that, and whether it has worked
    painted: Option<Instant>, // the card, None = it has to be drawn again
    stars: Option<(u8, f32)>, // those that are being chosen, and for how many seconds more they can be changed
    rest: f32, // for how long the pointer is on it
    silent: f32, // for how long there is no music
    rows: Rows, // of the card
    want: Rows, // those it is to have
    page: bool, // how the taskbar looks can be chosen on it now
    paged: Option<looks::Page>, // that page as it is drawn
    says: String, // of that on the first page
    film: Vec<Arc<Kept>>, // the last pictures, the newest first
    filmed: Option<u64>, // see `snap::changes`
    chosen: Option<u64>, // of them
    near: Option<usize>, // the pointer or the keyboard is on it
    view: view::View, // that one, larger
}

impl Island {
    pub fn new(cv: &Canvas, over: HWND) -> Result<Self> {
        CALLS.take();
        ON.set(false);
        snap::forget(); // what offered it is gone
        let fly = Flyout::new(cv, w!("taskbar_lab_card"), size(Rows::default()), looks::SIZE.1)?;
        Ok(Self {
            pill: Pill::new(cv, over)?, view: view::View::new(cv, fly.hwnd())?, fly, at: None, there: false, scale: 1., light: false, made: Floor::Milk, theme: None, media: Media::new(), track: None, count: 0,
            load: Load::default(), power: life::power(), snap: snap::now(), asked: Instant::now(), note: None, held: false, focus: None, down: None, address: None, copied: None, painted: None,
            stars: None, rest: 0., silent: SILENT, rows: Rows::default(), want: Rows::default(), page: false, paged: None, says: String::new(), film: vec![], filmed: None, chosen: None, near: None,
        })
    }

    /// What is on the bar and how things look now. `there`: the bar can be seen; `scale`: its own, `dpi`: that of the display.
    pub fn follow(&mut self, on: Option<&State>, there: bool, scale: f32, dpi: f32, (light, made): (bool, Floor), theme: Option<&'static Theme>) {
        if self.theme.map(|t| t.key) != theme.map(|t| t.key) {
            self.painted = None;
        }
        (self.there, self.scale, self.light, self.made, self.theme) = (there, scale, light, made, theme);
        if !there {
            self.fly.close();
        }
        self.at = on.and_then(|s| free(s, native::bar_rect(), scale));
        self.want = Rows { track: self.track.is_some() || self.fly.is_open() && self.rows.track && self.silent < SILENT, film: !self.film.is_empty() };
        self.fit();
        if self.fly.follow(self.pill.window, dpi, light) {
            self.painted = None;
        }
    }

    /// The size the card is to have.
    fn fit(&mut self) {
        self.fly.fit(if self.page { looks::SIZE } else { size(self.want) }, self.fly.size() == looks::SIZE);
    }

    /// Where it begins on the screen.
    pub fn place(&self) -> (i32, i32) {
        self.at.map_or((0, 0), |r| (r.left, r.top))
    }

    fn open(&mut self, keys: bool) {
        self.load.begin();
        snap::look();
        (self.chosen, self.says) = (None, looks::says(&panel::config()));
        self.snap = self.pictures();
        self.address = address();
        (self.painted, self.focus, self.copied) = (None, None, None);
        if keys {
            self.go(1);
        }
        self.fly.open();
        self.media.ask(Ask::State); // where it is by now
    }

    /// What can be done with pictures now. For one that is chosen it does not matter what is on the clipboard.
    fn pictures(&self) -> snap::Now {
        let (now, chosen) = (snap::now(), self.film.iter().find(|k| Some(k.id) == self.chosen).map(|k| k.when));
        snap::Now { image: now.image || chosen.is_some(), chosen, ..now }
    }

    /// Whether a click there is one on the words that offer to look at what was read, and not on the lighthouse.
    fn offers(&self, x: i32) -> bool {
        let d = self.pill.drawn.as_ref().filter(|d| matches!(d.topic, Topic::Note(Note::Shot(snap::Told::Read(_)))) && d.long());
        d.is_some_and(|d| x as f32 >= (face::SAID - 4.) * d.scale + self.pill.pad as f32) && self.held
    }

    fn toggle(&mut self, keys: bool) {
        if self.fly.is_open() { self.fly.close() } else if self.there { self.open(keys) }
    }

    fn spots(&self) -> Vec<(Spot, [f32; 4])> {
        if self.page {
            return looks::spots(panel::looks::unsaved());
        }
        face::spots(self.rows, self.track.as_ref(), self.snap, self.film.len(), self.address.is_some())
    }

    /// To the other page, or back.
    fn turn(&mut self, looks: bool) {
        (self.page, self.down, self.painted) = (looks, None, None);
        self.focus = self.focus.map(|_| if looks { Spot::Home } else { Spot::Looks });
        self.fly.page(looks);
        self.fit(); // at once: the page waits for that
    }

    /// To the next one for the keyboard, or back.
    fn go(&mut self, by: isize) {
        let all = self.spots();
        let n = all.len() as isize;
        let at = self.focus.and_then(|f| all.iter().position(|s| s.0 == f));
        self.focus = Some(all[at.map_or(if by > 0 { 0 } else { n - 1 }, |a| (a as isize + by).rem_euclid(n)) as usize].0);
        self.painted = None;
    }

    fn act(&mut self, s: Spot) {
        if !self.fly.is_up() || !self.fly.settled() {
            return;
        }
        let now = Instant::now();
        match s {
            Spot::Back => self.media.ask(Ask::Back),
            Spot::Play => self.media.ask(Ask::Toggle),
            Spot::Next => self.media.ask(Ask::Next),
            Spot::Past(k) => if let Some(id) = self.film.get(k).map(|k| k.id) {
                self.chosen = Some(id).filter(|_| self.chosen != Some(id));
                if self.chosen.is_some() {
                    snap::ask_with(Order::Again, id);
                }
                self.snap = self.pictures();
            },
            Spot::Bin => snap::discard(),
            Spot::Read | Spot::Paste if self.chosen.is_some() => {
                self.fly.close();
                snap::ask_with(if s == Spot::Read { Order::Words } else { Order::Stay }, self.chosen.unwrap_or(0));
            }
            Spot::Shot | Spot::Read | Spot::Paste => {
                self.fly.close();
                snap::ask(match s { Spot::Shot => Order::Shot, Spot::Read => Order::Read, _ => Order::Paste });
            }
            Spot::Hide => snap::ask(Order::Hide),
            Spot::Wipe => snap::ask(Order::Wipe),
            Spot::Address => if let Some(a) = &self.address {
                let done = snap::text(a, self.fly.hwnd());
                if let Err(e) = &done {
                    log!("ERROR the address is not copied: {e}");
                }
                self.copied = Some((done.is_ok(), now));
                let told = Note::Shot(if done.is_ok() { snap::Told::Copied } else { snap::Told::Failed });
                self.note = Some((told, told.lasts()));
            },
            Spot::Looks => self.turn(true),
            Spot::Home => self.turn(false),
            Spot::Choice(row, k) => panel::looks::pick(row, k),
            Spot::Undo => panel::looks::undo(),
            Spot::Keep => panel::looks::keep(),
            Spot::More => {
                // first that window: only who is in front may bring another one there
                panel::open_more();
                self.fly.close();
            }
        }
        // the one that was pressed may be gone
        if self.focus.is_some() && !self.spots().iter().any(|a| Some(a.0) == self.focus) {
            self.focus = Some(if self.page { Spot::Home } else { Spot::Shot });
        }
        self.painted = None;
    }

    /// More stars or fewer. They count when the wheel has stood still for a moment.
    fn wheel(&mut self, by: i32) {
        let had = TIMER.get().map(|t| t.stars(Instant::now()));
        let Some(is) = self.stars.map(|s| s.0).or(had).or((by > 0).then_some(0)) else { return };
        (self.stars, self.note) = (Some((life::turned(is, by), CHOSEN)), None);
        USED.set(true);
    }

    /// The night begins, goes on or is over.
    fn choose(&mut self, stars: u8) {
        let now = Instant::now();
        // turned there and back: it goes on as it was
        if TIMER.get().is_none_or(|t| t.stars(now) != stars) {
            TIMER.set((stars > 0).then(|| Timer::new(stars, now)));
        }
    }

    fn hear(&mut self) -> Result<()> {
        for c in CALLS.take() {
            match c {
                Call::Near => {
                    self.fly.prepare();
                    if !self.fly.is_open() {
                        self.load.prepare();
                    }
                }
                Call::Click(x) if self.offers(x) => {
                    // from here on the words belong to the window that shows them
                    (self.note, self.held) = (None, false);
                    self.fly.close();
                    snap::ask(Order::Check);
                }
                Call::Click(_) => self.toggle(false),
                Call::Middle if self.track.is_some() => self.media.ask(Ask::Toggle),
                Call::Middle => {}
                Call::Wheel(by) => self.wheel(by),
            }
        }
        for w in self.fly.hear()? {
            let hit = |s: &Self, x, y| { if !s.fly.settled() { return None } let (x, y) = s.fly.logical(x, y); face::hit(&s.spots(), x, y).map(|h| h.0) };
            match w {
                Word::Keys => self.toggle(true),
                Word::Left => self.fly.close(),
                Word::Down(x, y) => self.down = hit(self, x, y),
                Word::Up(x, y) => {
                    if let Some(s) = self.down.take().filter(|s| hit(self, x, y) == Some(*s)) {
                        self.act(s);
                    }
                }
                Word::Key(k) => match VIRTUAL_KEY(k) {
                    VK_ESCAPE if self.page => self.act(Spot::Home),
                    VK_ESCAPE => self.fly.close(),
                    VK_UP | VK_DOWN if self.page && self.focus.is_some() => self.focus = looks::row(&self.spots(), self.focus, k == VK_DOWN.0, &panel::config()),
                    VK_TAB if unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0 => self.go(-1),
                    VK_TAB | VK_RIGHT | VK_DOWN => self.go(1),
                    VK_LEFT | VK_UP => self.go(-1),
                    VK_ADD | VK_OEM_PLUS => self.wheel(1),
                    VK_SUBTRACT | VK_OEM_MINUS => self.wheel(-1),
                    VK_RETURN | VK_SPACE => if let Some(s) = self.focus { self.act(s) },
                    _ => {}
                },
            }
        }
        while let Ok(t) = self.media.news.try_recv() {
            let of = |t: &Option<Track>| t.as_ref().map(|t| (t.title.clone(), t.art.is_some()));
            self.count += (of(&t) != of(&self.track)) as u32;
            (self.track, self.painted) = (t, None);
            if self.focus.is_some() && !self.spots().iter().any(|a| Some(a.0) == self.focus) {
                self.focus = None;
            }
        }
        // it has got the size it was to have
        let rows = if self.fly.size() == looks::SIZE { self.want } else { Rows::of(self.fly.size()) };
        if std::mem::replace(&mut self.rows, rows) != rows {
            self.painted = None;
        }
        Ok(())
    }

    /// What has happened by itself.
    fn live(&mut self, dt: f32) {
        let now = Instant::now();
        if let Some(t) = snap::news() {
            self.note = Some((Note::Shot(t), Note::Shot(t).lasts()));
        }
        let filmed = Some(snap::changes());
        if std::mem::replace(&mut self.filmed, filmed) != filmed {
            (self.film, self.painted) = (snap::kept(), None);
            self.chosen = self.chosen.filter(|c| self.film.iter().any(|k| k.id == *c));
        }
        if self.fly.is_open() {
            let snap = self.pictures();
            if std::mem::replace(&mut self.snap, snap) != snap {
                self.painted = None;
                if self.focus.is_some() && !self.spots().iter().any(|a| Some(a.0) == self.focus) {
                    self.focus = Some(Spot::Shot);
                }
            }
        }
        self.rest = if ON.get() { self.rest + dt } else { 0. };
        self.silent = if self.track.is_some() { 0. } else { self.silent + dt };
        if let Some((stars, more)) = self.stars {
            self.stars = (more > dt).then_some((stars, more - dt));
            if self.stars.is_none() {
                self.choose(stars);
            }
        } else if TIMER.get().is_some_and(|t| t.left(now).is_zero()) {
            TIMER.set(None);
            self.note = Some((Note::Done, Note::Done.lasts()));
            let _ = unsafe { MessageBeep(MB_ICONINFORMATION) };
        }
        if self.asked.elapsed() > Duration::from_secs(5) {
            self.asked = now;
            let power = life::power();
            if let Some(n) = life::noted(self.power, power).filter(|_| self.note.is_none_or(|n| n.0 != Note::Done)) {
                self.note = Some((n, n.lasts()));
            }
            self.power = power;
        }
        // behind a program that fills the screen it waits. What was read is not kept that long, only while the pointer is on its way to it
        let read = |n: &Option<(Note, f32)>| matches!(n, Some((Note::Shot(snap::Told::Read(_)), _)));
        let goes = if read(&self.note) { !ON.get() } else { self.there && self.at.is_some() };
        if let (Some(n), true) = (&mut self.note, goes) {
            n.1 -= dt;
        }
        self.note = self.note.filter(|n| n.1 > 0.);
        let held = read(&self.note);
        if std::mem::replace(&mut self.held, held) && !held {
            snap::forget();
        }
    }

    /// The colour of what counts: that of the mark below the app in front, on something light or dark.
    fn accent(&self, light: bool) -> [f32; 3] {
        self.theme.and_then(|t| t.pill).map_or_else(|| light::accent(light), |p| p[light as usize])
    }

    /// The same for the card, where there is room for more than one.
    fn suit(&self, light: bool) -> Suit {
        self.theme.and_then(|t| t.suit).map_or_else(|| Suit::plain(self.accent(light)), |s| s[light as usize])
    }

    fn small(&self, at: RECT) -> Small {
        let (now, timer) = (Instant::now(), TIMER.get());
        let (room, high) = ((at.right - at.left) as f32 / self.scale, (at.bottom - at.top) as f32 / self.scale);
        let left = self.stars.map(|s| s.0).or(timer.map(|t| t.stars(now)));
        let topic = life::topic(self.note.map(|n| n.0), left.is_some(), self.track.is_some());
        let light = self.pill.glass.pale().filter(|_| self.made == Floor::Clear).unwrap_or(self.light);
        let words = match (topic, self.stars, timer) {
            (Topic::Timer, Some((0, _)), _) => face::OFF.say().into(),
            (Topic::Timer, Some((n, _)), _) => face::minutes(n as u32 * 5),
            (Topic::Timer, _, Some(t)) if self.rest > REST.0 => face::minutes(t.minutes(now)),
            (Topic::Rest, ..) if self.rest > REST.1 && !USED.get() && !self.fly.is_open() => face::HINT.say().into(),
            _ => String::new(),
        };
        let sky = match topic {
            Topic::Timer => Some(Sky::Night { stars: left.unwrap_or(0), dawn: timer.filter(|_| self.stars.is_none()).map_or(0, |t| (t.gone(now) * DAWN as f32) as u8) }),
            Topic::Note(Note::Done) => Some(Sky::Day),
            _ => None,
        };
        let title = self.track.as_ref().filter(|_| topic == Topic::Track).map_or(words.as_str(), |t| &t.title);
        Small {
            topic, size: (topic.wide(title, room, high), high),
            track: self.track.as_ref().filter(|_| topic == Topic::Track).map(|t| (t.title.clone(), t.playing)),
            scale: self.scale, light, accent: self.accent(light), count: self.count, sea: if sky.is_none() { TIDE.with_borrow(Tide::sea) } else { Default::default() }, sky, words, fresh: false,
        }
    }

    /// One step. `below`: our window over the bar. `since`: seconds since the last one, `dt`: the same, but never more than a picture may take.
    pub fn step(&mut self, below: HWND, look: &Look, desk: Option<(&Behind, u32)>, since: f32, dt: f32) -> Result<bool> {
        self.hear()?;
        self.live(since);
        let mut busy = TIDE.with_borrow_mut(|t| t.live(dt, light::still())) && self.there && self.at.is_some();
        busy |= self.stars.is_some();
        match self.at.filter(|_| self.there) {
            Some(at) => {
                let want = self.small(at);
                let art = self.track.as_ref().and_then(|t| t.art.as_ref());
                busy |= self.pill.step(at, want, (self.light, self.made), self.theme, art, (below, look, desk), self.fly.is_up(), dt)?;
            }
            None => self.pill.hide(),
        }
        if !self.fly.rise()? {
            self.view.hide();
            self.down = None;
            // the next time it begins with the first page
            self.page = false;
            self.fly.page(false);
            return Ok(busy || self.fly.is_open());
        }
        self.fly.wear(self.theme)?;
        if self.copied.is_some_and(|c| c.1.elapsed() > Duration::from_millis(1800)) {
            (self.copied, self.painted) = (None, None);
        }
        if self.load.due() {
            self.load.read();
            self.address = address();
            if self.address.is_none() && self.focus == Some(Spot::Address) {
                self.focus = Some(Spot::Shot);
            }
            self.painted = None;
        }
        let all = self.spots();
        self.show_looks()?;
        // the pointer counts before the keyboard
        let past = |s: Spot| if let Spot::Past(k) = s { Some(k) } else { None };
        let near = self.fly.under().filter(|_| self.fly.settled()).and_then(|(x, y)| face::hit(&all, x, y)).and_then(|h| past(h.0)).or(self.focus.and_then(past)).filter(|k| *k < self.film.len());
        if std::mem::replace(&mut self.near, near) != near {
            self.painted = None;
        }
        // nobody sees the first page while the other one is there
        if self.painted.is_none() && !(self.page && self.fly.settled()) {
            let light = self.fly.light();
            let past = TIDE.with_borrow(Tide::past);
            let c = Card { rows: self.rows, film: &self.film, chosen: self.film.iter().position(|k| Some(k.id) == self.chosen), near, track: self.track.as_ref(), load: &self.load, past: &past, power: self.power, snap: self.snap, looks: &self.says, address: self.address.as_deref(), copied: self.copied.map(|c| c.0), now: Instant::now(), light, suit: self.suit(light), at: self.focus };
            if let Some(p) = face::card(&c, self.fly.scale()) {
                self.fly.draw(0, &p)?;
            }
            self.painted = Some(Instant::now());
        }
        // a small picture gets a frame instead of light: that would only make it pale
        busy |= self.fly.step(self.pill.window, |x, y| face::hit(&all, x, y).filter(|h| past(h.0).is_none()).map(|h| h.1), self.down.is_some(), dt)?;
        if self.fly.is_up() {
            let (card, scale, light) = (self.fly.window(), self.fly.scale(), self.fly.light());
            let at = near.and_then(|k| Some((&**self.film.get(k)?, all.iter().find(|s| s.0 == Spot::Past(k))?.1)));
            if !self.film.is_empty() {
                busy |= self.view.step(at.map(|(k, [l, _, r, _])| (k, card.left + ((l + r) / 2. * scale) as i32)), card, native::screen(), (scale, light, self.suit(light)), dt)?;
            } else {
                self.view.hide();
            }
        } else {
            self.view.hide();
        }
        Ok(busy)
    }

    /// Draws the other page when something of it has changed.
    fn show_looks(&mut self) -> Result<()> {
        if !self.page {
            return Ok(());
        }
        let (now, light) = (panel::config(), self.fly.light());
        let says = looks::says(&now);
        if self.says != says {
            (self.says, self.painted) = (says, None);
        }
        let page = looks::Page { unsaved: panel::looks::unsaved(), off: looks::offs(&now), lang: words::now(), light, suit: self.suit(light), at: self.focus, scale: self.fly.scale(), now };
        if self.paged.as_ref() != Some(&page) {
            if let Some(p) = looks::draw(&page) {
                self.fly.draw(1, &p)?;
            }
            self.paged = Some(page);
        }
        Ok(())
    }

    pub fn is_open(&self) -> bool {
        self.fly.is_open()
    }

    /// The stretch of the bar its tab covers, or did until just now.
    pub fn covers(&self) -> Option<(f32, f32)> {
        self.pill.tab.covers().or(self.pill.peek.covers())
    }
}

/// The free place on the screen, for a bar that is at `bar` now. At a side there is only room for a sign.
fn free(s: &State, bar: RECT, scale: f32) -> Option<RECT> {
    let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
    let (long, thick, by) = (w.max(h), w.min(h), (layout::INSET * scale).round() as i32);
    let least = (thick - 2 * by) as f32;
    let want = if w >= h { (face::WIDEST * scale).max(least) } else { least };
    let (a, n) = life::berth(layout::pieces(s, scale), long as f32, (least, (face::FAIR * scale).max(least), want), 2. * by as f32)?;
    let (a, n) = (a.ceil() as i32, n.floor() as i32);
    Some(if w >= h { RECT { left: bar.left + a, top: bar.top + by, right: bar.left + a + n, bottom: bar.bottom - by } } else { RECT { left: bar.left + by, top: bar.top + a, right: bar.right - by, bottom: bar.top + a + n } })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::tests::{app, state};

    #[test]
    fn it_is_made_of_what_the_bar_is_made_of() {
        let c = [9, 8, 7];
        assert_eq!([(0, false), (0, true), (MILK, false), (MILK, true), (2, false), (2, true)].map(|(g, p)| Floor::of(g, p, c)), [Floor::Bare, Floor::Plain(c), Floor::Milk, Floor::Milk, Floor::Clear, Floor::Clear]);
    }

    #[test]
    fn it_lies_in_the_bar_beside_the_pieces_and_goes_along_when_the_bar_hides() {
        crate::bar::enter("an island".into());
        let mut s = state(true);
        s.apps = vec![app(700, 1300)];
        let r = free(&s, s.bar, 1.).unwrap();
        assert_eq!((r.left, r.top, r.right, r.bottom), (1300 + 20 + 8, 1004, 1328 + face::WIDEST as i32, 1044));
        let low = free(&s, RECT { top: 1040, bottom: 1088, ..s.bar }, 1.).unwrap();
        assert_eq!((low.top - r.top, low.left), (40, r.left));
        s.apps = vec![app(160, 1690)];
        assert_eq!(free(&s, s.bar, 1.), None, "a full bar");
    }
}
