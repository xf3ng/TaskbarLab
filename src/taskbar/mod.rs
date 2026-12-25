//! The taskbar without its icons, from the bottom up:
//!
//!   layout    the long bar or its three pieces, and the way from one to the other
//!   material  the taskbar's own, or glass: clear, or milky (`milk`)
//!   content   what the widgets and the tray show, when glass covers the system's own
pub mod content;
pub mod layout;
pub mod material;
pub mod milk;

use crate::canvas::{Canvas, Look, PACE, color, ends, step};
use crate::{config::MILK, desktop::Behind, frame::{self, Colors}, state::State};
use layout::APPS;
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// The background of the whole bar as a picture, shown where the apps are.
struct Ground {
    shape: CompositionRoundedRectangleGeometry,
    surface: CompositionDrawingSurface,
    size: (i32, i32),
}

/// A soft line in the colour of the bar along the hard edge of every piece.
struct Edge {
    shapes: [(CompositionRoundedRectangleGeometry, CompositionSpriteShape); 3],
    stops: Vec<CompositionColorGradientStop>,
}

/// Six dots on the strip of taskbar that stays free for its own menu.
struct Grip {
    dots: Vec<(SpriteVisual, f32, f32)>, // and how far from the middle
    lit: bool,
    at: (f32, f32),
    to: (f32, f32),
    seen: f32,
    goal: f32,
    fresh: bool,
}

pub struct Strip {
    cv: Canvas,
    root: ContainerVisual,
    skin: ContainerVisual, // all that stands in for the system's row
    pub tint: ContainerVisual, // between the glass and what is on it, for a theme
    colors: Colors,
    ground: Option<Ground>,
    edge: Option<Edge>,
    span: (i32, i32),  // of the bar that the icons need, with a little more at both ends
    read: Vec<RECT>,   // the open parts when the colours were last read
    slots: [RECT; 3],  // of the bar as they are now, in taskbar coordinates
    bent: f32,         // the radius of their corners
    unrest: [f32; 3],  // how much they move
    material: material::Material,
    content: content::Content,
    grip: Grip,
}

impl Strip {
    pub fn new(cv: &Canvas, root: &ContainerVisual, skin: &ContainerVisual) -> Result<Self> {
        let (glass, tint) = (cv.group(skin)?, cv.group(skin)?);
        Ok(Self {
            cv: cv.clone(), root: root.clone(), skin: skin.clone(), tint, colors: Colors::default(), ground: None, edge: None, span: (0, 0), read: vec![], slots: Default::default(), bent: 0., unrest: [0.; 3],
            material: material::Material::new(cv, &glass)?,
            content: content::Content::new(cv, skin)?,
            grip: Grip { dots: vec![], lit: false, at: (0., 0.), to: (0., 0.), seen: 0., goal: 0., fresh: false },
        })
    }

    pub fn slots(&self) -> &[RECT; 3] {
        &self.slots
    }

    /// The pieces as they are seen now: capsules, what the bar is cut into, or all of it.
    pub fn pieces(&self, look: &Look) -> Vec<RECT> {
        self.material.caps(look).unwrap_or_else(|| if look.config.trim { self.slots.iter().filter(|r| r.right > r.left).copied().collect() } else { vec![look.local(look.at)] })
    }

    // ---------------------------------------------------------------- what it is made of

    pub fn behind(&mut self, b: Behind) {
        self.material.behind(b);
    }

    /// What is behind this very taskbar.
    pub fn wallpaper(&self) -> Option<&Behind> {
        let b = self.material.behind.as_ref()?;
        self.ground.as_ref().is_some_and(|g| g.size == b.size()).then_some(b)
    }

    /// Whether glass lies over all of the bar, with everything on it.
    pub fn covers(&self) -> bool {
        self.material.covers() && self.content.ready
    }

    /// Whether there is glass, and whether it is bright.
    pub fn glass(&self, look: &Look) -> (bool, bool) {
        match &self.material.behind {
            // on milk everything goes by the colours of Windows, whatever the wallpaper is
            Some(_) if look.config.glass == MILK && !look.labels && self.content.ready => (true, look.light),
            Some(b) if look.config.glass > 0 && !look.labels && self.content.ready => (true, b.bright() > 140.),
            _ => (false, look.light),
        }
    }

