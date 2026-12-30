//! Puts the pictures of a theme along the pieces of the bar. Each is drawn once, as two ends and what is between them, and then only
//! moved: so it stays with a piece while that grows, shrinks or parts. What lies on the edge is below the icons and their tabs: the
//! window of the app in front comes down through it, wherever that slides to.
use super::board::Board;
use super::bits::Bits;
use super::{ABOVE, Cover, GILT, HANG, Piece, Theme, fire::SPARK};
use crate::canvas::{Canvas, Look, PACE, soft, step};
use crate::{bar::here, hue, light, native};
use std::sync::atomic::Ordering::Relaxed;
use crate::taskbar::layout::{INSET, ROUND};
use windows::Foundation::TimeSpan;
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// What it is made for: the theme, the size of the bar, whether its pieces are round, whether there is glass, and its light.
pub type Made = (usize, (i32, i32), bool, bool, bool);

struct Layer {
    parts: [[SpriteVisual; 3]; 3], // of every piece: the middle, the left end and the right one
    ends: [[CompositionBrush; 2]; 2], // what the ends look like, and those of a small piece
    narrow: f32, // how wide that is
    wide: f32,
    from: f32,
    high: f32,
}

impl Layer {
    fn new(cv: &Canvas, to: &ContainerVisual, c: &Cover, p: Piece, long: i32, k: f32) -> Result<Self> {
        let h = ((p.high + ABOVE + 3.) * k).ceil() as i32;
        let wide = (c.wide * k).round();
        let brush = |b: &Board, turned: bool| -> Result<CompositionBrush> {
            let s = cv.surface(b.w as f32, b.h as f32)?;
            cv.fill(&s, b.w, b.h, &b.bytes(turned))?;
            let brush = cv.c.CreateSurfaceBrushWithSurface(&s)?;
            brush.SetStretch(CompositionStretch::None)?;
            brush.SetHorizontalAlignmentRatio(if turned { 1. } else { 0. })?;
            brush.SetVerticalAlignmentRatio(0.)?;
            brush.cast()
        };
        let draw = |w: i32, f: fn(&mut Board, &Piece), turn: f32, small: bool| {
            let mut b = Board::new(w, h, k, (0., ABOVE));
            f(&mut b, &Piece { turn, small, ..p });
            b
        };
        let middle = brush(&draw(long, c.middle, 1., false), false)?;
        let both = |small: bool| -> Result<[CompositionBrush; 2]> { Ok([brush(&draw(wide as i32, c.end, 0.4, small), false)?, brush(&draw(wide as i32, c.end, 2.6, small), true)?]) };
        let ends = [both(false)?, both(true)?];
        let one = || -> Result<[SpriteVisual; 3]> { Ok([cv.sprite(to, &middle, 0., 0.)?, cv.sprite(to, &ends[0][0], 0., 0.)?, cv.sprite(to, &ends[0][1], 0., 0.)?]) };
        Ok(Self { parts: [one()?, one()?, one()?], ends, narrow: 88. * k, wide, from: (c.from * k).round(), high: h as f32 })
    }

    fn put(&self, rects: &[(RECT, f32)], above: f32) -> Result<()> {
        for (i, [middle, left, right]) in self.parts.iter().enumerate() {
            let (r, seen) = rects.get(i).copied().unwrap_or_default();
            let (a, w) = (r.left as f32, (r.right - r.left) as f32);
            let end = self.wide.min((w / 2.).floor());
            let y = r.top as f32 - above;
            let look = &self.ends[(w < self.narrow) as usize];
            left.SetBrush(&look[0])?;
            right.SetBrush(&look[1])?;
            for (v, x, w) in [(middle, a + self.from, w - 2. * self.from), (left, a, end), (right, a + w - end, end)] {
                v.SetOffset(Vector3 { X: x, Y: y, Z: 0. })?;
                v.SetSize(Vector2 { X: w.max(0.), Y: if w > 0. { self.high } else { 0. } })?;
                v.SetOpacity(soft(seen))?;
            }
        }
        Ok(())
    }
}

/// How far what lies on the edge of a piece reaches above it, at most: as far as a piece stays away from the edge of the bar.
pub const LIFT: f32 = INSET;

/// The same on a piece of its own that is not one of the bar: the island and its card.
pub struct Trim {
    over: ContainerVisual,
    under: ContainerVisual,
    layers: Option<[Layer; 2]>,
    made: Option<(&'static str, (i32, i32), f32, bool)>, // the theme, the size, the scale and the light
    at: Option<(RECT, f32)>,
    above: f32,
    kept: f32, // see `Theme`
    calm: f32, // what that makes of it on the glass as it is
    glass: bool, // there is some: without it there is nothing to have a tone
}

impl Trim {
    /// `over` lies on top of the piece and is not cut to its shape, `under` lies on its glass.
    pub fn new(over: ContainerVisual, under: ContainerVisual) -> Self {
        Self { over, under, layers: None, made: None, at: None, above: 0., kept: 1., calm: 1., glass: true }
    }

