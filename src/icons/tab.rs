//! The tab of the app in front: a piece of the window's own surface that reaches down into the taskbar and holds its icon, like the
//! tabs in Explorer. There is one, and it slides from app to app. It hangs at the edge of the bar that faces the screen.
use crate::canvas::{Canvas, Look, soft, step};
use crate::{frame, native, skin::{Paper, Skin}};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub const DEEP: f32 = 43.4; // how far it reaches into the bar

pub struct Tab {
    cv: Canvas,
    v: SpriteVisual,
    made: Option<Skin>, // what it is drawn for
    size: (f32, f32), // along the bar and into it
    edge: (bool, bool), // where the bar is, see `native::edge`
    at: f32, // its middle along the bar
    seen: f32,
    swept: Option<(f32, f32, Instant)>, // where it has been a moment ago
}

impl Tab {
    /// Below all that is in `to`.
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let v = cv.c.CreateSpriteVisual()?;
        v.SetOpacity(0.)?;
        to.Children()?.InsertAtBottom(&v)?;
        Ok(Self { cv: cv.clone(), v, made: None, size: (0., 0.), edge: native::edge(), at: 0., seen: 0., swept: None })
    }

    /// The stretch of the bar that is covered, or was until just now: its colours are not to be seen there.
    pub fn covers(&self) -> Option<(f32, f32)> {
        self.swept.map(|(a, b, _)| (a, b))
    }

    /// One step on the way to the app in front, whose middle is at `to`. True while it moves.
    pub fn step(&mut self, to: Option<f32>, look: &Look, quick: f32) -> Result<bool> {
        if to.is_none() && self.seen == 0. {
            if self.swept.is_some_and(|s| s.2.elapsed() > Duration::from_millis(1200)) {
                self.swept = None;
            }
            return Ok(false);
        }
        if self.made != Some(look.skin()) {
            self.draw(look)?;
        }
        let was = (self.at, self.seen);
        if let Some(to) = to {
            // the first one opens where it belongs
            let d = to - self.at;
            self.at = if self.seen == 0. || d.abs() < 0.3 { to } else { self.at + d * (1. - (-26. * quick).exp()) };
        }
        self.seen = step(self.seen, if to.is_some() { 1. } else { 0. }, 12. * quick);
        let half = self.size.0 / 2.;
        let old = self.swept.filter(|s| was != (self.at, self.seen) || s.2.elapsed() < Duration::from_millis(1200));
        let since = if was == (self.at, self.seen) { old.map_or_else(Instant::now, |s| s.2) } else { Instant::now() };
        self.swept = Some((old.map_or(f32::MAX, |s| s.0).min(self.at - half), old.map_or(f32::MIN, |s| s.1).max(self.at + half), since));
        if was == (self.at, self.seen) {
            return Ok(false);
        }
        let deep = if look.wide() { look.at.bottom - look.at.top } else { look.at.right - look.at.left } as f32;
        let (a, b) = ((self.at - half).round(), if self.edge.1 { deep - self.size.1 } else { 0. });
        let (x, y) = if look.wide() { (a, b) } else { (b, a) };
        self.v.SetOffset(Vector3 { X: x, Y: y, Z: 0. })?;
        self.v.SetOpacity(soft(self.seen))?;
        Ok(true)
    }

    fn draw(&mut self, look: &Look) -> Result<()> {
        let (px, w, h) = shape(44. * frame::app() - 4. * look.scale, DEEP, look.scale, look.skin().tab());
        let (px, w2, h2) = turn(&px, w, h, self.edge);
        let s = self.cv.surface(w2 as f32, h2 as f32)?;
        self.cv.fill(&s, w2, h2, &px)?;
        self.v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)?;
        self.v.SetSize(Vector2 { X: w2 as f32, Y: h2 as f32 })?;
        (self.size, self.made, self.at) = ((w as f32, h as f32), Some(look.skin()), self.at + 0.01); // it has to be placed anew
        Ok(())
    }
}

