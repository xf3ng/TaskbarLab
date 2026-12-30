//! What the taskbar is made of. A layout only says what there is to be (`plan`, `layout`); how that is done is up to each material, and whoever
//! wants to know how it came out asks here: which pieces are seen, whether they are lower than the bar, what lies on the wallpaper.
//!
//!   native  that of Windows
//!   shade   the shadow of windows on what native covers
//!   clear   glass one can see through
//!   milk    glass that keeps only the colours of the wallpaper
//!   flow    how much of glass is seen, and how one kind turns into the other
//!   skin    which tones each of them offers to what stands on it
pub mod clear;
pub mod flow;
pub mod milk;
mod native;
mod shade;
pub mod skin;

use super::plan::{self, Sides};
use crate::canvas::{Canvas, Look, soft};
use crate::{bar::here, config::MILK, desktop::Behind, hue, shadow::Shades, state::State};
use clear::Clear;
use flow::Flow;
use milk::{Groups, Milk};
use native::Cover;
use shade::Shaded;
use std::sync::atomic::Ordering::Relaxed;
use windows::UI::Composition::*;
use windows::Win32::Foundation::{HWND, RECT};
use windows::core::*;

/// Whether glass is so light at a place that what lies on it has to be dark.
pub fn pale(b: &Behind, r: RECT, look: &Look) -> bool {
    match look.config.glass {
        0 => b.pale(r),
        MILK => look.light,
        _ => clear::pale(b, r, look.light),
    }
}

/// The material on the screen, below everything else.
pub struct Material {
    cv: Canvas,
    root: ContainerVisual,
    cover: Cover,
    shaded: Shaded, // on it
    clear: Clear,
    milk: Option<Milk>, // above the clear one
    groups: Groups, // what lies together on it
    behind: Option<Behind>,
    plain: Option<[u8; 3]>, // its colour, when it has only one
    through: Option<(Behind, (u32, bool, f32))>, // the same as it is seen through clear glass: which, and in the light mode or not
    taken: u32, // how often that has changed
    size: (i32, i32), // of the taskbar
    slots: ([RECT; 3], f32), // its pieces as the layout has them, and the radius of their corners
    sides: [f32; 3], // how much of each piece is seen
    pub flow: Flow,
}

impl Material {
    /// `on`: the window everything is in.
    pub fn new(cv: &Canvas, to: &ContainerVisual, on: HWND) -> Result<Self> {
        let (cover, clear) = (Cover::new(cv, on)?, Clear::new(cv, to)?);
        Ok(Self { cv: cv.clone(), root: to.clone(), cover, shaded: Shaded::new(cv, to)?, clear, milk: None, groups: Groups::default(), behind: None, plain: None, through: None, taken: 0, size: (0, 0), slots: Default::default(), sides: [1.; 3], flow: Flow::default() })
    }

    // ---------------------------------------------------------------- what it is told

    /// What is behind the taskbar now.
    pub fn behind(&mut self, b: Behind) {
        self.plain = b.plain();
        self.behind = Some(b);
        self.taken += 1;
    }

    /// Windows throw another shadow beside the pieces.
    pub fn shades(&mut self, s: Shades) {
        self.shaded.told(s);
    }

    /// The mode of Windows, or the desktop, may be another one. Glass on its way out stays what it was.
    pub fn tone(&mut self, look: &Look) {
        let now = (self.taken, look.light, hue::now().dim());
        if let Some(b) = self.behind.as_ref().filter(|_| look.config.glass > 0 && look.config.glass != MILK && self.through.as_ref().is_none_or(|t| t.1 != now)) {
            self.through = Some((b.through(look.light), now));
            self.clear.fresh = true;
        }
    }

    /// How large the taskbar is.
    pub fn size(&mut self, size: (i32, i32)) {
        self.size = size;
    }

    /// What is on it.
    pub fn show(&mut self, f: &State, scale: f32) {
        self.groups = Groups::of(f, scale);
    }

    /// How much is to be seen of what is below each piece.
    pub fn sides(&mut self, s: [f32; 3]) {
        self.sides = s;
    }

    /// Everything is shown or hidden.
    pub fn visible(&mut self, on: bool) {
        self.cover.visible(on);
    }

    pub fn raise(&self, bar: HWND) {
        self.cover.raise(bar);
    }

    // ---------------------------------------------------------------- what it tells

    /// The desktop behind this very taskbar.
    fn desk(&self) -> Option<&Behind> {
        self.behind.as_ref().filter(|b| b.size() == self.size)
    }

    /// The same for a piece that is not one of the taskbar but has to look like them, and how often it was another one.
    pub fn shared(&self) -> Option<(&Behind, u32)> {
        self.desk().map(|b| (b, self.taken))
    }

    /// The same as it is seen through the glass, for what lies on that.
    pub fn wallpaper(&self, look: &Look) -> Option<&Behind> {
        self.desk().filter(|_| look.config.glass > 0).map(|b| self.through.as_ref().filter(|_| look.config.glass != MILK).map_or(b, |t| &t.0))
    }

    /// What is below the widgets and the tray, which lie on the wallpaper in some layouts.
    pub fn ground(&self) -> Option<&Behind> {
        self.behind.as_ref()
    }

