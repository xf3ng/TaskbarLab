//! Where everything in the window is, in logical pixels. The same list serves the pointer, the keyboard and the ring that shows where that is.
use super::{rows::{COLOR, EXTRA, LINES, MAIN, ROWS, apart}, state::{S, Spot}};
use crate::config::KEYED;
use crate::settings::{keys::{Keys, held}, words::{T, wide}};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;

pub const SIZE: (f32, f32) = (400., 658.);
const SIDE: f32 = 20.;
const SPAN: f32 = SIZE.0 - 2. * SIDE;
const FOOT: f32 = SIZE.1 - 54.;
const LINE: f32 = 46.;
const TALL: f32 = 54.; // a line of the other page, with a second row of words

pub fn rect(l: f32, t: f32, w: f32, h: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: l + w, bottom: t + h }
}

/// The little picture of the taskbar.
pub const PICTURE: D2D_RECT_F = D2D_RECT_F { left: SIDE, top: 8., right: SIDE + SPAN, bottom: 112. };

/// The picture with a bit of the ground around it: what is painted when nothing else has changed.
pub const AROUND: D2D_RECT_F = D2D_RECT_F { left: SIDE - 4., top: 4., right: SIDE + SPAN + 4., bottom: 116. };

/// The heading over the choices of a main row, or that of the other page (0 there).
pub fn head(k: usize, more: bool) -> D2D_RECT_F {
    rect(SIDE, if more { 6. } else { 124. + k as f32 * 120. }, SPAN, 26.)
}

/// One of the choices with a picture, with its name below.
pub fn tile(k: usize, n: usize, all: usize) -> D2D_RECT_F {
    let w = (SPAN - 10. * (all as f32 - 1.)) / all as f32;
    rect(SIDE + n as f32 * (w + 10.), head(k, false).bottom + 4., w, 78.)
}

/// How much of that the picture is.
pub const TILE: f32 = 54.;

pub fn line(k: usize) -> D2D_RECT_F {
    rect(SIDE, 368. + k as f32 * LINE, SPAN, LINE)
}

/// One of the names at the end of a line. Between two of them on the way.
pub fn name(k: usize, at: f32) -> D2D_RECT_F {
    // a colour is a dot, its name is beside the label
    let of = |n: &T| if LINES[k] == COLOR { 27. } else { wide(n.say(), 13.) + 22. };
    let (r, w): (_, Vec<f32>) = (line(k), (ROWS[LINES[k]].names)().iter().map(of).collect());
    slide(&w, r.right, (r.top + r.bottom) / 2., 30., at)
}

/// Pieces of these widths side by side, the last one ending at `right`.
fn slide(w: &[f32], right: f32, middle: f32, high: f32, at: f32) -> D2D_RECT_F {
    let one = |n: usize| { let l = right - w[n..].iter().sum::<f32>(); (l, w[n]) };
    let at = at.clamp(0., w.len() as f32 - 1.);
    let (a, b, k) = (one(at.floor() as usize), one(at.ceil() as usize), at.fract());
    rect(a.0 + (b.0 - a.0) * k, middle - high / 2., a.1 + (b.1 - a.1) * k, high)
}

// ---------------------------------------------------------------- the other page

// the extras come first, then these: another extra moves them on by itself
pub const KEYS: usize = EXTRA.len(); // the keys, a line each
pub const AUTO: usize = KEYS + KEYED; // the start with Windows
pub const SPEECH: usize = AUTO + 1; // the language
pub const PLAIN: usize = AUTO + 2; // back to plain Windows
pub const LEAVE: usize = AUTO + 3; // quitting
#[cfg(test)]
pub const REST: usize = AUTO + 4;

pub fn rest(k: usize) -> D2D_RECT_F {
    rect(SIDE, 40. + k as f32 * TALL, SPAN, TALL)
}

pub fn switch(k: usize) -> D2D_RECT_F {
    let r = rest(k);
    rect(r.right - 40., (r.top + r.bottom) / 2. - 10.5, 40., 21.)
}

/// What is written in the place for keys, and where that is. `now`: what is held while others are being chosen.
pub fn keys(k: usize, own: Keys, now: Option<u8>) -> (String, D2D_RECT_F) {
    let text = match (now, own) {
        (Some(0), _) => T("按下快捷键…", "按下快速鍵…", "Press keys…").say().into(),
        (Some(m), _) => held(m) + "…",
        (_, Keys::NONE) => T("无", "無", "None").say().into(),
        _ => own.text(),
    };
    let (r, w) = (rest(KEYS + k), (wide(&text, 13.) + 24.).max(48.));
    (text, rect(r.right - w, (r.top + r.bottom) / 2. - 15., w, 30.))
}

pub const LANGS: [&str; 3] = ["简", "繁", "EN"];
pub fn lang(at: f32) -> D2D_RECT_F {
    let r = rest(SPEECH);
    slide(&[40.; 3], r.right - 3., (r.top + r.bottom) / 2., 28., at)
}

/// A button with a text, ending at `right`.
fn button(text: T, right: f32, middle: f32) -> D2D_RECT_F {
    let w = (wide(text.say(), 14.) + 28.).max(60.);
    rect(right - w, middle - 16., w, 32.)
}

pub const BACK: T = T("还原", "還原", "Undo");
pub const KEEP: T = T("保存", "儲存", "Save");
pub const NATIVE: T = T("恢复", "恢復", "Restore");
pub const QUIT: T = T("退出", "結束", "Quit");
pub const MORE: [T; 2] = [T("更多", "更多", "More"), T("‹ 返回", "‹ 返回", "‹ Back")];

