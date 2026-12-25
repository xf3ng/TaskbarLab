//! What the widgets and the tray show, on glass: the pictures and texts come from the system's own taskbar, which is hidden
//! below. Clicks go through to it.
use crate::canvas::{Canvas, Look, color, ends, inked, soft, step};
use crate::{config::MILK, desktop::Behind, frame, items::widgets::{self, Widgets}, state::{Side, State}};
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// What one side of the bar shows.
pub struct Art {
    cv: Canvas,
    to: ContainerVisual,
    glows: bool, // what could not be seen on this ground gets a light behind it
    shown: Option<Shown>,
}

struct Shown {
    v: SpriteVisual,
    surface: CompositionDrawingSurface,
    side: Side,
    lit: bool, // drawn for something light
}

impl Art {
    pub fn new(cv: &Canvas, to: &ContainerVisual, glows: bool) -> Self {
        Self { cv: cv.clone(), to: to.clone(), glows, shown: None }
    }

    pub fn show(&mut self, side: Option<&Side>, look: &Look, behind: Option<&Behind>) -> Result<()> {
        // while the glass goes the text stays as it was
        let was = self.shown.as_ref().filter(|_| look.config.glass == 0).map(|a| a.lit);
        let lit = was.unwrap_or_else(|| side.zip(behind).is_some_and(|(s, b)| if look.config.glass == MILK { look.light } else { b.pale(s.rect) }));
        let old = self.shown.take();
        let Some(side) = side else {
            if let Some(o) = old {
                self.to.Children()?.Remove(&o.v)?;
            }
            return Ok(());
        };
        if let Some(o) = old {
            if o.side == *side && o.lit == lit {
                self.shown = Some(o);
                return Ok(());
            }
            let size = |s: &Side| (s.rect.right - s.rect.left, s.rect.bottom - s.rect.top);
            if size(&o.side) == size(side) {
                self.shown = Some(Shown { side: side.clone(), lit, ..o });
                return self.engrave();
            }
            self.to.Children()?.Remove(&o.v)?;
        }
        let (w, h) = ((side.rect.right - side.rect.left) as f32, (side.rect.bottom - side.rect.top) as f32);
        let surface = self.cv.surface(w, h)?;
        let v = self.cv.sprite(&self.to, &self.cv.c.CreateSurfaceBrushWithSurface(&surface)?.cast()?, w, h)?;
        self.shown = Some(Shown { v, surface, side: side.clone(), lit });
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
    widgets: Widgets,
    tray: Art,
    spot: Spot,
    pub ready: bool, // what they show is known
}

impl Content {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let root = cv.group(to)?;
        root.SetOpacity(0.)?;
        let ink = cv.c.CreateColorBrushWithColor(color(46, 255, 255, 255))?;
        let v = cv.sprite(&root, &ink.cast()?, 0., 0.)?;
        v.SetOpacity(0.)?;
        let spot = Spot { all: vec![], shape: cv.cut(&v)?, v, ink, at: None, seen: 0. };
        Ok(Self { widgets: Widgets::new(cv, &root), tray: Art::new(cv, &root, true), root, spot, ready: false })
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
        self.widgets.show(sides[0].as_ref(), look, behind)?;
        self.tray.show(sides[1].as_ref(), look, behind)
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

#[cfg(test)]
mod tests {
    use super::*;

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
}
