//! The shadow of windows on the desktop that `native` shows in place of a frame. It is the one that is seen right beside that (`shadow`), so
//! that nobody can tell where the one ends and the other begins.
use crate::canvas::{Canvas, Look, ends};
use crate::{bar::here, shadow::Shades};
use std::sync::atomic::Ordering::Relaxed;
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub struct Shaded {
    cv: Canvas,
    parts: [SpriteVisual; 2],
    shades: Shades,
    fresh: bool, // they are not drawn yet
    at: [Option<(RECT, u8)>; 3],
}

impl Shaded {
    /// Below all that is in `to`.
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let one = || -> Result<_> {
            let v = cv.c.CreateSpriteVisual()?;
            v.SetOpacity(0.)?;
            to.Children()?.InsertAtBottom(&v)?;
            Ok(v)
        };
        Ok(Self { cv: cv.clone(), parts: [one()?, one()?], shades: Shades::default(), fresh: false, at: [None; 3] })
    }

    pub fn told(&mut self, s: Shades) {
        (self.shades, self.fresh) = (s, true);
    }

    /// `at`: where the desktop is shown, and how much of it is seen.
    pub fn show(&mut self, at: [Option<(RECT, u8)>; 3], look: &Look) -> Result<()> {
        if self.at == at && !self.fresh {
            return Ok(());
        }
        let wide = look.wide();
        for (i, v) in self.parts.iter().enumerate() {
            let at = at[i * 2];
            // towards the middle of the bar: at the other side there may be the edge of the screen
            let place = at.map_or(0, |(r, _)| {
                let (a, b) = ends(&r, wide);
                if a + b < ends(&look.local(look.at), wide).1 { b + 1 } else { a - 4 }
            });
            here().beside[i].store(place, Relaxed);
            let Some((r, seen)) = at.filter(|_| !self.shades[i].is_empty()) else {
                v.SetOpacity(0.)?;
                continue;
            };
            if self.fresh || self.at[i * 2].is_none_or(|o| o.0 != r) {
                self.draw(v, i, r, wide)?;
            }
            v.SetOpacity(seen as f32 / 255.)?;
        }
        (self.at, self.fresh) = (at, false);
        Ok(())
    }

    fn draw(&self, v: &SpriteVisual, i: usize, r: RECT, wide: bool) -> Result<()> {
        let (a, b) = ends(&r, !wide);
        let n = (b - a).max(1);
        let (w, h) = if wide { (1, n) } else { (n, 1) };
        let shade = &self.shades[i];
        let px: Vec<u8> = (a..a + n).flat_map(|k| [0, 0, 0, (255f32 * shade[(k.max(0) as usize).min(shade.len() - 1)]).round() as u8]).collect();
        let s = self.cv.surface(w as f32, h as f32)?;
        self.cv.fill(&s, w, h, &px)?;
        let brush = self.cv.c.CreateSurfaceBrushWithSurface(&s)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        v.SetBrush(&brush)?;
        v.SetOffset(Vector3 { X: r.left as f32, Y: r.top as f32, Z: 0. })?;
        v.SetSize(Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 })
    }
}
