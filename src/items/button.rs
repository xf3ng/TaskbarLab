//! One of them that is only a figure: Task View, and the search when it is no box. A figure is made of a few pictures, and for every mood it
//! has another pose; between them they swing, one after the other. What the pictures and the poses are is told by `task_view` and `search`.
use super::spring::Spring;
use std::collections::HashMap;
use crate::canvas::{Canvas, Look, color, soft, step};
use crate::{frame, icon, image::Image, state::App, theme::Theme};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const SIZE: f32 = 30.; // how wide a picture is, beside icons with a thickness
const FLAT: f32 = 0.82; // and as a share of that beside flat ones
const NEXT: f32 = 0.04; // how long after the one before it a picture sets out, seconds

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Away, // it is not on the bar
    Rest,
    Over, // the pointer is on it
    Open, // what it opens is there
}

/// Where a picture is beside the middle of the button, right and down, in logical pixels; how far it is turned, in degrees; its size, and
/// how much of it is seen.
pub type Pose = [f32; 5];

/// What it is made of, from the back to the front.
#[derive(Clone, Copy)]
pub struct Figure {
    pub id: &'static str,
    pub pictures: fn(Option<&Theme>) -> Vec<Image>,
    pub pose: fn(usize, Mood, Option<&Theme>) -> Pose,
    pub turn: fn(usize, Mood, Option<&Theme>) -> f32, // what goes on turning: how fast, degrees in a second
    pub shine: Option<fn(usize, f32, Option<&Theme>) -> f32>, // under the pointer: how much of a picture is seen after so many seconds
}

struct Part {
    v: SpriteVisual,
    spring: Spring<5>,
    wait: f32, // until it sets out
    turned: f32, // by itself, beside its pose
}

pub struct Button {
    pub figure: Figure,
    cv: Canvas,
    root: ContainerVisual,
    light: SpriteVisual,
    ink: CompositionColorBrush,
    corner: CompositionRoundedRectangleGeometry,
    parts: Vec<Part>,
    made: (i32, usize), // the size and the theme the pictures are made for
    drawn: HashMap<(i32, usize), Vec<CompositionSurfaceBrush>>, // its pictures, for every one it had
    theme: Option<&'static Theme>,
    parted: bool, // it has just left its rest
    big: (f32, f32), // its size, and where that goes
    area: RECT, // on the screen
    at: (f32, f32),
    to: (f32, f32),
    mood: Mood,
    there: bool,
    over: bool, // the pointer is on it
    open: bool, // what it opens is there
    lit: f32,
    clock: f32, // how long the pointer is on it, seconds
    fresh: bool,
}

/// Whether Windows lights it up because what it opens is there. Under the pointer it is lit as well: only what is more than that says so.
fn opened(lit: f32, over: bool, glow: (f32, f32)) -> bool {
    lit > if over { (glow.0 + glow.1) / 2. } else { 0.02 }
}

impl Button {
    pub fn new(cv: &Canvas, plates: &ContainerVisual, figure: Figure) -> Result<Self> {
        let root = cv.group(plates)?;
        let ink = cv.c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let light = cv.sprite(&root, &ink.cast()?, 0., 0.)?;
        light.SetOpacity(0.)?;
        Ok(Self { figure, cv: cv.clone(), corner: cv.cut(&light)?, root, light, ink, parts: vec![], made: (0, 0), drawn: HashMap::new(), theme: None, parted: false, big: (1., 1.), area: RECT::default(), at: (0., 0.), to: (0., 0.), mood: Mood::Away, there: false, over: false, open: false, lit: 0., clock: 0., fresh: false })
    }

    pub fn show(&mut self, b: Option<&App>, look: &Look, first: bool, glow: (f32, f32)) -> Result<()> {
        self.there = b.is_some();
        let Some(b) = b else { return Ok(()) };
        let (r, u) = (look.local(b.rect), frame::app());
        (self.area, self.to) = (b.rect, ((r.left + r.right) as f32 / 2., (r.top + r.bottom) as f32 / 2.));
        self.open = b.tint.is_none() && opened(b.lit, self.over, glow);
        let n = (SIZE * u).round();
        self.big.1 = if look.config.depth && !look.labels { 1. } else { FLAT };
        if self.made != (n as i32, look.config.theme) {
            self.theme = look.config.theme();
            for p in self.parts.drain(..) {
                self.root.Children()?.Remove(&p.v)?;
            }
            let key = (n as i32, look.config.theme);
            if !self.drawn.contains_key(&key) {
                let all = (self.figure.pictures)(self.theme).iter().map(|i| self.cv.upload(&icon::resize(i, n as usize * 2))).collect::<Result<_>>()?;
                self.drawn.insert(key, all);
            }
            for (k, i) in self.drawn[&key].iter().enumerate() {
                let v = self.cv.picture(&self.root, i, n)?;
                v.SetBorderMode(CompositionBorderMode::Soft)?; // it turns
                self.parts.push(Part { v, spring: Spring::new((self.figure.pose)(k, self.mood, self.theme)), wait: 0., turned: 0. });
            }
            if self.made.0 != n as i32 {
                self.big.0 = self.big.1;
            }
            self.made = (n as i32, look.config.theme);
        }
        if first {
            self.mood = Mood::Rest;
            for (k, p) in self.parts.iter_mut().enumerate() {
                p.spring = Spring::new((self.figure.pose)(k, Mood::Rest, self.theme));
            }
        }
        if self.mood == Mood::Away {
            self.at = self.to;
        }
        let (room, along) = (look.skin().room() * look.scale, 40. * u);
        let s = if look.wide() { Vector2 { X: along, Y: room } } else { Vector2 { X: room, Y: along } };
        self.light.SetSize(s)?;
        self.light.SetOffset(Vector3 { X: -s.X / 2., Y: -s.Y / 2., Z: 0. })?;
        self.corner.SetSize(s)?;
        self.corner.SetCornerRadius(Vector2 { X: 4. * look.scale, Y: 4. * look.scale })?;
        self.ink.SetColor(look.skin().hover())?;
        self.fresh = true;
        Ok(())
    }