/// The picture for a bar at the lower edge of the screen: open at the top, where it flares out into the window.
pub fn shape(body: f32, deep: f32, scale: f32, paper: Paper) -> (Vec<u8>, i32, i32) {
    let (deep, round, flare, m) = (deep * scale, 8. * scale, 7. * scale, (3. * scale).ceil() as i32);
    let (w, h) = ((body + 2. * flare).round() as i32 + 2 * m, deep.ceil() as i32 + m);
    let inside = |x: f32, y: f32| {
        let x = (x - w as f32 / 2.).abs() - body / 2.; // beyond its side
        if x > 0. {
            y < flare && x < flare && (flare - x).hypot(flare - y) > flare
        } else {
            y < deep && (y < deep - round || x < -round || (x + round).hypot(y - deep + round) < round)
        }
    };
    let cover: Vec<f32> = (0..w * h).map(|i| (0..16).filter(|k| inside((i % w) as f32 + (k % 4) as f32 * 0.25 + 0.125, (i / w) as f32 + (k / 4) as f32 * 0.25 + 0.125)).count() as f32 / 16.).collect();
    // a soft shadow, that is not thrown on the window
    let mut dark = cover.clone();
    for (dx, dy) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
        let r = (1.1 * scale).round().max(1.) as i32;
        dark = (0..w * h).map(|i| (-r..=r).map(|k| dark[(((i / w + k * dy).clamp(0, h - 1)) * w + (i % w + k * dx).clamp(0, w - 1)) as usize]).sum::<f32>() / (2 * r + 1) as f32).collect();
    }
    let px = cover.iter().zip(&dark).enumerate().flat_map(|(i, (c, d))| {
        // it goes over from the window to its own tone in the upper half
        let down = ((i as i32 / w) as f32 / (0.5 * h as f32)).min(1.);
        let tone = paper.from + (paper.to - paper.from) * down;
        let line = paper.line * (1. - d) * down;
        let tone = tone + if line > 0. { (255. - tone) * line } else { tone * line };
        let a = c * paper.cover;
        let v = (tone * a) as u8;
        [v, v, v, (255. * (a + d * 0.24 * (1. - c))).ceil().min(255.) as u8]
    }).collect();
    (px, w, h)
}

/// The same for another edge. `side` = the bar stands, `near` = at the left or the top.
pub fn turn(px: &[u8], w: i32, h: i32, (side, near): (bool, bool)) -> (Vec<u8>, i32, i32) {
    let (w2, h2) = if side { (h, w) } else { (w, h) };
    let out = (0..w2 * h2).flat_map(|i| {
        let (a, b) = if side { (i / w2, i % w2) } else { (i % w2, i / w2) }; // along the bar and into it
        let k = ((if near { h - 1 - b } else { b }) * w + a) as usize * 4;
        [px[k], px[k + 1], px[k + 2], px[k + 3]]
    }).collect();
    (out, w2, h2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_is_open_to_the_window_at_every_edge() {
        let (px, w, h) = shape(60., DEEP, 1.5, Paper { from: 251., to: 251., cover: 1., line: 0. });
        let full = |px: &[u8], w: i32, x: i32, y: i32| px[((y * w + x) * 4 + 3) as usize] == 255;
        assert!((0..w).filter(|x| full(&px, w, *x, 0)).count() > (0..w).filter(|x| full(&px, w, *x, h / 2)).count(), "it flares out at the open end");
        assert!(full(&px, w, w / 2, h / 2) && !full(&px, w, w / 2, h - 1) && !full(&px, w, 0, h / 2));
        for (edge, x, y) in [((false, false), w / 2, 0), ((false, true), w / 2, h - 1), ((true, true), h - 1, w / 2), ((true, false), 0, w / 2)] {
            let (px, w2, h2) = turn(&px, w, h, edge);
            assert_eq!((w2 * h2, px.len() as i32), (w * h, w * h * 4));
            assert!(full(&px, w2, x, y), "{edge:?}");
        }
        assert!(px.chunks_exact(4).all(|p| p[0] <= p[3]), "premultiplied");
    }
}
