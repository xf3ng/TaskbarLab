//! The row of app icons. What there is on every button, from the back to the front:
//!
//!   state   what says how its app is: the highlight and the pill it stands on, the piece of its window
//!   icon    the icon: where its picture comes from, its thickness, how it moves
//!   wears   what a theme puts on it: snow, firecrackers, the hat on Start
//!   badge   the messages of its app, always above all of that
//!
//! and what is done with it:
//!
//!   hand    moving it, pulling it out, which window belongs to it
//!
//! What Windows itself puts between them, the search and Task View, is none of them: `items`.
//!
//! Every visual lives as long as what it stands for: a new state of the taskbar moves and recolours it, it is not built again.
mod badge;
pub mod hand;
pub mod icon;
pub mod state;
mod wears;

use crate::canvas::{Canvas, Look};
use crate::{config::MERGED, desktop::Behind, frame, image::Image, items::{self, Items}, light, state::{Mark, State}};
use crate::theme::{CRUMB, bits::Bits, fire::{EMBER, FLASHES, SCRAP, SMOKE, SPARK}};
use hand::{order, pulled};
use icon::{motion::{Beat, Hand, Motion}, picture, piece::{DEPTH, Piece, stack}};
use state::{base::Base, peek, tab};
use wears::{crackers, heap};
use crate::system::window::Zone;
use std::collections::HashMap;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;

const ICON: f32 = 30.; // a little more than the system's 24: a thickness needs room to show

/// The front of an icon, its side, what a theme lays on it, with how much larger that is, and the corner something can hang on.
type Brushes = (CompositionSurfaceBrush, CompositionSurfaceBrush, Option<(CompositionSurfaceBrush, f32)>, (f32, f32));

/// What is on one button. The order is made here once and for all: a new icon comes to lie over the old one, but never over its badge.
#[derive(Clone)]
struct Spot {
    all: ContainerVisual,
    below: ContainerVisual, // the icon and what it wears
    above: ContainerVisual, // its badge, the hat
}

/// The button a piece belongs to.
fn home(key: &str) -> &str {
    if key == "hat" { "StartButton" } else { key.strip_suffix(" badge").unwrap_or(key) }
}

pub struct Icons {
    cv: Canvas,
    plates: ContainerVisual, // what they stand on
    tab: tab::Tab,
    peek: peek::Peek, // below it
    items: Items, // of Windows itself
    body: ContainerVisual,
    spots: HashMap<String, Spot>, // of the buttons
    pieces: Vec<Piece>,
    pictures: HashMap<String, Option<Brushes>>,
    shelf: HashMap<(usize, bool), (Instant, HashMap<String, Option<Brushes>>)>, // those of the looks it had before
    bits: Bits, // what flies off them
    fence: RECT, // the piece of the bar they are on
    opened: Option<(String, Instant)>, // the last app that had no window and has one
    parts: Option<(usize, f32, crackers::Parts)>, // of the firecrackers: for which theme and size
    banged: bool,
    tried: HashMap<String, (u32, Instant)>, // how often a file was looked for, for an app without a picture
    shares: HashMap<String, f32>, // how much of its real size every icon has
    taken: HashMap<String, Image>, // what the icons without a picture of their own were taken from
    badges: HashMap<String, Image>, // as they are drawn
    glow: (f32, f32), // how strong the system lights up the button of the window in front and the one under the pointer
    pills: [Mark; 2], // the mark of an app that runs and of the one in front, as last seen
    accent: [f32; 3], // of Windows, red, green, blue
    front: Option<(Option<String>, Instant)>, // Windows has just told which one is in front, or none: the picture is a moment behind
    alone: bool, // none is, whatever the picture says: a card of ours is in front
    fore: Option<String>, // the one that is in front, for those whose mark says something else
    pace: (Option<POINT>, f32), // the pointer and how fast it is, in pixels a second
    pressed: bool, // the button of the mouse is held on the taskbar
    tapped: Option<(String, Instant)>, // the app it was last held on
    drag: Option<order::Drag>,
    began: Instant, // at first every app is new
    hand: Option<pulled::Hand>,
}

/// How much of an icon has to be something else before ours is changed.
const OTHER: f32 = 0.12;

/// Whether the icons have a thickness.
fn solid(look: &Look) -> bool {
    look.config.depth && !look.labels
}

/// The front of an icon. The light on it belongs to its thickness: a flat one is as the program has made it, or it would be paler than that
/// of Windows.
fn front(i: &Image, look: &Look) -> Image {
    if solid(look) { picture::face(i) } else { i.clone() }
}

