//! Glass one can see the wallpaper through. The material of the taskbar is drawn by Explorer and cannot be made clearer, so the
//! desktop behind it is drawn once more on top: a little softer, bent and lit at the edges like a rounded pane.
use crate::canvas::{Canvas, Look, soft, step};
use super::milk::{Groups, Milk};
use crate::{config::MILK, desktop::{Behind, PAD}, native};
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

impl Behind {
    /// The middle of a pane, for the whole taskbar: what is seen of it while its edges move.
    pub fn clear(&self) -> Vec<u8> {
        let (w, h) = self.size();
        (0..w * h).flat_map(|i| {
            let white = haze(w >= h, (i / w) as f32 / h as f32);
            let p = self.px[((i / w + PAD) * self.w + i % w + PAD) as usize].map(|v| {
                let v = v as f32 * (1. - SHADE);
                (v + (255. - v) * white) as u8
            });
            [p[0], p[1], p[2], 255]
        }).collect()
    }

    /// Draws the pane `r` into a picture `w` pixels wide, whose origin is that of the taskbar. Premultiplied.
    pub fn pane(&self, px: &mut [u8], w: i32, r: RECT, radius: f32, scale: f32) {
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
                let white = (haze(a >= b, (y - r.top) as f32 / b) + bell(0.87, 0.8) * (0.13 + 0.32 * lit * lit + 0.14 * low * low) + (-e / 4.7).exp() * (0.12 * lit + 0.05 * low)).min(1.);
                let dark = 0.1 * bell(3., 1.6) + SHADE;
                let i = ((y * w + x) * 4) as usize;
                for c in 0..3 {
                    // every colour is bent a little differently
                    let k = bend * (1. + (1. - c as f32) * 0.09);
                    let v = self.at(x as f32 - nx * k, y as f32 - ny * k, c) * (1. - dark);
                    px[i + c] = ((v + (255. - v) * white) * cover + px[i + c] as f32 * (1. - cover)) as u8;
                }
                px[i + 3] = (255. * cover + px[i + 3] as f32 * (1. - cover)).ceil() as u8;
            }
        }
    }
}

/// The glass of the taskbar on the screen, below everything else.
pub struct Material {
    cv: Canvas,
    root: ContainerVisual,
    clear: [(SpriteVisual, CompositionRoundedRectangleGeometry); 3], // cut to its piece, moves with it
    rim: SpriteVisual, // the same with their edges, drawn once the pieces rest
    surfaces: Option<([CompositionDrawingSurface; 2], (i32, i32))>,
    pub behind: Option<Behind>,
    pub taken: u32, // how often that has changed
    fresh: bool,    // it is not drawn yet
    milk: Option<Milk>, // above the clear one
    milky: f32,     // how much of it is seen
    groups: Groups, // what lies together on it
    drawn: Option<([RECT; 3], f32)>, // the edges: where and how round
    place: ([RECT; 3], f32), // the pieces as last seen, and since when
    since: Instant,
    pub seen: f32, // 0..1
    edged: f32,    // how much of the edges is seen
    stays: bool,   // it is not on its way out
    hold: f32,     // seconds until it goes: the taskbar below gets its own shape first
}

impl Material {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let layer = || -> Result<SpriteVisual> {
            let v = cv.c.CreateSpriteVisual()?;
            v.SetOpacity(0.)?;
            to.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let one = || layer().and_then(|v| cv.cut(&v).map(|s| (v, s)));
        let clear = [one()?, one()?, one()?];
        Ok(Self { cv: cv.clone(), root: to.clone(), clear, rim: layer()?, surfaces: None, behind: None, taken: 0, fresh: false, milk: None, milky: 0., groups: Groups::default(), drawn: None, place: Default::default(), since: Instant::now(), seen: 0., edged: 0., stays: false, hold: 0. })
    }

    /// What is behind the taskbar now.
    pub fn behind(&mut self, b: Behind) {
        self.behind = Some(b);
        self.fresh = true;
        self.taken += 1;
    }

    /// Whether nothing below it is to be seen.
    pub fn covers(&self) -> bool {
        self.seen == 1. && self.stays
    }

    /// The capsules of milk, when that is what is seen.
    pub fn caps(&self, look: &Look) -> Option<Vec<RECT>> {
        self.milk.as_ref().map(|m| m.shown(look)).filter(|c| look.glass && look.config.glass == MILK && !c.is_empty())
    }

    /// What lies together now.
    pub fn group(&mut self, g: Groups) {
        self.groups = g;
    }

    /// The pieces of the bar changed, or their corners.
    pub fn open(&self, slots: &[RECT; 3], radius: f32, unrest: [f32; 3], look: &Look) -> Result<()> {
        let mut parts = [RECT::default(); 3];
        for ((((_, shape), r), unrest), part) in self.clear.iter().zip(slots).zip(unrest).zip(&mut parts) {
            // the taskbar can be a picture ahead. What is too wide lies on the very wallpaper it shows, and is not seen
            let more = 1 + (unrest * 0.02).min(60. * look.scale) as i32;
            let (dx, dy) = if r.right <= r.left || r.bottom <= r.top { (0, 0) } else if look.wide() { (more, 0) } else { (0, more) };
            *part = RECT { left: r.left - dx, top: r.top - dy, right: r.right + dx, bottom: r.bottom + dy };
            shape.SetOffset(Vector2 { X: part.left as f32, Y: part.top as f32 })?;
            shape.SetSize(Vector2 { X: (part.right - part.left) as f32, Y: (part.bottom - part.top) as f32 })?;
            shape.SetCornerRadius(Vector2 { X: radius, Y: radius })?;
        }
        self.milk.as_ref().map_or(Ok(()), |m| m.open(&parts, radius))
    }

