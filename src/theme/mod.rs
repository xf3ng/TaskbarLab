//! Themes. The taskbar itself is dressed for the day: something lies along the upper edge of its pieces, their glass has a tone, one
//! thing catches the eye, and the app in front is told apart. The icons stay as they are. A new theme is an entry in `THEMES`.
//!
//!   board   what the pictures are drawn on
//!   gear    what the magnifying glass and the windows of Task View wear
//!   dress   puts them along the pieces of the bar
//!   bits    what flies off: snow, sparks, paper
//!   fire    a string of firecrackers, and what flies when it goes off
//!   decor   what falls over it, whatever the theme is
pub mod bits;
pub mod board;
pub mod decor;
pub mod dress;
pub mod fire;
pub mod gear;

use crate::{image::Image, settings::words::T};
use bits::Stuff;
use board::{Board, Ink, Path, Point, shade};
use fire::Crackers;
use gear::{Cards, Glass};

pub struct Theme {
    pub key: &'static str, // in settings.ini
    pub name: T,
    pub over: Cover,  // along the upper edge of every piece
    pub under: Cover, // in its glass, below everything
    pub kept: f32, // how much of that is left on glass with a colour of its own: a tone would make it another one
    pub hat: Option<Hat>, // on the Start button
    pub hangs: Option<fn(usize) -> Image>, // behind the widgets, as wide as it is high: `HANG`
    pub crackers: Option<Crackers>, // on the icons of the apps that run and are not in front
    pub heap: Option<fn(&Image, f32) -> (Image, usize)>, // on the icons that are not in use: with its thickness, and how much wider than the icon it is at every side
    pub pill: Option<[[f32; 3]; 2]>, // the colour of its mark, on something dark and on something light
    pub suit: Option<[Suit; 2]>, // the card of the island, on something dark and on something light. None = all in the colour of the mark
    pub frame: [f32; 3], // the line around its pieces, which goes on around the tab of the app in front
    pub turns: bool, // that line is at the free edge of the long bar, also where that is the lower one
    pub glass: Glass, // the magnifying glass of the search
    pub cards: Cards, // the windows of Task View
}

/// The colours of a card. One alone is too much where it covers a whole button, so a theme may share them out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Suit {
    pub button: [f32; 3], // the one that counts most
    pub data: [f32; 3], // curves, rings and what goes on
    pub sign: [f32; 3], // in front of a row, and that something has worked
}

impl Suit {
    pub fn plain(c: [f32; 3]) -> Self {
        Self { button: c, data: c, sign: c }
    }
}

pub struct Hat {
    pub draw: fn(usize) -> Image,
    pub size: f32, // an icon is 24
    pub at: Point, // its middle, from that of the button
}

/// What covers a piece of the bar, in three parts: its left end, turned around for the right one, and what is between them.
pub struct Cover {
    pub end: fn(&mut Board, &Piece),
    pub middle: fn(&mut Board, &Piece),
    pub wide: f32, // how wide an end is
    pub from: f32, // where the middle begins, from the end of the piece
}

/// What they have to know about it.
#[derive(Clone, Copy, PartialEq)]
pub struct Piece {
    pub high: f32,
    pub round: f32, // its corners: 0 = the long bar
    pub light: bool,
    pub small: bool, // there is no room for more than an edge
    pub turn: f32, // so that the two ends are not the same
    pub below: bool, // the long bar is at the upper edge of the screen: its free edge is the lower one
}

/// From here on nothing may lie on a piece but near its ends.
pub const FREE: f32 = 2.6;
/// How far what lies along the edge may reach above it.
pub const ABOVE: f32 = 6.;
/// How big the picture of what hangs is, and the room it takes along the bar.
pub const HANG: f32 = 42.;
pub const TAIL: f32 = 22.;

