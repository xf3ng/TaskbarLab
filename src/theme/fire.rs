//! Firecrackers: what a string of them is made of, and what flies when they go off.
use super::GOLD;
use super::bits::Stuff;
use super::board::{Board, Path, shade};
use crate::image::Image;

type Rgb = [f32; 3];

/// A string that hangs on the icons of the apps that run and are not in front. How long it is and how it hangs is another one for every app.
pub struct Crackers {
    pub kinds: [fn(usize) -> Image; 2], // one of them, tied on at its upper end: the usual one, and one that stands out
    pub knot: fn(usize) -> Image,
    pub cord: Rgb,
    pub fuse: Rgb,
}

pub const RED: Crackers = Crackers { kinds: [red, gilded], knot, cord: [158., 24., 30.], fuse: [214., 176., 118.] };
pub const BOX: f32 = 6.; // the picture of one, in units; it is tied on in the middle, one unit below the upper edge

fn red(n: usize) -> Image {
    cracker(n, &[(0., [255., 118., 94.]), (0.4, [228., 42., 42.]), (1., [146., 14., 26.])], &GOLD)
}

fn gilded(n: usize) -> Image {
    cracker(n, &GOLD, &[(0., [255., 104., 84.]), (1., [170., 20., 30.])])
}

fn cracker(n: usize, paper: &[(f32, Rgb)], band: &[(f32, Rgb)]) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / BOX, (BOX / 2., 1.));
    let across = |x: f32| (x + 1.05) / 2.1;
    b.line(&Path::new("M0 0L0 0.6"), 0.4, |_, _| ([120., 16., 24.], 1.));
    b.line(&Path::new("M-0.8 0.6L0.8 0.6L0.8 4.1L-0.8 4.1z"), 0.7, |_, _| ([60., 6., 12.], 0.35));
    b.fill(&Path::new("M-1.05 0.5L1.05 0.5L1.05 4.2L-1.05 4.2z"), |x, _| (shade(paper, across(x)), 1.));
    // only one: at this size more of them make it a blur
    b.fill(&Path::new("M-1.1 0.5L1.1 0.5L1.1 1.4L-1.1 1.4z"), |x, _| (shade(band, across(x)), 1.));
    b.image()
}

fn knot(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / BOX, (BOX / 2., BOX / 2.));
    b.line(&Path::new("M0 0C-3.2 -2.2 -2.6 1.6 0 0C3.2 -2.2 2.6 1.6 0 0"), 0.7, |_, _| ([226., 46., 44.], 1.));
    b.oval((0., 0.), (1.2, 1.), |x, y| (shade(&GOLD, (x + y + 1.4) / 3.), 1.));
    b.image()
}

/// What glows at the end of the fuse.
pub fn ember(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    let all = b.everywhere();
    b.lay(all, |x, y| {
        let d = x.hypot(y);
        (shade(&[(0., [255., 253., 230.]), (0.3, [255., 212., 100.]), (1., [255., 110., 30.])], d), (1.5 * (1. - d).max(0.).powf(1.6)).min(1.))
    });
    b.image()
}

pub static SPARK: Stuff = Stuff { key: "spark", draw: spark, size: (1.8, 3.6), wide: 78., up: 40., fall: 130., life: 0.45, turns: false };
pub static EMBER: Stuff = Stuff { key: "ember", draw: spark, size: (1., 1.9), wide: 30., up: 12., fall: 80., life: 0.35, turns: false };
pub static SCRAP: Stuff = Stuff { key: "scrap", draw: scrap, size: (2., 3.2), wide: 13., up: 26., fall: 130., life: 2.7, turns: true };
pub static SMOKE: Stuff = Stuff { key: "smoke", draw: smoke, size: (9., 14.), wide: 7., up: 13., fall: -5., life: 1.3, turns: false };
const fn flash(key: &'static str, size: f32) -> Stuff {
    Stuff { key, draw: burst, size: (size, size * 1.15), wide: 0., up: 0., fall: 0., life: 0.24, turns: false }
}
/// From the first to the last.
pub static FLASHES: [Stuff; 3] = [flash("flash", 17.), flash("flash 2", 22.), flash("flash 3", 29.)];

fn spark(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    let all = b.everywhere();
    b.lay(all, |x, y| { let d = x.hypot(y); (shade(&[(0., [255., 252., 226.]), (0.4, [255., 208., 96.]), (1., [255., 138., 40.])], d), ((1. - d) * 2.).clamp(0., 1.)) });
    b.image()
}

fn scrap(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 10., (5., 5.));
    b.fill(&Path::new("M-4 -2.4L3.2 -3.4L4.2 1.8L-2.8 3.2z"), |x, _| (shade(&[(0., [255., 92., 78.]), (1., [196., 22., 34.])], (x + 4.) / 8.), 1.));
    b.image()
}

fn burst(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    let all = b.everywhere();
    b.lay(all, |x, y| {
        // four long rays and a glow
        let d = x.hypot(y);
        let ray = (1. - x.abs() * y.abs() * 60.).max(0.) * (1. - d).max(0.);
        (shade(&[(0., [255., 253., 236.]), (0.5, [255., 214., 110.]), (1., [255., 150., 50.])], d), (ray + 1.3 * (1. - d * 1.8).max(0.).powi(2)).min(1.))
    });
    b.image()
}

fn smoke(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    for (x, y, r) in [(-0.3, 0.2, 0.62), (0.3, 0.1, 0.6), (0., -0.32, 0.6)] {
        b.oval((x, y), (r, r), |u, v| ([206., 202., 204.], 0.3 * (1. - (u - x).hypot(v - y) / r).max(0.)));
    }
    b.image()
}
