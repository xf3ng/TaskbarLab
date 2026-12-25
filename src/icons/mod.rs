//! The row of app icons:
//!
//!   picture  where an icon comes from, and what it is made into
//!   piece    how it looks: its thickness, its turn
//!   motion   how it moves under the pointer and to another place
//!   base     what it stands on and what that says about its app
//!   tab      the piece of a window that holds the icon of the app in front
//!   peek     the same for the app under the pointer, and one more behind it when it has more than one window
//!   heap     what a theme lays on the icons that are not in use
//!   search   the search box, which is a well and no icon
//!   order    moving a button by hand
//!   hand     pulling an icon out, to where its window is to be
//!   follow   which button a window belongs to
//!
//! Every visual lives as long as what it stands for: a new state of the taskbar moves and recolours it, it is not built again.
pub mod base;
pub mod follow;
mod hand;
mod heap;
mod logo;
pub mod motion;
mod order;
mod peek;
pub mod picture;
pub mod piece;
mod search;
mod tab;

use crate::canvas::{Canvas, Look};
use crate::{config::MERGED, desktop::Behind, frame, icon, image::{Image, hash}, sense::{self, Cue}, state::{App, Mark, State}};
use crate::theme::{CRUMB, FLASH, SCRAP, SPARK, bits::Bits};
use base::{Base, Signs};
use motion::{Beat, Hand, Motion};
use piece::{DEPTH, Piece, stack};
use crate::system::window::Zone;
use std::collections::HashMap;
use std::sync::{Arc, atomic::AtomicBool};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;

const ICON: f32 = 30.; // a little more than the system's 24: a thickness needs room to show

/// The front of an icon, its side, and what a theme lays on it, with how much larger that is.
type Brushes = (CompositionSurfaceBrush, CompositionSurfaceBrush, Option<(CompositionSurfaceBrush, f32)>);

pub struct Icons {
    cv: Canvas,
    plates: ContainerVisual, // what they stand on
    tab: tab::Tab,
    peek: peek::Peek, // below it
    search: search::Search,
    body: ContainerVisual,
    pieces: Vec<Piece>,
    pictures: HashMap<String, Option<Brushes>>,
    bits: Bits, // what flies off them
    fence: RECT, // the piece of the bar they are on
    opened: Option<(String, Instant)>, // the last app that had no window and has one
    bangs: Vec<(f32, (f32, f32))>, // that are still to come: in how many seconds, and where
    banged: bool,
    tried: HashMap<String, (u32, Instant)>, // how often a file was looked for, for an app without a picture
    shares: HashMap<String, f32>, // how much of its real size every icon has
    badges: HashMap<String, Image>, // as they are drawn
    glow: (f32, f32), // how strong the system lights up the button of the window in front and the one under the pointer
    pills: [Mark; 2], // the mark of an app that runs and of the one in front, as last seen
    accent: [f32; 3], // of Windows, red, green, blue
    front: Option<(Option<String>, Instant)>, // Windows has just told which one is in front, or none: the picture is a moment behind
    fore: Option<String>, // the one that is in front, for those whose mark says something else
    pace: (Option<POINT>, f32), // the pointer and how fast it is, in pixels a second
    pressed: bool, // the button of the mouse is held on the taskbar
    tapped: Option<(String, Instant)>, // the app it was last held on
    drag: Option<order::Drag>,
    began: Instant, // at first every app is new
    hand: Option<hand::Hand>,
}

/// Whether the icons have a thickness.
fn solid(look: &Look) -> bool {
    look.config.depth && !look.labels
}

