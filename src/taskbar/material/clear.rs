//! Glass one can see the wallpaper through. The material of the taskbar is drawn by Explorer and cannot be made clearer, so the
//! desktop behind it is drawn once more on top: a little softer, bent and lit at the edges like a rounded pane.
use crate::canvas::{Canvas, Look, soft, step};
use crate::{desktop::{Behind, PAD}, hue::{self, Tint}, native};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::Vector2;

/// Everywhere on the glass: a trace of shade, and of white, a little more at the top of one that lies.
const SHADE: f32 = 0.05;
fn haze(wide: bool, down: f32) -> f32 {
    0.12 + if wide { 0.07 * (1. - down).powi(2) } else { 0. }
}

/// What the glass itself is made of, in the light and in the dark mode of Windows: blue, green, red, and how much of it hides the wallpaper.
const LIGHT: ([f32; 3], f32) = ([255., 255., 255.], 0.32);
const DARK: ([f32; 3], f32) = ([28., 23., 21.], 0.42);

/// One colour of the wallpaper seen through it.
fn through(p: [f32; 3], light: bool) -> [f32; 3] {
    let (own, much) = if light { LIGHT } else { DARK };
    let dim = hue::now().dim();
    std::array::from_fn(|c| (p[c] + (own[c] - p[c]) * much) * dim)
}

/// Whether it is so light at a place that what lies on it has to be dark.
pub fn pale(b: &Behind, r: RECT, light: bool) -> bool {
    let [b, g, r] = through(b.mean(r), light);
    0.11 * b + 0.59 * g + 0.3 * r > 140.
}

impl Behind {
    /// The desktop as it is seen through the glass.
    pub fn through(&self, light: bool) -> Self {
        let tone: Vec<[u8; 3]> = (0..=255u8).map(|v| through([v as f32; 3], light).map(|v| v.round() as u8)).collect();
        Self { w: self.w, h: self.h, px: self.px.iter().map(|p| std::array::from_fn(|c| tone[p[c] as usize][c])).collect() }
    }

    /// The middle of a pane, for the whole taskbar: what is seen of it while its edges move.
    pub fn clear(&self, tint: &Tint) -> Vec<u8> {
        let (w, h) = self.size();
        (0..w * h).flat_map(|i| {
            let down = (i / w) as f32 / h as f32;
            let white = haze(w >= h, down);
            let p = self.px[((i / w + PAD) * self.w + i % w + PAD) as usize].map(|v| {
                let v = v as f32 * (1. - SHADE);
                v + (255. - v) * white
            });
            let p = tint.wash(p, 0., if w >= h { down } else { 0. });
            [p[0] as u8, p[1] as u8, p[2] as u8, 255]
        }).collect()
    }