/// An app whose window is to come to a place: which one, where, on which screen, and what to say when it is there.
pub struct Landing {
    pub id: String,
    pub zone: Zone,
    pub area: RECT,
    pub done: Arc<AtomicBool>,
}

impl Icons {
    pub fn new(cv: &Canvas, body: &ContainerVisual) -> Result<Self> {
        let plates = cv.group(body)?; // below the icons to come
        Ok(Self {
            cv: cv.clone(), tab: tab::Tab::new(cv, &plates, tab::Whose::Apps)?, peek: peek::Peek::new(cv, &plates)?, items: Items::new(cv, &plates)?, plates, body: body.clone(), spots: HashMap::new(), pieces: vec![], pictures: HashMap::new(), shelf: HashMap::new(), bits: Bits::new(cv, body)?, fence: RECT::default(), opened: None, parts: None, banged: false, tried: HashMap::new(), shares: HashMap::new(), badges: HashMap::new(), taken: HashMap::new(),
            glow: (0., 0.), pills: Default::default(), accent: [0., 120., 212.], front: None, alone: false, fore: None, pace: (None, 0.), pressed: false, tapped: None, began: Instant::now(), drag: None, hand: None,
        })
    }

    /// The pieces of the bar as they are now: what flies off an icon stays over that of the apps.
    pub fn fence(&mut self, pieces: &[(RECT, f32)], look: &Look) -> Result<()> {
        let Some(x) = self.pieces.iter().find(|p| p.leaf()).map(|p| p.motion.at.0 as i32).filter(|_| look.wide()) else { return Ok(()) };
        match pieces.iter().map(|r| r.0).find(|r| r.left <= x && x < r.right) {
            Some(r) if r != self.fence => {
                self.fence = r;
                self.bits.fence(r, look.at.right - look.at.left)
            }
            _ => Ok(()),
        }
    }

    /// Whether firecrackers have gone off since the last call.
    pub fn banged(&mut self) -> bool {
        std::mem::take(&mut self.banged)
    }

    pub fn none(&self) -> bool {
        self.pieces.is_empty()
    }

    fn stack(&self, to: &ContainerVisual, face: &Image, n: usize, step: f32, s: f32) -> Result<Vec<(SpriteVisual, f32)>> {
        stack(&self.cv, to, &self.cv.upload(face)?, &self.cv.upload(&picture::side(face))?, n, step, s)
    }

    fn spot(&mut self, id: &str) -> Result<Spot> {
        if let Some(s) = self.spots.get(id) {
            return Ok(s.clone());
        }
        let all = self.cv.group(&self.body)?;
        let s = Spot { below: self.cv.group(&all)?, above: self.cv.group(&all)?, all };
        self.spots.insert(id.into(), s.clone());
        Ok(s)
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.pieces.iter().position(|p| p.key == key && !p.motion.gone)
    }

    /// Another light or theme, or other settings: what was made for the old ones goes.
    pub fn restyle(&mut self, old: &Look, look: &Look) -> Result<()> {
        if look.config.theme != old.config.theme || solid(look) != solid(old) {
            let of = |l: &Look| (l.config.theme, solid(l));
            let mut had = std::mem::take(&mut self.pictures);
            had.retain(|_, p| p.is_some());
            self.shelf.insert(of(old), (Instant::now(), had));
            self.pictures = self.shelf.remove(&of(look)).filter(|s| s.0.elapsed() < picture::STALE).map(|s| s.1).unwrap_or_default();
            self.tried.clear();
            self.badges.clear();
        }
        if look.light != old.light || self.none() {
            // until they have been seen
            self.glow = if look.light { (0.6, 0.4) } else { (0.085, 0.06) };
        }
        if look.config != old.config {
            self.pieces.iter_mut().for_each(|p| p.motion.fresh = true);
        }
        Ok(())
    }