    /// The plain background at `x` along the bar, near its upper (0) or lower (1) edge. Trimmed parts show the desktop: what lies between two open places
    /// is made of both.
    fn base(&self, row: usize, x: f32, look: &Look) -> [f32; 3] {
        let g = &self.colors.ground[row];
        if g.len() < 2 {
            return if look.light { [225.; 3] } else { [32.; 3] };
        }
        let parts: &[RECT] = if self.read.is_empty() { &self.slots } else { &self.read };
        let wide = look.wide();
        let edge = 24. * look.scale;
        let at = |x: f32| -> [f32; 3] {
            let k = x.max(0.) / frame::STEP as f32;
            let i = (k as usize).min(g.len() - 2);
            std::array::from_fn(|c| g[i][c] as f32 + (g[i + 1][c] as f32 - g[i][c] as f32) * (k - i as f32).clamp(0., 1.))
        };
        // what can be read of every open part, and the nearest on both sides of `x`
        let known = parts.iter().map(|o| ends(o, wide)).filter(|(a, b)| b > a).map(|(a, b)| (a as f32 + edge, (b as f32 - edge).max(a as f32 + edge)));
        let (mut left, mut right) = (None::<f32>, None::<f32>);
        for (a, b) in known {
            if x >= a && x <= b {
                return at(x);
            }
            if b < x {
                left = Some(left.map_or(b, |l| l.max(b)));
            } else {
                right = Some(right.map_or(a, |r| r.min(a)));
            }
        }
        match (left, right) {
            (Some(l), Some(r)) => { let (p, q, k) = (at(l), at(r), (x - l) / (r - l).max(1.)); std::array::from_fn(|c| p[c] + (q[c] - p[c]) * k) }
            (Some(v), None) | (None, Some(v)) => at(v),
            (None, None) => at(x),
        }
    }

    /// New colours of the bar. Something of ours `covers` a stretch of it: there it is taken for what it is on both sides.
    pub fn colors(&mut self, mut now: Colors, covers: Option<(f32, f32)>, look: &Look) -> Result<()> {
        if let Some((a, b)) = covers {
            // beyond the piece of the apps there is the desktop
            let ((from, to), edge) = (ends(&self.slots[APPS], look.wide()), 24. * look.scale);
            let (left, right) = (a > from as f32 + edge, b < to as f32 - edge);
            for (row, old) in now.ground.iter_mut().zip(&self.colors.ground) {
                bridge(row, old, a / frame::STEP as f32 - 0.5, b / frame::STEP as f32 + 0.5, left, right);
            }
        }
        // below glass there is nothing to be read: what was known there counts on
        if self.material.seen > 0. {
            for (a, b) in self.slots.iter().map(|r| ends(r, look.wide())).filter(|(a, b)| b > a) {
                for (new, old) in now.ground.iter_mut().zip(&self.colors.ground) {
                    for i in (a / frame::STEP).max(0) as usize..((b / frame::STEP + 2) as usize).min(new.len()).min(old.len()) {
                        new[i] = old[i];
                    }
                }
            }
        }
        let old = std::mem::replace(&mut self.colors, now);
        let read = std::mem::replace(&mut self.read, self.slots.to_vec());
        self.calm(look);
        // the material of the bar trembles a little all the time
        if old.near(&self.colors) && read == self.read {
            self.colors = old;
            return Ok(());
        }
        self.recolor(look)
    }

    /// Takes the middle of the neighbours for every colour: a focus ring or a flash reaches the edge too.
    fn calm(&mut self, look: &Look) {
        let edge = (16. * look.scale) as i32;
        for row in 0..2 {
            let old = self.colors.ground[row].clone();
            for r in &self.read {
                let (a, b) = ends(r, look.wide());
                let (a, b) = (((a + edge) / frame::STEP + 1) as usize, ((b - edge).max(0) / frame::STEP) as usize);
                for i in a..b.min(old.len()) {
                    let near = &old[i.saturating_sub(4).max(a)..(i + 5).min(b).min(old.len())];
                    let mut order: Vec<_> = near.to_vec();
                    order.sort_by_key(|c| c.iter().map(|v| *v as u32).sum::<u32>());
                    self.colors.ground[row][i] = order[order.len() / 2];
                }
            }
        }
    }