pub static THEMES: [Theme; 2] = [Theme {
    key: "christmas",
    name: T("圣诞", "聖誕", "Christmas"),
    over: Cover { end: |b, p| snow(b, p, true), middle: |b, p| snow(b, p, false), wide: 48., from: 26. },
    under: Cover { end: |b, p| frost(b, p, true), middle: |b, p| frost(b, p, false), wide: 30., from: 30. },
    kept: 1.,
    hat: Some(Hat { draw: santa_hat, size: 27., at: (-7.6, -16.) }),
    hangs: None,
    crackers: None,
    heap: Some(heap),
    pill: Some([[250., 214., 138.], [184., 40., 44.]]),
    // fir and berries
    suit: Some([Suit { button: [38., 132., 80.], data: [242., 100., 98.], sign: [122., 198., 142.] }, Suit { button: [30., 112., 68.], data: [184., 40., 44.], sign: [30., 112., 68.] }]),
    frame: [236., 243., 250.],
    turns: true,
    glass: gear::CANDY,
    cards: gear::TREES,
}, Theme {
    key: "goat",
    name: T("羊年春节", "羊年春節", "Goat Year"),
    over: Cover { end: |b, p| rim(b, p, true), middle: |b, p| rim(b, p, false), wide: 34., from: 34. },
    under: Cover { end: |b, p| warm(b, p, true), middle: |b, p| warm(b, p, false), wide: 30., from: 30. },
    kept: 0.5,
    hat: None,
    hangs: Some(lantern),
    crackers: Some(fire::RED),
    heap: None,
    pill: Some([[240., 202., 116.], [200., 142., 46.]]),
    suit: None,
    frame: [240., 202., 116.],
    turns: true,
    glass: gear::GOLD,
    cards: gear::PACKETS,
}];

/// How far inside a piece a place is, at its left end.
fn inside(p: &Piece, x: f32, y: f32) -> f32 {
    if p.round == 0. {
        return y.min(p.high - y);
    }
    let (qx, qy) = (p.round - x, (y - p.high / 2.).abs() - p.high / 2. + p.round);
    p.round - (qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.))
}

// ---------------------------------------------------------------- Christmas

pub const SNOW: [(f32, [f32; 3]); 3] = [(0., [255.; 3]), (0.55, [246., 250., 255.]), (1., [193., 214., 241.])];

/// Snow along the upper edge: high near the ends, thin between them. The window of the app in front comes down through it. Away from
/// the ends it is heaped up and hardly comes down: just below the edge the colours of the bar are read (`frame::colors`).
fn snow(b: &mut Board, p: &Piece, end: bool) {
    let waves = |x: f32| 0.9 * (x * 0.23 + p.turn).sin() + 0.55 * (x * 0.61 + 2. * p.turn).sin();
    let deep = |x: f32| if end {
        let drift = 2.2 + if p.small { 1.6 } else { 4.4 } * (-(x - 13.).powi(2) / 170.).exp() + waves(x);
        drift * if p.round > 0. { (x / 6.).clamp(0., 1.) } else { 1. } * ((47. - x) / 16.).clamp(0., 1.).sqrt()
    } else {
        2.3 + 0.5 * (x * 0.071).sin() + waves(x)
    };
    let all = b.everywhere();
    let k = b.k;
    if p.below {
        // it cannot hang from there: it lies on the lower edge as on a sill, and stays below the marks of the apps
        return b.lay(((all.0.0, p.high - 12.), (all.1.0, p.high)), |x, y| {
            let t = deep(x).max(0.);
            let top = p.high - (t * 1.15).min(if end { 7. } else { 3.2 });
            let cover = ((y - top) * k + 0.5).clamp(0., 1.) * (t * 2.).min(1.);
            let dark = if y < top { 0.3 * (-(top - y) / 0.9).exp() * (t / 2.).min(1.) } else { 0. };
            let white = shade(&SNOW, (y - top) / (p.high - top).max(0.5) * 0.85);
            let a = cover + dark * (1. - cover);
            (std::array::from_fn(|i| (white[i] * cover + [40., 70., 110.][i] * dark * (1. - cover)) / a.max(0.001)), a)
        });
    }
    b.lay((all.0, (all.1.0, 24.)), |x, y| {
        let t = deep(x).max(0.);
        let edge = if end && x < p.round { p.round - (p.round.powi(2) - (p.round - x.max(0.)).powi(2)).max(0.).sqrt() } else { 0. };
        let most = FREE - 1.45 + 0.3 * (x * 0.37 + p.turn).sin() + if end { 5. * ((23. - x) / 8.).clamp(0., 1.) } else { 0. };
        let down = (t * 0.85).min(most);
        let (top, low) = (edge - (t * 1.25 - down).clamp((t * 0.4).min(1.9), 3.4), edge + down);
        let cover = ((y - top) * k + 0.5).min((low - y) * k + 0.5).clamp(0., 1.) * (t * 2.).min(1.);
        // it throws a little shade on what is below
        let dark = if y > low { 0.36 * (-(y - low) / 1.1).exp() * (t / 2.).min(1.) * if down < most { 1. } else { (1.2 - (y - low)).clamp(0., 1.) } } else { 0. };
        let white = shade(&SNOW, (y - top) / (low - top).max(0.5));
        let a = cover + dark * (1. - cover);
        (std::array::from_fn(|i| (white[i] * cover + [40., 70., 110.][i] * dark * (1. - cover)) / a.max(0.001)), a)
    });
}

