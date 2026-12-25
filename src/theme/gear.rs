//! What the magnifying glass of the search and the windows of Task View wear. How they are shaped and how they move is their own affair
//! (`items`); a theme only says which colours they have and what lies on them, and does not know who asks. Without a theme it is `PLAIN` and
//! `WINDOWS`.
use super::{SNOW, board::{Board, Path, shade}, star};
use crate::{frame, image::Image};
use windows::Win32::Foundation::COLORREF;
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

type Rgb = [f32; 3];

pub struct Glass {
    pub ring: [Rgb; 2], // from the upper left to the lower right
    pub grip: [Rgb; 2],
    pub over: Option<fn(&mut Board)>, // the middle of the glass is at 0, 0, its outer edge at 62, and the grip goes down to 92, 92
    pub glow: Rgb, // in it, while the search is open
    pub find: fn(usize) -> Image, // what it finds where there is no text
    pub spins: bool, // that turns
}

pub struct Cards {
    pub tints: [[Rgb; 3]; 3], // for each, from the back to the front: its upper edge, its lower one, its title
    pub over: Option<fn(&mut Board, usize)>, // the card is 168 wide and 132 high
    pub sheds: bool, // something falls off when they part
    /// Something else than windows: three things that stand, from the back to the front, each followed by what shines on it, in two sets
    /// that take turns.
    pub instead: Option<fn() -> Vec<Image>>,
}

pub const PLAIN: Glass = Glass { ring: [[116., 204., 255.], [14., 104., 214.]], grip: [[46., 136., 232.], [10., 84., 186.]], over: None, glow: [96., 186., 255.], find: twinkle, spins: true };
pub const WINDOWS: Cards = Cards {
    tints: [[[96., 176., 246.], [44., 118., 214.], [200., 228., 255.]], [[158., 168., 184.], [112., 124., 142.], [206., 213., 224.]], [[255.; 3], [206., 215., 229.], [150., 164., 186.]]],
    over: None,
    sheds: false,
    instead: None,
};

/// A star with four points, and a small one beside it.
fn twinkle(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 200., (100., 100.));
    let gold = |x: f32, y: f32| (shade(&[(0., [255., 226., 120.]), (1., [240., 150., 20.])], (x + y + 100.) / 200.), 1.);
    b.fill(&Path::new("M-8 -88 Q6 -20 72 6 Q6 26 -8 96 Q-20 26 -88 6 Q-20 -20 -8 -88z"), gold);
    b.fill(&Path::new("M62 -84 Q66 -62 88 -56 Q66 -50 62 -28 Q58 -50 36 -56 Q58 -62 62 -84z"), gold);
    b.image()
}

// ---------------------------------------------------------------- christmas

pub const CANDY: Glass = Glass { ring: [[255., 120., 108.], [176., 22., 32.]], grip: [[255.; 3], [226., 230., 240.]], over: Some(candy), glow: [255., 214., 150.], find: |n| star(n, true), spins: true };
pub const TREES: Cards = Cards { sheds: true, instead: Some(trees), ..WINDOWS };

/// Stripes around the grip, and ice along the inner edge of the glass.
fn candy(b: &mut Board) {
    b.lay(((40., 40.), (104., 104.)), |x, y| {
        let (along, across) = ((x + y) / 1.414, (x - y) / 1.414);
        let cover = (11.5 - across.abs()).min(along - 68.).min(136. - along).clamp(0., 1.);
        let red = ((along + across * 0.9) / 11.).rem_euclid(2.);
        ([214., 34., 42.], cover * (red.min(2. - red) * 11. - 5.).clamp(0., 1.))
    });
    b.lay(((-62., -62.), (62., 62.)), |x, y| {
        let (d, a) = (x.hypot(y), y.atan2(x));
        let deep = 9. + 5. * (a * 3. + 0.6).sin() + 2.5 * (a * 11.).sin();
        ([244., 250., 255.], ((d - (47. - deep)) / 6.).clamp(0., 1.) * (48. - d).clamp(0., 1.) * 0.92)
    });
}

/// Three firs under the snow, and their lights.
fn trees() -> Vec<Image> {
    [([42., 122., 92.], [16., 70., 56.]), ([48., 134., 94.], [18., 78., 58.]), ([62., 160., 100.], [20., 92., 60.])].into_iter().enumerate().flat_map(|(k, (top, low))| [fir(top, low, k == 2), lights(0, k == 2), lights(1, k == 2)]).collect()
}

