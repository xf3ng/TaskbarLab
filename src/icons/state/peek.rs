//! What slides out of the window's edge for an app the pointer is on: a tab like that of the app in front, and for an app with more than one window another one behind it, a little to the side. There are never more than these two. The app in front
//! has its own tab already, so there only the one behind comes.
use super::tab::{DEEP, shape, turn};
use crate::canvas::{Canvas, Look, step};
use crate::{frame, native, skin::Skin};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const ASIDE: f32 = 5.5; // how far the one behind is moved along the bar
const LESS: f32 = 3.4; // and how much shorter it is

struct Leaf {
    key: String,
    tabs: [SpriteVisual; 2], // the one behind, and the one in front of it
    seen: [f32; 2], // 0 = inside the window, 1 = all of it is out
    at: f32, // the middle of the button
}

pub struct Peek {
    cv: Canvas,
    root: ContainerVisual,
    made: Option<Skin>, // what they are drawn for
    brushes: Vec<CompositionSurfaceBrush>,
    size: (f32, f32), // of one, along the bar and into it
    leaves: Vec<Leaf>,
    swept: Option<(f32, f32, Instant)>, // where they have been a moment ago
}

impl Peek {
    /// Below all that is in `to`.
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let root = cv.c.CreateContainerVisual()?;
        // what is still inside the window is not seen
        root.SetClip(&cv.c.CreateInsetClip()?)?;
        to.Children()?.InsertAtBottom(&root)?;
        Ok(Self { cv: cv.clone(), root, made: None, brushes: vec![], size: (0., 0.), leaves: vec![], swept: None })
    }

    /// The stretch of the bar that is covered, or was until just now: its colours are not to be seen there.
    pub fn covers(&self) -> Option<(f32, f32)> {
        self.swept.map(|(a, b, _)| (a, b))
    }

    /// Whether there is one for this app that is not on its way out only.
    pub fn has(&self, key: &str) -> bool {
        self.leaves.iter().any(|l| l.key == key && l.seen != [0.; 2])
    }

    /// One step. `on`: the app under the pointer, the middle of its button along the bar, whether it is in front, and whether it has
    /// more than one window. True while something moves.
    pub fn step(&mut self, on: Option<(&str, f32, bool, bool)>, look: &Look, swift: f32) -> Result<bool> {
        if self.leaves.is_empty() && on.is_none() {
            self.swept = self.swept.filter(|s| s.2.elapsed() < Duration::from_millis(1200));
            return Ok(false);
        }
        if self.made != Some(look.skin()) {
            self.draw(look)?;
        }
        if let Some((key, at, ..)) = on.filter(|o| !self.leaves.iter().any(|l| l.key == o.0)) {
            let (a, b) = if look.wide() { self.size } else { (self.size.1, self.size.0) };
            let one = |s: &CompositionSurfaceBrush| self.cv.sprite(&self.root, &s.cast()?, a, b);
            let tabs = [one(&self.brushes[0])?, one(&self.brushes[1])?];
            self.leaves.push(Leaf { key: key.into(), tabs, seen: [0.; 2], at });
        }
        let (side, near) = native::edge();
        let deep = if side { look.at.right - look.at.left } else { look.at.bottom - look.at.top } as f32;
        self.root.SetSize(Vector2 { X: (look.at.right - look.at.left) as f32, Y: (look.at.bottom - look.at.top) as f32 })?;
        let mut busy = false;
        for l in &mut self.leaves {
            let on = on.filter(|o| o.0 == l.key);
            if let Some((_, at, ..)) = on {
                l.at = at;
            }
            let (first, more) = on.map_or((false, false), |(_, _, active, more)| (!active, more));
            // for an app that is not in front they are only an offer: fainter than the tab of the one that is
            let faint = if first { look.skin().faint() } else { 1. };
            // the one behind follows
            let ready = !first || l.seen[1] > 0.2;
            for (k, there) in [more && ready, first].into_iter().enumerate() {
                let seen = step(l.seen[k], if there { 1. } else { 0. }, if there { 20. } else { 24. } * swift);
                busy |= seen != l.seen[k];
                if on.is_some() {
                    l.tabs[k].SetOpacity(faint)?;
                }
                l.seen[k] = seen;
                let out = 1. - (1. - seen).powi(3); // quick at first
                let into = (out - 1.) * self.size.1;
                let along = l.at - self.size.0 / 2. + if k == 0 { ASIDE * frame::app() } else { 0. };
                // at a bar on the other side of the screen the window is on the other side too
                let b = if near { deep - self.size.1 - into } else { into };
                l.tabs[k].SetOffset(if side { Vector3 { X: b, Y: along.round(), Z: 0. } } else { Vector3 { X: along.round(), Y: b, Z: 0. } })?;
            }
        }
        for l in self.leaves.iter().filter(|l| l.seen != [0.; 2]) {
            let (a, b) = (l.at - self.size.0 / 2., l.at + self.size.0 / 2. + ASIDE * frame::app());
            self.swept = Some(self.swept.map_or((a, b, Instant::now()), |s| (s.0.min(a), s.1.max(b), Instant::now())));
        }
        let gone = |l: &Leaf| l.seen == [0.; 2] && on.is_none_or(|o| o.0 != l.key);
        for l in self.leaves.iter().filter(|l| gone(l)) {
            for v in &l.tabs {
                self.root.Children()?.Remove(v)?;
            }
        }
        self.leaves.retain(|l| !gone(l));
        Ok(busy)
    }

    /// Both pictures for another material, colour or size of the bar.
    fn draw(&mut self, look: &Look) -> Result<()> {
        for l in self.leaves.drain(..) {
            for v in &l.tabs {
                self.root.Children()?.Remove(v)?;
            }
        }
        let body = 44. * frame::app() - 4. * look.scale;
        self.brushes = [(DEEP - LESS, look.skin().back(), Some((ASIDE * frame::app(), DEEP))), (DEEP, look.skin().tab(), None)].into_iter().map(|(deep, paper, aside)| {
            let (px, w, h) = shape(body, deep, look.scale, &paper, aside);
            // both pictures have the same size, so that they lie at the same place
            self.size = (w as f32, (DEEP * look.scale).ceil() + (3. * look.scale).ceil());
            let mut all = vec![0u8; w as usize * self.size.1 as usize * 4];
            all[..(w * h * 4) as usize].copy_from_slice(&px);
            let (px, w, h) = turn(&all, w, self.size.1 as i32, native::edge());
            let s = self.cv.surface(w as f32, h as f32)?;
            self.cv.fill(&s, w, h, &px)?;
            self.cv.c.CreateSurfaceBrushWithSurface(&s)
        }).collect::<Result<_>>()?;
        self.made = Some(look.skin());
        Ok(())
    }
}