/// The glass is cold: misted along its edge, with ferns of ice in the lower corners.
fn frost(b: &mut Board, p: &Piece, end: bool) {
    let (k, all) = (b.k, b.everywhere());
    let (tone, share, mist) = if p.light { ([222., 238., 255.], 0.13, 0.5) } else { ([120., 160., 215.], 0.12, 0.18) };
    b.lay(all, |x, y| {
        let e = if end { inside(p, x, y) } else { y.min(p.high - y) };
        let m = mist * (-(e.max(0.) / 3.4).powi(2)).exp();
        let a = m + share * (1. - m);
        (std::array::from_fn(|i| (244. * m + tone[i] * share * (1. - m)) / a), a * (e * k + 0.5).clamp(0., 1.))
    });
    if end && p.round > 0. && !p.small {
        let (x, y) = (4., p.high - 3.5);
        let mut text = String::new();
        for (turn, long) in [(-62f32, 11.5f32), (-28., 13.), (-5., 9.5)] {
            let r = turn.to_radians();
            text += &format!("M{x} {y}L{} {}", x + r.cos() * long, y + r.sin() * long);
            for at in [0.4, 0.62, 0.8] {
                for by in [-0.8f32, 0.8] {
                    let (a, b) = (x + r.cos() * long * at, y + r.sin() * long * at);
                    text += &format!("M{a} {b}L{} {}", a + (r + by).cos() * long * 0.22, b + (r + by).sin() * long * 0.22);
                }
            }
        }
        b.line(&Path::new(&text), 0.7, |_, _| ([255.; 3], if p.light { 0.85 } else { 0.4 }));
    }
}

fn santa_hat(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 112., (2., 4.));
    // it sits askew
    let (sin, cos) = (-12f32).to_radians().sin_cos();
    let turn = move |(x, y): Point| { let (x, y) = (x - 50., y - 50.); (50. + x * cos - y * sin, 50. + x * sin + y * cos) };
    let back = move |x: f32, y: f32| { let (x, y) = (x - 50., y - 50.); (50. + x * cos + y * sin, 50. - x * sin + y * cos) };
    let path = |s: &str| Path::new(s).map(turn);
    const RED: [(f32, [f32; 3]); 3] = [(0., [255., 90., 82.]), (0.5, [217., 37., 43.]), (1., [150., 18., 29.])];
    b.fill(&path("M10 74C12 46 26 18 52 11C74 6 92 20 97 46C90 40 84 38 78 40C82 50 86 62 88 74z"), |x, y| { let (x, y) = back(x, y); (shade(&RED, (x - 10.) / 87. * 0.75 + (y - 8.) / 66. * 0.25), 1.) });
    b.line(&path("M78 40C70 34 62 33 55 36"), 3., |_, _| ([125., 13., 23.], 0.55));
    b.line(&path("M24 60C26 42 36 27 50 21"), 4., |_, _| ([255., 156., 146.], 0.7));
    let fur = |c: Point, r: f32| move |x: f32, y: f32| -> Ink { (shade(&[(0., [255.; 3]), (1., [203., 217., 235.])], ((x - c.0 + r * 0.2).hypot(y - c.1 + r * 0.4) / (1.6 * r)).powi(2)), 1.) };
    for (x, y, r) in [(97., 53., 12.), (8., 78., 10.), (21., 81., 11.), (36., 82.5, 11.5), (51., 82.5, 11.5), (66., 82., 11.5), (80., 80., 11.), (92., 76., 9.5)] {
        let c = turn((x, y));
        b.oval(c, (r, r), fur(c, r));
    }
    b.line(&path("M8 75Q50 81 92 72"), 9., |_, _| ([255.; 3], 0.9));
    b.image()
}