fn fir(top: Rgb, low: Rgb, star: bool) -> Image {
    let mut b = Board::new(256, 256, 1., (128., 134.));
    b.oval((0., 78.), (40., 8.), |x, y| ([20., 34., 60.], 0.28 * (1. - (x / 40.).hypot(y / 8.)).max(0.)));
    b.fill(&Path::new("M-10 48L10 48L12 78L-12 78z"), |x, _| (shade(&[(0., [150., 104., 66.]), (1., [92., 58., 34.])], (x + 12.) / 24.), 1.));
    // from the lowest up, each a little over the one below it
    for (y, wide, high) in [(54., 66., 84.), (6., 53., 72.), (-38., 38., 58.)] {
        let p = Path::new("M0 -1C0.24 -0.62 0.6 -0.3 1 -0.14Q0.86 0.02 0.62 -0.02Q0.42 0.12 0.2 0.02Q0 0.14 -0.2 0.02Q-0.42 0.12 -0.62 -0.02Q-0.86 0.02 -1 -0.14C-0.6 -0.3 -0.24 -0.62 0 -1z").map(|p| (p.0 * wide, y + p.1 * high));
        b.fill(&p, |x, v| (shade(&[(0., top), (1., low)], (v - y + high) / high * 0.75 + (x / wide + 1.) * 0.16), 1.));
        // snow on its shoulders
        let s = Path::new("M0 -1.02C0.24 -0.64 0.6 -0.32 1.02 -0.16Q0.94 -0.04 0.8 -0.14Q0.7 -0.1 0.6 -0.24Q0.5 -0.2 0.4 -0.38Q0.3 -0.3 0.22 -0.5Q0.12 -0.4 0.04 -0.56Q-0.06 -0.42 -0.16 -0.54Q-0.26 -0.32 -0.38 -0.42Q-0.46 -0.18 -0.6 -0.26Q-0.7 -0.06 -0.84 -0.14Q-0.96 -0.02 -1.02 -0.16C-0.6 -0.32 -0.24 -0.64 0 -1.02z").map(|p| (p.0 * wide, y + p.1 * high));
        b.fill(&s, |_, v| (shade(&SNOW, (v - y + high) / high * 0.9), 1.));
    }
    for (x, y, c) in BALLS {
        b.oval((x, y), (6.5, 6.5), |u, v| (shade(&[(0., c.map(|v| v * 0.86 + 34.)), (1., c.map(|v| v * 0.55))], (u - x + v - y + 9.) / 18.), 1.));
    }
    if star {
        b.fill(&Path::new("M0 -118L6 -103L22 -102L10 -92L14 -77L0 -86L-14 -77L-10 -92L-22 -102L-6 -103z"), |x, y| (shade(&LEAF, (x + y + 118.) / 50.), 1.));
    }
    b.image()
}

const BALLS: [(f32, f32, Rgb); 8] = [(-9., -52., [255., 76., 70.]), (13., -44., [255., 206., 84.]), (-26., -10., [96., 186., 255.]), (4., -14., [255., 206., 84.]), (28., -6., [255., 76., 70.]), (-38., 38., [255., 206., 84.]), (-6., 34., [255., 76., 70.]), (34., 36., [96., 186., 255.])];

/// Every second one of them, lit.
fn lights(set: usize, star: bool) -> Image {
    let mut b = Board::new(256, 256, 1., (128., 134.));
    let mut glow = |x: f32, y: f32, r: f32, c: Rgb| {
        b.oval((x, y), (r, r), |u, v| (c, 0.75 * (1. - (u - x).hypot(v - y) / r).max(0.).powf(1.4)));
        b.oval((x, y), (6., 6.), |_, _| (c.map(|v| v * 0.35 + 166.), 1.));
    };
    BALLS.iter().skip(set).step_by(2).for_each(|(x, y, c)| glow(*x, *y, 20., *c));
    if star {
        glow(0., -96., 34., [255., 226., 130.]);
    }
    b.image()
}

// ---------------------------------------------------------------- the year of the goat

