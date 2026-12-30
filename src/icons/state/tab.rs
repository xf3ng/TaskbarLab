//! The tab of the app in front: it reaches down from the window into the taskbar and holds its icon, like the tabs in Explorer. What it is made
//! of is up to the material, see `skin::Paper`; it does not depend on what the window looks like. There is one, and it goes from app to app,
//! but not across the icons between them, which would look as if each was opened for a moment: it draws back into the window, its foot first,
//! and grows out of it again where it is wanted.
use crate::canvas::{Canvas, Look, soft, step};
use crate::{frame, native, skin::{Paper, Skin}};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

pub const DEEP: f32 = 43.4; // how far it reaches into the bar
const BACK: f32 = 5.5; // how fast it goes back into the window: what is not wanted any more makes room quickly
const OUT: f32 = 4.2; // and how fast it comes out, which is what one looks at

/// How far it is out when so much of the way is done. It is fastest at the window: going back it gets faster and faster, and the next one
/// comes out as fast and slows down where it belongs, so that both are one movement. The same both ways, or it would jump when it turns round.
fn reach(done: f32) -> f32 {
    1. - (1. - done).powf(2.2)
}

/// There is one below the apps and one below the island, but never both at once: the second comes when the first is back in the window.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Whose {
    Apps,
    Island,
}
thread_local! { static TAB: std::cell::Cell<Option<Whose>> = const { std::cell::Cell::new(None) }; }

/// Where it is, as numbers only.
struct Way {
    whose: Whose,
    key: String, // the app it is at
    at: f32, // its middle along the bar
    out: f32, // how much of the way out of the window is done
    leaves: bool, // it is not at the app in front yet
}

impl Way {
    fn new(whose: Whose) -> Self {
        Self { whose, key: String::new(), at: 0., out: 0., leaves: false }
    }

    /// One step. False = it is in the window and stays there.
    fn go(&mut self, to: Option<(&str, f32)>, quick: f32) -> bool {
        // the other one is on its way back, and pictures are drawn as long as it is
        let waits = to.is_some() && TAB.get().is_some_and(|w| w != self.whose);
        let to = to.filter(|_| !waits);
        if to.is_none() && self.out == 0. {
            self.leaves = waits;
            return false;
        }
        // one that is gone back goes on at the next app in the same moment
        if to.is_none_or(|t| t.0 != self.key) {
            self.out = step(self.out, 0., BACK * quick);
        }
        if let Some((key, at)) = to.filter(|_| self.out == 0.) {
            (self.key, self.at) = (key.into(), at);
        }
        let here = to.filter(|t| t.0 == self.key);
        self.leaves = waits || to.is_some() && here.is_none();
        if let Some((_, at)) = here {
            // the button itself is moved by others that come and go
            let d = at - self.at;
            self.at = if d.abs() < 0.3 { at } else { self.at + d * (1. - (-26. * quick).exp()) };
            self.out = step(self.out, 1., OUT * quick);
        }
        self.claim();
        true
    }

    fn claim(&self) {
        if self.out > 0. {
            TAB.set(Some(self.whose));
        } else if TAB.get() == Some(self.whose) {
            TAB.set(None);
        }
    }
}

impl Drop for Way {
    fn drop(&mut self) {
        self.out = 0.;
        self.claim();
    }
}

pub struct Tab {
    cv: Canvas,
    v: SpriteVisual,
    made: Option<Skin>, // what it is drawn for
    size: (f32, f32), // along the bar and into it
    edge: (bool, bool), // where the bar is, see `native::edge`
    way: Way,
    swept: Option<(f32, f32, Instant)>, // where it has been a moment ago
}

impl Tab {
    /// Below all that is in `to`.
    pub fn new(cv: &Canvas, to: &ContainerVisual, whose: Whose) -> Result<Self> {
        let v = cv.c.CreateSpriteVisual()?;
        v.SetOpacity(0.)?;
        to.Children()?.InsertAtBottom(&v)?;
        Ok(Self { cv: cv.clone(), v, made: None, size: (0., 0.), edge: native::edge(), way: Way::new(whose), swept: None })
    }

    /// The stretch of the bar that is covered, or was until just now: its colours are not to be seen there.
    pub fn covers(&self) -> Option<(f32, f32)> {
        self.swept.map(|(a, b, _)| (a, b))
    }

    /// Whether it still goes back from another app: the mark of the one in front waits for it.
    pub fn leaves(&self) -> bool {
        self.way.leaves
    }

