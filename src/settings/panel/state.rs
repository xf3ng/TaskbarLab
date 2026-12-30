//! What is chosen, what of that is kept for the next start, and what the window shows of it just now.
use super::{art::Art, rows::{EXTRA, LINES, ROWS}, scene::{Look, Scene, WAYS}};
use crate::{config::Config, settings::words};
use std::{cell::RefCell, rc::Rc};
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::InvalidateRect;

/// Something that can be clicked, and reached with the keyboard.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Choice(usize, usize), // a row, and one of its choices
    Switch(usize),
    Auto,
    Lang(usize),
    Keys(usize), // for a picture of the screen, for pinning, for the island
    Native,
    Quit,
    More, // the other page
    Back,
    Keep,
}

#[derive(Default)]
pub struct State {
    pub config: Option<Config>,
    pub kept: Config, // as it is at every start
    pub changed: bool,
    pub hwnd: Option<HWND>,
    pub screen: isize, // the one it was on when its button came there
    pub zoom: Option<f32>, // how large it was made by hand
    pub art: Option<Rc<Art>>,
    pub auto: bool,
    pub error: String,
    pub more: bool, // the other page is shown
    pub hot: Option<Spot>,
    pub focus: Option<Spot>, // shown once the keyboard is used
    pub record: Option<(usize, bool)>, // keys are being chosen: which, and whether some were refused
    pub scene: Scene,
}
thread_local! { pub static S: RefCell<State> = RefCell::default(); }

pub fn init(c: Config, kept: Config) {
    words::speak(kept.lang);
    S.with_borrow_mut(|s| (s.config, s.kept) = (Some(c), kept));
}

/// Keeps all that is chosen for the next start.
pub fn keep() {
    S.with_borrow_mut(|s| {
        s.kept = s.config.clone().unwrap_or_default();
        s.kept.save();
    });
    redraw();
}

pub fn config() -> Config {
    S.with_borrow(|s| s.config.clone().unwrap_or_default())
}

pub fn change(f: impl FnOnce(&mut Config)) {
    S.with_borrow_mut(|s| {
        f(s.config.get_or_insert_default());
        s.changed = true;
    });
    redraw();
}

/// What the card of the island shows: only how the taskbar looks. What else was changed is not its concern, neither the way back nor for good.
pub mod looks {
    use super::*;
    use crate::settings::panel::rows::MAIN;

    fn copy(from: &Config, to: &mut Config) {
        MAIN.iter().chain(&LINES).for_each(|r| (ROWS[*r].set)(to, (ROWS[*r].get)(from)));
    }

    pub fn pick(row: usize, k: usize) {
        change(|c| (ROWS[row].set)(c, k));
    }

    /// Whether some of it goes with the end of the program.
    pub fn unsaved() -> bool {
        S.with_borrow(|s| s.config.as_ref().is_some_and(|c| MAIN.iter().chain(&LINES).any(|r| (ROWS[*r].get)(c) != (ROWS[*r].get)(&s.kept))))
    }

    pub fn undo() {
        let kept = S.with_borrow(|s| s.kept.clone());
        change(|c| copy(&kept, c));
    }

    pub fn keep() {
        S.with_borrow_mut(|s| {
            if let Some(c) = &s.config {
                copy(c, &mut s.kept);
            }
            #[cfg(not(test))]
            s.kept.save();
        });
        redraw();
    }
}

/// The settings if they changed since the last call.
pub fn take() -> Option<Config> {
    S.with_borrow_mut(|s| std::mem::take(&mut s.changed).then(|| s.config.clone()).flatten())
}

/// Moves on what moves in the window. True while there is more to come.
pub fn step(dt: f32) -> bool {
    let c = config();
    S.with_borrow_mut(|s| {
        let mut to = [0.; WAYS];
        LINES.iter().chain(&EXTRA).enumerate().for_each(|(k, row)| to[k] = (ROWS[*row].get)(&c) as f32);
        to[LINES.len() + EXTRA.len()..].copy_from_slice(&[s.auto as u8 as f32, words::now() as f32]);
        s.scene.step(&Look::of(&c.shown()), &to, dt)
    })
}

pub fn redraw() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        let _ = unsafe { InvalidateRect(Some(h), None, false) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_island_keeps_and_takes_back_nothing_but_looks() {
        S.with_borrow_mut(|s| s.kept = Config { glass: 1, ..Config::default() });
        change(|c| *c = Config { glass: 1, island: true, ..Config::default() });
        assert!(!looks::unsaved(), "that the island is on is no look");
        looks::pick(crate::settings::panel::rows::THEME, 1);
        looks::pick(crate::settings::panel::rows::GLASSES, 0);
        assert!(looks::unsaved());
        looks::undo();
        assert_eq!(config(), Config { glass: 1, island: true, ..Config::default() }, "and it is still on");
        looks::pick(crate::settings::panel::rows::FALL, 2);
        looks::keep();
        assert!(!looks::unsaved() && S.with_borrow(|s| s.kept == Config { glass: 1, falling: 2, ..Config::default() }));
    }

    #[test]
    fn all_comes_to_rest_and_a_new_click_turns_it() {
        step(f32::INFINITY);
        change(|c| (c.layout, c.falling) = (2, 2));
        step(0.03);
        change(|c| (c.layout, c.falling) = (0, 0));
        let steps = (0..600).take_while(|_| step(0.007)).count();
        assert!(steps < 300, "{steps}");
        assert!(S.with_borrow(|s| s.scene.look() == Look::of(&config()) && s.scene.ways()[4] == 0.));
    }
}
