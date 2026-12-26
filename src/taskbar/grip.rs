//! Six dots on the strip of taskbar that stays free behind the apps: a click there opens the tiles (`tiles`), or the menu of Windows.
use super::{layout::{self, APPS}, plan};
use crate::canvas::{Canvas, Look, color, step};
use crate::state::State;
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::Vector3;

#[derive(Default)]
pub struct Grip {
    dots: Vec<(SpriteVisual, f32, f32)>, // and how far from the middle
    lit: bool,
    at: (f32, f32),
    to: (f32, f32),
    room: i32, // that is free for them
    seen: f32,
    goal: f32,
    fresh: bool,
}

impl Grip {
    /// Where the dots are, in taskbar coordinates, with all that is free around them. None = there are none.
    pub fn dots(&self, look: &Look) -> Option<RECT> {
        if self.goal == 0. || !look.wide() {
            return None;
        }
        let ((x, y), half) = (self.to, self.room / 2); // up to the last button and not over it: that takes its own clicks
        let high = ((24. - layout::INSET) * look.scale) as i32;
        Some(RECT { left: x.ceil() as i32 - half, top: y as i32 - high, right: x as i32 + half + (4. * look.scale) as i32, bottom: y as i32 + high })
    }

    /// Takes over a new state of the taskbar. `width`: of the strip, `root`: where they are drawn.
    pub fn show(&mut self, f: &State, width: i32, look: &Look, cv: &Canvas, root: &ContainerVisual) -> Result<()> {
        let (wide, scale) = (look.wide(), look.scale);
        let g = self;
        let Some(all) = f.spans()[APPS].filter(|_| plan::now().parts) else {
            g.goal = 0.;
            return Ok(());
        };
        let gap = width.min(layout::behind(f, scale) as i32) - (3. * scale) as i32;
        let r = if wide { RECT { left: all.right, right: all.right + gap, ..all } } else { RECT { top: all.bottom, bottom: all.bottom + gap, ..all } };
        g.to = ((r.left + r.right) as f32 / 2. - f.bar.left as f32, (r.top + r.bottom) as f32 / 2. - f.bar.top as f32);
        g.room = gap;
        g.goal = 1.;
        if g.dots.is_empty() || g.lit != look.lit {
            for (v, ..) in g.dots.drain(..) {
                root.Children()?.Remove(&v)?;
            }
            let dot = cv.c.CreateColorBrushWithColor(if look.lit { color(120, 40, 44, 52) } else { color(130, 225, 228, 235) })?;
            let n = (2. * scale).round();
            g.dots = (0..6).map(|k| ((k % 2) as f32 - 0.5, (k / 2) as f32 - 1.)).map(|(i, j)| {
                let (i, j) = if wide { (i, j) } else { (j, i) };
                Ok((cv.sprite(root, &dot.cast()?, n, n)?, i * 5. * scale, j * 5. * scale))
            }).collect::<Result<_>>()?;
            (g.lit, g.fresh) = (look.lit, true);
        }
        if g.seen == 0. {
            g.at = g.to;
        }
        Ok(())
    }

    pub fn leave(&mut self) {
        self.goal = 0.;
    }

    /// One step. True while they move.
    pub fn step(&mut self, quick: f32) -> Result<bool> {
        let g = self;
        if !(g.fresh || g.at != g.to || g.seen != g.goal) {
            return Ok(false);
        }
        let near = 1. - (-22. * quick).exp();
        let go = |a: f32, b: f32| if (b - a).abs() < 0.3 { b } else { a + (b - a) * near };
        g.at = (go(g.at.0, g.to.0), go(g.at.1, g.to.1));
        g.seen = step(g.seen, g.goal, 5. * quick);
        g.fresh = false;
        for (v, x, y) in &g.dots {
            let s = v.Size()?;
            v.SetOffset(Vector3 { X: g.at.0 + x - s.X / 2., Y: g.at.1 + y - s.Y / 2., Z: 0. })?;
            v.SetOpacity(g.seen)?;
        }
        Ok(true)
    }
}