    /// Takes over a theme, for a piece of at most this size, pixels.
    pub fn wear(&mut self, cv: &Canvas, theme: Option<&Theme>, (w, h): (i32, i32), k: f32, light: bool) -> Result<()> {
        let made = theme.map(|t| (t.key, (w, h), k, light));
        if self.made == made {
            return Ok(());
        }
        (self.layers, self.made, self.at, self.above) = (None, made, None, (ABOVE * k).round());
        self.over.Children()?.RemoveAll()?;
        self.under.Children()?.RemoveAll()?;
        if let Some(t) = theme {
            self.kept = t.kept;
            let p = Piece { high: h as f32 / k, round: ROUND, light, small: false, turn: 1., below: false };
            self.layers = Some([Layer::new(cv, &self.over, &t.over, p, w, k)?, Layer::new(cv, &self.under, &t.under, p, w, k)?]);
        }
        Ok(())
    }

    pub fn on_glass(&mut self, yes: bool) {
        self.glass = yes;
    }

    /// How many pixels above the piece are needed.
    pub fn lift(&self) -> i32 {
        self.made.map_or(0, |m| (LIFT * m.2).round() as i32)
    }

    /// Where the piece is now, and how much of what lies on it is seen.
    pub fn put(&mut self, r: RECT, seen: f32) -> Result<()> {
        let calm = if self.glass { hue::now().yields(self.kept) } else { 0. };
        if calm != self.calm {
            self.calm = calm;
            self.under.SetOpacity(calm)?;
        }
        if let Some(l) = self.layers.as_ref().filter(|_| self.at != Some((r, seen))) {
            l[0].put(&[(r, seen)], self.above)?;
            l[1].put(&[(r, 1.)], self.above)?;
            self.at = Some((r, seen));
        }
        Ok(())
    }
}

/// What goes on around it.
#[derive(Clone, Copy, PartialEq)]
pub struct Air {
    pub far: f32,    // how far what hangs there swings by itself, degrees
    pub pause: u64,  // and how often, seconds
    pub snow: bool,  // some lies on it
    pub night: bool, // its light is on
}

/// Whether it is dark outside at this hour (18.5 = half past six) of this month, about, on the northern half of the earth.
pub fn dark(hour: f32, month: u32) -> bool {
    let summer = ((month as f32 - 6.5) / 12. * std::f32::consts::TAU).cos();
    hour >= 18.3 + 1.1 * summer || hour < 6.3 - 1.1 * summer
}

const NIGHT: f32 = 0.5; // how bright its light is then, as a share of what a click gives

const LAMP: f32 = 22.; // the middle of what hangs, from where it is fixed

/// What hangs there, behind the widgets.
struct Hanging {
    v: SpriteVisual,
    n: f32,
    at: Option<(f32, f32)>,
    to: Option<(f32, f32)>,
    seen: f32,
    glow: SpriteVisual, // on it: at night, and brighter for a moment
    cap: SpriteVisual, // snow on it
    bits: Bits,
    over: bool, // the pointer is on it
}

pub struct Dress {
    pub over: ContainerVisual,
    pub under: ContainerVisual,
    layers: Vec<Layer>,
    hanging: Option<Hanging>,
    above: f32,
    k: f32,
    pub made: Made,
    air: Option<Air>,
    at: Vec<(RECT, f32)>, // the pieces, and how much of each is seen
    seen: f32,
    goal: f32,
    kept: f32, // see `Theme`
    calm: f32, // what that makes of it on the glass as it is
}

impl Dress {
    pub fn new(cv: &Canvas, t: &Theme, made: Made, look: &Look) -> Result<Self> {
        let (over, under) = (cv.c.CreateContainerVisual()?, cv.c.CreateContainerVisual()?);
        let (_, (w, h), round, glass, light) = made;
        let k = look.scale;
        let mut layers = vec![];
        if w > h {
            let (inset, bend) = if round { ((INSET * k).round() as i32, ROUND) } else { (0, 0.) };
            let p = Piece { high: (h - 2 * inset) as f32 / k, round: bend, light, small: false, turn: 1., below: t.turns && !round && native::edge() == (false, true) };
            layers.push(Layer::new(cv, &over, &t.over, p, w, k)?);
            if glass {
                layers.push(Layer::new(cv, &under, &t.under, p, w, k)?);
            }
        }
        let hanging = t.hangs.map(|draw| -> Result<Hanging> {
            let n = (HANG * k).round();
            let v = cv.picture(&over, &cv.upload(&draw(n as usize * 2))?, n)?;
            v.SetCenterPoint(Vector3 { X: n / 2., Y: 0., Z: 0. })?;
            v.SetBorderMode(CompositionBorderMode::Soft)?;
            v.SetOpacity(0.)?;
            // it goes with it
            let glow = cv.picture(&v.cast()?, &cv.upload(&super::glow(n as usize))?, n)?;
            glow.SetOffset(Vector3 { X: 0., Y: LAMP * k - n / 2., Z: 0. })?;
            glow.SetOpacity(0.)?;
            let cap = cv.picture(&v.cast()?, &cv.upload(&super::cap(n as usize * 2))?, n)?;
            cap.SetOpacity(0.)?;
            Ok(Hanging { v, n, at: None, to: None, seen: 0., glow, cap, bits: Bits::new(cv, &over)?, over: false })
        }).transpose()?;
        over.SetOpacity(0.)?;
        under.SetOpacity(0.)?;
        Ok(Self { over, under, layers, hanging, above: (ABOVE * k).round(), k, made, air: None, at: vec![], seen: 0., goal: 1., kept: t.kept, calm: 1. })
    }

