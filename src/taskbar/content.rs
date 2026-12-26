//! What the widgets and the tray show, on glass: the pictures and texts come from the system's own taskbar, which is hidden
//! below. Clicks go through to it.
use crate::canvas::{Canvas, Look, color, ends, inked, soft, step};
use crate::{desktop::Behind, frame, items::widgets::{self, Widgets}, state::{Side, State}};
use super::{material, plan::{self, Sides}};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// What one side of the bar shows.
pub struct Art {
    cv: Canvas,
    to: ContainerVisual,
    glows: bool, // what could not be seen on this ground gets a light behind it
    free: bool, // it lies on the wallpaper itself
    shown: Option<Shown>,
}

struct Shown {
    v: SpriteVisual,
    surface: CompositionDrawingSurface,
    side: Side,
    lit: bool, // drawn for something light
    rough: f32, // how restless it is below
}

impl Art {
    pub fn new(cv: &Canvas, to: &ContainerVisual, glows: bool, free: bool) -> Self {
        Self { cv: cv.clone(), to: to.clone(), glows, free, shown: None }
    }

    pub fn show(&mut self, side: Option<&Side>, look: &Look, behind: Option<&Behind>) -> Result<()> {
        // while the glass goes the text stays as it was
        let was = self.shown.as_ref().filter(|_| look.config.glass == 0 && !self.free).map(|a| a.lit);
        let lit = was.unwrap_or_else(|| side.zip(behind).is_some_and(|(s, b)| if self.free { b.pale(s.rect) } else { material::pale(b, s.rect, look) }));
        let rough = side.zip(behind).filter(|_| self.free).map_or(0., |(s, b)| (b.rough(s.rect) * 10.).round() / 10.);
        let old = self.shown.take();
        let Some(side) = side else {
            if let Some(o) = old {
                self.to.Children()?.Remove(&o.v)?;
            }
            return Ok(());
        };
        if let Some(o) = old {
            if o.side == *side && o.lit == lit && o.rough == rough {
                self.shown = Some(o);
                return Ok(());
            }
            let size = |s: &Side| (s.rect.right - s.rect.left, s.rect.bottom - s.rect.top);
            if size(&o.side) == size(side) {
                self.shown = Some(Shown { side: side.clone(), lit, rough, ..o });
                return self.engrave();
            }
            self.to.Children()?.Remove(&o.v)?;
        }
        let (w, h) = ((side.rect.right - side.rect.left) as f32, (side.rect.bottom - side.rect.top) as f32);
        let surface = self.cv.surface(w, h)?;
        let v = self.cv.sprite(&self.to, &self.cv.c.CreateSurfaceBrushWithSurface(&surface)?.cast()?, w, h)?;
        self.shown = Some(Shown { v, surface, side: side.clone(), lit, rough });
        self.engrave()
    }

    /// Draws it, the text in what can be read here.
    fn engrave(&self) -> Result<()> {
        let Some(a) = &self.shown else { return Ok(()) };
        let r = a.side.rect;
        a.v.SetOffset(Vector3 { X: r.left as f32, Y: r.top as f32, Z: 0. })?;
        let mut px = inked(&a.side, a.lit);
        if self.glows {
            glow(&mut px, (r.right - r.left) as usize, a.lit, (2.4 * frame::dpi()) as usize);
        }
        if self.free {
            let w = (r.right - r.left) as usize;
            halo(&mut px, w, a.lit, (1.7 * frame::dpi()).ceil() as usize, (1.7, 0.62));
            // on something restless that is not enough: a wide and faint ground below all of it
            if a.rough > 0. {
                halo(&mut px, w, a.lit, (5. * frame::dpi()) as usize, (3.2, 0.66 * a.rough));
            }
        }
        self.cv.fill(&a.surface, r.right - r.left, r.bottom - r.top, &px)
    }
}

/// The button under the pointer.
struct Spot {
    all: Vec<RECT>, // on the screen
    v: SpriteVisual,
    ink: CompositionColorBrush,
    shape: CompositionRoundedRectangleGeometry,
    at: Option<RECT>,
    seen: f32,
}

pub struct Content {
    pub root: ContainerVisual,
    cv: Canvas,
    widgets: (ContainerVisual, Widgets),
    tray: (ContainerVisual, Art),
    free: Option<Free>,
    spot: Spot,
    pub ready: bool, // what they show is known
}

/// The same on the wallpaper, where there is no glass below it.
struct Free {
    widgets: (ContainerVisual, Widgets),
    tray: (ContainerVisual, Art),
}