    /// Draws the pane `r` into a picture `w` pixels wide, whose origin is that of the taskbar. Premultiplied.
    pub fn pane(&self, px: &mut [u8], w: i32, r: RECT, radius: f32, scale: f32, tint: &Tint) {
        let (a, b) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        // a piece can be shrinking to nothing
        if a < 2. || b < 2. {
            return;
        }
        let round = radius.clamp(1., a.min(b) / 2.);
        for y in r.top.max(0)..r.bottom.min(px.len() as i32 / 4 / w) {
            for x in r.left.max(0)..r.right.min(w) {
                let (cx, cy) = ((x - r.left) as f32 + 0.5 - a / 2., (y - r.top) as f32 + 0.5 - b / 2.);
                let (qx, qy) = (cx.abs() - a / 2. + round, cy.abs() - b / 2. + round);
                // how far inside, in pixels, and the way out
                let e = round - (qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.));
                let cover = (e + 0.5).clamp(0., 1.);
                if cover <= 0. {
                    continue;
                }
                let (nx, ny) = if qx > 0. && qy > 0. {
                    let l = qx.hypot(qy).max(0.001);
                    (qx / l * cx.signum(), qy / l * cy.signum())
                } else if qx > qy {
                    (cx.signum(), 0.)
                } else {
                    (0., cy.signum())
                };
                let e = e.max(0.) / scale;
                let bend = 11.3 * scale * (1. - e / 17.3).max(0.).powf(2.2);
                // the light comes from the upper left; opposite of it some comes out again
                let side = -(nx * 0.55 + ny * 0.84);
                let (lit, low) = (side.max(0.), (-side).max(0.));
                let bell = |at: f32, wide: f32| (-((e - at) / wide).powi(2)).exp();
                let white = (bell(0.87, 0.8) * (0.13 + 0.32 * lit * lit + 0.14 * low * low) + (-e / 4.7).exp() * (0.12 * lit + 0.05 * low)).min(1.);
                let dark = 0.1 * bell(3., 1.6) + SHADE;
                let i = ((y * w + x) * 4) as usize;
                let haze = haze(a >= b, (y - r.top) as f32 / b);
                let own = std::array::from_fn(|c| {
                    // every colour is bent a little differently
                    let k = bend * (1. + (1. - c as f32) * 0.09);
                    let v = self.at(x as f32 - nx * k, y as f32 - ny * k, c) * (1. - dark);
                    v + (255. - v) * haze
                });
                // the light on its edge lies over the colour
                let own = tint.wash(own, (-e / 7.).exp(), if a >= b { (y - r.top) as f32 / b } else { 0. });
                for c in 0..3 {
                    px[i + c] = ((own[c] + (255. - own[c]) * white) * cover + px[i + c] as f32 * (1. - cover)) as u8;
                }
                px[i + 3] = (255. * cover + px[i + 3] as f32 * (1. - cover)).ceil() as u8;
            }
        }
    }
}

/// It on the screen: the glass itself, and its edges, which come when the pieces rest.
pub struct Clear {
    cv: Canvas,
    glass: [(SpriteVisual, CompositionRoundedRectangleGeometry); 3], // cut to its piece, moves with it
    rim: [(SpriteVisual, CompositionRoundedRectangleGeometry); 3], // the same with their edges, drawn once the pieces rest
    surfaces: Option<([CompositionDrawingSurface; 2], (i32, i32))>,
    pub fresh: bool, // there is another wallpaper, which is not drawn yet
    tint: Tint, // what is drawn has this colour
    drawn: Option<([RECT; 3], f32)>, // the edges: where and how round
    place: ([RECT; 3], f32), // the pieces as last seen, and since when
    since: Instant,
    edged: f32, // how much of the edges is seen
}