    /// Paints the ground and the edges in the colours of the bar.
    fn recolor(&mut self, look: &Look) -> Result<()> {
        let wide = look.wide();
        if let Some(e) = &self.edge {
            let n = e.stops.len() as f32 - 1.;
            let long = ends(&look.at, wide).1 - ends(&look.at, wide).0;
            for (i, s) in e.stops.iter().enumerate() {
                let g = self.base(0, long as f32 * i as f32 / n, look);
                s.SetColor(color(255, g[2] as u8, g[1] as u8, g[0] as u8))?;
            }
        }
        let Some(g) = &self.ground else { return Ok(()) };
        let (w, h) = g.size;
        let (long, thick) = if wide { (w, h) } else { (h, w) };
        let rows: [Vec<[f32; 3]>; 2] = std::array::from_fn(|r| (0..long).map(|x| self.base(r, x as f32, look)).collect());
        let mut px = vec![0u8; (w * h * 4) as usize];
        // it fades out beside the icons
        let ((from, to), scale) = (self.span, look.scale);
        let share = |a: usize| if to <= from { 1. } else { ((a as i32 - from) as f32 / (6. * scale)).min((to - a as i32) as f32 / (14. * scale)).clamp(0., 1.) };
        // a little noise: the steps between colours that close are seen as stripes otherwise
        let mut seed = 99u32;
        for a in 0..long as usize {
            let share = share(a);
            for b in 0..thick as usize {
                let k = b as f32 / (thick - 1).max(1) as f32;
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = (seed >> 24) as f32 / 256.;
                let i = if wide { b * w as usize + a } else { a * w as usize + b } * 4;
                for c in 0..3 {
                    px[i + c] = ((rows[0][a][c] + (rows[1][a][c] - rows[0][a][c]) * k + noise) * share) as u8;
                }
                px[i + 3] = (255. * share) as u8;
            }
        }
        self.cv.fill(&g.surface, w, h, &px)
    }

    // ---------------------------------------------------------------- its shape

    /// The pieces of the bar changed, or their corners.
    pub fn open(&mut self, slots: [RECT; 3], radius: f32, unrest: [f32; 3], look: &Look) -> Result<()> {
        (self.slots, self.bent, self.unrest) = (slots, radius, unrest);
        self.material.open(&slots, radius, unrest, look)?;
        // the line lies half outside of what is left of the taskbar, which has hard corners
        let t = 2.4 * look.scale;
        if let Some(e) = &self.edge {
            let bare = 1. - self.material.seen; // glass has an edge of its own
            for (((g, s), r), unrest) in e.shapes.iter().zip(&slots).zip(unrest) {
                let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
                // the plain bar has no edges of ours
                let on = w > 2. * t && h > 2. * t && radius > 0.5;
                // on the way the bar itself is a picture ahead of the line, which would be left behind alone
                s.SetStrokeThickness(if on { t * (1. - unrest / 90.).max(0.) * bare } else { 0. })?;
                g.SetOffset(Vector2 { X: r.left as f32 + t / 2., Y: r.top as f32 + t / 2. })?;
                g.SetSize(Vector2 { X: (w - t).max(0.), Y: (h - t).max(0.) })?;
                g.SetCornerRadius(Vector2 { X: (radius - t / 2.).max(0.), Y: (radius - t / 2.).max(0.) })?;
            }
        }
        if let Some(g) = &self.ground {
            // the outermost rows stay free: the colours are read there
            // and it only lies below the icons: where there is nothing to hide the taskbar itself is the best picture of it
            let (r, wide) = (slots[APPS], look.wide());
            let (a, b) = (ends(&r, wide), self.span);
            let own = (a.0 - b.0).abs() < 3 && (a.1 - b.1).abs() < 3 || b.1 <= b.0;
            let (from, to) = if own { a } else { (a.0.max(b.0), a.1.min(b.1)) };
            let r = if wide { RECT { left: from, right: to, ..r } } else { RECT { top: from, bottom: to, ..r } };
            let radius = if own || a.0 > b.0 || a.1 < b.1 { radius } else { 0. };
            let rim = frame::rim(look.scale) as f32 + 1.;
            // a piece ends where the marks of Windows are: at that side nothing stays free, and the colours are read at the other one
            let (first, last) = if look.config.trim { if frame::marks_last(wide) { (rim, 0.) } else { (0., rim) } } else { (rim, rim) };
            let ((x0, x1), (y0, y1)) = if wide { ((0., 0.), (first, last)) } else { ((first, last), (0., 0.)) };
            g.shape.SetOffset(Vector2 { X: r.left as f32 + x0, Y: r.top as f32 + y0 })?;
            // below glass there is nothing left to hide, and it would look out at the edges
            let there = if self.material.seen == 1. { 0. } else { 1. };
            g.shape.SetSize(Vector2 { X: ((r.right - r.left) as f32 - x0 - x1).max(0.) * there, Y: ((r.bottom - r.top) as f32 - y0 - y1).max(0.) })?;
            let round = if look.config.trim { radius } else { (radius - rim * 0.6).max(0.) };
            g.shape.SetCornerRadius(Vector2 { X: round, Y: round })?;
        }
        Ok(())
    }