pub const GOLD: Glass = Glass { ring: [[255., 232., 150.], [190., 122., 30.]], grip: [[226., 164., 62.], [160., 96., 22.]], over: Some(knot), glow: [255., 206., 110.], find: fortune, spins: false };
const RED: [Rgb; 3] = [[238., 74., 58.], [178., 20., 28.], [238., 74., 58.]];
pub const PACKETS: Cards = Cards { tints: [[[206., 48., 42.], [140., 12., 22.], [206., 48., 42.]], [[222., 60., 48.], [160., 16., 25.], [222., 60., 48.]], RED], over: Some(packet), ..WINDOWS };
const LEAF: [(f32, Rgb); 3] = [(0., [255., 236., 160.]), (0.5, [236., 184., 78.]), (1., [186., 120., 30.])];

/// A red string around the grip.
fn knot(b: &mut Board) {
    let red = |x: f32, y: f32| (shade(&[(0., [244., 84., 70.]), (1., [166., 14., 26.])], (x + y - 60.) / 90.), 1.);
    b.line(&Path::new("M52 64Q40 92 50 112M52 64Q58 92 68 110"), 6., red);
    for (x, y) in [(66., 38.), (38., 66.)] {
        b.oval((x, y), (13., 13.), red);
        b.oval((x, y), (5., 5.), |_, _| ([120., 8., 18.], 0.8));
    }
    b.oval((53., 53.), (10., 10.), red);
}

/// A red packet: its flap, gold along the edges, and a coin that holds it.
fn packet(b: &mut Board, _: usize) {
    let gold = |x: f32, y: f32| (shade(&LEAF, (x + y) / 300.), 1.);
    b.fill(&Path::new("M4 3L84 66L164 3z"), |_, y| (shade(&[(0., [250., 96., 76.]), (1., [196., 30., 34.])], y / 66.), 1.));
    b.line(&Path::new("M4 5L84 68L164 5"), 5., gold);
    b.line(&Path::new("M20 3L148 3Q165 3 165 20L165 112Q165 129 148 129L20 129Q3 129 3 112L3 20Q3 3 20 3z"), 6., gold);
    b.oval((84., 66.), (24., 24.), gold);
    b.fill(&Path::new("M75 57L93 57L93 75L75 75z"), |_, _| ([176., 22., 28.], 1.));
}

/// "Good fortune", as it is hung on doors: gold on a red square that stands on its corner.
fn fortune(n: usize) -> Image {
    let mut b = Board::new(n as i32, n as i32, n as f32 / 200., (100., 100.));
    b.fill(&Path::new("M0 -96L96 0L0 96L-96 0z"), |x, y| (shade(&[(0., [240., 70., 56.]), (1., [172., 16., 26.])], (x + y + 100.) / 200.), 1.));
    b.line(&Path::new("M0 -82L82 0L0 82L-82 0z"), 6., |x, y| (shade(&LEAF, (x + y + 80.) / 160.), 1.));
    const SIZE: i32 = 160;
    if let Some(p) = letter("福", SIZE) {
        b.lay(((-54., -54.), (54., 54.)), |x, y| {
            let at = |v: f32| (((v + 54.) / 108. * SIZE as f32) as i32).clamp(0, SIZE - 1);
            (shade(&LEAF, (x + y + 80.) / 200.), p.at(at(x), at(y))[1] as f32 / 255.)
        });
    }
    b.image()
}

/// A letter in white on black, as large as the picture.
fn letter(c: &str, n: i32) -> Option<frame::Picture> {
    frame::paint(n, n, |dc| unsafe {
        let font = CreateFontW(-n * 94 / 100, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, ANTIALIASED_QUALITY, 0, w!("KaiTi"));
        let old = SelectObject(dc, font.into());
        SetTextColor(dc, COLORREF(0xFFFFFF));
        SetBkMode(dc, TRANSPARENT);
        let mut r = windows::Win32::Foundation::RECT { left: 0, top: 0, right: n, bottom: n };
        let done = DrawTextW(dc, &mut c.encode_utf16().collect::<Vec<_>>(), &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP) != 0;
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        done
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_found_fills_its_picture_and_has_soft_edges() {
        for g in [PLAIN, CANDY, GOLD] {
            let i = (g.find)(120);
            let alpha: Vec<u8> = i.px.chunks(4).map(|p| p[3]).collect();
            assert!(alpha.iter().filter(|a| **a > 200).count() > alpha.len() / 12 && alpha.iter().any(|a| (30..220).contains(a)));
            assert!(i.px.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
        }
    }

    #[test]
    fn the_letter_is_there() {
        let p = letter("福", 100).unwrap();
        let white = p.px.chunks(4).filter(|c| c[1] > 128).count();
        assert!((800..6000).contains(&white), "{white}");
    }
}
