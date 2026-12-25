//! Task View. Its button on the bar is three windows, held like cards: under the pointer they fan out, and while Task View is open they lie
//! side by side, as it shows them. What happens to the taskbar meanwhile: `view`.
pub mod view;

use super::button::{Figure, Mood, Pose};
use crate::image::Image;
use crate::theme::{Theme, board::{Board, Path, shade}, gear};

/// The card at the back is only seen when they part.
pub const FIGURE: Figure = Figure { id: super::TASK_VIEW, pictures, pose, turn: |_, _, _| 0., shine: Some(shine) };

/// What they wear.
pub fn cards(t: Option<&Theme>) -> &gear::Cards {
    t.map_or(&gear::WINDOWS, |t| &t.cards)
}

/// Windows with a title each, and a little shade below.
fn pictures(t: Option<&Theme>) -> Vec<Image> {
    let c = cards(t);
    if let Some(f) = c.instead {
        return f();
    }
    c.tints.iter().enumerate().map(|(k, [top, low, bar])| {
        let mut b = Board::new(256, 256, 1., (44., 62.));
        let card = Path::new("M20 0L148 0Q168 0 168 20L168 112Q168 132 148 132L20 132Q0 132 0 112L0 20Q0 0 20 0z");
        for (y, a) in [(9., 0.08), (6., 0.1), (3., 0.12)] {
            b.fill(&Path::new("M20 0L148 0Q168 0 168 20L168 112Q168 132 148 132L20 132Q0 132 0 112L0 20Q0 0 20 0z").map(|p| (p.0, p.1 + y)), |_, _| ([20., 30., 50.], a));
        }
        b.fill(&card, |_, y| (if y < 30. { *bar } else { shade(&[(0., *top), (1., *low)], y / 132.) }, 1.));
        b.line(&Path::new("M18 2L150 2"), 3., |_, _| ([255.; 3], 0.5));
        if let Some(over) = c.over {
            over(&mut b, k);
        }
        b.image()
    }).collect()
}

/// Lights take turns, in the order in which they come.
fn shine(k: usize, t: f32, theme: Option<&Theme>) -> f32 {
    if cards(theme).instead.is_none() || k % 3 == 0 {
        return 1.;
    }
    0.5 + 0.5 * (t * 5.5 + (k % 3) as f32 * std::f32::consts::PI + (k / 3) as f32 * 0.9).sin()
}

/// Things that stand keep upright: they make room for each other and lean a little. What shines on them goes along.
fn standing(k: usize, mood: Mood) -> Pose {
    let [x, y, turn, size, seen] = match mood {
        Mood::Away => [0., 13., 0., 0.35, 0.],
        Mood::Rest => [[-6.6, 2., 0., 0.76, 1.], [6.8, 1.4, 0., 0.8, 1.], [0., 0., 0., 1., 1.]][k / 3],
        Mood::Over => [[-10.4, 1., -9., 0.86, 1.], [10.6, 0.6, 9., 0.9, 1.], [0., -1.6, 0., 1.12, 1.]][k / 3],
        Mood::Open => [[-11.4, 3.2, 0., 0.7, 1.], [11.4, 3.2, 0., 0.7, 1.], [0., -1.4, 0., 1.16, 1.]][k / 3],
    };
    [x, y, turn, size, if k % 3 == 0 || mood != Mood::Rest { seen } else { 0. }]
}

fn pose(k: usize, mood: Mood, theme: Option<&Theme>) -> Pose {
    if cards(theme).instead.is_some() {
        return standing(k, mood);
    }
    match mood {
        Mood::Away => [0., 13., 0., 0.35, 0.],
        Mood::Rest => [[1., -1., 0., 0.9, 0.], [4., -3.8, 0., 1., 1.], [-3.2, 3.6, 0., 1., 1.]][k],
        Mood::Over => [[8.2, -4.4, 15., 0.94, 1.], [0.6, -4.4, 1., 0.97, 1.], [-7., 1.6, -13., 1., 1.]][k],
        Mood::Open => [[10.6, -6.6, 0., 0.68, 1.], [10.6, 6.6, 0., 0.68, 1.], [-7.4, 0., 0., 1.02, 1.]][k],
    }
}