/// A little snow on an icon, wherever its outline faces up. The picture is larger than that of the icon: snow lies on it, not in it.
fn heap(i: &Image, thick: f32) -> (Image, usize) {
    let (n, more) = (i.size, (thick * 0.7).ceil() as usize);
    let top: Vec<Option<f32>> = (0..n).map(|x| (0..n * 5 / 8).find(|y| i.px[(y * n + x) * 4 + 3] > 120).map(|y| y as f32)).collect();
    let size = n + 2 * more;
    let mut b = Board::new(size as i32, size as i32, 1., (more as f32, more as f32));
    let (Some(first), Some(last)) = (top.iter().position(|t| t.is_some()), top.iter().rposition(|t| t.is_some())) else { return (b.image(), more) };
    let steep = |x: usize| {
        let near = |d: isize| (x as isize + d).try_into().ok().and_then(|k: usize| top.get(k).copied().flatten());
        near(-3).zip(near(3)).map_or(2., |(a, b)| (a - b).abs() / 6.)
    };
    // none where it is steep, and most in the middle
    let full: Vec<f32> = (0..n).map(|x| if top[x].is_none() { 0. } else {
        let u = (x - first.min(x)) as f32 / (last - first).max(1) as f32;
        (1.35 - steep(x)).clamp(0., 1.) * (4. * u * (1. - u)).max(0.).powf(0.35)
    }).collect();
    let soft = |x: usize| { let r = (thick * 0.3) as usize; let near = &full[x.saturating_sub(r)..(x + r + 1).min(n)]; near.iter().sum::<f32>() / near.len() as f32 };
    let depth: Vec<f32> = (0..n).map(|x| if top[x].is_some() { soft(x) * thick } else { 0. }).collect();
    let all = b.everywhere();
    b.lay(all, |x, y| {
        let at = x.floor();
        let Some((t, d)) = (at >= 0.).then(|| at as usize).and_then(|x| top.get(x).copied().flatten().map(|t| (t, depth[x]))).filter(|p| p.1 > 0.6) else { return ([0.; 3], 0.) };
        let u = x / thick;
        let (from, to) = (t - 0.5 * d, t + d * (0.62 + 0.14 * (u * 1.9 + 0.6).sin() + 0.1 * (u * 4.3).sin()));
        let cover = ((y - from + 0.5).min(to - y + 0.5)).clamp(0., 1.);
        let dark = if y > to { 0.3 * (-(y - to) / (thick * 0.14)).exp() } else { 0. };
        let white = shade(&SNOW, (y - from) / (to - from).max(1.));
        let a = cover + dark * (1. - cover);
        (std::array::from_fn(|i| (white[i] * cover + [40., 70., 110.][i] * dark * (1. - cover)) / a.max(0.001)), a)
    });
    (b.image(), more)
}

/// A crumb of it.
pub static CRUMB: Stuff = Stuff { key: "crumb", draw: crumb, size: (1.6, 3.8), wide: 46., up: 50., fall: 420., life: 0.6, turns: false };
fn crumb(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    b.oval((0., 0.), (0.9, 0.9), |_, y| (shade(&SNOW, (y + 1.) / 2.), 1.));
    b.image()
}

// ---------------------------------------------------------------- the year of the goat

const GOLD: [(f32, [f32; 3]); 4] = [(0., [255., 240., 194.]), (0.35, [233., 185., 92.]), (0.6, [197., 138., 44.]), (1., [255., 230., 166.])];

/// A fine line of gold around a piece, that ends in a cloud at both corners.
fn rim(b: &mut Board, p: &Piece, end: bool) {
    let (k, all) = (b.k, b.everywhere());
    b.lay(all, |x, y| {
        let y = if p.below { p.high - y } else { y };
        // the long bar has only the free one
        let e = if p.round == 0. { y } else if end { inside(p, x, y) } else { y.min(p.high - y) };
        let t = (y / p.high).clamp(0., 1.);
        let a = if t < 0.45 { 1. - t / 0.45 * 0.5 } else { 0.5 + (t - 0.45) / 0.55 * 0.25 };
        ([238., 192., 104.], a * ((0.65 - (e - 0.65).abs()) * k + 0.5).clamp(0., 1.))
    });
    if end && !p.small {
        for part in ["M1 9.5C-1.5 5.5 1.6 1.8 5.4 2.6C6.4 -.8 11.6 -1 12.8 2.4C16 1.2 19 3.6 18.2 6.4C21.6 5.6 24 7 26 9.5", "M12.8 2.4C14 5 11.8 7.2 9.6 6.6C7.8 6 8.2 3.8 9.8 4.2M5.4 2.6C3 3.4 2.8 6.4 5 6.8"] {
            b.line(&Path::new(part).map(|(x, y)| (3. + x * 0.9, if p.below { p.high - 1.2 - y * 0.9 } else { y * 0.9 - 1.2 })), 1.4, |x, y| (shade(&GOLD, (x - 3. + y) / 32.), 1.));
        }
    }
}