    /// Where the thing that hangs is fixed, None = there is no room for it.
    pub fn hang(&mut self, to: Option<(f32, f32)>) {
        if let Some(h) = &mut self.hanging {
            h.to = to;
        }
    }

    /// Whether nothing of it is seen any more.
    pub fn gone(&self) -> bool {
        self.goal == 0. && self.seen == 0.
    }

    pub fn leave(&mut self) {
        self.goal = 0.;
    }

    /// One step. `rects`: the pieces as they are on the screen now. True while something moves.
    pub fn step(&mut self, rects: Vec<(RECT, f32)>, dt: f32) -> Result<bool> {
        let mut busy = false;
        if rects != self.at {
            for l in &self.layers {
                l.put(&rects, self.above)?;
            }
            if let Some((h, x)) = self.hanging.as_ref().and_then(|h| Some((h, h.to.or(h.at)?.0 as i32))) {
                rects.iter().map(|r| r.0).find(|r| r.left <= x && x < r.right).map_or(Ok(()), |r| h.bits.fence(r, self.made.1.0))?;
            }
            self.at = rects;
            busy = true;
        }
        // what belongs to the long bar waits until the pieces have met: it would lie over the gaps between them
        let early = !self.made.2 && self.seen == 0. && self.goal > 0. && here().inset.load(Relaxed) > 0;
        busy |= early;
        if self.seen != self.goal && !early {
            // what goes must not be seen following pieces that become one
            self.seen = step(self.seen, self.goal, if self.goal == 0. { 9. } else { 5. } * dt);
            self.over.SetOpacity(soft(self.seen))?;
            busy = true;
        }
        let calm = hue::now().yields(self.kept);
        if busy || calm != self.calm {
            self.calm = calm;
            self.under.SetOpacity(soft(self.seen) * calm)?;
        }
        if let Some(h) = &mut self.hanging {
            // where there is no room it goes, and comes back at the new place
            // at once: a new button is coming there
            let seen = if h.to.is_some() { step(h.seen, 1., 5. * dt) } else { step(h.seen, 0., 25. * dt) };
            if seen != h.seen {
                h.seen = seen;
                h.v.SetOpacity(soft(seen))?;
                busy = true;
            }
            if let Some(t) = h.to.filter(|_| h.at != h.to) {
                let near = 1. - (-22. * light::pace(dt) * PACE).exp();
                let go = |a: f32, b: f32| if (b - a).abs() < 0.3 { b } else { a + (b - a) * near };
                let (x, y) = h.at.filter(|_| h.seen > 0.3).map_or(t, |a| (go(a.0, t.0), go(a.1, t.1)));
                h.at = Some((x, y));
                h.v.SetOffset(Vector3 { X: (x - h.n / 2.).round(), Y: y.round(), Z: 0. })?;
                busy = true;
            }
            busy |= h.bits.step(dt)?;
        }
        Ok(busy)
    }

    /// The pointer is at a place of the bar, and its button has just gone down there or not.
    pub fn point(&mut self, p: Option<(f32, f32)>, click: bool) -> Result<()> {
        let k = self.k;
        let Some(h) = &mut self.hanging else { return Ok(()) };
        let on = p.zip(h.at).is_some_and(|((x, y), at)| h.seen == 1. && (x - at.0).abs() < 11. * k && y > at.1 + 9. * k);
        let came = on && !std::mem::replace(&mut h.over, on);
        h.over = on;
        if on && click { self.knock() } else if came { self.swing(5., 2.4) } else { Ok(()) }
    }

