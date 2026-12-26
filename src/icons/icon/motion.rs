//! How an icon moves: up from the bar, up under the pointer, down under a finger, and along to another place. Only numbers
//! here; `piece` and `base` turn them into something to look at.
use crate::canvas::PACE;
use windows::Win32::Foundation::{POINT, RECT};

/// What all icons have in common at one step.
pub struct Beat {
    pub p: Option<POINT>,
    pub dt: f32,
    pub calm: f32, // 0 = the pointer rushes past, 1 = it takes its time
    pub pressed: bool,
    pub ours: bool, // our icons are seen, and not those of the system, which move by themselves
    pub still: bool, // nothing is to move: whatever goes somewhere else is there at once, and only its light answers to the pointer
}

impl Beat {
    /// The time at the pace of all that does not answer to the pointer.
    pub fn quick(&self) -> f32 {
        self.dt * PACE
    }

    /// The time for what answers to it: the faster it is, the sooner that is there and gone again, so nothing trails behind.
    pub fn swift(&self) -> f32 {
        self.dt * (2. - self.calm)
    }

    /// How much of the way to a place is done now.
    pub fn near(&self) -> f32 {
        1. - (-22. * self.quick()).exp()
    }

    pub fn over(&self, r: &RECT) -> bool {
        self.p.is_some_and(|p| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom)
    }
}

/// What happens to one of them.
pub struct Hand {
    pub over: bool,
    pub held: bool,    // it goes with the pointer
    pub carried: bool, // or is on its way from there to its place
}

pub struct Motion {
    pub at: (f32, f32), // the middle, on its way to `to`
    pub to: (f32, f32),
    pub seen: f32, // 0..1: new ones pop up, closed ones shrink away
    pub gone: bool,
    pub rise: (f32, f32, f32), // 0 = flat and as the system draws it, 1 = 2.5D; the goal; seconds until it begins
    pub tilt: (f32, f32),
    pub hop: (f32, f32), // how high it has jumped, 1 = where it stays under a calm pointer, and its speed
    pub high: f32, // how high it is to be: the calmest the pointer has been on it
    pub dip: (f32, f32), // how far it is pushed down, or up when below 0, and its speed
    pub kick: (f32, f32), // a push that is to come: in how many seconds, and how strong
    pub fresh: bool, // must be placed though it does not move
    pub faint: bool, // it is somewhere else, in the hand of the user
}

/// One step of a spring to `aim`.
fn spring(v: &mut (f32, f32), aim: f32, quick: f32, damp: f32, dt: f32, floor: bool) {
    let steps = (dt / 0.004).ceil().max(1.);
    let dt = dt / steps;
    for _ in 0..steps as u32 {
        v.1 += (quick * quick * (aim - v.0) - 2. * damp * quick * v.1) * dt;
        v.0 += v.1 * dt;
        if floor && v.0 < 0. {
            *v = (-v.0 * 0.35, -v.1 * 0.35); // it lands on the bar
        }
    }
}

impl Motion {
    /// Something that is there from now on.
    pub fn new(to: (f32, f32), seen: f32, rise: (f32, f32, f32)) -> Self {
        Self { at: to, to, seen, gone: false, rise, tilt: (9., 9.), hop: (0., 0.), high: 0., dip: (0., 0.), kick: (0., 0.), fresh: true, faint: false }
    }

    pub fn go(&mut self, to: (f32, f32)) {
        self.fresh |= self.to != to;
        self.to = to;
    }

    /// Whether it answers to the mouse and to its windows. A flat one does so too, only less (see `piece`).
    pub fn lively(&self, b: &Beat) -> bool {
        !b.still && (self.rise.1 > 0. || b.ours)
    }