pub fn rest_button(k: usize) -> D2D_RECT_F {
    let r = rest(k);
    button(if k == PLAIN { NATIVE } else { QUIT }, r.right, (r.top + r.bottom) / 2.)
}

pub const FOOT_LINE: f32 = FOOT;
const MIDDLE: f32 = FOOT + 27.;

pub fn more(open: bool) -> D2D_RECT_F {
    let w = wide(MORE[open as usize].say(), 14.) + 28.;
    // its words begin where all the others do
    rect(SIDE - 14., MIDDLE - 16., w, 32.)
}

pub fn foot() -> [D2D_RECT_F; 2] {
    let keep = button(KEEP, SIDE + SPAN, MIDDLE);
    [button(BACK, keep.left - 8., MIDDLE), keep]
}

/// Everything that can be clicked now, in the order of the keyboard.
pub fn spots() -> Vec<(Spot, D2D_RECT_F)> {
    let open = S.with_borrow(|s| s.more);
    let mut all: Vec<(Spot, D2D_RECT_F)> = vec![];
    if open {
        all.extend(EXTRA.iter().enumerate().map(|(k, row)| (Spot::Switch(*row), rest(k))));
        all.extend((0..KEYED).map(|k| (Spot::Keys(k), rest(KEYS + k))));
        all.push((Spot::Auto, rest(AUTO)));
        all.extend((0..LANGS.len()).map(|k| (Spot::Lang(k), lang(k as f32))));
        all.extend([(Spot::Native, rest_button(PLAIN)), (Spot::Quit, rest_button(LEAVE))]);
    } else {
        for (k, row) in MAIN.iter().enumerate() {
            let n = (ROWS[*row].names)().len();
            all.extend((0..n).map(|c| (Spot::Choice(*row, c), tile(k, c, n))));
        }
        for (k, row) in LINES.iter().enumerate() {
            all.extend((0..(ROWS[*row].names)().len()).map(|c| (Spot::Choice(*row, c), name(k, c as f32))));
        }
    }
    all.push((Spot::More, more(open)));
    if S.with_borrow(|s| apart(s.config.as_ref().unwrap_or(&s.kept), &s.kept)) {
        let [back, keep] = foot();
        all.extend([(Spot::Back, back), (Spot::Keep, keep)]);
    }
    all
}

pub fn hit((x, y): (f32, f32)) -> Option<Spot> {
    spots().into_iter().find(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom).map(|s| s.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{config::Config, settings::{panel::state::change, words}};

    #[test]
    fn everything_is_in_the_window_and_nothing_lies_over_another() {
        change(|c| *c = Config { layout: 1, theme: 1, ..Config::default() });
        for (lang, more) in (1..4).flat_map(|l| [false, true].map(|m| (l, m))) {
            words::speak(lang);
            S.with_borrow_mut(|s| s.more = more);
            let all = spots();
            assert!(all.iter().any(|s| s.0 == Spot::Keep));
            for (s, r) in &all {
                assert!(r.left >= 0. && r.top >= 0. && r.right <= SIZE.0 && r.bottom <= SIZE.1 && r.right - r.left >= 24. && r.bottom - r.top >= 24., "{s:?} {r:?}");
                assert_eq!(hit(((r.left + r.right) / 2., (r.top + r.bottom) / 2.)), Some(*s));
            }
            assert!(line(LINES.len() - 1).bottom <= FOOT && rest(REST - 1).bottom <= FOOT && tile(1, 0, 2).bottom <= line(0).top);
        }
    }

    #[test]
    fn the_words_fit_in_every_language() {
        for lang in 1..4 {
            words::speak(lang);
            for (k, row) in LINES.iter().enumerate() {
                let own = if *row == COLOR { crate::hue::NAMES.iter().fold(0f32, |a, n| a.max(wide(n.say(), 13.))) + 10. } else { 0. };
                assert!(SIDE + wide(ROWS[*row].label.say(), 14.) + own + 8. < name(k, 0.).left, "{}", ROWS[*row].label.say());
            }
            assert!(EXTRA.iter().all(|r| wide(ROWS[*r].hint.say(), 12.) < SPAN - 50.));
            // what is said about keys ends before the keys
            let long = Keys::of(3, 0x53).unwrap();
            for (own, now, record) in [(long, None, None), (long, Some(0), Some((0, false))), (long, Some(7), Some((0, true))), (Keys::NONE, None, None)] {
                let (text, r) = keys(0, own, now);
                assert!((0..KEYED).all(|k| SIDE + wide(super::super::paint::pressed(k, record.map(|r: (usize, bool)| (k, r.1))).say(), 12.) < r.left), "{text}");
            }
            assert!(MAIN.iter().flat_map(|r| (ROWS[*r].names)()).all(|n| wide(n.say(), 13.) < 110.));
            assert!(more(false).right < foot()[0].left && more(true).right < foot()[0].left);
        }
    }

    #[test]
    fn the_piece_goes_from_one_name_to_the_next() {
        words::speak(3);
        let (a, b, half) = (name(2, 0.), name(2, 1.), name(2, 0.5));
        assert!((a.right - b.left).abs() < 0.01 && half.left > a.left && half.left < b.left && half.right > a.right && half.right < b.right);
        assert_eq!(name(2, 7.).right, SIDE + SPAN, "and never past the last");
    }

    #[test]
    fn what_is_painted_with_the_picture_alone_touches_nothing_else() {
        assert!(AROUND.left < PICTURE.left && AROUND.top < PICTURE.top && AROUND.right > PICTURE.right && AROUND.bottom > PICTURE.bottom);
        assert!(AROUND.bottom <= head(0, false).top && AROUND.left >= 0. && AROUND.right <= SIZE.0);
    }
}