/// The glass is warm.
fn warm(b: &mut Board, p: &Piece, end: bool) {
    let (k, all) = (b.k, b.everywhere());
    let (tone, share) = if p.light { ([255., 158., 96.], 0.13) } else { ([150., 44., 34.], 0.2) };
    b.lay(all, |x, y| (tone, share * (if end { inside(p, x, y) } else { y.min(p.high - y) } * k + 0.5).clamp(0., 1.)));
}

/// It hangs from the middle of its upper edge. The curls on it are the horns of the goat.
fn lantern(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / HANG, (HANG / 2., 22.));
    let gold = |x: f32, y: f32| -> Ink { (shade(&GOLD, (x + y + 12.) / 24.), 1.) };
    b.lay(((-20., -18.), (20., 20.)), |x, y| ([255., 154., 74.], 0.42 * (1. - x.hypot(y - 1.) / 19.).max(0.).powf(1.6)));
    b.line(&Path::new("M0 -22L0 -9"), 1., gold);
    for x in [-1.8, 0., 1.8] {
        b.line(&Path::new(&format!("M{x} 10L{x} {}", if x == 0. { 18.2 } else { 16.8 })), 1.1, |_, _| ([226., 59., 54.], 1.));
    }
    b.oval((0., 0.), (10., 8.4), |x, y| (shade(&[(0., [255., 186., 100.]), (0.42, [238., 74., 52.]), (1., [165., 20., 31.])], (x / 12.4).hypot((y - 0.8) / 10.4)), 1.));
    b.line(&Path::new("M-5.4 -7C-8 -3 -8 3 -5.4 7M5.4 -7C8 -3 8 3 5.4 7"), 0.5, |_, _| ([125., 13., 23.], 0.6));
    b.line(&Path::new("M-.4 -2.6C-3.4 -5.4 -7 -3 -6 .6C-5.4 2.8 -2.6 2.8 -2.6 .8C-2.6 -.5 -4 -.6 -4.2 .4M.4 -2.6C3.4 -5.4 7 -3 6 .6C5.4 2.8 2.6 2.8 2.6 .8C2.6 -.5 4 -.6 4.2 .4M0 -1.4L0 3.6"), 1.05, |_, _| ([255., 224., 154.], 1.));
    for y in [-9., 9.] {
        b.fill(&Path::new(&format!("M-4.5 {}L4.5 {}L4.5 {}L-4.5 {}z", y - 1.2, y - 1.2, y + 1.2, y + 1.2)), gold);
    }
    b.image()
}

pub static GILT: Stuff = Stuff { key: "gilt", draw: |n| leaf(n, false), size: (2.6, 4.2), wide: 40., up: 34., fall: 90., life: 1.1, turns: true };

/// Snow on the lantern, in the same picture.
pub fn cap(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / HANG, (HANG / 2., 22.));
    b.fill(&Path::new("M-9.4 -3.4C-9 -6 -7 -8 -5 -8.6C-5.4 -11 -3 -11.8 0 -11.8C3 -11.8 5.4 -11 5 -8.6C7 -8 9 -6 9.4 -3.4C8.4 -2 7.4 -4.4 6 -4.2C4.8 -2.6 3.4 -5.4 1.8 -5.2C0.6 -3.4 -1 -5.6 -2.6 -5C-4 -2.8 -5.2 -4.8 -6.6 -4C-7.6 -2.4 -8.8 -2.4 -9.4 -3.4z"), |_, y| (shade(&SNOW, (y + 11.8) / 10.), 1.));
    b.image()
}

