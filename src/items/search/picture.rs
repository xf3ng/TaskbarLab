//! What the magnifying glass is made of. Which colours it has and what lies on it is told by the theme (`theme::gear`).
use crate::image::Image;
use crate::theme::{board::{Board, Path, shade}, gear::Glass};

/// In a picture 256 wide: from the middle of the glass to the outer edge of its ring, and how thick that is.
pub const RING: f32 = 62.;
pub const THICK: f32 = 16.;

fn board() -> Board {
    Board::new(256, 256, 1., (128., 128.))
}

/// How much of a place the ring covers.
fn around(x: f32, y: f32) -> f32 {
    THICK / 2. - (x.hypot(y) - RING + THICK / 2.).abs() + 0.5
}

/// The ring and its grip.
pub fn ring(g: &Glass) -> Image {
    let mut b = board();
    let (all, grip) = (((-70., -70.), (112., 112.)), Path::new("M47 47L90 90"));
    let two = |c: &[[f32; 3]; 2], t: f32| shade(&[(0., c[0]), (1., c[1])], t);
    // its lower side
    b.lay(all, |x, y| ([10., 26., 52.], around(x - 1.5, y - 5.).clamp(0., 1.) * 0.3));
    b.line(&Path::new("M46 51L89 95"), 21., |_, _| ([10., 26., 52.], 0.3));
    b.line(&grip, 21., |x, y| (two(&g.grip, (x + y - 94.) / 90.), 1.));
    b.lay(all, |x, y| (two(&g.ring, ((x + y) / RING + 1.) / 2.), around(x, y).clamp(0., 1.)));
    // light from above
    b.lay(all, |x, y| ([255.; 3], (around(x, y) - 3.).min(18. - (x + 37.).hypot(y + 37.)).clamp(0., 1.) * 0.8));
    if let Some(over) = g.over {
        over(&mut b);
    }
    b.image()
}

/// The same in one colour, like the text beside it.
pub fn sign(tone: f32) -> Image {
    let mut b = board();
    b.line(&Path::new("M46 46L90 90"), 20., |_, _| ([tone; 3], 1.));
    b.lay(((-70., -70.), (70., 70.)), |x, y| ([tone; 3], around(x, y).clamp(0., 1.)));
    b.image()
}

/// What is in the ring: clear glass with light on it, or a light of its own.
pub fn pane(glow: Option<[f32; 3]>) -> Image {
    let mut b = board();
    let r = RING - THICK * 0.6;
    b.lay(((-r, -r), (r, r)), |x, y| {
        let (d, inside) = (x.hypot(y), (r - x.hypot(y)).clamp(0., 1.));
        match glow {
            Some(c) => (shade(&[(0., [255.; 3]), (0.5, c), (1., c)], d / r), inside),
            None => (shade(&[(0., [255.; 3]), (1., [196., 222., 246.])], ((x + y) / r + 1.4) / 2.8), inside * 0.8),
        }
    });
    if glow.is_none() {
        b.line(&Path::new("M-30 8Q-28 -24 4 -32"), 7., |_, _| ([255.; 3], 0.95));
    }
    b.image()
}