    /// How bright its light is by itself.
    fn base(&self) -> f32 {
        if self.air.is_some_and(|a| a.night) { NIGHT } else { 0. }
    }

    /// Something else goes on around it: its light comes or goes slowly, and so does the snow.
    pub fn air(&mut self, now: Air) -> Result<()> {
        let was = self.air.replace(now);
        let Some(h) = self.hanging.as_ref().filter(|_| was != Some(now)) else { return Ok(()) };
        for (v, to) in [(&h.glow, self.base()), (&h.cap, now.snow as u8 as f32)] {
            let a = self.over.Compositor()?.CreateScalarKeyFrameAnimation()?;
            a.InsertKeyFrame(1., to)?; // from what it is
            a.SetDuration(TimeSpan { Duration: 25_000_000 })?;
            v.StartAnimation(h!("Opacity"), &a)?;
        }
        Ok(())
    }

    /// Somebody pulls at it: it jerks, swings far, and its light flares up.
    pub fn knock(&mut self) -> Result<()> {
        if light::still() {
            return Ok(());
        }
        self.swing(17., 3.6)?;
        let (k, base) = (self.k, self.base());
        let Some(h) = &mut self.hanging else { return Ok(()) };
        let c = self.over.Compositor()?;
        let a = c.CreateVector3KeyFrameAnimation()?;
        for (t, x, y) in [(0., 1., 1.), (0.16, 1.07, 0.86), (0.42, 0.96, 1.07), (0.7, 1.02, 0.98), (1., 1., 1.)] {
            a.InsertKeyFrame(t, Vector3 { X: x, Y: y, Z: 1. })?;
        }
        a.SetDuration(TimeSpan { Duration: 5_200_000 })?;
        h.v.StartAnimation(h!("Scale"), &a)?;
        let a = c.CreateScalarKeyFrameAnimation()?;
        for (t, v) in [(0., base), (0.06, 1.), (0.22, 0.8), (0.32, 0.95), (0.6, base.max(0.4)), (1., base)] {
            a.InsertKeyFrame(t, v)?;
        }
        a.SetDuration(TimeSpan { Duration: 15_000_000 })?;
        h.glow.StartAnimation(h!("Opacity"), &a)?;
        if let Some((x, y)) = h.at {
            h.bits.throw(&SPARK, 14, (x, y + (LAMP - 2.) * k), 7. * k, k)?;
            h.bits.throw(&GILT, 8, (x, y + (LAMP - 5.) * k), 7. * k, k)?;
        }
        Ok(())
    }

    /// What hangs swings as far as the wind goes, and at night its light flickers up with it.
    pub fn stir(&self) -> Result<()> {
        if light::still() {
            return Ok(());
        }
        let (far, base) = (self.air.map_or(8., |a| a.far), self.base());
        if let Some(h) = self.hanging.as_ref().filter(|_| base > 0.) {
            let a = self.over.Compositor()?.CreateScalarKeyFrameAnimation()?;
            for (t, v) in [(0., base), (0.3, base * 1.5), (0.45, base * 1.2), (0.6, base * 1.45), (1., base)] {
                a.InsertKeyFrame(t, v)?;
            }
            a.SetDuration(TimeSpan { Duration: 45_000_000 })?;
            h.glow.StartAnimation(h!("Opacity"), &a)?;
        }
        self.swing(far, 3.6 + far * 0.1)
    }

    /// So many degrees at first, and to rest after so many seconds. Windows does that by itself: nothing here has to stay awake for it.
    fn swing(&self, far: f32, seconds: f32) -> Result<()> {
        let Some(h) = self.hanging.as_ref().filter(|_| !light::still()) else { return Ok(()) };
        let a = self.over.Compositor()?.CreateScalarKeyFrameAnimation()?;
        for k in 0..=24 {
            let t = k as f32 / 24.;
            a.InsertKeyFrame(t, 1.35 * far * (-3.4 * t).exp() * (t * 3. * std::f32::consts::TAU).sin() * (1. - t))?;
        }
        a.SetDuration(TimeSpan { Duration: (seconds * 1e7) as i64 })?;
        h.v.StartAnimation(h!("RotationAngleInDegrees"), &a)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_gets_dark_early_in_winter_and_late_in_summer() {
        assert!(dark(17.5, 12) && !dark(17.5, 6) && dark(20., 6) && dark(2., 6) && dark(7., 12) && !dark(7., 6) && !dark(12., 1));
    }
}