impl Clear {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let one = || -> Result<_> {
            let v = cv.c.CreateSpriteVisual()?;
            v.SetOpacity(0.)?;
            to.Children()?.InsertAtTop(&v)?;
            Ok((v.clone(), cv.cut(&v)?))
        };
        let glass = [one()?, one()?, one()?];
        let rim = [one()?, one()?, one()?];
        Ok(Self { cv: cv.clone(), glass, rim, surfaces: None, fresh: false, tint: Tint::default(), drawn: None, place: Default::default(), since: Instant::now(), edged: 0. })
    }

    /// The pieces of the bar changed, or their corners.
    pub fn open(&self, parts: &[RECT; 3], radius: f32) -> Result<()> {
        for ((_, shape), part) in self.glass.iter().zip(parts) {
            shape.SetOffset(Vector2 { X: part.left as f32, Y: part.top as f32 })?;
            shape.SetSize(Vector2 { X: (part.right - part.left) as f32, Y: (part.bottom - part.top) as f32 })?;
            shape.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
        }
        Ok(())
    }

    /// It is not used: nothing is kept.
    pub fn forget(&mut self) -> Result<()> {
        if self.surfaces.take().is_some() {
            self.drawn = None;
            for (v, _) in self.glass.iter().chain(&self.rim) {
                v.SetBrush(None)?;
            }
        }
        Ok(())
    }

    /// One step, on `b`. `seen`: how much there is of it, `stays`: it is not on its way out. True while there is something to do.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, b: &Behind, size: (i32, i32), (slots, bent): ([RECT; 3], f32), sides: [f32; 3], (seen, stays): (f32, bool), look: &Look, dt: f32) -> Result<bool> {
        if self.surfaces.as_ref().is_none_or(|s| s.1 != size) {
            let (w, h) = (size.0 as f32, size.1 as f32);
            let one = |all: &[&SpriteVisual]| -> Result<CompositionDrawingSurface> {
                let s = self.cv.surface(w, h)?;
                for v in all {
                    v.SetSize(Vector2 { X: w, Y: h })?;
                    v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)?;
                }
                Ok(s)
            };
            self.surfaces = Some(([one(&self.glass.each_ref().map(|c| &c.0))?, one(&self.rim.each_ref().map(|c| &c.0))?], size));
            self.fresh = true;
        }
        let Some(([clear, rim], _)) = &self.surfaces else { return Ok(false) };
        let tint = hue::now();
        // the edges are not taken away for another colour: they get it where they are
        let other = self.tint != tint && b.size() == size;
        if (self.fresh || other) && b.size() == size {
            self.cv.fill(clear, size.0, size.1, &b.clear(&tint))?;
            if std::mem::take(&mut self.fresh) {
                self.drawn = None;
            }
            self.tint = tint;
        }
        let edges = |slots: [RECT; 3], bent: f32| -> Result<()> {
            let mut px = vec![0u8; (size.0 * size.1 * 4) as usize];
            for r in whole(slots) {
                // the long bar ends at the edges of the screen: there its glass goes on, and only the free edge is lit
                let r = if bent < 0.5 { beyond(r, native::rest(look.at), native::screen()) } else { r };
                b.pane(&mut px, size.0, r, bent, look.scale, &tint);
            }
            self.cv.fill(rim, size.0, size.1, &px)
        };
        if let Some((slots, bent)) = self.drawn.filter(|_| other) {
            edges(slots, bent)?;
        }
        let place = (slots, bent);
        if self.place != place {
            (self.place, self.since) = (place, Instant::now());
        }
        if self.drawn != Some(place) {
            self.edged = 0.; // those of another place
            if stays && self.since.elapsed() > Duration::from_millis(40) {
                edges(slots, bent)?;
                for ((_, s), r) in self.rim.iter().zip(slots) {
                    s.SetOffset(Vector2 { X: r.left as f32, Y: r.top as f32 })?;
                    s.SetSize(Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 })?;
                }
                self.drawn = Some(place);
            }
        } else {
            self.edged = step(self.edged, 1., 6. * dt);
        }
        for (((v, _), (rim, _)), side) in self.glass.iter().zip(&self.rim).zip(sides) {
            v.SetOpacity(soft(seen) * soft(side))?;
            rim.SetOpacity(soft(seen) * soft(self.edged) * soft(side))?;
        }
        Ok(stays && (self.drawn != Some(place) || self.edged < 1.))
    }
}

/// Pieces that touch are one.
fn whole(slots: [RECT; 3]) -> Vec<RECT> {
    let mut out: Vec<RECT> = vec![];
    let mut slots = slots;
    slots.sort_by_key(|r| (r.left, r.top)); // the widgets are not always the first
    for r in slots.into_iter().filter(|r| r.right > r.left && r.bottom > r.top) {
        match out.last_mut() {
            Some(l) if l.right == r.left && l.top == r.top || l.bottom == r.top && l.left == r.left => (l.right, l.bottom) = (r.right, r.bottom),
            _ => out.push(r),
        }
    }
    out
}