    /// One step: it comes and goes, and gets its edges when the pieces rest. True while there is something to do.
    pub fn step(&mut self, look: &Look, size: (i32, i32), slots: [RECT; 3], bent: f32, dt: f32) -> Result<bool> {
        // what is behind another size of the taskbar has to be taken first
        let goal = if look.glass && self.behind.as_ref().is_some_and(|b| b.size() == size) { 1. } else { 0. };
        let milky = (look.config.glass == MILK) as u8 as f32;
        let before = self.milky;
        // glass that goes stays the glass it was
        self.milky = if goal == 0. && self.seen > 0. { self.milky } else if self.seen == 0. { milky } else { step(self.milky, milky, 4. * dt) };
        self.stays = goal > 0.;
        self.hold = if self.stays { 0.1 } else { self.hold - dt };
        if self.stays || self.hold <= 0. || !look.config.trim {
            self.seen = step(self.seen, goal, 4.5 * dt);
        }
        let mut busy = self.seen != goal || self.milky != before;
        if goal == 0. && self.seen == 0. || self.milky == 0. {
            if let Some(m) = self.milk.take() {
                self.root.Children()?.Remove(&m.root)?;
            }
        }
        if goal == 0. && self.seen == 0. || self.milky == 1. {
            // not used: nothing is kept
            if self.surfaces.take().is_some() {
                self.drawn = None;
                for v in self.clear.iter().map(|c| &c.0).chain([&self.rim]) {
                    v.SetBrush(None)?;
                }
            }
        }
        if goal == 0. && self.seen == 0. {
            if look.config.glass == 0 {
                self.behind = None;
            }
            return Ok(busy);
        }
        if self.milky > 0. && self.behind.as_ref().is_some_and(|b| b.size() == size) {
            if self.milk.is_none() {
                self.milk = Some(Milk::new(&self.cv, &self.root)?);
                self.open(&slots, bent, [0.; 3], look)?;
            }
            if let (Some(m), Some(b)) = (&mut self.milk, &self.behind) {
                m.draw(b, self.taken, look)?;
                busy |= m.step(&self.groups, look, dt)?;
                m.root.SetOpacity(soft(self.seen) * soft(self.milky))?;
            }
        }
        if self.milky < 1. {
            busy |= self.pane(look, size, slots, bent, goal, dt)?;
        }
        Ok(busy)
    }

    /// The same for clear glass.
    fn pane(&mut self, look: &Look, size: (i32, i32), slots: [RECT; 3], bent: f32, goal: f32, dt: f32) -> Result<bool> {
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
            self.surfaces = Some(([one(&self.clear.each_ref().map(|c| &c.0))?, one(&[&self.rim])?], size));
            self.fresh = true;
        }
        let (Some(b), Some(([clear, rim], _))) = (&self.behind, &self.surfaces) else { return Ok(false) };
        if self.fresh && b.size() == size {
            self.fresh = false;
            self.cv.fill(clear, size.0, size.1, &b.clear())?;
            self.drawn = None;
        }
        let place = (slots, bent);
        if self.place != place {
            (self.place, self.since) = (place, Instant::now());
        }
        if self.drawn != Some(place) {
            self.edged = 0.; // those of another place
            if goal > 0. && self.since.elapsed() > Duration::from_millis(40) {
                let mut px = vec![0u8; (size.0 * size.1 * 4) as usize];
                for r in whole(slots) {
                    // the long bar ends at the edges of the screen: there its glass goes on, and only the free edge is lit
                    let r = if bent < 0.5 { beyond(r, native::rest(look.at), native::screen()) } else { r };
                    b.pane(&mut px, size.0, r, bent, look.scale);
                }
                self.cv.fill(rim, size.0, size.1, &px)?;
                self.drawn = Some(place);
            }
        } else {
            self.edged = step(self.edged, 1., 6. * dt);
        }
        for (v, _) in &self.clear {
            v.SetOpacity(soft(self.seen))?;
        }
        self.rim.SetOpacity(soft(self.seen) * soft(self.edged))?;
        Ok(goal > 0. && (self.drawn != Some(place) || self.edged < 1.))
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
        even(60).pane(&mut px, 200, RECT { left: 20, top: 0, right: 180, bottom: 48 }, 14., 1.);
        let at = |x: usize, y: usize| &px[(y * 200 + x) * 4..(y * 200 + x) * 4 + 4];
        assert_eq!((at(19, 24)[3], at(180, 24)[3], at(20, 0)[3]), (0, 0, 0), "outside, and its corner");
        assert_eq!(at(100, 24)[3], 255);
        assert!((60..100).contains(&at(100, 24)[0]) && at(100, 0)[0] > 110, "clear in the middle, bright at the rim");
        assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }

    #[test]
    fn the_edges_come_without_a_change_in_the_middle() {
        let mut px = vec![0u8; 200 * 48 * 4];
        even(60).pane(&mut px, 200, RECT { left: 0, top: 0, right: 200, bottom: 48 }, 14., 1.);
        let clear = even(60).clear();
        assert_eq!(clear.len(), px.len());
        assert!((20..28).all(|y| px[(y * 200 + 100) * 4].abs_diff(clear[(y * 200 + 100) * 4]) <= 4));
    }

    #[test]
    fn a_pane_may_reach_beyond_the_taskbar() {
        let mut px = vec![0u8; 200 * 48 * 4];
        even(60).pane(&mut px, 200, RECT { left: -30, top: -5, right: 260, bottom: 60 }, 14., 1.);
        even(60).pane(&mut px, 200, RECT { left: 50, top: 0, right: 50, bottom: 48 }, 14., 1.);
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
    fn soft_keeps_the_brightness() {
        assert_eq!(even(90).soft(2).bright().round(), 90.);
    }
}