impl Content {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let root = cv.group(to)?;
        let (left, right) = (cv.group(&root)?, cv.group(&root)?);
        left.SetOpacity(0.)?;
        right.SetOpacity(0.)?;
        let ink = cv.c.CreateColorBrushWithColor(color(46, 255, 255, 255))?;
        let v = cv.sprite(&root, &ink.cast()?, 0., 0.)?;
        v.SetOpacity(0.)?;
        let spot = Spot { all: vec![], shape: cv.cut(&v)?, v, ink, at: None, seen: 0. };
        Ok(Self { cv: cv.clone(), widgets: (left.clone(), Widgets::new(cv, &left, false)), tray: (right.clone(), Art::new(cv, &right, true, false)), free: None, root, spot, ready: false })
    }

    /// Takes over what they show now.
    pub fn show(&mut self, f: &State, look: &Look, behind: Option<&Behind>) -> Result<()> {
        self.ready = f.sides.is_some();
        // the small ones, network and volume, are one button
        let wide = look.wide();
        let small = |r: &RECT| { let (a, b) = ends(r, wide); (b - a) as f32 / frame::dpi() };
        let mut all: Vec<RECT> = widgets::places(f).collect();
        let mut joins = false;
        for r in f.tray.iter().map(|b| b.rect).filter(|r| small(r) > 14.) {
            let tiny = small(&r) < 28.;
            match all.last_mut() {
                Some(l) if tiny && joins => *l = RECT { left: l.left.min(r.left), top: l.top.min(r.top), right: l.right.max(r.right), bottom: l.bottom.max(r.bottom) },
                _ => all.push(r),
            }
            joins = tiny;
        }
        self.spot.all = all;
        let Some(sides) = &f.sides else { return Ok(()) };
        self.widgets.1.show(sides[0].as_ref(), look, behind)?;
        self.tray.1.show(sides[1].as_ref(), look, behind)?;
        if plan::now().sides == Sides::Pointer {
            if self.free.is_none() {
                let (left, right) = (self.cv.group(&self.root)?, self.cv.group(&self.root)?);
                left.SetOpacity(0.)?;
                right.SetOpacity(0.)?;
                self.free = Some(Free { widgets: (left.clone(), Widgets::new(&self.cv, &left, true)), tray: (right.clone(), Art::new(&self.cv, &right, true, true)) });
            }
            if let Some(f) = &mut self.free {
                f.widgets.1.show(sides[0].as_ref(), look, behind)?;
                f.tray.1.show(sides[1].as_ref(), look, behind)?;
            }
        }
        Ok(())
    }

    /// How much of the frame of each piece is seen: without it the other one of the two is. In a frame of Windows it shows that itself, so ours
    /// comes with the `glass`.
    pub fn sides(&mut self, s: [f32; 3], glass: f32) -> Result<()> {
        self.widgets.0.SetOpacity(soft(s[0]) * soft(glass))?;
        self.tray.0.SetOpacity(soft(s[2]) * soft(glass))?;
        if let Some(f) = &self.free {
            f.widgets.0.SetOpacity(lead(s[0]))?;
            f.tray.0.SetOpacity(lead(s[2]))?;
        }
        if s == [1.; 3] && let Some(f) = self.free.take() {
            self.root.Children()?.Remove(&f.widgets.0)?;
            self.root.Children()?.Remove(&f.tray.0)?;
        }
        Ok(())
    }

    /// Lights up what is under the pointer. True while it changes.
    pub fn point(&mut self, p: Option<POINT>, look: &Look, dt: f32) -> Result<bool> {
        let margin = (4. * look.scale) as i32;
        let s = &mut self.spot;
        let over = p.filter(|_| look.glass).and_then(|p| s.all.iter().find(|r| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)).copied();
        if let Some(r) = over.filter(|r| s.at != Some(*r)) {
            let r = look.local(r);
            let r = if look.wide() { RECT { top: r.top + margin, bottom: r.bottom - margin, ..r } } else { RECT { left: r.left + margin, right: r.right - margin, ..r } };
            s.v.SetOffset(Vector3 { X: r.left as f32, Y: r.top as f32, Z: 0. })?;
            let size = Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 };
            s.v.SetSize(size)?;
            s.shape.SetSize(size)?;
            s.shape.SetCornerRadius(Vector2 { X: 7. * look.scale, Y: 7. * look.scale })?;
            s.ink.SetColor(look.skin().hover())?;
            s.at = over;
        }
        let goal = if over.is_some() { 1. } else { 0. };
        if s.seen == goal {
            return Ok(false);
        }
        s.seen = step(s.seen, goal, 14. * dt);
        s.v.SetOpacity(soft(s.seen))?;
        if s.seen == 0. {
            s.at = None;
        }
        Ok(true)
    }
}