/// The light of what hangs, for a moment much brighter: as large as that, around its middle.
pub fn glow(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / HANG, (HANG / 2., HANG / 2.));
    let all = b.everywhere();
    b.lay(all, |x, y| {
        let d = x.hypot(y * 1.1) / 21.;
        (shade(&[(0., [255., 250., 222.]), (0.35, [255., 206., 110.]), (1., [255., 132., 44.])], d), (0.92 * (1. - d).max(0.).powf(1.5)).min(1.))
    });
    b.image()
}

// ---------------------------------------------------------------- what falls

/// What falls over the taskbar, whatever the theme is.
pub struct Fall {
    pub kinds: &'static [Bit], // one after the other
}
pub struct Bit {
    pub draw: fn(usize, bool) -> Image, // the bool: on a light taskbar
    pub size: (f32, f32),
    pub seen: (f32, f32),
    pub slow: f32, // how many seconds it takes, about
    pub flips: bool, // it turns over on its way, else it only turns around
}
const FAR: Bit = Bit { draw: dot, size: (2., 2.8), seen: (0.45, 0.65), slow: 10., flips: false };
pub static FLAKES: Fall = Fall { kinds: &[Bit { draw: star, size: (9., 12.), seen: (0.9, 1.), slow: 6.5, flips: false }, FAR, Bit { draw: dot, size: (3., 4.), seen: (0.8, 1.), slow: 7.5, flips: false }, FAR] };
pub static PETALS: Fall = Fall { kinds: &[Bit { draw: petal, size: (6.5, 8.5), seen: (0.9, 1.), slow: 7., flips: true }, Bit { draw: petal, size: (4., 5.), seen: (0.55, 0.75), slow: 10., flips: true }, Bit { draw: leaf, size: (3.2, 4.4), seen: (0.9, 1.), slow: 6., flips: true }] };

fn dot(n: usize, light: bool) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 2., (1., 1.));
    b.oval((0., 0.), (0.86, 0.86), |_, _| (if light { [150., 178., 214.] } else { [246., 250., 255.] }, 1.));
    b.image()
}

/// A flake with six arms.
pub fn star(n: usize, light: bool) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 15.6, (7.8, 7.8));
    let mut text = String::new();
    for a in (0..6).map(|a| (a as f32 * 60.).to_radians()) {
        for ((x, y), (u, v)) in [((0., 0.), (0., -6.)), ((0., -3.4), (-1.9, -5.)), ((0., -3.4), (1.9, -5.))] {
            let t = |x: f32, y: f32| (x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
            let ((x, y), (u, v)) = (t(x, y), t(u, v));
            text += &format!("M{x} {y}L{u} {v}");
        }
    }
    let p = Path::new(&text);
    b.line(&p, 2.4, |_, _| ([60., 96., 146.], if light { 0.4 } else { 0.2 }));
    b.line(&p, 1.3, |_, _| ([255.; 3], 1.));
    b.image()
}

fn petal(n: usize, _: bool) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 12., (6., 6.));
    let p = Path::new("M0 -5.2C4.4 -4 5 1 0 5.2C-5 1 -4.4 -4 0 -5.2z");
    b.fill(&p, |_, y| (shade(&[(0., [255., 196., 206.]), (1., [246., 112., 138.])], (y + 5.) / 10.), 1.));
    b.line(&Path::new("M0 -2L0 4"), 0.6, |_, _| ([214., 84., 112.], 0.5));
    b.image()
}