    /// Takes over a new state of the taskbar: what stays keeps its visuals, what is new gets some, what has gone fades.
    pub fn show(&mut self, f: &State, look: &Look, behind: Option<&Behind>) -> Result<()> {
        let first = self.none();
        let (config, bar, u) = (&look.config, f.bar, frame::app());
        let middle = |r: &RECT| ((r.left + r.right) as f32 / 2. - bar.left as f32, (r.top + r.bottom) as f32 / 2. - bar.top as f32);
        let s = (ICON * u).round();
        let plain = frame::icon() / s;
        let rise = if solid(look) { 1. } else { 0. };
        let mut there: Vec<String> = vec![];
        let count = f.apps.len();
        // waves start in the middle of the row
        let wait = |k: usize| (k as f32 - (count as f32 - 1.) / 2.).abs() * 0.022;
        // how a new one rises: all of them at the very beginning, one by one later
        let rising = |k: usize| if first { (0., rise, 0.16 + wait(k)) } else { (rise, rise, 0.) };

        self.items.show(f, look, behind, first, self.glow)?;
        for (k, b) in f.apps.iter().enumerate() {
            let (x, y) = middle(&b.rect);
            if items::is_item(b) {
                continue; // that is no icon
            }
            there.push(b.id.clone());
            let at = self.find(&b.id);
            // for an app without an icon of its own the picture on the taskbar has to do
            let native = b.native.as_ref();
            let made = self.picture(&b.id, s as usize * 2, look, native, f);
            let style = 1 + 2 * config.theme as u64 + solid(look) as u64;
            // a native picture is taken anew all the time and never quite the same: one stays until it is really another
            let other = native.is_some_and(|i| b.badge.is_none() && self.taken.get(&b.id).is_some_and(|t| t.apart(i) > OTHER));
            let face = if made.is_some() { style } else if native.is_some() { style + 1000 } else { 0 };
            let same = at.is_some_and(|i| self.pieces[i].face == face && (made.is_some() || !other) || made.is_none() && native.is_none());
            if let (Some(i), true) = (at, same) {
                let p = &mut self.pieces[i];
                p.area = b.rect;
                p.motion.go((x, y));
            } else {
                if let (None, Some(i)) = (&made, native) {
                    self.taken.insert(b.id.clone(), i.clone());
                }
                let heap = match (&made, native) { (Some(m), _) => m.2.clone(), (None, Some(i)) => self.heap(i, look), _ => None };
                let corner = match (&made, native) { (Some(m), _) => m.3, (None, Some(i)) => crackers::corner(i), _ => (-0.4, -0.4) };
                let to = self.spot(&b.id)?.below;
                let (layers, size, plain) = match (made, native) {
                    (Some((face, side, ..)), _) => { let n = s + picture::PAD as f32; (stack(&self.cv, &to, &face, &side, DEPTH, s * 0.026, n)?, n, plain / self.shares.get(&b.id).copied().unwrap_or(1.)) } // drawn at half size
                    (None, Some(i)) => { let n = i.size as f32 / plain; (stack(&self.cv, &to, &self.cv.upload(&front(i, look))?, &self.cv.upload(&picture::side(i))?, DEPTH, s * 0.026, n)?, n, plain) } // as large as the others, and flat just as it is
                    (None, None) => (vec![], s, 1.),
                };
                let mut motion = Motion::new((x, y), if first { 1. } else { 0. }, rising(k));
                let mut stand = None;
                // another look for something that was there: it hops
                if let Some(i) = at {
                    let old = &mut self.pieces[i];
                    (motion.at, motion.tilt, motion.rise) = (old.motion.at, (old.motion.tilt.0 + 0.01, old.motion.tilt.1), old.motion.rise);
                    stand = old.base.take();
                    motion.seen = if stand.is_some() { 0.72 } else { 0. };
                    self.discard(i)?;
                }
                let stand = match stand { Some(b) => b, None => Base::new(&self.cv, &self.plates)? };
                let heap = heap.filter(|_| b.id.starts_with("Appid: ")).map(|(h, more)| heap::Heap::new(self.cv.picture(&to, &h, size * more)?, size * more)).transpose()?;
                let string = self.string(&b.id, &to, corner, look)?;
                self.pieces.push(Piece { key: b.id.clone(), to, face, area: b.rect, size, plain, swing: 1., layers, heap, string, motion, base: Some(stand) });
            }
            if let Some(i) = &b.badge {
                there.push(format!("{} badge", b.id));
                self.badge(b, i, (x, y), rising(k), first)?;
            }
            if let (Some(t), "StartButton") = (config.theme().and_then(|t| t.hat.as_ref()), b.id.as_str()) {
                there.push("hat".into());
                self.hat(b, t, config.theme, (x, y), rise)?;
            }
            let windows = |s: &Self| s.find(&b.id).and_then(|i| s.pieces[i].base.as_ref()).map_or(0, |b| b.windows);
            let was = windows(self);
            self.state(b, look);
            if !first && b.id.starts_with("Appid: ") && was == 0 && windows(self) > 0 {
                self.opened = Some((b.id.clone(), Instant::now()));
            }
        }

        for p in &mut self.pieces {
            if !there.contains(&p.key) && !p.motion.gone {
                p.motion.gone = true;
                p.area = RECT::default();
            }
        }
        // the switch between flat and 2.5D runs through the row as a wave too
        for (k, b) in f.apps.iter().enumerate() {
            for p in self.pieces.iter_mut().filter(|p| (p.of(&b.id) || p.key == "hat" && b.id == "StartButton") && p.motion.rise.1 != rise) {
                p.motion.rise = (p.motion.rise.0, rise, if rise > 0. { wait(k) } else { 0. });
            }
        }
        Ok(())
    }

