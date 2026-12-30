//! One of the last pictures, larger, beside the card while the pointer is on the small one. It is only looked at: clicks go through it.
//! Its window has room for the largest one and stays where it is; what is seen of it is cut to the picture that is shown.
use crate::canvas::{Canvas, Sheet, color, soft, step};
use crate::flyout::{self, CORNER, Glass};
use crate::{frame::Picture, light, pen::{self, Side}, snap::{Kept, VIEW}, theme::Suit};
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const PAD: f32 = 8.; // around the picture, and between this and the card
const FOOT: f32 = 27.; // when it was taken, and how large it is
const LEAST: f32 = 128.; // for those words
/// How long the pointer has to be on it, and how long it may be between two of them, seconds.
const REST: f32 = 0.3;
const GAP: f32 = 0.12;

pub struct View {
    cv: Canvas,
    sheet: Sheet,
    body: ContainerVisual,
    cut: CompositionRoundedRectangleGeometry,
    glass: Glass,
    face: SpriteVisual,
    room: Option<(RECT, bool)>, // of the window, and whether that is above the card
    drawn: Option<(u64, RECT, f32, bool)>, // which one, and for what
    on: bool,
    rest: f32, // for how long the pointer is on one, or on none
    seen: f32,
    there: bool, // the window
}

impl View {
    /// `card`: its window. This one stays above it.
    pub fn new(cv: &Canvas, card: HWND) -> Result<Self> {
        let sheet = Sheet::beside(cv.clone(), w!("taskbar_lab_view"), Some(card))?;
        let body = cv.group(&sheet.root)?;
        let cut = cv.c.CreateRoundedRectangleGeometry()?;
        body.SetClip(&cv.c.CreateGeometricClipWithGeometry(&cut)?)?;
        body.SetOpacity(0.)?;
        let glass = Glass::new(cv, &body, true)?;
        let face = cv.sprite(&body, &cv.c.CreateColorBrushWithColor(color(0, 0, 0, 0))?.cast()?, 0., 0.)?;
        Ok(Self { cv: cv.clone(), sheet, body, cut, glass, face, room: None, drawn: None, on: false, rest: 0., seen: 0., there: false })
    }

    /// At once: it is not to be on a picture of the screen.
    pub fn hide(&mut self) {
        (self.on, self.rest, self.seen, self.room) = (false, 0., 0., None);
        if std::mem::take(&mut self.there) {
            let _ = unsafe { ShowWindow(self.sheet.hwnd, SW_HIDE) };
            let _ = self.body.SetOpacity(0.);
        }
    }

    /// One step while the card is open. `at`: which one the pointer is on, and where its middle is on the screen; `card`: what the card
    /// covers. True while something moves or is waited for.
    pub fn step(&mut self, at: Option<(&Kept, i32)>, card: RECT, screen: RECT, (scale, light, suit): (f32, bool, Suit), dt: f32) -> Result<bool> {
        let room = room(card, screen, scale);
        if self.room != room {
            self.hide();
            self.room = room;
        }
        let Some((r, above)) = room else { return Ok(false) };
        // the glass takes a moment, so it is asked for before anybody wants to see it
        let ground = flyout::ground(r, light);
        self.glass.hear(ground)?;
        self.glass.ask(ground, None, scale);
        let mut busy = false;
        if at.is_some() != self.on {
            self.rest += dt;
            busy = true;
            if self.rest >= if self.on { GAP } else { REST } {
                (self.on, self.rest) = (!self.on, 0.);
            }
        } else {
            self.rest = 0.;
        }
        if let Some((k, middle)) = at.filter(|_| self.on) {
            let want = (k.id, r, scale, light);
            if self.drawn != Some(want) && let Some(p) = face(k, (r.bottom - r.top) as f32 / scale, scale, light, suit) {
                flyout::show(&self.cv, &self.face, &p)?;
                let (x, y) = put((p.w, p.h), middle, r, above);
                self.cut.SetOffset(Vector2 { X: x as f32, Y: y as f32 })?;
                self.cut.SetSize(Vector2 { X: p.w as f32, Y: p.h as f32 })?;
                self.cut.SetCornerRadius(Vector2 { X: CORNER * scale, Y: CORNER * scale })?;
                self.face.SetOffset(Vector3 { X: x as f32, Y: y as f32, Z: 0. })?;
                self.drawn = Some(want);
            }
            if !self.there {
                if !self.glass.any() {
                    self.glass.pour(ground, None)?;
                }
                self.sheet.place(r)?;
                self.there = true;
            }
        }
        let (was, to) = (self.seen, self.on as u8 as f32);
        self.seen = if light::still() { to } else { step(was, to, 9. * dt) };
        if self.seen != was {
            self.body.SetOpacity(soft(self.seen))?;
            busy = true;
        }
        if self.seen == 0. && self.there {
            self.there = false;
            let _ = unsafe { ShowWindow(self.sheet.hwnd, SW_HIDE) };
        }
        Ok(busy)
    }
}

