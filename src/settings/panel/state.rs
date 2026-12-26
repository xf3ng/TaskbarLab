//! What is chosen, what of that is kept for the next start, and what the window shows of it just now.
use super::{art::Art, rows::{LINES, ROWS}, scene::{Look, Scene, WAYS}};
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

/// The settings if they changed since the last call.
pub fn take() -> Option<Config> {
    S.with_borrow_mut(|s| std::mem::take(&mut s.changed).then(|| s.config.clone()).flatten())
}

/// Moves on what moves in the window. True while there is more to come.
pub fn step(dt: f32) -> bool {
    let c = config();
    S.with_borrow_mut(|s| {
        let mut to = [0.; WAYS];
        LINES.iter().enumerate().for_each(|(k, row)| to[k] = (ROWS[*row].get)(&c) as f32);
        to[4..].copy_from_slice(&[c.pull as u8 as f32, c.tiles as u8 as f32, s.auto as u8 as f32, words::now() as f32]);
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
    fn all_comes_to_rest_and_a_new_click_turns_it() {
        step(f32::INFINITY);
        change(|c| (c.layout, c.falling) = (2, 2));
        step(0.03);
        change(|c| (c.layout, c.falling) = (0, 0));
        let steps = (0..600).take_while(|_| step(0.007)).count();
        assert!(steps < 300, "{steps}");
        assert!(S.with_borrow(|s| s.scene.look() == Look::of(&config()) && s.scene.ways()[3] == 0.));
    }
}
