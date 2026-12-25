//! The search box, when it is more than an icon. It is no icon that stands on the bar but a well sunk into it: the material draws the
//! well, the text in it is taken from the system's own as it is, and over it goes a magnifying glass of ours (`lens`).
use super::{Found, lens::Lens};
use crate::canvas::{Canvas, Look, color, inked, soft, step};
use crate::{desktop::Behind, skin::Skin, state::Side};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub struct Search {
    cv: Canvas,
    root: ContainerVisual,
    well: SpriteVisual,
    light: SpriteVisual, // while the pointer is on it
    shape: CompositionRoundedRectangleGeometry,
    tint: CompositionColorBrush,
    art: SpriteVisual,
    lens: Lens,
    side: Option<Side>,
    spot: Option<RECT>, // where the glass of Windows is
    made: Option<(Skin, bool, (i32, i32), usize)>, // what it is drawn for: the material, dark text, the size, the theme
    area: RECT, // on the screen
    at: (f32, f32),
    to: (f32, f32),
    seen: f32,
    goal: f32,
    over: f32,
    open: bool, // what it opens is there: it is lit all the time
    fresh: bool,
}

impl Search {
    pub fn new(cv: &Canvas, plates: &ContainerVisual) -> Result<Self> {
        let root = cv.group(plates)?;
        root.SetOpacity(0.)?;
        let tint = cv.c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let one = || cv.sprite(&root, &tint.cast()?, 0., 0.);
        let (well, light, art) = (one()?, one()?, one()?);
        light.SetOpacity(0.)?;
        let lens = Lens::new(cv, &root)?;
        Ok(Self { cv: cv.clone(), shape: cv.cut(&light)?, root, well, light, tint, art, lens, spot: None, side: None, made: None, area: RECT::default(), at: (0., 0.), to: (0., 0.), seen: 0., goal: 0., over: 0., open: false, fresh: false })
    }

    /// Takes over what the system shows. `area`: its button, None = there is no box.
    pub fn show(&mut self, area: Option<RECT>, found: &Found, look: &Look, behind: Option<&Behind>) -> Result<()> {
        let side = found.text.as_ref();
        self.open = found.open;
        self.goal = if area.is_some() && (side.is_some() || self.side.is_some()) { 1. } else { 0. };
        let Some(area) = area else { return Ok(()) };
        let r = look.local(area);
        (self.area, self.to) = (area, ((r.left + r.right) as f32 / 2., (r.top + r.bottom) as f32 / 2.));
        let Some(s) = side.or(self.side.as_ref()) else { return Ok(()) };
        let size = (s.rect.right - s.rect.left, s.rect.bottom - s.rect.top);
        let skin = look.skin();
        let dark = behind.filter(|_| skin.local()).map_or(look.light, |b| b.shaded(s.rect, 0.2));
        let made = Some((skin, dark, size, look.config.theme));
        let new = side.is_some() && self.side.as_ref() != side || found.lens.is_some() && self.spot != found.lens;
        if !new && self.made == made {
            return Ok(());
        }
        let picture = |v: &SpriteVisual, px: &[u8]| -> Result<()> {
            let surface = self.cv.surface(size.0 as f32, size.1 as f32)?;
            self.cv.fill(&surface, size.0, size.1, px)?;
            v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&surface)?)
        };
        picture(&self.art, &inked(s, dark))?;
        self.spot = found.lens.or(self.spot);
        let (w, full) = (size.0 as usize, |i: &usize| s.ink[*i] > 60 || s.color[*i * 4 + 3] > 60);
        let ends = (0..s.ink.len()).filter(full).map(|i| (i % w) as f32).fold((f32::MAX, 0f32), |e, x| (e.0.min(x), e.1.max(x)));
        self.lens.show(self.spot.map(|r| [r.left, r.top, r.right, r.bottom].map(|v| v as f32)), &self.art.Brush()?, if ends.0 < ends.1 { ends } else { (0., 0.) }, (size.0 as f32, size.1 as f32), dark, look.config.theme())?;
        if self.made != made {
            picture(&self.well, &skin.well(size, look.scale))?;
            let s = Vector2 { X: size.0 as f32, Y: size.1 as f32 };
            for v in [&self.well, &self.light, &self.art] {
                v.SetSize(s)?;
            }
            self.shape.SetSize(s)?;
            self.shape.SetCornerRadius(Vector2 { X: s.Y.min(s.X) / 2., Y: s.Y.min(s.X) / 2. })?;
            self.tint.SetColor(if look.light { color(70, 255, 255, 255) } else { color(20, 255, 255, 255) })?;
        }
        (self.made, self.fresh) = (made, true);
        if let Some(s) = side {
            self.side = Some(s.clone());
        }
        Ok(())
    }

    /// One step. True while it moves, comes or goes.
    pub fn step(&mut self, p: Option<POINT>, quick: f32, swift: f32) -> Result<bool> {
        let r = self.area;
        let over = self.goal > 0. && p.is_some_and(|p| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom);
        let wide = self.made.as_ref().map_or(0, |m| m.2.0);
        let along = p.filter(|_| over).map(|p| (p.x - r.left) as f32 - ((r.right - r.left) - wide) as f32 / 2.);
        let busy = self.lens.step(along, self.open && self.goal > 0., swift)?;
        let over = step(self.over, if over || self.open && self.goal > 0. { 1. } else { 0. }, 14. * swift);
        if self.over != over {
            self.over = over;
            self.light.SetOpacity(soft(over))?;
            self.fresh = true;
        }
        if self.seen != self.goal {
            if self.seen == 0. {
                self.at = self.to;
            }
            self.seen = step(self.seen, self.goal, 5. * quick);
            self.root.SetOpacity(soft(self.seen))?;
            self.fresh = true;
        }
        if !std::mem::take(&mut self.fresh) && self.at == self.to {
            return Ok(busy);
        }
        let near = 1. - (-22. * quick).exp();
        let go = |a: f32, z: f32| if (z - a).abs() < 0.3 { z } else { a + (z - a) * near };
        self.at = (go(self.at.0, self.to.0), go(self.at.1, self.to.1));
        if let Some((.., (w, h), _)) = self.made {
            self.root.SetOffset(Vector3 { X: (self.at.0 - w as f32 / 2.).round(), Y: (self.at.1 - h as f32 / 2.).round(), Z: 0. })?;
        }
        Ok(true)
    }
}