/// As wide as the card, above it or below, wherever there is more room, and whether it is above. None = there is too little.
fn room(card: RECT, screen: RECT, scale: f32) -> Option<(RECT, bool)> {
    let px = |v: f32| (v * scale).round() as i32;
    let (gap, most) = (px(PAD), px(VIEW.1 + PAD + FOOT));
    let (over, under) = (card.top - screen.top - 2 * gap, screen.bottom - card.bottom - 2 * gap);
    let above = over >= most.min(under);
    let high = most.min(if above { over } else { under });
    if high < px(100.) {
        return None;
    }
    let top = if above { card.top - gap - high } else { card.bottom + gap };
    Some((RECT { left: card.left, top, right: card.right, bottom: top + high }, above))
}

/// Where a panel of this size lies in the window: around the small one as far as there is room, and beside the card.
fn put((w, h): (i32, i32), middle: i32, r: RECT, above: bool) -> (i32, i32) {
    ((middle - r.left - w / 2).min(r.right - r.left - w).max(0), if above { r.bottom - r.top - h } else { 0 })
}

/// How large the picture is, logical pixels: never larger than it was, and not higher than there is room.
fn fit(size: (i32, i32), high: f32, scale: f32) -> (f32, f32) {
    let (w, h) = (size.0 as f32 / scale, size.1 as f32 / scale);
    let k = (VIEW.0 / w).min(VIEW.1.min(high - PAD - FOOT) / h).min(1.);
    ((w * k).max(1. / scale), (h * k).max(1. / scale))
}

/// `high`: how much room there is.
pub fn face(k: &Kept, high: f32, scale: f32, light: bool, suit: Suit) -> Option<Picture> {
    let (w, h) = fit(k.size, high, scale);
    let all = (w.max(LEAST) + 2. * PAD, h + PAD + FOOT);
    pen::draw(all, scale, |p| {
        let i = p.inks(light, suit.data)?;
        let left = ((all.0 - w) / 2. * scale).round() / scale;
        let at = [left, PAD, left + w, PAD + h];
        p.frame([0., 0., all.0, all.1], CORNER, 1., &i.edge);
        p.photo(&k.view, at, 6.)?;
        p.frame(at, 6., 1., &i.rim);
        let foot = [PAD + 3., PAD + h, all.0 - PAD - 3., all.1];
        let small = p.letters(false, 11.5, Side::Start)?;
        p.say(&format!("{}:{:02}", k.when.0, k.when.1), &small, foot, &i.dim);
        p.say(&format!("{} × {}", k.size.0, k.size.1), &p.letters(false, 11.5, Side::End)?, foot, &i.dim);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_stays_beside_the_card_and_on_the_screen() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let inside = |r: RECT| r.top >= 0 && r.bottom <= 1440;
        for scale in [1., 1.5, 2.] {
            for (top, above) in [(900, true), (80, false)] {
                let card = RECT { left: 700, top, right: 700 + (360. * scale) as i32, bottom: top + (262. * scale) as i32 };
                let (r, a) = room(card, screen, scale).unwrap();
                assert!(a == above && inside(r) && (r.left, r.right) == (card.left, card.right) && if a { r.bottom < card.top } else { r.top > card.bottom }, "{r:?}");
            }
        }
        assert!(room(RECT { left: 0, top: 60, right: 360, bottom: 700 }, RECT { bottom: 720, ..screen }, 1.).is_none(), "a low screen");
        let r = RECT { left: 700, top: 500, right: 1060, bottom: 755 };
        assert_eq!([720, 900, 1040].map(|m| put((166, 200), m, r, true)), [(0, 55), (117, 55), (194, 55)]);
        assert_eq!(put((360, 255), 720, r, false), (0, 0));
    }

    #[test]
    fn a_picture_keeps_its_shape_and_never_grows() {
        assert_eq!(fit((60, 30), 255., 1.5), (40., 20.));
        for (size, high) in [((860, 420), 255.), ((600, 880), 255.), ((2560, 1440), 140.), ((4000, 9), 255.)] {
            let (w, h) = fit(size, high, 1.5);
            assert!(w <= VIEW.0 + 0.01 && h <= high - PAD - FOOT + 0.01 && (h < 1. || (w / h - size.0 as f32 / size.1 as f32).abs() < 0.02), "{size:?} {w} {h}");
        }
    }
}