    /// One step. True when it has to be drawn anew.
    pub fn step(&mut self, b: &Beat, h: &Hand, area: &RECT, swings: bool) -> bool {
        let (up, lively) = (self.rise.1 > 0., self.lively(b));
        let mut moved = std::mem::take(&mut self.fresh) || h.carried;
        // to its place
        if !h.held && self.at != self.to {
            let go = |a: f32, z: f32| if (z - a).abs() < 0.3 { z } else { a + (z - a) * b.near() };
            self.at = (go(self.at.0, self.to.0), go(self.at.1, self.to.1));
            moved = true;
        }
        if self.gone || self.seen < 1. {
            self.seen = if self.gone { self.seen - 6. * b.quick() } else { (self.seen + 4.2 * b.quick()).min(1.) };
            moved = true;
        }
        // up from the bar or down to it
        if self.rise.0 != self.rise.1 {
            self.rise.2 -= b.quick();
            if self.rise.2 <= 0. {
                let d = self.rise.1 - self.rise.0;
                self.rise.0 = if d.abs() < 0.004 { self.rise.1 } else { self.rise.0 + d * (1. - (-13. * b.quick()).exp()) };
            }
            moved = true;
        }
        // under the pointer it jumps up at once, a little too high at first; when that leaves it goes straight back. One the pointer
        // only passes rises less, or not at all, and what it has reached it keeps
        self.high = if h.over && !h.carried && swings && lively { self.high.max(b.calm) } else { 0. };
        let aim = self.high;
        if self.hop != (aim, 0.) {
            let (time, damp) = if aim > 0. { (b.dt, 0.6) } else { (b.swift(), 1.) };
            spring(&mut self.hop, aim, 30., damp, time, true);
            if (self.hop.0 - aim).abs() < 0.006 && self.hop.1.abs() < 0.12 {
                self.hop = (aim, 0.);
            }
            moved = true;
        }
        // it gives way when it is pressed or a window lands on it, and swings back
        if self.kick.0 > 0. {
            self.kick.0 -= b.dt;
            if self.kick.0 <= 0. && lively {
                self.dip.1 += self.kick.1;
            }
            moved = true;
        }
        let aim = if h.over && b.pressed && !h.carried && lively { 0.8 } else { 0. };
        if self.dip != (aim, 0.) {
            spring(&mut self.dip, aim, 38., 0.68, b.dt, false);
            if (self.dip.0 - aim).abs() < 0.008 && self.dip.1.abs() < 0.2 {
                self.dip = (aim, 0.);
            }
            moved = true;
        }
        // it turns towards the pointer
        let want = b.p.filter(|_| h.over && up && !b.still).map_or((0., 0.), |p| {
            let f = |v: i32, a: i32, z: i32| ((v - a) as f32 / (z - a) as f32 * 2. - 1.).clamp(-1., 1.);
            (f(p.x, area.left, area.right) * b.calm, f(p.y, area.top, area.bottom) * b.calm)
        });
        let turn = 1. - (-24. * b.swift()).exp();
        let new = if self.tilt.0 > 2. { want } else { (self.tilt.0 + (want.0 - self.tilt.0) * turn, self.tilt.1 + (want.1 - self.tilt.1) * turn) };
        let turned = (new.0 - self.tilt.0).abs() + (new.1 - self.tilt.1).abs() > 0.002;
        if turned {
            self.tilt = new;
        }
        moved || turned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AREA: RECT = RECT { left: 0, top: 0, right: 44, bottom: 48 };
    fn beat(pressed: bool, p: Option<POINT>) -> Beat {
        Beat { p, dt: 0.007, calm: 1., pressed, ours: true, still: false }
    }
    fn run(m: &mut Motion, b: &Beat, n: usize) -> usize {
        let h = Hand { over: b.over(&AREA), held: false, carried: false };
        (0..n).take_while(|_| m.step(b, &h, &AREA, true)).count()
    }

    #[test]
    fn it_jumps_gives_way_and_comes_to_rest_where_it_was() {
        let mut m = Motion::new((22., 24.), 1., (1., 1., 0.));
        run(&mut m, &beat(false, None), 400);
        let p = Some(POINT { x: 22, y: 24 });
        run(&mut m, &beat(false, p), 400);
        assert_eq!((m.hop, m.dip), ((1., 0.), (0., 0.)), "up under the pointer");
        run(&mut m, &beat(true, p), 400);
        assert_eq!(m.dip, (0.8, 0.), "down under a finger");
        let steps = run(&mut m, &beat(false, None), 400);
        assert!(steps < 300 && (m.hop, m.dip, m.at) == ((0., 0.), (0., 0.), (22., 24.)), "{steps}");
    }

    #[test]
    fn it_answers_at_once_and_leaves_nothing_behind_a_fast_pointer() {
        let p = Some(POINT { x: 22, y: 24 });
        let new = || Motion::new((22., 24.), 1., (1., 1., 0.));
        let mut m = new();
        run(&mut m, &beat(false, p), 9);
        assert!(m.hop.0 > 0.6, "after 63 ms: {}", m.hop.0);
        assert!(run(&mut m, &beat(false, p), 400) < 45, "and soon at rest");
        // it keeps its height while the pointer moves on it
        run(&mut m, &Beat { calm: 0.2, ..beat(false, p) }, 9);
        assert_eq!(m.hop, (1., 0.));
        let away = |calm: f32| { let mut m = new(); run(&mut m, &beat(false, p), 400); run(&mut m, &Beat { calm, ..beat(false, None) }, 400) };
        assert!(away(1.) < 50 && away(0.) * 10 < away(1.) * 7, "{} {}", away(1.), away(0.));
        // one that is only passed
        let mut m = new();
        run(&mut m, &Beat { calm: 0., ..beat(false, p) }, 20);
        assert_eq!(m.hop.0, 0.);
        run(&mut m, &Beat { calm: 0.4, ..beat(false, p) }, 400);
        assert_eq!(m.hop, (0.4, 0.));
    }

    #[test]
    fn a_flat_one_moves_too_but_not_when_it_is_that_of_the_system() {
        let (p, mut m) = (Some(POINT { x: 5, y: 5 }), Motion::new((22., 24.), 1., (0., 0., 0.)));
        run(&mut m, &beat(false, None), 9);
        assert_eq!(run(&mut m, &Beat { ours: false, ..beat(true, p) }, 9), 0);
        assert!(run(&mut m, &beat(true, p), 400) < 300);
        assert_eq!((m.dip, m.tilt), ((0.8, 0.), (0., 0.)), "it gives way but does not turn");
        assert!(run(&mut m, &beat(false, None), 400) < 300 && (m.hop, m.dip) == ((0., 0.), (0., 0.)));
    }

    #[test]
    fn without_animations_it_is_there_at_once_and_keeps_still_under_the_pointer() {
        let (mut m, area) = (Motion::new((10., 10.), 0., (0., 1., 0.2)), RECT { left: 0, top: 0, right: 40, bottom: 40 });
        let p = Some(POINT { x: 5, y: 30 });
        let b = Beat { still: true, dt: 1., ..beat(true, p) };
        m.go((90., 10.));
        (0..3).for_each(|_| _ = m.step(&b, &Hand { over: true, held: false, carried: false }, &area, true));
        assert_eq!((m.at, m.seen, m.rise.0, m.hop, m.dip, m.tilt), ((90., 10.), 1., 1., (0., 0.), (0., 0.), (0., 0.)));
        assert!(!m.step(&b, &Hand { over: true, held: false, carried: false }, &area, true), "it rests");
    }
}
