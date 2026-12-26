//! The layouts of the taskbar, as data. Whoever draws a part of it looks up what is said about that part, and nobody asks which layout it is.
//! Another one is another entry here; the settings show it by themselves.
use crate::{bar::here, settings::words::T};
use std::sync::atomic::Ordering::Relaxed;

pub struct Plan {
    pub name: T,
    pub parts: bool,  // the widgets, the apps and the tray are a piece each, else all is one long bar
    pub sides: Sides,
}

/// What is below the widgets and the tray. How that is done is up to the material.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sides {
    Framed,  // a piece like that of the apps
    Pointer, // only while the pointer is there: else they lie on the wallpaper
}

const LONG: Plan = Plan { name: T("原生", "原生", "Native"), parts: false, sides: Sides::Framed };

/// In the order of the settings, and with these numbers in the file.
pub static PLANS: [Plan; 3] = [
    LONG,
    Plan { name: T("分段", "分段", "Split"), parts: true, ..LONG },
    // only the apps have a frame, and that is the very same
    Plan { name: T("聚焦", "聚焦", "Focus"), parts: true, sides: Sides::Pointer },
];
pub const SPLIT: usize = 1;

/// The layout of this taskbar from now on.
pub fn set(k: usize) {
    here().plan.store(k.min(PLANS.len() - 1), Relaxed);
}

/// The one it has.
pub fn now() -> &'static Plan {
    &PLANS[here().plan.load(Relaxed)]
}

/// The number of the one it has.
pub fn number() -> usize {
    here().plan.load(Relaxed)
}

/// The next one on the way from one layout to another. Only one thing changes at a time: the long bar parts into plain pieces, and those are
/// changed when they are there. Back it goes the same way.
pub fn next(from: usize, to: usize) -> usize {
    if PLANS[from].parts == PLANS[to].parts || from == SPLIT || to == SPLIT { to } else { SPLIT }
}

impl PartialEq for Plan {
    fn eq(&self, o: &Self) -> bool {
        std::ptr::eq(self, o)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_the_long_bar_and_what_is_made_of_the_pieces_there_are_plain_pieces() {
        assert_eq!([(0, 1), (0, 2), (1, 2), (2, 1), (2, 0), (1, 0), (2, 2)].map(|(a, b)| next(a, b)), [1, 1, 2, 1, 1, 0, 2]);
        for (a, b) in (0..PLANS.len()).flat_map(|a| (0..PLANS.len()).map(move |b| (a, b))) {
            let (mut at, mut steps) = (a, 0);
            while at != b {
                (at, steps) = (next(at, b), steps + 1);
                assert!(steps <= 2, "it arrives");
            }
        }
    }
}