/// A piece of the bar at `bar` on the screen `m`, drawn out where it meets the edge.
fn beyond(r: RECT, bar: RECT, m: RECT) -> RECT {
    let more = |meets: bool| if meets { PAD } else { 0 };
    RECT { left: r.left - more(bar.left <= m.left), top: r.top - more(bar.top <= m.top), right: r.right + more(bar.right >= m.right), bottom: r.bottom + more(bar.bottom >= m.bottom) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even(v: u8) -> Behind {
        Behind { w: 200 + 2 * PAD, h: 48 + 2 * PAD, px: vec![[v; 3]; ((200 + 2 * PAD) * (48 + 2 * PAD)) as usize] }
    }

    #[test]
    fn a_pane_stays_inside_its_place_and_is_clear_in_the_middle() {
        let mut px = vec![0u8; 200 * 48 * 4];
        even(60).pane(&mut px, 200, RECT { left: 20, top: 0, right: 180, bottom: 48 }, 14., 1., &Tint::default());
        let at = |x: usize, y: usize| &px[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4];
        assert_eq!((at(19, 24)[3], at(180, 24)[3], at(20, 0)[3]), (0, 0, 0), "outside, and its corner");
        assert_eq!(at(100, 24)[3], 255);
        assert!((60..100).contains(&at(100, 24)[0]) && at(100, 0)[0] > 110, "clear in the middle, bright at the rim");
        assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }

    #[test]
    fn the_edges_come_without_a_change_in_the_middle() {
        let mut px = vec![0u8; 200 * 48 * 4];
        even(60).pane(&mut px, 200, RECT { left: 0, top: 0, right: 200, bottom: 48 }, 14., 1., &Tint::default());
        let clear = even(60).clear(&Tint::default());
        assert_eq!(clear.len(), px.len());
        assert!((20..28).all(|y| px[(y * 200 + 100) * 4].abs_diff(clear[(y * 200 + 100) * 4]) <= 4));
    }

    #[test]
    fn a_pane_may_reach_beyond_the_taskbar() {
        let mut px = vec![0u8; 200 * 48 * 4];
        even(60).pane(&mut px, 200, RECT { left: -30, top: -5, right: 260, bottom: 60 }, 14., 1., &Tint::default());
        even(60).pane(&mut px, 200, RECT { left: 50, top: 0, right: 50, bottom: 48 }, 14., 1., &Tint::default());
    }

    #[test]
    fn the_long_bar_is_one_pane_and_goes_on_beyond_the_screen() {
        let r = |left, right| RECT { left, top: 0, right, bottom: 48 };
        assert_eq!(whole([r(0, 50), r(50, 150), r(150, 200)]), [r(0, 200)]);
        assert_eq!(whole([r(0, 50), r(60, 150), r(200, 200)]).len(), 2);
        assert_eq!(whole([r(150, 180), r(0, 150), r(180, 200)]), [r(0, 200)], "in any order");
        let (bar, screen) = (RECT { left: 0, top: 952, right: 200, bottom: 1000 }, RECT { left: 0, top: 0, right: 200, bottom: 1000 });
        assert_eq!(beyond(r(0, 200), bar, screen), RECT { left: -PAD, top: 0, right: 200 + PAD, bottom: 48 + PAD });
    }

    #[test]
    fn light_and_dark_can_be_told_apart_on_every_wallpaper_and_it_is_still_seen() {
        for v in (0..=255).step_by(15) {
            let (light, dark) = (even(v).through(true).bright(), even(v).through(false).bright());
            assert!(light - dark > 60., "{v}: {light} {dark}");
        }
        for light in [true, false] {
            assert!(even(255).through(light).bright() - even(0).through(light).bright() > 140.);
        }
    }

    #[test]
    fn text_goes_by_the_glass_it_is_on() {
        let r = RECT { left: 10, top: 5, right: 100, bottom: 40 };
        for v in (0..=255).step_by(5) {
            for light in [true, false] {
                let bright = even(v).through(light).bright();
                assert!((bright - 140.).abs() < 1. || pale(&even(v), r, light) == (bright > 140.), "{v} {light}");
            }
        }
        assert!(pale(&even(110), r, true) && !pale(&even(180), r, false), "each mode has its own text on what is neither light nor dark");
    }

    #[test]
    fn soft_keeps_the_brightness() {
        assert_eq!(even(90).soft(2).bright().round(), 90.);
    }
}