    /// Makes the ground and the edges for a bar of this size.
    fn build(&mut self, bar: RECT) -> Result<()> {
        let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
        if self.ground.as_ref().is_some_and(|g| g.size == (w, h)) {
            return Ok(());
        }
        let c = self.cv.c.clone();
        let (fw, fh) = (w as f32, h as f32);
        let surface = self.cv.surface(fw, fh)?;
        let v = c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: fw, Y: fh })?;
        v.SetBrush(&c.CreateSurfaceBrushWithSurface(&surface)?)?;
        let shape = self.cv.cut(&v)?;
        self.skin.Children()?.InsertAtBottom(&v)?;
        self.ground = Some(Ground { shape, surface, size: (w, h) });

        let v = c.CreateShapeVisual()?;
        v.SetSize(Vector2 { X: fw, Y: fh })?;
        let g = c.CreateLinearGradientBrush()?;
        g.SetMappingMode(CompositionMappingMode::Absolute)?;
        g.SetStartPoint(Vector2::default())?;
        g.SetEndPoint(if w > h { Vector2 { X: fw, Y: 0. } } else { Vector2 { X: 0., Y: fh } })?;
        let stops = (0..=64).map(|i| {
            let s = c.CreateColorGradientStopWithOffsetAndColor(i as f32 / 64., color(0, 0, 0, 0))?;
            g.ColorStops()?.Append(&s)?;
            Ok(s)
        }).collect::<Result<Vec<_>>>()?;
        let one = || -> Result<_> {
            let r = c.CreateRoundedRectangleGeometry()?;
            let s = c.CreateSpriteShapeWithGeometry(&r)?;
            s.SetStrokeBrush(&g)?;
            s.SetStrokeThickness(0.)?;
            v.Shapes()?.Append(&s)?;
            Ok((r, s))
        };
        let shapes = [one()?, one()?, one()?];
        // under the icons: one that jumps reaches over it
        self.root.Children()?.InsertAbove(&v, &self.skin)?;
        self.edge = Some(Edge { shapes, stops });
        Ok(())
    }

    // ---------------------------------------------------------------- what is on it

    /// Whether there is all that glass has to show, for this state.
    pub fn read(&mut self, f: &State, look: &Look) -> Result<()> {
        self.build(f.bar)?;
        self.content.show(f, look, self.material.behind.as_ref())
    }

    /// Takes over a new state of the taskbar. `grip`: how wide its strip is. `anew`: the light has changed.
    pub fn show(&mut self, f: &State, grip: i32, anew: bool, look: &Look) -> Result<()> {
        let (wide, scale) = (look.wide(), look.scale);
        self.material.group(milk::Groups::of(f, scale));
        self.hold(f, grip, look)?;
        let span = f.spans()[APPS].map_or((0, 0), |r| {
            let ((a, b), from) = (ends(&r, wide), if wide { f.bar.left } else { f.bar.top });
            (a - from - (6. * scale) as i32, b - from + (20. * scale) as i32 + layout::behind(f, scale).0 as i32)
        });
        if anew || span != self.span {
            self.span = span;
            self.recolor(look)?;
        }
        Ok(())
    }

    /// The grip.
    fn hold(&mut self, f: &State, width: i32, look: &Look) -> Result<()> {
        let (wide, scale) = (look.wide(), look.scale);
        let g = &mut self.grip;
        let Some(all) = f.spans()[APPS].filter(|_| look.config.trim) else {
            g.goal = 0.;
            return Ok(());
        };
        let (tail, strip) = layout::behind(f, scale);
        let (tail, gap) = (tail as i32, width.min(strip as i32) - (3. * scale) as i32);
        let r = if wide { RECT { left: all.right + tail, right: all.right + tail + gap, ..all } } else { RECT { top: all.bottom + tail, bottom: all.bottom + tail + gap, ..all } };
        g.to = ((r.left + r.right) as f32 / 2. - f.bar.left as f32, (r.top + r.bottom) as f32 / 2. - f.bar.top as f32);
        g.goal = 1.;
        if g.dots.is_empty() || g.lit != look.lit {
            for (v, ..) in g.dots.drain(..) {
                self.root.Children()?.Remove(&v)?;
            }
            let dot = self.cv.c.CreateColorBrushWithColor(if look.lit { color(120, 40, 44, 52) } else { color(130, 225, 228, 235) })?;
            let n = (2. * scale).round();
            g.dots = (0..6).map(|k| ((k % 2) as f32 - 0.5, (k / 2) as f32 - 1.)).map(|(i, j)| {
                let (i, j) = if wide { (i, j) } else { (j, i) };
                Ok((self.cv.sprite(&self.root, &dot.cast()?, n, n)?, i * 5. * scale, j * 5. * scale))
            }).collect::<Result<_>>()?;
            (g.lit, g.fresh) = (look.lit, true);
        }
        if g.seen == 0. {
            g.at = g.to;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- moving

    pub fn leave(&mut self) {
        self.grip.goal = 0.;
    }

    /// One step of everything that moves. True while something does.
    pub fn step(&mut self, p: Option<POINT>, look: &Look, dt: f32) -> Result<bool> {
        let was = self.material.seen;
        let mut busy = match &self.ground {
            Some(g) => self.material.step(look, g.size, self.slots, self.bent, dt)?,
            None => false,
        };
        if was != self.material.seen {
            self.content.root.SetOpacity(crate::canvas::soft(self.material.seen))?;
            self.open(self.slots, self.bent, self.unrest, look)?;
        }
        busy |= self.content.point(p, look, dt)?;
        let quick = dt * PACE;

        let g = &mut self.grip;
        if g.fresh || g.at != g.to || g.seen != g.goal {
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
            busy = true;
        }
        Ok(busy)
    }
}

/// Fills the stretch from `a` to `b` of a row with what is beside it, as far as that can be used, else with what was there before.
fn bridge(row: &mut [[u8; 3]], old: &[[u8; 3]], a: f32, b: f32, left: bool, right: bool) {
    if row.len() < 2 {
        return;
    }
    let (from, to) = ((a.floor().max(0.) as usize).min(row.len() - 1), (b.ceil().max(0.) as usize).min(row.len() - 1));
    let (p, q) = (row[from], row[to]);
    for i in from..=to {
        let k = (i - from) as f32 / (to - from).max(1) as f32;
        row[i] = match (left, right) {
            (true, true) => std::array::from_fn(|c| (p[c] as f32 + (q[c] as f32 - p[c] as f32) * k) as u8),
            (true, false) => p,
            (false, true) => q,
            _ => old.get(i).copied().unwrap_or(row[i]),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_covered_takes_the_colour_beside_it_but_never_that_of_the_desktop() {
        let row = [[200; 3], [200; 3], [250; 3], [250; 3], [100; 3], [0; 3]]; // the bar, a tab, the bar, the desktop
        let run = |b, left, right| { let mut r = row; bridge(&mut r, &[[9; 3]; 6], 1.2, b, left, right); r.map(|c| c[0]) };
        assert_eq!(run(3.6, true, true)[1..5], [200, 166, 133, 100]);
        assert_eq!(run(4.6, true, false), [200; 6]);
        assert_eq!(run(4.6, false, false)[1..], [9; 5]);
    }
}