    /// Takes a piece away at once.
    fn discard(&mut self, i: usize) -> Result<()> {
        let p = self.pieces.remove(i);
        for v in p.visuals() {
            p.to.Children()?.Remove(&v)?;
        }
        p.base.map_or(Ok(()), |b| b.remove(&self.plates))
    }

    // ---------------------------------------------------------------- what they do

    /// The button of the mouse goes down on the taskbar, or up.
    pub fn press(&mut self, on: bool) {
        self.pressed = on;
    }

    /// A window goes into its button or comes out of it: the icon catches it, or sends it off.
    pub fn answer(&mut self, id: &str, back: bool) {
        // after a click the icon has moved already: once is enough
        let click = self.tapped.as_ref().is_some_and(|(k, t)| k == id && t.elapsed() < Duration::from_millis(1500));
        if click {
            return;
        }
        for p in self.pieces.iter_mut().filter(|p| !p.motion.gone && p.of(id)) {
            // Windows takes a moment to bring it there
            p.motion.kick = if back { (0.001, -34.) } else { (0.15, 40.) };
        }
    }

    /// Back to how the system draws them.
    pub fn flatten(&mut self) {
        for p in &mut self.pieces {
            p.motion.rise = (p.motion.rise.0, 0., 0.);
            p.motion.gone |= p.key == "hat";
        }
        self.items.flatten();
    }