/// The front of an icon. The light on it belongs to its thickness: a flat one is as the program has made it, or it would be paler than that
/// of Windows.
fn front(i: &Image, look: &Look) -> Image {
    if solid(look) { icon::face(i) } else { i.clone() }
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
            cv: cv.clone(), tab: tab::Tab::new(cv, &plates)?, peek: peek::Peek::new(cv, &plates)?, search: search::Search::new(cv, &plates)?, plates, body: body.clone(), pieces: vec![], pictures: HashMap::new(), bits: Bits::new(cv, body)?, fence: RECT::default(), opened: None, bangs: vec![], banged: false, tried: HashMap::new(), shares: HashMap::new(), badges: HashMap::new(),
            glow: (0., 0.), pills: Default::default(), accent: [0., 120., 212.], front: None, fore: None, pace: (None, 0.), pressed: false, tapped: None, began: Instant::now(), drag: None, hand: None,
        })
    }

    /// The pieces of the bar as they are now: what flies off an icon stays over that of the apps.
    pub fn fence(&mut self, pieces: &[RECT], look: &Look) -> Result<()> {
        let Some(x) = self.pieces.iter().find(|p| p.leaf()).map(|p| p.motion.at.0 as i32).filter(|_| look.wide()) else { return Ok(()) };
        match pieces.iter().find(|r| r.left <= x && x < r.right) {
            Some(r) if *r != self.fence => {
                self.fence = *r;
                self.bits.fence(*r, look.at.right - look.at.left)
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

    /// The picture of an app with its side. For one without any its program file is looked for, as long as it runs.
    fn picture(&mut self, id: &str, n: usize, look: &Look, small: Option<&Image>, f: &State) -> Option<Brushes> {
        let known = self.pictures.get(id).map(|p| p.is_some());
        let again = small.filter(|_| known == Some(false) && self.tried.get(id).is_none_or(|t| t.0 < 6 && t.1.elapsed() > Duration::from_secs(1)));
        if known.is_none() || again.is_some() {
            let found = match again {
                Some(small) => {
                    let t = self.tried.entry(id.into()).or_insert((0, Instant::now()));
                    *t = (t.0 + 1, Instant::now());
                    let apps: Vec<_> = f.buttons().cloned().collect();
                    crate::window::file(id, &apps).and_then(|p| icon::from_file(id, &p, small, n))
                }
                None => icon::load(id, n).or_else(|| {
                    sense::ring(&[Cue::Row]); // the one the taskbar shows is wanted now
                    None
                }),
            };
            if again.is_some() && found.is_none() {
                return None;
            }
            let (loaded, share) = found.unzip();
            self.shares.insert(id.into(), share.unwrap_or(1.));
            let made = loaded.and_then(|i| {
                let up = |i: &Image| self.cv.upload(i).map_err(|e| log!("ERROR picture of an icon: {e}")).ok();
                Some((up(&front(&i, look))?, up(&icon::side(&i))?, self.heap(&i, look)))
            });
            self.pictures.insert(id.into(), made);
        }
        self.pictures[id].clone()
    }

    /// What the theme lays on an icon.
    fn heap(&self, i: &Image, look: &Look) -> Option<(CompositionSurfaceBrush, f32)> {
        let (h, more) = (look.config.theme()?.heap?)(i, i.size as f32 * 0.155);
        Some((self.cv.upload(&h).ok()?, (i.size + 2 * more) as f32 / i.size as f32))
    }

    fn stack(&self, face: &Image, n: usize, step: f32, s: f32) -> Result<Vec<(SpriteVisual, f32)>> {
        stack(&self.cv, &self.body, &self.cv.upload(face)?, &self.cv.upload(&icon::side(face))?, n, step, s)
    }

    fn find(&self, key: &str) -> Option<usize> {
        self.pieces.iter().position(|p| p.key == key && !p.motion.gone)
    }

    /// Another light or theme, or other settings: what was made for the old ones goes.
    pub fn restyle(&mut self, old: &Look, look: &Look) -> Result<()> {
        if look.config.theme != old.config.theme || solid(look) != solid(old) {
            self.pictures.clear();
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

        self.search.show(f.apps.iter().find(|b| frame::is_box(b)).map(|b| b.rect), f.search.as_ref(), look, behind)?;
        for (k, b) in f.apps.iter().enumerate() {
            let (x, y) = middle(&b.rect);
            if frame::is_box(b) {
                continue; // that is no icon
            }
            there.push(b.id.clone());
            let at = self.find(&b.id);
            let made = self.picture(&b.id, s as usize * 2, look, b.native.as_ref(), f);
            // for an app without an icon of its own the picture the taskbar shows has to do
            let native = b.native.as_ref();
            let face = made.as_ref().map_or_else(|| native.map_or(0, hash), |_| 1 + 2 * config.theme as u64 + solid(look) as u64);
            // a native picture is taken anew all the time and never quite the same: the first good one stays
            let same = at.is_some_and(|i| { let old = self.pieces[i].face; old == face || made.is_none() && old > 100 });
            if let (Some(i), true) = (at, same) {
                let p = &mut self.pieces[i];
                p.area = b.rect;
                p.motion.go((x, y));
            } else {
                let heap = match (&made, native) { (Some(m), _) => m.2.clone(), (None, Some(i)) => self.heap(i, look), _ => None };
                let (layers, size, plain) = match (made, native) {
                    (Some((face, side, _)), _) => { let n = s + icon::PAD as f32; (stack(&self.cv, &self.body, &face, &side, DEPTH, s * 0.026, n)?, n, plain / self.shares.get(&b.id).copied().unwrap_or(1.)) } // drawn at half size
                    (None, Some(i)) => (stack(&self.cv, &self.body, &self.cv.upload(&front(i, look))?, &self.cv.upload(&icon::side(i))?, DEPTH, s * 0.026, i.size as f32)?, i.size as f32, 1.),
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
                let heap = heap.filter(|_| b.id.starts_with("Appid: ")).map(|(h, more)| heap::Heap::new(self.cv.picture(&self.body, &h, size * more)?, size * more)).transpose()?;
                self.pieces.push(Piece { key: b.id.clone(), face, area: b.rect, size, plain, swing: 1., layers, heap, told: (false, false), motion, base: Some(stand) });
            }
            if let Some(i) = &b.badge {
                there.push(format!("{} badge", b.id));
                self.badge(b, i, (x, y), rising(k), first)?;
            }
            if let (Some(t), "StartButton") = (config.theme().and_then(|t| t.hat.as_ref()), b.id.as_str()) {
                there.push("hat".into());
                let (to, face) = ((x + t.at.0 * u, y + t.at.1 * u), 1 + config.theme as u64);
                if let Some(o) = self.find("hat").filter(|o| self.pieces[*o].face == face) {
                    self.pieces[o].area = b.rect;
                    self.pieces[o].motion.go(to);
                } else {
                    if let Some(o) = self.find("hat") {
                        self.pieces[o].motion.gone = true;
                    }
                    let n = (t.size * u).round();
                    let layers = self.stack(&(t.draw)(n as usize * 2), 2, n * 0.03, n)?;
                    self.pieces.push(Piece { key: "hat".into(), face, area: b.rect, size: n, plain: 1., swing: 0.6, layers, heap: None, told: (false, false), motion: Motion::new(to, 0., (rise, rise, 0.)), base: None });
                }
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

    /// The badge `i` of the button at `x`, `y`.
    fn badge(&mut self, b: &App, i: &Image, (x, y): (f32, f32), rise: (f32, f32, f32), first: bool) -> Result<()> {
        let u = frame::app();
        let key = format!("{} badge", b.id);
        let small = u < frame::dpi() * 0.8;
        let to = if small { (x + 8. * frame::dpi(), y - 9. * frame::dpi()) } else { (x + 9.7 * u, y - 11. * u) };
        let (old, face) = (self.find(&key), hash(i));
        // the highlight of the button shines through its edge: that is no other badge
        let same = self.badges.get(&b.id).is_some_and(|o| !icon::differ(i, o));
        if let Some(o) = old.filter(|o| self.pieces[*o].face == face || same) {
            self.pieces[o].area = b.rect;
            self.pieces[o].motion.go(to);
            return Ok(());
        }
        let n = (i.size as f32 * 1.06).min(if small { 10. * frame::dpi() } else { f32::MAX });
        let layers = self.stack(i, 2, n * 0.05, n)?;
        self.badges.insert(b.id.clone(), i.clone());
        let mut motion = Motion::new(to, if first { 1. } else { 0. }, rise);
        // another one in place of the old goes on with what that was doing
        if let Some(o) = old {
            let m = &self.pieces[o].motion;
            motion = Motion { seen: 1., at: m.at, tilt: m.tilt, rise: m.rise, hop: m.hop, dip: m.dip, kick: m.kick, ..motion };
            self.discard(o)?;
        }
        self.pieces.push(Piece { key, face, area: b.rect, size: n, plain: 1. / 1.06, swing: 0.6, layers, heap: None, told: (false, false), motion, base: None });
        Ok(())
    }

    /// Takes a piece away at once.
    fn discard(&mut self, i: usize) -> Result<()> {
        let p = self.pieces.remove(i);
        for v in p.visuals() {
            self.body.Children()?.Remove(v)?;
        }
        p.base.map_or(Ok(()), |b| b.remove(&self.plates))
    }

    // ---------------------------------------------------------------- what they say

    /// How the button of an app is lit. The window in front and the pointer follow a rule, the same for every button; only
    /// what has a colour (a message, the progress of a copy) is taken from the system as it is.
    fn state(&mut self, a: &App, look: &Look) {
        let u = frame::app();
        let active = a.mark.width > 9. * u;
        let Some(i) = self.find(&a.id) else { return };
        let r = self.pieces[i].area;
        let over = self.pace.0.is_some_and(|p| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom);
        let Some(l) = &mut self.pieces[i].base else { return };
        if a.tint.is_none() && !over && active && (0.03..0.85).contains(&a.lit) {
            self.glow.0 = a.lit;
        } else if a.tint.is_none() && over && !active && (0.02..0.7).contains(&a.lit) {
            self.glow.1 = a.lit;
        }
        // on its way from long to short a mark has a colour of its own, which is neither the one nor the other
        let whole = if active { a.mark.width > 15.2 * u } else { a.mark.width < 7. * u };
        if a.tint.is_none() && a.mark.width > 2. && a.mark.width < 24. * u && whole {
            self.pills[active as usize] = a.mark;
        }
        (l.seen, l.tint, l.windows) = (a.mark, a.tint, a.windows);
        // Start, search and Task View are lit while what they open is there. Under the pointer that is more than its own light
        let open = !a.id.starts_with("Appid: ") && a.tint.is_none() && a.lit > if over { (self.glow.0 + self.glow.1) / 2. } else { 0.02 };
        l.open = open;
        self.relight(look);
    }

    pub fn relight(&mut self, look: &Look) {
        let s = Signs { told: self.front.as_ref().map(|f| f.0.as_deref()), fore: self.fore.as_deref(), pills: self.pills, glow: self.glow.0, accent: self.accent };
        for p in self.pieces.iter_mut().filter(|p| !p.motion.gone) {
            if let Some(b) = &mut p.base {
                b.light(&p.key, &s, look);
            }
        }
    }

    /// The accent colour of Windows. It is not read from the marks: they pass through other colours on their way.
    pub fn accent(&mut self, c: [f32; 3], look: &Look) {
        self.accent = c;
        self.relight(look);
    }

    /// Windows has told which app is in front. It is shown at once, and for a moment counts more than the picture.
    pub fn front(&mut self, id: Option<String>, look: &Look) {
        if id.as_ref().is_none_or(|id| self.find(id).is_some()) {
            self.front = Some((id, Instant::now()));
            self.relight(look);
        }
    }

    /// Which one is in front. For most the mark of Windows tells it.
    pub fn fore(&mut self, id: Option<String>, look: &Look) {
        if self.fore != id {
            self.fore = id;
            self.relight(look);
        }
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

    /// Where the bar is hidden just below its edge.
    pub fn covers(&self) -> Vec<(f32, f32)> {
        let tabs = match (self.tab.covers(), self.peek.covers()) {
            (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
            (a, b) => a.or(b),
        };
        // and what stands up at the upper edge: a badge, or the hat
        let high = self.pieces.iter().filter(|p| p.key.ends_with(" badge") || p.key == "hat").map(|p| (p.motion.to.0 - p.size / 2., p.motion.to.0 + p.size / 2.));
        tabs.into_iter().chain(high).collect()
    }

    /// The button of an app at a place.
    pub fn at(&self, p: POINT, look: &Look) -> Option<String> {
        let there = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        self.pieces.iter().find(|i| i.base.is_some() && i.key.starts_with("Appid: ") && !i.motion.gone && there(&i.area)).filter(|_| !look.labels).map(|i| i.key.clone())
    }

    pub fn pull(&mut self, id: &str, look: &Look) -> Result<()> {
        let Some(i) = self.find(id) else { return Ok(()) };
        let i = &self.pieces[i];
        let Some((face, _)) = i.layers.last() else { return Ok(()) };
        self.hand = Some(hand::Hand::new(&self.cv, id.into(), i.area, &face.Brush()?, i.size, self.accent, look.paper)?);
        self.faint(id, true);
        Ok(())
    }

    fn faint(&mut self, id: &str, on: bool) {
        for i in self.pieces.iter_mut().filter(|i| i.of(id)) {
            (i.motion.faint, i.motion.fresh) = (on, true);
        }
    }

    pub fn pulled(&self) -> bool {
        self.hand.as_ref().is_some_and(|h| !h.landing())
    }

    pub fn let_go(&mut self, back: bool) -> Option<Landing> {
        let h = self.hand.as_mut().filter(|h| !h.landing())?;
        let (id, area, done) = (h.key.clone(), h.area(), Arc::new(AtomicBool::new(false)));
        let zone = h.zone.filter(|_| !back);
        match zone {
            Some(_) => h.land(done.clone()),
            None => self.hand = None,
        }
        self.faint(&id, false);
        Some(Landing { id, zone: zone?, area, done })
    }

    /// Back to how the system draws them.
    pub fn flatten(&mut self) {
        for p in &mut self.pieces {
            p.motion.rise = (p.motion.rise.0, 0., 0.);
            p.motion.gone |= p.key == "hat";
        }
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
        let beat = Beat { p, dt, calm, pressed: self.pressed, ours: !look.bare() };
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
        let front = front.filter(|_| merged).map(along);
        let mut busy = self.tab.step(front, look, beat.quick())?;
        busy |= self.search.step(p, beat.quick(), beat.swift())?;
        // at any pace but that of a rush across the bar, where one that is there stays, and not for one that is dragged
        let on = self.pieces.iter().filter(|i| merged && (pace < 1600. || self.peek.has(&i.key)) && self.drag.is_none() && i.leaf() && beat.over(&i.area));
        let on = on.filter_map(|i| i.base.as_ref().map(|b| (i.key.as_str(), along(i), b.active, b.windows > 1))).next();
        busy |= self.peek.step(on, look, beat.swift())?;
        if let Some(h) = &mut self.hand {
            busy = true;
            if !h.step(p.or(self.pace.0).unwrap_or_default(), look.paper, dt)? {
                self.hand = None;
            }
        }
        let bangs = look.config.theme().is_some_and(|t| t.bangs) && !look.labels;
        for i in &mut self.pieces {
            let drag = self.drag.as_ref().filter(|d| i.of(&d.key));
            let hand = Hand { over: beat.over(&i.area), held: drag.is_some_and(|d| d.held), carried: drag.is_some() };
            if hand.over && beat.pressed && !hand.carried && i.motion.lively(&beat) && i.base.is_some() {
                self.tapped = Some((i.key.clone(), Instant::now()));
            }
            let mut moved = i.motion.step(&beat, &hand, &i.area, i.swing > 0.);
            let mut lost = false; // what lay on it
            if let Some(h) = &mut i.heap {
                let front = !i.motion.gone && i.base.as_ref().is_some_and(|b| b.active);
                let (other, off) = h.lies.step(front, hand.over || hand.carried, dt);
                moved |= other;
                lost = off;
                if off && !bangs {
                    let u = frame::app();
                    self.bits.throw(&CRUMB, 9, (i.motion.at.0, i.motion.at.1 - 12. * u), 10. * u, u)?;
                }
            }
            if bangs && i.leaf() {
                let front = !i.motion.gone && i.base.as_ref().is_some_and(|b| b.active);
                let over = hand.over && !hand.carried && beat.calm > 0.3;
                let ((x, y), u) = (i.motion.at, frame::app());
                // an app that is new had no time to get any
                let new = self.opened.as_ref().is_some_and(|o| o.0 == i.key && o.1.elapsed() < Duration::from_secs(5));
                if front && !i.told.0 && (lost || new) && self.began.elapsed() > Duration::from_secs(3) {
                    // where they hang, and on along its upper edge
                    self.bangs.extend([(0., (-10., -6.)), (0.1, (-3., -11.)), (0.21, (7., -9.))].map(|(t, (a, b))| (t, (x + a * u, y + b * u))));
                    i.motion.kick = (0.001, 30.);
                    (self.opened, self.banged) = (None, true);
                } else if over && !i.told.1 && !front {
                    self.bits.throw(&SPARK, 3, (x - 11. * u, y - 12. * u), 2. * u, u)?; // the fuse
                }
                // for a moment the pointer can be too fast on its way out
                i.told = (front, hand.over && (over || i.told.1));
            }
            let leaf = merged && i.leaf();
            if let Some(b) = &mut i.base {
                let m = &i.motion;
                busy |= b.step(&beat, look, m.at, !m.gone, hand.over && !hand.held, m.dip.0, hover, leaf, moved)?;
            }
            if moved {
                i.place(look, drag.map_or(1., |d| d.zoom), room)?;
            }
            busy |= moved;
        }
        for (t, at) in &mut self.bangs {
            *t -= dt;
            if *t <= 0. {
                let u = frame::app();
                self.bits.throw(&FLASH, 1, *at, 0., u)?;
                self.bits.throw(&SPARK, 11, *at, 2. * u, u)?;
                self.bits.throw(&SCRAP, 6, *at, 3. * u, u)?;
            }
        }
        self.bangs.retain(|b| b.0 > 0.);
        busy |= !self.bangs.is_empty();
        busy |= self.bits.step(dt)?;
        while let Some(i) = self.pieces.iter().position(|p| p.motion.gone && p.motion.seen <= 0.) {
            self.discard(i)?;
        }
        Ok(busy)
    }
}
