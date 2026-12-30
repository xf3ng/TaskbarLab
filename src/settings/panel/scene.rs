//! The little picture of the taskbar, in numbers: how it looks for the settings, and how it gets from one look to the next.
use super::rows::{EXTRA, LINES};
use crate::{config::{Config, MERGED}, hue, items::spring::Spring, taskbar::plan::{PLANS, Sides}};

const NUMBERS: usize = 15;
/// What slides besides: the piece of each line that shows its choice, the switches, and the language.
pub const WAYS: usize = LINES.len() + EXTRA.len() + 2;

/// What the taskbar looks like. Everything is a share from 0 to 1, so that every look can turn into every other.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub parted: f32, // the long bar is in pieces
    pub sides: f32,  // how much is seen of the frames beside the apps
    pub glass: [f32; 3],
    pub depth: f32,
    pub merged: f32,
    pub theme: [f32; 2],
    pub fall: [f32; 2],
    pub tint: [f32; 4], // of the glass: red, green, blue, and how much
}

impl Look {
    pub fn of(c: &Config) -> Self {
        let on = |v: bool| v as u8 as f32;
        Self {
            parted: on(PLANS[c.layout].parts),
            sides: on(PLANS[c.layout].sides == Sides::Framed),
            glass: std::array::from_fn(|k| on(c.glass == k)),
            depth: on(c.depth),
            merged: on(c.mark == MERGED),
            theme: std::array::from_fn(|k| on(c.theme == k + 1)),
            fall: std::array::from_fn(|k| on(c.falling == k + 1)),
            tint: hue::swatch(c.color).filter(|_| c.glass != 0).map_or([1., 1., 1., 0.], |[r, g, b]| [r / 255., g / 255., b / 255., 1.]),
        }
    }

    fn numbers(&self) -> [f32; NUMBERS] {
        let ([a, b, c], [d, e], [f, g], [h, i, j, k]) = (self.glass, self.theme, self.fall, self.tint);
        [self.parted, self.sides, a, b, c, self.depth, self.merged, d, e, f, g, h, i, j, k]
    }

    fn from(n: &[f32; NUMBERS]) -> Self {
        let one = |k: usize| n[k].clamp(0., 1.);
        // the shape may swing a little past its goal
        Self { parted: n[0].clamp(0., 1.1), sides: one(1), glass: [one(2), one(3), one(4)], depth: one(5), merged: one(6), theme: [one(7), one(8)], fall: [one(9), one(10)], tint: std::array::from_fn(|k| one(11 + k)) }
    }

    /// The three pieces of the bar, from left to right, on a picture that is this wide.
    pub fn pieces(&self, wide: f32) -> [(f32, f32); 3] {
        let parted = [(6., wide * 0.2), (wide * 0.27, wide * 0.73), (wide * 0.8, wide - 6.)];
        let (a, b) = (wide * 0.235, wide * 0.765);
        let joined = [(0., a), (a, b), (b, wide)];
        std::array::from_fn(|k| {
            let at = |j: f32, p: f32| j + (p - j) * self.parted;
            (at(joined[k].0, parted[k].0), at(joined[k].1, parted[k].1))
        })
    }
}

pub struct Scene {
    look: Spring<NUMBERS>,
    ways: Spring<WAYS>,
    pub time: f32, // seconds, for what falls
}

impl Default for Scene {
    fn default() -> Self {
        Self { look: Spring::new(Look::of(&Config::default()).numbers()), ways: Spring::new([0.; WAYS]), time: 0. }
    }
}

impl Scene {
    pub fn look(&self) -> Look {
        Look::from(&self.look.at)
    }

    pub fn ways(&self) -> [f32; WAYS] {
        self.ways.at
    }

    /// True while something is on its way. An endless step arrives at once.
    pub fn step(&mut self, to: &Look, ways: &[f32; WAYS], dt: f32) -> bool {
        if dt.is_infinite() {
            (self.look, self.ways) = (Spring::new(to.numbers()), Spring::new(*ways));
            return false;
        }
        self.time = (self.time + dt) % 3600.;
        let moves = self.look.step(&to.numbers(), 13., 0.72, dt);
        self.ways.step(ways, 22., 1., dt) | moves
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_look_turns_into_every_other_and_the_pieces_never_cross() {
        let all = || (0..PLANS.len()).flat_map(|l| (0..3).map(move |g| Config { layout: l, glass: g, theme: g, depth: g == 1, ..Config::default() }));
        for (a, b) in all().flat_map(|a| all().map(move |b| (a.clone(), b))) {
            let mut s = Scene::default();
            s.step(&Look::of(&a), &[0.; WAYS], f32::INFINITY);
            assert_eq!(s.look(), Look::of(&a));
            let mut n = 0;
            while s.step(&Look::of(&b), &[0.; WAYS], 0.008) {
                let p = s.look().pieces(360.);
                assert!(p.windows(2).all(|w| w[0].1 <= w[1].0 + 0.01) && p[0].0 >= 0. && p[2].1 <= 360.01, "{p:?}");
                n += 1;
                assert!(n < 250, "it arrives");
            }
            assert_eq!(s.look(), Look::of(&b));
        }
    }
}