    /// Where it was when it left its rest. Told once.
    pub fn parted(&mut self) -> Option<(f32, f32)> {
        std::mem::take(&mut self.parted).then_some(self.at)
    }

    /// Back to the size that Windows gives it.
    pub fn flatten(&mut self) {
        self.big.1 = FLAT;
    }

    pub fn step(&mut self, p: Option<POINT>, quick: f32, swift: f32) -> Result<bool> {
        let r = self.area;
        self.over = self.there && p.is_some_and(|p| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom);
        let mood = if !self.there { Mood::Away } else if self.open { Mood::Open } else if self.over { Mood::Over } else { Mood::Rest };
        if mood != self.mood {
            let last = self.parts.len().saturating_sub(1);
            let next = NEXT * 3. / (last + 1).max(3) as f32; // together they take as long as three
            for (k, p) in self.parts.iter_mut().enumerate() {
                p.wait = next * if mood == Mood::Away { last - k } else { k } as f32; // the front one goes first, and comes last
            }
            self.parted |= self.mood == Mood::Rest && mood != Mood::Away;
            self.mood = mood;
        }
        let was = (self.at, self.lit, self.big.0);
        self.lit = step(self.lit, if self.over || self.there && self.open { 1. } else { 0. }, 14. * swift);
        let near = 1. - (-22. * quick).exp();
        let go = |a: f32, z: f32, e: f32| if (z - a).abs() < e { z } else { a + (z - a) * near };
        self.at = (go(self.at.0, self.to.0, 0.3), go(self.at.1, self.to.1, 0.3));
        self.big.0 = go(self.big.0, self.big.1, 0.01);
        let mut busy = std::mem::take(&mut self.fresh) || was != (self.at, self.lit, self.big.0);
        let shine = self.figure.shine.filter(|f| mood == Mood::Over && (0..self.parts.len()).any(|k| f(k, 0.4, self.theme) != 1.));
        self.clock = if shine.is_some() { self.clock + quick } else { 0. };
        busy |= shine.is_some();
        for (k, p) in self.parts.iter_mut().enumerate() {
            let turn = (self.figure.turn)(k, mood, self.theme);
            if turn != 0. {
                p.turned += turn * quick;
                busy = true;
            }
            if p.wait > 0. {
                p.wait -= quick;
                busy = true;
            } else {
                busy |= p.spring.step(&(self.figure.pose)(k, mood, self.theme), 19., if mood == Mood::Away { 1. } else { 0.62 }, quick);
            }
        }
        if !busy {
            return Ok(false);
        }
        self.root.SetOffset(Vector3 { X: self.at.0, Y: self.at.1, Z: 0. })?;
        self.light.SetOpacity(soft(self.lit))?;
        let (n, u) = (self.made.0 as f32, frame::app() * self.big.0);
        for (k, p) in self.parts.iter().enumerate() {
            let [x, y, turn, size, seen] = p.spring.at;
            let seen = seen * shine.map_or(1., |f| f(k, self.clock, self.theme));
            let k = size.max(0.) * self.big.0;
            p.v.SetCenterPoint(Vector3 { X: n / 2., Y: n / 2., Z: 0. })?;
            p.v.SetRotationAngleInDegrees(turn + p.turned)?;
            p.v.SetScale(Vector3 { X: k, Y: k, Z: 1. })?;
            p.v.SetOffset(Vector3 { X: x * u - n / 2., Y: y * u - n / 2., Z: 0. })?;
            p.v.SetOpacity(seen.clamp(0., 1.))?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_of_the_pointer_does_not_say_that_it_is_open() {
        let glow = (0.6, 0.4);
        assert!(!opened(0.4, true, glow) && opened(0.6, true, glow));
        assert!(opened(0.6, false, glow) && !opened(0., false, glow));
    }

    /// What swings over must still be on the button and on the bar.
    #[test]
    fn every_pose_stays_on_its_button_and_nothing_is_left_when_it_is_away() {
        for f in [crate::items::task_view::FIGURE, crate::items::search::FIGURE] {
            for k in 0..(f.pictures)(None).len() {
                assert_eq!((f.pose)(k, Mood::Away, None)[4], 0.);
                for mood in [Mood::Rest, Mood::Over, Mood::Open] {
                    let [x, y, turn, size, _] = (f.pose)(k, mood, None);
                    let (sin, cos) = turn.to_radians().abs().sin_cos();
                    let (w, h) = if f.id == crate::items::SEARCH { (7.4 * size, 7.4 * size) } else { (9.9 * size, 7.8 * size) }; // half a card, or the ring
                    assert!(x.abs() + w * cos + h * sin <= 22. && y.abs() + w * sin + h * cos <= 20., "{} {k} {mood:?}", f.id);
                }
            }
        }
    }
}