    /// One step of everything that moves. True while something does. `room`: there is some above the bar.
    pub fn step(&mut self, p: Option<POINT>, look: &Look, room: bool, dt: f32) -> Result<bool> {
        if self.front.as_ref().is_some_and(|f| f.1.elapsed() > Duration::from_millis(700)) {
            self.front = None; // from now on the picture is right
            self.relight(look);
        }
        // icons the pointer only rushes past keep still, or a whole row would wave
        if let (Some(p), Some(q), true) = (p, self.pace.0, dt > 0.) {
            let v = ((((p.x - q.x).pow(2) + (p.y - q.y).pow(2)) as f32).sqrt() / dt).min(2500. * frame::dpi());
            self.pace.1 += (v - self.pace.1) * if v > self.pace.1 { 0.7 } else { 1. - (-45. * dt).exp() };
        }
        self.pace.0 = p;
        let pace = self.pace.1 / frame::dpi();
        let calm = 1. - ((pace - 200.) / 1000.).clamp(0., 1.);
        let dt = light::pace(dt);
        let beat = Beat { p, dt, calm, pressed: self.pressed, ours: !look.bare(), still: light::still() };
        if let Some(d) = &mut self.drag {
            d.zoom += (if d.held { 1.1 } else { 1. } - d.zoom) * beat.near();
        }
        // from here on it answers to the pointer again, whether the taskbar has told of its new place or not
        if self.drag.as_ref().is_some_and(|d| !d.held && d.zoom < 1.01 && self.pieces.iter().filter(|i| i.of(&d.key)).all(|i| i.motion.at == i.motion.to)) {
            self.dropped();
        }
        let hover = self.glow.1 * look.skin().calm();
        let merged = look.config.mark == MERGED && !look.labels;
        let along = |i: &Piece| if look.wide() { i.motion.at.0 } else { i.motion.at.1 };
        let front = self.pieces.iter().find(|i| !i.motion.gone && i.base.as_ref().is_some_and(|b| b.active));
        let front = front.filter(|_| merged).map(|i| (i.key.as_str(), along(i)));
        let mut busy = self.tab.step(front, look, beat.quick())?;
        busy |= self.items.step(p, beat.quick(), beat.swift())?;
        if let Some((x, y)) = self.items.sheds(look) {
            let u = frame::app();
            self.bits.throw(&CRUMB, 7, (x, y - 9. * u), 11. * u, u)?;
        }
        // at any pace but that of a rush across the bar, where one that is there stays, and not for one that is dragged
        let on = self.pieces.iter().filter(|i| merged && (pace < 1600. || self.peek.has(&i.key)) && self.drag.is_none() && i.leaf() && beat.over(&i.area));
        let on = on.filter_map(|i| i.base.as_ref().map(|b| (i.key.as_str(), along(i), b.active, b.windows > 1))).next();
        busy |= self.peek.step(on, look, beat.swift())?;
        let waits = self.tab.leaves();
        if let Some(h) = &mut self.hand {
            busy = true;
            if !h.step(p.or(self.pace.0).unwrap_or_default(), look.paper, dt)? {
                self.hand = None;
            }
        }
        let mut shock = None; // where the first one of a string went off
        for i in &mut self.pieces {
            let drag = self.drag.as_ref().filter(|d| i.of(&d.key));
            let hand = Hand { over: beat.over(&i.area), held: drag.is_some_and(|d| d.held), carried: drag.is_some() };
            if hand.over && beat.pressed && !hand.carried && i.motion.lively(&beat) && i.base.is_some() {
                self.tapped = Some((i.key.clone(), Instant::now()));
            }
            let mut moved = i.motion.step(&beat, &hand, &i.area, i.swing > 0.);
            if let Some(h) = &mut i.heap {
                let front = !i.motion.gone && i.base.as_ref().is_some_and(|b| b.active);
                let (other, off) = h.lies.step(front, hand.over || hand.carried, dt);
                moved |= other;
                if off {
                    let u = frame::app();
                    self.bits.throw(&CRUMB, 9, (i.motion.at.0, i.motion.at.1 - 12. * u), 10. * u, u)?;
                }
            }
            if let Some(s) = &mut i.string {
                let (runs, active) = i.base.as_ref().map_or((false, false), |b| (b.windows > 0, b.active));
                let front = !i.motion.gone && active;
                // an app that is new had no time to get any
                if front && self.opened.as_ref().is_some_and(|o| o.0 == i.key && o.1.elapsed() < Duration::from_secs(5)) && self.began.elapsed() > Duration::from_secs(3) {
                    self.opened = None;
                    s.rope.fill();
                }
                let over = p.filter(|_| hand.over && !hand.carried).map(|p| p.x as f32 - (i.area.left + i.area.right) as f32 / 2.);
                let now = s.rope.step(&crackers::Around { runs, front, over, calm: beat.calm > 0.3 }, dt);
                let u = frame::app();
                if let Some(k) = now.burst {
                    let at = s.cracker(k);
                    self.bits.throw(&FLASHES[s.flash(k)], 1, at, 0., u)?;
                    self.bits.throw(&SPARK, 5, at, 2. * u, u)?;
                    self.bits.strew(&SCRAP, 3, at, 3. * u, u, Some(i.motion.at.1 + 13. * u))?;
                    i.motion.kick = (0.001, 9.);
                    if now.last {
                        self.bits.throw(&SMOKE, 3, at, 4. * u, u)?;
                    }
                }
                if now.spark {
                    self.bits.throw(&EMBER, 1, s.spark(), 0., u)?;
                }
                if now.first {
                    (shock, self.banged) = (Some(i.motion.at.0), true);
                }
                moved |= now.moved;
            }
            let leaf = merged && i.leaf();
            if let Some(b) = &mut i.base {
                let m = &i.motion;
                busy |= b.step(&beat, look, m.at, !m.gone, hand.over && !hand.held, m.dip.0, hover, leaf, waits, moved)?;
            }
            if moved {
                i.place(look, drag.map_or(1., |d| d.zoom), room)?;
            }
            busy |= moved;
        }
        // the others beside it feel it
        if let Some(x) = shock {
            let far = 170. * frame::app();
            for i in &mut self.pieces {
                let d = i.motion.at.0 - x;
                if let Some(s) = i.string.as_mut().filter(|_| d != 0. && d.abs() < far) {
                    s.rope.blow(d.abs() / far * 0.25, -d.signum() * 9. * (1. - d.abs() / far));
                }
            }
            busy = true;
        }
        busy |= self.bits.step(dt)?;
        while let Some(i) = self.pieces.iter().position(|p| p.motion.gone && p.motion.seen <= 0.) {
            let id = home(&self.pieces[i].key).to_string();
            self.discard(i)?;
            // its button has gone too, and not only a badge or a picture that is replaced
            if !self.pieces.iter().any(|o| home(&o.key) == id) && let Some(s) = self.spots.remove(&id) {
                self.body.Children()?.Remove(&s.all)?;
            }
        }
        Ok(busy)
    }
}