    /// One step on the way to the app in front: its key and the middle of its button along the bar. True while it moves.
    pub fn step(&mut self, to: Option<(&str, f32)>, look: &Look, quick: f32) -> Result<bool> {
        let was = (self.way.at, self.way.out);
        if !self.way.go(to, quick) {
            if self.swept.is_some_and(|s| s.2.elapsed() > Duration::from_millis(1200)) {
                self.swept = None;
            }
            return Ok(false);
        }
        if self.made != Some(look.skin()) {
            self.draw(look)?;
        } else if was == (self.way.at, self.way.out) {
            return Ok(false);
        }
        let (old, half) = (self.swept, self.size.0 / 2.);
        self.swept = Some((old.map_or(f32::MAX, |s| s.0).min(self.way.at - half), old.map_or(f32::MIN, |s| s.1).max(self.way.at + half), Instant::now()));
        self.place(look)?;
        Ok(true)
    }

    /// At once, for one that cannot be seen any more.
    pub fn drop_back(&mut self) {
        if self.way.out != 0. {
            self.way = Way::new(self.way.whose);
            let _ = self.v.SetOpacity(0.);
        }
    }

    fn place(&self, look: &Look) -> Result<()> {
        let (long, high) = self.size;
        let deep = if look.wide() { look.at.bottom - look.at.top } else { look.at.right - look.at.left } as f32;
        let turned = |along: f32, into: f32, z: f32| if look.wide() { Vector3 { X: along, Y: into, Z: z } } else { Vector3 { X: into, Y: along, Z: z } };
        self.v.SetOffset(turned((self.way.at - long / 2.).round(), if self.edge.1 { deep - high } else { 0. }, 0.))?;
        // its wide end stays at the window all the time
        self.v.SetCenterPoint(turned(long / 2., if self.edge.1 { high } else { 0. }, 0.))?;
        let e = reach(self.way.out);
        self.v.SetScale(turned(0.86 + 0.14 * e, e, 1.))?;
        self.v.SetOpacity((self.way.out * 12.).min(1.))
    }

    fn draw(&mut self, look: &Look) -> Result<()> {
        self.edge = native::edge();
        let (px, w, h) = shape(44. * frame::app() - 4. * look.scale, DEEP, look.scale, &look.skin().tab(), None);
        self.size = (w as f32, h as f32);
        let (px, w, h) = turn(&px, w, h, self.edge);
        let s = self.cv.surface(w as f32, h as f32)?;
        self.cv.fill(&s, w, h, &px)?;
        self.v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)?;
        self.v.SetSize(Vector2 { X: w as f32, Y: h as f32 })?;
        self.made = Some(look.skin());
        Ok(())
    }
}

