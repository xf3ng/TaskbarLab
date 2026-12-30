//! What is on the taskbar right now, as one table. `sense` fills it in, everything that draws reads it and does not know
//! where any of it comes from.
use crate::{image::Image, items::search::Found, native::{Button, union}};
use windows::Win32::Foundation::RECT;

/// Places along a button where its colour is known.
pub const TONES: usize = 5;
pub type Tone = [f32; 4]; // red, green, blue and how much of it covers what is below

/// The running mark at a button: how long it is and its colour (blue, green, red). No length = it does not run.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Mark {
    pub width: f32,
    pub color: [u8; 3],
    pub done: f32, // of a download or a copy, 0 to 1. Its colour is that of this part then
}

impl Mark {
    /// Whether it is no mark but the line of a download or a copy. That is 24 units long, wherever the window is, and the mark of the app in front 16.
    pub fn progress(&self, u: f32) -> bool {
        self.width > 20. * u
    }
}

#[derive(Clone)]
pub struct App {
    pub button: Button,
    pub windows: u8, // how many it has open, as far as the system tells
    pub mark: Mark,
    pub lit: f32, // how much lighter or darker than the bar the button is
    pub tint: Option<[Tone; TONES]>, // it has a colour: a message, the progress of a copy
    pub badge: Option<Image>,
    pub empty: bool, // the system shows no icon on it: Explorer loses some now and then, until it is started anew
    pub native: Option<Image>, // the system's icon, for an app we have none for
}

impl std::ops::Deref for App {
    type Target = Button;
    fn deref(&self) -> &Button {
        &self.button
    }
}

/// What the widgets, the tray or the search box show, without what is behind it.
#[derive(Clone, PartialEq)]
pub struct Side {
    pub rect: RECT, // in taskbar coordinates
    pub color: Vec<u8>, // icons: blue, green, red and how much covers what is below, premultiplied
    pub ink: Vec<u8>, // text and signs of one colour: how much there is of it
}

#[derive(Clone, Default)]
pub struct State {
    pub bar: RECT,
    pub apps: Vec<App>,
    pub widgets: Vec<Button>,
    pub tray: Vec<Button>,
    pub search: Found, // what is in the search box, when it is more than an icon
    pub sides: Option<[Option<Side>; 2]>, // the widgets and the tray, when they are wanted for glass
}

impl State {
    pub fn buttons(&self) -> impl Iterator<Item = &Button> + Clone {
        self.apps.iter().map(|a| &a.button)
    }

    /// Where the widgets, the apps and the tray are.
    pub fn spans(&self) -> [Option<RECT>; 3] {
        [union(&self.widgets), union(self.buttons()), union(&self.tray)]
    }

    /// How many buttons have lost their icon.
    pub fn holes(&self) -> usize {
        self.apps.iter().filter(|a| a.empty).count()
    }

    pub fn count(&self) -> (usize, usize, usize) {
        (self.apps.len(), self.widgets.len(), self.tray.len())
    }

    /// While buttons slide, what is seen of them is a mix of two places: what was known of each app counts on.
    pub fn keep(&mut self, old: &State) {
        for a in &mut self.apps {
            let o = old.apps.iter().find(|o| o.id == a.id);
            a.mark = o.map_or(Mark::default(), |o| o.mark);
            a.lit = o.map_or(0., |o| o.lit);
            a.tint = o.and_then(|o| o.tint);
            a.badge = o.and_then(|o| o.badge.clone());
            a.empty = o.is_some_and(|o| o.empty);
            a.native = o.and_then(|o| o.native.clone());
        }
        self.search = old.search.clone();
        if self.sides.is_some() && old.sides.is_some() {
            self.sides = old.sides.clone();
        }
    }

    /// Whether both look the same. Names can differ, they are not drawn.
    pub fn same(&self, o: &State) -> bool {
        let row = |a: &[Button], b: &[Button]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.id == b.id && a.rect == b.rect);
        self.bar == o.bar && row(&self.widgets, &o.widgets) && row(&self.tray, &o.tray) && self.search == o.search && self.sides == o.sides
            && self.apps.len() == o.apps.len()
            && self.apps.iter().zip(&o.apps).all(|(a, b)| a.id == b.id && a.rect == b.rect && a.windows == b.windows && a.mark == b.mark && (a.lit - b.lit).abs() < 0.02 && a.tint == b.tint && a.empty == b.empty && a.badge == b.badge && a.native == b.native)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, at: i32) -> App {
        let button = Button { id: id.into(), name: id.into(), rect: RECT { left: at, top: 0, right: at + 44, bottom: 48 } };
        App { button, windows: 1, mark: Mark { width: 6., color: [1, 2, 3], done: 0. }, lit: 0., tint: None, badge: Some(Image { size: 1, px: vec![9; 4] }), empty: false, native: None }
    }

    #[test]
    fn sliding_buttons_keep_what_was_known_of_them() {
        let old = State { apps: vec![app("a", 0), app("b", 44)], ..Default::default() };
        let mut new = State { apps: vec![app("c", 0), app("a", 44), app("b", 88)], ..Default::default() };
        new.apps[1].badge = None;
        new.apps[2].mark.width = 40.;
        new.keep(&old);
        assert!(new.apps[0].badge.is_none() && new.apps[0].mark.width == 0.);
        assert!(new.apps[1].badge.is_some());
        assert_eq!(new.apps[2].mark.width, 6.);
        assert_eq!(new.apps[2].rect.left, 88);
    }

    #[test]
    fn a_new_title_is_no_new_look() {
        let old = State { apps: vec![app("a", 0)], ..Default::default() };
        let mut new = old.clone();
        new.apps[0].button.name = "another title".into();
        assert!(new.same(&old));
        new.apps[0].badge = None;
        assert!(!new.same(&old));
    }
}