    /// Whether there is glass, and whether it is bright. `ready`: what lies on it is known.
    pub fn glass(&self, ready: bool, look: &Look) -> (bool, bool) {
        match &self.behind {
            // on milk everything goes by the colours of Windows, whatever the wallpaper is
            Some(_) if look.config.glass == MILK && !look.labels && ready => (true, look.light),
            Some(b) if look.config.glass > 0 && !look.labels && ready => (true, self.through.as_ref().map_or(b, |t| &t.0).bright() > 140.),
            _ => (false, look.light),
        }
    }

    /// Whether nothing below it is to be seen.
    pub fn covers(&self) -> bool {
        self.flow.covers()
    }

    /// Whether what is seen of the bar is lower than the bar, with round corners: every piece is, and so are the capsules of milk on the long one.
    pub fn low(&self, look: &Look) -> bool {
        plan::now().parts || look.glass && look.config.glass == MILK
    }

    /// Whether what is beside the apps lies on the wallpaper as long as the pointer is not there.
    pub fn free(&self, ready: bool, look: &Look) -> bool {
        plan::now().sides == Sides::Pointer && (look.glass || look.config.glass == 0 && !look.labels && ready && self.desk().is_some() && !self.cover.fails)
    }

    /// The places of the widgets, the apps and the tray as they are seen now.
    pub fn places(&self, look: &Look) -> [Option<RECT>; 3] {
        let caps = self.milk.as_ref().map(|m| m.shown(look)).filter(|c| look.glass && look.config.glass == MILK && c.iter().any(Option::is_some));
        caps.unwrap_or(self.slots.0.map(|r| Some(r).filter(|r| r.right > r.left)))
    }

    /// What is seen as one piece: these places, or all of the bar. And how much is seen of each.
    pub fn pieces(&self, look: &Look) -> Vec<(RECT, f32)> {
        if !self.low(look) || !plan::now().parts && self.milk.as_ref().is_none_or(|m| m.shown(look).iter().all(Option::is_none)) {
            return vec![(look.local(look.at), 1.)];
        }
        self.places(look).into_iter().zip(self.sides).filter_map(|(r, s)| r.map(|r| (r, s))).collect()
    }

    // ---------------------------------------------------------------- how it moves

    /// The pieces of the bar changed, or their corners.
    pub fn open(&mut self, slots: &[RECT; 3], radius: f32, unrest: [f32; 3], look: &Look) -> Result<()> {
        self.slots = (*slots, radius);
        let mut parts = [RECT::default(); 3];
        for ((r, unrest), part) in slots.iter().zip(unrest).zip(&mut parts) {
            // the taskbar can be a picture ahead. What is too wide lies on the very wallpaper it shows, and is not seen
            let more = 1 + (unrest * 0.02).min(60. * look.scale) as i32;
            let (dx, dy) = if r.right <= r.left || r.bottom <= r.top { (0, 0) } else if look.wide() { (more, 0) } else { (0, more) };
            *part = RECT { left: r.left - dx, top: r.top - dy, right: r.right + dx, bottom: r.bottom + dy };
        }
        self.clear.open(&parts, radius)?;
        self.milk.as_ref().map_or(Ok(()), |m| m.open(&parts, radius))
    }

    /// One step: it comes and goes, and gets its edges when the pieces rest. True while there is something to do.
    pub fn step(&mut self, look: &Look, dt: f32) -> Result<bool> {
        let busy = self.pour(look, dt)?;
        // where all of the taskbar is not seen the wallpaper itself is there
        let wanted = !self.covers() && (plan::now().sides == Sides::Pointer || self.sides != [1.; 3]);
        self.cover.plain(self.plain)?;
        self.cover.show(self.slots.0, self.sides, wanted, look)?;
        self.shaded.show(self.cover.parts(), look)?;
        Ok(busy)
    }

    /// The same for glass.
    fn pour(&mut self, look: &Look, dt: f32) -> Result<bool> {
        // what is behind another size of the taskbar has to be taken first
        let there = look.glass && self.desk().is_some();
        let mut busy = self.flow.step(there, look.config.glass == MILK, !here().veiled.load(Relaxed), dt);
        let (Flow { seen, milky, stays, .. }, none) = (self.flow, self.flow.none());
        if !none && hue::moves() {
            busy = true;
            self.tone(look);
        }
        if none || milky == 0. {
            if let Some(m) = self.milk.take() {
                self.root.Children()?.Remove(&m.root)?;
            }
        }
        if none || milky == 1. {
            self.clear.forget()?;
            self.through = None;
        }
        if none {
            if !here().glass.load(Relaxed) {
                self.behind = None;
            }
            return Ok(busy);
        }
        let Some(b) = &self.behind else { return Ok(busy) };
        if milky > 0. && b.size() == self.size {
            if self.milk.is_none() {
                let m = Milk::new(&self.cv, &self.root)?;
                m.open(&self.slots.0, self.slots.1)?;
                self.milk = Some(m);
            }
            if let Some(m) = &mut self.milk {
                m.draw(b, self.taken, look)?;
                busy |= m.step(&self.groups, self.sides, look, dt)?;
                m.root.SetOpacity(soft(seen) * soft(milky))?;
            }
        }
        if milky < 1. {
            let b = self.through.as_ref().map_or(b, |t| &t.0);
            busy |= self.clear.step(b, self.size, self.slots, self.sides, (seen, stays), look, dt)?;
        }
        Ok(busy)
    }
}