/// Its picture, for a bar at the lower edge of the screen: open at the top, where it flares out into the window, with a shadow that does not
/// fall on the window. Premultiplied, blue first. `aside`: another one lies on it, moved by so much: only what is seen beside that is drawn,
/// as the bar shows through both.
pub fn shape(body: f32, deep: f32, scale: f32, paper: &Paper, aside: Option<(f32, f32)>) -> (Vec<u8>, i32, i32) {
    let (round, flare, m) = (8. * scale, 7. * scale, (3. * scale).ceil() as i32);
    let (w, h) = ((body + 2. * flare).round() as i32 + 2 * m, (deep * scale).ceil() as i32 + m);
    // how far inside its edge a place is
    let within = |x: f32, y: f32, deep: f32| {
        let x = (x - w as f32 / 2.).abs() - body / 2.; // beyond its side
        if y < flare {
            return (flare - x).max(0.).hypot(flare - y) - flare;
        }
        let (qx, qy) = (x + round, y - deep * scale + round);
        round - (qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.))
    };
    let places = || (0..w * h).map(|i| ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5));
    let over = |x: f32, y: f32| aside.map_or(0., |(by, deep)| (within(x + by, y, deep) + 0.5).clamp(0., 1.));
    let cover: Vec<f32> = places().map(|(x, y)| (within(x, y, deep) + 0.5).clamp(0., 1.)).collect();
    let mut dark = cover.clone();
    for (dx, dy) in [(1, 0), (0, 1), (1, 0), (0, 1)] {
        let r = (1.1 * scale).round().max(1.) as i32;
        dark = (0..w * h).map(|i| (-r..=r).map(|k| dark[(((i / w + k * dy).clamp(0, h - 1)) * w + (i % w + k * dx).clamp(0, w - 1)) as usize]).sum::<f32>() / (2 * r + 1) as f32).collect();
    }
    let px = places().zip(cover.iter().zip(&dark)).flat_map(|((x, y), (c, d))| {
        let down = (y / (deep * scale)).min(1.);
        let turn = soft(((down - 0.12) / 0.88).clamp(0., 1.));
        let thick = (paper.wide * scale).max(1.) / 2.;
        // that of the bar runs into it: between the window and a piece there is none
        let begun = if paper.edge > 0. { (y - paper.edge * scale + 0.5).clamp(0., 1.) } else { 1. };
        let line = paper.line.1 * begun * (thick + 0.5 - (within(x, y, deep) - thick).abs()).clamp(0., 1.);
        let (fill, seen) = (1. - (1. - paper.cover) * turn, 1. - over(x, y));
        let all = line + fill * (1. - line);
        let of = |i: usize| ((paper.line.0[i] * line + (paper.from[i] + (paper.to[i] - paper.from[i]) * turn) * fill * (1. - line)) * c * seen) as u8;
        [of(2), of(1), of(0), (255. * (all * c + d * 0.24 * (1. - c)) * seen).ceil().min(255.) as u8]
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
    fn it_never_stands_still_between_two_apps() {
        let fast = |a: f32| (reach(a + 0.05) - reach(a)) / 0.05;
        assert!(reach(0.) == 0. && reach(1.) == 1. && fast(0.) > 1.8 && fast(0.95) < 0.2);
        assert!((0..19).all(|k| fast(k as f32 / 20.) >= fast((k + 1) as f32 / 20.)), "slower and slower on its way out");
    }

    #[test]
    fn the_one_below_the_island_comes_when_that_of_the_app_is_back_and_the_other_way_round() {
        let [mut app, mut island] = [Whose::Apps, Whose::Island].map(Way::new);
        for open in [false, true, false] {
            for _ in 0..80 {
                app.go((!open).then_some(("app", 100.)), 0.016);
                island.go(open.then_some(("island", 400.)), 0.016);
                assert!(app.out == 0. || island.out == 0., "never both");
            }
            assert_eq!((app.out, island.out), if open { (0., 1.) } else { (1., 0.) });
        }
        drop(app);
        assert_eq!(TAB.get(), None, "one that is gone is in nobody's way");
    }

    #[test]
    fn the_line_of_the_bar_goes_on_around_a_tab_from_where_it_is() {
        for edge in [0., 4.] {
            let (px, w, _) = shape(60., DEEP, 1.5, &Paper { from: [0.; 3], to: [0.; 3], cover: 1., line: ([255.; 3], 1.), wide: 1.3, edge }, None);
            let lit = |y: i32| (0..w / 2).any(|x| px[((y * w + x) * 4) as usize] > 150);
            assert!((9..30).all(lit), "without a gap");
            assert_eq!((1..4).any(lit), edge == 0., "and not before");
        }
    }

    #[test]
    fn a_tab_is_open_to_the_window_at_every_edge() {
        let (px, w, h) = shape(60., DEEP, 1.5, &Paper { from: [250., 240., 20.], to: [250., 240., 20.], cover: 1., line: ([0.; 3], 0.), wide: 1., edge: 0. }, None);
        let full = |px: &[u8], w: i32, x: i32, y: i32| px[((y * w + x) * 4 + 3) as usize] == 255;
        assert!((0..w).filter(|x| full(&px, w, *x, 0)).count() > (0..w).filter(|x| full(&px, w, *x, h / 2)).count(), "it flares out at the open end");
        assert!(full(&px, w, w / 2, h / 2) && !full(&px, w, w / 2, h - 1) && !full(&px, w, 0, h / 2));
        for (edge, x, y) in [((false, false), w / 2, 0), ((false, true), w / 2, h - 1), ((true, true), h - 1, w / 2), ((true, false), 0, w / 2)] {
            let (px, w2, h2) = turn(&px, w, h, edge);
            assert_eq!((w2 * h2, px.len() as i32), (w * h, w * h * 4));
            assert!(full(&px, w2, x, y), "{edge:?}");
        }
        assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
        let i = ((h / 2 * w + w / 2) * 4) as usize;
        assert_eq!(px[i..i + 4], [20, 240, 250, 255], "just its colour");
    }
}