/// Leaf gold.
fn leaf(n: usize, _: bool) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 12., (6., 6.));
    b.fill(&Path::new("M-5 -2.4L3.4 -4L5 2.2L-2.6 4z"), |x, y| (shade(&GOLD, (x + y + 9.) / 18.), 1.));
    b.image()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Image;

    fn share(px: &[u8], w: usize, from: usize, to: usize, y: usize) -> f32 {
        (from..to).map(|x| px[(y * w + x) * 4 + 3] as f32 / 255.).sum::<f32>() / (to - from) as f32
    }

    #[test]
    fn snow_lies_on_the_edge_and_leaves_the_text_free() {
        for (round, k) in [(12., 1.), (12., 1.5), (0., 1.5)] {
            let p = Piece { high: 40., round, light: true, small: false, turn: 1., below: false };
            let t = &THEMES[0].over;
            for (draw, w) in [(t.end, t.wide), (t.middle, 200.)] {
                let mut b = Board::new((w * k) as i32, (46. * k) as i32, k, (0., ABOVE));
                draw(&mut b, &p);
                let (px, n) = (b.bytes(false), b.w as usize);
                let row = |y: f32| share(&px, n, (14. * k) as usize, (22. * k) as usize, ((y + ABOVE) * k) as usize);
                assert!(row(0.4) > 0.85, "{round} {k}: {}", row(0.4));
                assert!(row(13.) < 0.02 && row(-5.) == 0.);
                let free = share(&px, n, (24. * k) as usize, n, ((FREE + 0.3 + ABOVE) * k).ceil() as usize);
                assert!(free < 0.02, "{round} {k}: the colours of the bar cannot be read, {free}");
                assert!(px.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
            }
        }
    }

    #[test]
    fn at_the_top_of_the_screen_the_line_of_a_theme_is_at_the_lower_edge() {
        for t in &THEMES {
            for draw in [t.over.end, t.over.middle] {
                let sum = |below: bool| {
                    let mut b = Board::new(120, 57 * 2, 2., (0., ABOVE));
                    draw(&mut b, &Piece { high: 48., round: 0., light: true, small: false, turn: 1., below });
                    let px = b.bytes(false);
                    let half = px.len() / 2;
                    let of = |p: &[u8]| p.chunks_exact(4).map(|p| p[3] as u32).sum::<u32>();
                    (of(&px[..half]), of(&px[half..]))
                };
                let (up, down) = (sum(false), sum(true));
                assert!(t.turns && up.0 > 1000 && down.1 > 1000 && up.1 < up.0 / 20 && down.0 < down.1 / 20, "{} {up:?} {down:?}", t.key);
            }
        }
    }

    /// The window of the island ends there.
    #[test]
    fn nothing_on_the_edge_stands_higher_than_there_is_room_above_a_piece() {
        for (t, high, k) in THEMES.iter().flat_map(|t| [(t, 40., 1.), (t, 40., 1.5), (t, 252., 1.25)]) {
            for (draw, w, small) in [(t.over.end, t.over.wide, false), (t.over.end, 20., true), (t.over.middle, 208., false)] {
                let mut b = Board::new((w * k) as i32, ((high + ABOVE + 3.) * k) as i32, k, (0., ABOVE));
                draw(&mut b, &Piece { high, round: 12., light: false, small, turn: 2.6, below: false });
                let (px, n) = (b.bytes(false), b.w as usize * 4);
                let rows = ((ABOVE - dress::LIFT) * k) as usize;
                assert!(px[..rows * n].chunks(4).all(|p| p[3] < 40), "{} {high} {k} {w}", t.key);
                assert!(px.chunks(4).any(|p| p[3] > 150), "{} {high} {k} {w}", t.key);
            }
        }
    }

    #[test]
    fn a_heap_lies_on_the_outline_of_its_icon() {
        // a disc
        let n = 90usize;
        let px = (0..n * n).flat_map(|i| if ((i % n) as f32 - 45.).hypot((i / n) as f32 - 45.) < 36. { [90, 60, 200, 255] } else { [0; 4] }).collect();
        let (h, more) = heap(&Image { size: n, px }, 13.);
        let at = |x: usize, y: usize| h.px[((y + more) * h.size + x + more) * 4 + 3];
        assert!(at(45, 8) > 200 && at(45, 12) > 200, "on its top");
        assert!(at(45, 45) == 0 && at(12, 40) == 0 && at(80, 40) == 0, "not in the middle nor down the sides");
    }

    #[test]
    fn every_picture_shows_something_and_ends_before_its_edge() {
        let all = [santa_hat(80), lantern(84), star(24, true), petal(24, true), leaf(24, false), dot(24, true), crumb(24), fire::RED.kinds[0](24), fire::RED.kinds[1](24), (fire::RED.knot)(24)];
        for (k, i) in all.iter().enumerate() {
            let a = |x: usize, y: usize| i.px[(y * i.size + x) * 4 + 3];
            assert!(i.px.chunks(4).filter(|p| p[3] > 60).count() * 8 > i.size * i.size, "{k}");
            assert!((0..i.size).all(|v| a(0, v) < 120 && a(i.size - 1, v) < 120 && a(v, i.size - 1) < 120), "{k}");
        }
    }
}