/// A soft shade around everything, or light around what is dark: whatever the wallpaper is, a thin letter can be told from it. `r`: how far it
/// reaches, `gain` and `most`: how strong it gets.
fn halo(px: &mut [u8], w: usize, lit: bool, r: usize, (gain, most): (f32, f32)) {
    let mut there: Vec<f32> = px.chunks_exact(4).map(|p| p[3] as f32 / 255.).collect();
    let h = there.len() / w.max(1);
    for (dx, dy) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
        there = (0..w * h).map(|i| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let at = |k: i32| there[((y + k * dy).clamp(0, h as i32 - 1) * w as i32 + (x + k * dx).clamp(0, w as i32 - 1)) as usize];
            (-(r as i32)..=r as i32).map(at).sum::<f32>() / (2 * r + 1) as f32
        }).collect();
    }
    let tone = if lit { 250. } else { 8. };
    for (p, v) in px.chunks_exact_mut(4).zip(there) {
        let a = (v * gain).min(most) * (1. - p[3] as f32 / 255.);
        for (c, p) in p.iter_mut().enumerate() {
            *p = (*p as f32 + a * if c == 3 { 255. } else { tone }).min(255.) as u8;
        }
    }
}

/// Icons stay as they are, also a black one on something dark: that gets a soft light behind it, or a shadow the other way round.
fn glow(px: &mut [u8], w: usize, lit: bool, r: usize) {
    let mut there: Vec<f32> = px.chunks_exact(4).map(|p| {
        let (hi, lo) = (p[..3].iter().max().unwrap(), p[..3].iter().min().unwrap());
        // text has got its colour already and is never on this side
        (p[3] > 150 && hi - lo < 30 && if lit { *lo > 215 } else { *hi < 75 }) as u8 as f32
    }).collect();
    if there.iter().all(|v| *v == 0.) {
        return;
    }
    let h = there.len() / w;
    for (dx, dy) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
        there = (0..w * h).map(|i| {
            let (x, y) = ((i % w) as i32, (i / w) as i32);
            let at = |k: i32| there[((y + k * dy).clamp(0, h as i32 - 1) * w as i32 + (x + k * dx).clamp(0, w as i32 - 1)) as usize];
            (-(r as i32)..=r as i32).map(at).sum::<f32>() / (2 * r + 1) as f32
        }).collect();
    }
    let tone = if lit { 40. } else { 240. };
    for (p, v) in px.chunks_exact_mut(4).zip(there) {
        let a = (v * 1.5).min(0.7) * (1. - p[3] as f32 / 255.);
        for (c, p) in p.iter_mut().enumerate() {
            *p = (*p as f32 + a * if c == 3 { 255. } else { tone }) as u8;
        }
    }
}

/// How much is seen of what lies on the wallpaper while its frame is seen that much: it is there before the other one has gone, or both together would
/// be darker for a moment.
fn lead(frame: f32) -> f32 {
    (2. * (1. - soft(frame))).min(1.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_on_the_wallpaper_gets_a_shade_around_it() {
        // a thin white stroke
        let mut px: Vec<u8> = (0..40 * 40).flat_map(|i| if i % 40 == 20 { [255; 4] } else { [0; 4] }).collect();
        halo(&mut px, 40, false, 3, (1.7, 0.62));
        let at = |x: usize| px[(20 * 40 + x) * 4..(20 * 40 + x) * 4 + 4].to_vec();
        assert_eq!((at(20), at(2)), (vec![255; 4], vec![0; 4]));
        assert!(at(21)[3] > 50 && at(21)[0] < 20 && at(21)[3] > at(24)[3], "dark, and softer further out: {:?} {:?}", at(21), at(24));
        assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }

    #[test]
    fn a_black_icon_on_something_dark_gets_a_light_behind_it_and_stays_black() {
        let picture = || (0..40 * 40).flat_map(|i| if (16..24).contains(&(i % 40)) && (16..24).contains(&(i / 40)) { [0, 0, 0, 255] } else { [0; 4] }).collect::<Vec<u8>>();
        let mut px = picture();
        glow(&mut px, 40, false, 2);
        let at = |x: usize| &px[(20 * 40 + x) * 4..(20 * 40 + x) * 4 + 4];
        assert_eq!((at(20), at(2)), (&[0, 0, 0, 255][..], &[0; 4][..]));
        assert!(at(14)[0] > 40 && at(14)[0] <= at(14)[3]);
        let mut px = picture();
        glow(&mut px, 40, true, 2);
        assert_eq!(px, picture(), "on something light it needs none");
    }

    #[test]
    fn what_is_written_does_not_get_dark_when_a_frame_comes_or_goes() {
        for k in 0..=20 {
            let s = k as f32 / 20.;
            let (ours, theirs) = (lead(s), soft(s));
            assert!(ours + (1. - ours) * theirs >= 0.87, "{s}");
        }
        assert_eq!((lead(0.), lead(1.)), (1., 0.));
    }
}
