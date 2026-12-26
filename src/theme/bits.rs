//! Small things that fly off and are gone in a moment: crumbs of snow, sparks, scraps of paper.
use crate::canvas::Canvas;
use crate::image::Image;
use crate::light;
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// Lengths are for a taskbar 48 high, times in seconds.
pub struct Stuff {
    pub key: &'static str,
    pub draw: fn(usize) -> Image,
    pub size: (f32, f32),
    pub wide: f32, // how fast it flies apart
    pub up: f32,   // and up
    pub fall: f32,
    pub life: f32,
    pub turns: bool, // it turns over on its way
}

struct Bit {
    v: SpriteVisual,
    at: (f32, f32),
    speed: (f32, f32),
    fall: f32,
    age: f32,
    life: f32,
    turns: f32,
    floor: Option<f32>, // where it comes to lie
    lies: bool,
}

const BLOWN: f32 = 0.6; // what lies there is blown away in the end, seconds

pub struct Bits {
    cv: Canvas,
    to: ContainerVisual,
    root: ContainerVisual,
    fence: InsetClip,
    all: Vec<Bit>,
    brushes: Vec<(&'static str, CompositionSurfaceBrush)>,
    seed: u32,
}

impl Bits {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let (root, fence) = (cv.group(to)?, cv.c.CreateInsetClip()?);
        Ok(Self { cv: cv.clone(), to: to.clone(), root, fence, all: vec![], brushes: vec![], seed: 1 })
    }

    /// They fly nowhere but over this piece of the bar, which is `long` in all: never over what is beside it.
    pub fn fence(&self, r: RECT, long: i32) -> Result<()> {
        // nothing is cut off above and below
        self.root.SetSize(Vector2 { X: long as f32, Y: r.bottom as f32 })?;
        self.fence.SetTopInset(-1000.)?;
        self.fence.SetBottomInset(-1000.)?;
        self.fence.SetLeftInset(r.left as f32)?;
        self.fence.SetRightInset((long - r.right) as f32)?;
        self.root.SetClip(&self.fence)
    }

    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1103515245).wrapping_add(12345);
        (self.seed >> 16 & 0x7FFF) as f32 / 32768.
    }

    /// `n` of them from a stretch as wide as `reach` to both sides of `at`. `u`: pixels to a unit.
    pub fn throw(&mut self, s: &'static Stuff, n: usize, at: (f32, f32), reach: f32, u: f32) -> Result<()> {
        self.strew(s, n, at, reach, u, None)
    }

    /// The same, but they come to lie at a height and stay there for most of their life.
    pub fn strew(&mut self, s: &'static Stuff, n: usize, at: (f32, f32), reach: f32, u: f32, floor: Option<f32>) -> Result<()> {
        if light::still() {
            return Ok(());
        }
        if !self.brushes.iter().any(|b| b.0 == s.key) {
            self.brushes.push((s.key, self.cv.upload(&(s.draw)((s.size.1 * u * 2.).ceil() as usize))?));
        }
        if self.all.is_empty() {
            // over what has come since
            self.to.Children()?.Remove(&self.root)?;
            self.to.Children()?.InsertAtTop(&self.root)?;
        }
        let Some(brush) = self.brushes.iter().find(|b| b.0 == s.key).map(|b| b.1.clone()) else { return Ok(()) };
        for k in 0..n {
            let side = if n > 1 { k as f32 / (n - 1) as f32 * 2. - 1. } else { 0. };
            let size = (s.size.0 + (s.size.1 - s.size.0) * self.random()) * u;
            let v = self.cv.picture(&self.root, &brush, size)?;
            v.SetCenterPoint(Vector3 { X: size / 2., Y: size / 2., Z: 0. })?;
            let speed = ((side + self.random() - 0.5) * s.wide * u, -s.up * (0.5 + self.random()) * u);
            let turns = if s.turns { 3. + 5. * self.random() } else { 0. };
            let bit = Bit { v, at: (at.0 + side * reach - size / 2., at.1 - size / 2.), speed, fall: s.fall * u, age: 0., life: s.life * if floor.is_some() { 0.92 + 0.16 * self.random() } else { 0.75 + 0.5 * self.random() }, turns, floor: floor.map(|y| y - size / 2. + 3.4 * u * (self.random() - 0.5)), lies: false };
            bit.v.SetOffset(Vector3 { X: bit.at.0, Y: bit.at.1, Z: 0. })?;
            self.all.push(bit);
        }
        Ok(())
    }

    /// One step. True while there are some.
    pub fn step(&mut self, dt: f32) -> Result<bool> {
        for b in &mut self.all {
            b.age += dt;
            let blown = b.floor.is_some() && b.age > b.life - BLOWN;
            if b.lies && !blown {
                continue; // nothing to do
            }
            if b.lies {
                // off to its side, and a little up
                (b.lies, b.floor, b.fall) = (false, Some(f32::MAX), b.fall * 0.3);
                b.speed = (b.speed.0.signum() * (0.35 + b.turns / 16.) * b.fall, -0.45 * b.fall);
            }
            b.speed.1 += b.fall * dt;
            b.at = (b.at.0 + b.speed.0 * dt, b.at.1 + b.speed.1 * dt);
            if let Some(y) = b.floor.filter(|y| b.at.1 >= *y && b.speed.1 > 0.) {
                (b.at.1, b.lies) = (y, true);
            }
            b.v.SetOffset(Vector3 { X: b.at.0, Y: b.at.1, Z: 0. })?;
            b.v.SetOpacity(if b.floor.is_some() { (b.life - b.age) / BLOWN } else { 2. - 2. * b.age / b.life }.clamp(0., 1.))?;
            if b.turns > 0. {
                b.v.SetRotationAngleInDegrees(b.turns * 60. * b.age)?;
                b.v.SetScale(Vector3 { X: (b.turns * 2. * b.age).cos().abs().max(0.25), Y: 1., Z: 1. })?;
            }
        }
        for b in self.all.iter().filter(|b| b.age >= b.life) {
            self.root.Children()?.Remove(&b.v)?;
        }
        self.all.retain(|b| b.age < b.life);
        Ok(!self.all.is_empty())
    }
}
