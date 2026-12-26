//! The search box of the taskbar, when it is more than an icon: how it is told from one, its size and its place, and what is in it. How ours
//! is drawn, how it comes and goes and answers to the pointer: `well`. When it is only an icon it is a plain button (`items/button.rs`).
mod lens;
mod picture;
pub mod well;

use super::button::{Figure, Mood, Pose};
use crate::badge::colored;
use crate::frame::{Picture, app, dpi};
use crate::{image::Image, items::{SEARCH, shown}, theme::{Theme, gear}};
use crate::native::Button;
use crate::state::Side;
use windows::Win32::Foundation::RECT;

/// How high it is in the middle of the bar, on one of any height in proportion.
const HIGH: f32 = 32.;
/// What is free on both sides of it. With its name beside the icon the button is a common one, as high as the bar and with nothing free, and
/// only what is drawn in it is lower.
const BESIDE: f32 = 2.;

/// Whether a button is the search box and not only its icon.
pub fn is_box(b: &Button) -> bool {
    b.id == SEARCH && (b.rect.right - b.rect.left) as f32 > (66. * app()).max(50. * dpi())
}

/// Clear glass, the same with a light in it, what it finds, and the ring around them.
pub const FIGURE: Figure = Figure { id: SEARCH, pictures, pose, turn, shine: None };

/// What the glass wears.
fn glass(t: Option<&Theme>) -> &gear::Glass {
    t.map_or(&gear::PLAIN, |t| &t.glass)
}

fn pictures(t: Option<&Theme>) -> Vec<Image> {
    let g = glass(t);
    vec![picture::pane(None), picture::pane(Some(g.glow)), (g.find)(256), picture::ring(g)]
}

/// Without a text there is nothing to make larger: it finds something instead, and while the search is open there is light in it.
fn pose(k: usize, mood: Mood, _: Option<&Theme>) -> Pose {
    // the ring is in the middle of its picture, and the grip goes out from there
    let (at, turn, size) = match mood {
        Mood::Away => (-1., -50., 0.4),
        Mood::Rest => (-2.8, 0., 1.2),
        Mood::Over => (-2., -8., 1.5),
        Mood::Open => (-2.4, 6., 1.4),
    };
    let seen = match (k, mood) {
        (_, Mood::Away) => 0.,
        (1, _) => (mood == Mood::Open) as u8 as f32,
        (2, _) => (mood == Mood::Over) as u8 as f32,
        _ => 1.,
    };
    let down = if mood == Mood::Away { 11. } else { 0. };
    match k {
        // it comes out of nothing, and scatters when the search opens
        2 => [at, at + down, 0., match mood { Mood::Over => 0.47, Mood::Open => 0.95, _ => 0.1 }, seen],
        3 => [at, at + down, turn, size, seen],
        _ => [at, at + down, 0., size, seen],
    }
}

/// How fast it turns, degrees in a second.
fn turn(k: usize, mood: Mood, t: Option<&Theme>) -> f32 {
    if k == 2 && mood == Mood::Over && glass(t).spins { 38. } else { 0. }
}

/// What is in the box.
#[derive(Clone, Default, PartialEq)]
pub struct Found {
    pub text: Option<Side>, // None = it is just changing
    pub lens: Option<RECT>, // the magnifying glass of Windows beside it, None = there is none, or only a part of it
    pub open: bool, // the search is
}

/// Takes the magnifying glass out, for ours is there instead, and says where it was. Windows draws it stroke by stroke, and in other colours
/// under the pointer: none of that is wanted.
fn take_lens(s: &mut Side, dpi: f32) -> Option<RECT> {
    let (w, h) = ((s.rect.right - s.rect.left) as usize, (s.rect.bottom - s.rect.top) as usize);
    let there = |s: &Side, x: usize, y: usize| s.ink[y * w + x] > 60 || s.color[(y * w + x) * 4 + 3] > 60;
    let mut runs: Vec<(usize, usize)> = vec![];
    for x in (0..w).filter(|x| (0..h).any(|y| there(s, *x, y))) {
        match runs.last_mut() {
            Some(r) if (x - r.1) as f32 <= 4. * dpi => r.1 = x + 1,
            _ => runs.push((x, x + 1)),
        }
    }
    let [(a, b), (next, _), ..] = runs[..] else { return None };
    if (b - a) as f32 > 22. * dpi {
        return None;
    }
    let rows: Vec<_> = (0..h).filter(|y| (a..b).any(|x| there(s, x, *y))).collect();
    let (top, bottom) = (*rows.first()?, rows.last()? + 1);
    for y in 0..h {
        s.ink[y * w..y * w + next - 1].fill(0);
        s.color[y * w * 4..(y * w + next - 1) * 4].fill(0);
    }
    let (long, high) = ((b - a) as f32, (bottom - top) as f32);
    (long.min(high) > 11. * dpi && (long - high).abs() < 4. * dpi).then_some(RECT { left: a as i32, top: top as i32, right: b as i32, bottom: bottom as i32 })
}

/// What is free on both sides of a button in the row. `unit`: pixels to a logical one.
pub fn beside(b: &Button, unit: f32) -> i32 {
    if is_box(b) && !shown::named() { (BESIDE * unit) as i32 } else { 0 }
}

/// Where it ends up on the bar. It slides in from below, and only what is on the bar already is told.
pub fn upright(r: RECT, bar: RECT, unit: f32) -> RECT {
    let (h, y) = ((HIGH * unit).round() as i32, bar.top + bar.bottom);
    RECT { top: (y - h) / 2, bottom: (y + h) / 2, ..r }
}

impl Picture {
    /// What is in the box whose button is at `r`, on `bg`.
    pub fn search(&self, r: RECT, bg: [u8; 3], light: bool, scale: f32) -> Found {
        let (mut text, open) = self.inside(self.pill(r, bg).unwrap_or(r), bg, (HIGH * scale).round() as i32, light);
        let lens = text.as_mut().and_then(|t| take_lens(t, dpi()));
        Found { text, lens, open }
    }

    /// Where the box is in the search button at `r`: with a label or on a small taskbar the button is larger than what is drawn.
    fn pill(&self, r: RECT, bg: [u8; 3]) -> Option<RECT> {
        let on = |x: i32, y: i32| { let p = self.at(x, y); p != [0; 3] && (0..3).any(|c| p[c].abs_diff(bg[c]) > 5) };
        // nearly all of the line: a sign or text alone is no box
        let full = |n: usize, all: i32| n as i32 * 20 > all * 17;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (a, z) = (r.left + h / 2, r.right - h / 2);
        let rows = |y: &i32| full((a..z).filter(|x| on(*x, *y)).count(), z - a);
        // from the middle outwards: with a label the button is as high as the bar, and that has a line along its edge
        let run = |from: i32, to: i32, on: &dyn Fn(&i32) -> bool| {
            let mid = (from + to) / 2;
            on(&mid).then(|| ((from..mid).rev().take_while(on).last().unwrap_or(mid), (mid..to).take_while(on).last().unwrap_or(mid) + 1))
        };
        let (top, bottom) = run(r.top, r.bottom, &rows)?;
        let (b, y) = (bottom - top, (top * 5 + bottom * 3) / 8..(top * 3 + bottom * 5) / 8); // the ends are round
        let columns = |x: &i32| full(y.clone().filter(|y| on(*x, *y)).count(), y.end - y.start);
        let (left, right) = ((r.left..r.right).find(columns)?, (r.left..r.right).rev().find(columns)? + 1);
        (b as f32 > 16. * dpi() && right - left > w / 2).then_some(RECT { left, top, right, bottom })
    }

    /// What is in the search box at `r`, without the box itself, for a well that is `tall`. The text keeps its size: it would blur.
    fn inside(&self, r: RECT, bg: [u8; 3], tall: i32, light: bool) -> (Option<Side>, bool) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let less = ((h - tall) / 2).clamp(0, h / 3);
        let rect = RECT { left: r.left + less, top: r.top + less, right: r.right - less, bottom: r.bottom - less };
        let n = ((w - 2 * less) * (h - 2 * less)) as usize;
        let (mut color, mut ink) = (vec![0u8; n * 4], vec![0u8; n]);
        let round = w.min(h) as f32 / 2.;
        let own = self.at(r.left + round as i32, r.top + (4. * dpi()) as i32);
        // its own edge is not wanted
        let counts = |x: i32, y: i32| {
            let (x, y) = ((x - r.left) as f32 + 0.5, (y - r.top) as f32 + 0.5);
            let (dx, dy) = ((round - x).max(x - w as f32 + round).max(0.), (round - y).max(y - h as f32 + round).max(0.));
            round - dx.hypot(dy) > 3.2 * dpi()
        };
        // while the search is open Windows fills the box with a strong colour, and all in it is white. Not so strong only because the bar is
        let open = own.iter().max().unwrap() - own.iter().min().unwrap() > 60 && colored(own, bg);
        if !open {
            self.pick(rect, own, own, light, counts, rect, &mut color, &mut ink);
            return (Some(Side { rect, color, ink }), false);
        }
        let ground = *own.iter().min().unwrap().max(&60) as f32 + 10.;
        for (i, k) in ink.iter_mut().enumerate() {
            let (x, y) = (rect.left + i as i32 % (rect.right - rect.left), rect.top + i as i32 / (rect.right - rect.left));
            if counts(x, y) {
                *k = (255. * ((*self.at(x, y).iter().min().unwrap() as f32 - ground) / (250. - ground)).clamp(0., 1.)) as u8;
            }
        }
        let there = ink.iter().any(|k| *k > 200);
        (there.then_some(Side { rect, color, ink }), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::set_units;

    #[test]
    fn the_search_box_is_found_at_any_size() {
        crate::bar::enter("a box".into());
        // the bar, the button, the box in it, the display scaling: usual, small with a small button, small with one as high as the bar
        for (h, button, (top, bottom), dpi) in [(72, (12, 60), (12, 60), 1.5), (48, (6, 42), (6, 42), 1.5), (48, (0, 48), (6, 42), 1.5), (60, (0, 60), (10, 50), 1.25), (32, (0, 32), (4, 28), 1.)] {
            set_units(h as f32 / 48., dpi);
            let round = (bottom - top) as f32 / 2.;
            let px = (0..h).flat_map(|y: i32| (0..300).flat_map(move |x: i32| {
                let (fx, fy) = (x as f32 + 0.5, (y - top) as f32 + 0.5 - round);
                let e = round - (14. + round - fx).max(fx - 286. + round).max(0.).hypot(fy);
                if e < 0. { [217, 217, 217, 255] } else if e < 1.5 { [205, 205, 205, 255] } else if (60..90).contains(&x) && fy.abs() < 5. { [30, 30, 30, 255] } else { [244, 244, 244, 255] }
            })).collect();
            let p = Picture { px, w: 300, h };
            let r = p.pill(RECT { left: 10, top: button.0, right: 290, bottom: button.1 }, [217; 3]).unwrap();
            assert!((r.top, r.bottom) == (top, bottom) && r.left.abs_diff(14) < 2 && r.right.abs_diff(286) < 2, "{h}: {r:?}");
            // only the text is left of it
            let (s, open) = p.inside(r, [217; 3], h * 2 / 3, true);
            let s = s.unwrap();
            assert!(!open);
            let w = s.rect.right - s.rect.left;
            assert!((s.rect.bottom - s.rect.top - (h * 2 / 3).min(bottom - top)).abs() < 2, "{h}");
            assert!(s.ink.iter().enumerate().all(|(i, a)| *a < 30 || (59..91).contains(&(i as i32 % w + s.rect.left))) && s.ink.iter().any(|a| *a > 200), "{h}");
        }
    }

    /// "Icon and label" as it was measured, 150 %: a button as high as the bar, the line along its edge, the box from 14 to 59.
    #[test]
    fn the_box_with_a_label_is_in_the_middle_and_blue_only_says_that_it_is_open() {
        crate::bar::enter("a label".into());
        set_units(1.5, 1.5);
        let picture = |open: bool| Picture { w: 200, h: 72, px: (0..72i32).flat_map(|y| (0..200i32).flat_map(move |x| {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5 - 36.5);
            let e = 22.5 - (25.5 + 22.5 - fx).max(fx - 177.5 + 22.5).max(0.).hypot(fy);
            let blue = [240 - x as u8 / 8, 180 - y as u8, 40 - y as u8 / 4, 255];
            if y < 2 { [177, 177, 177, 255] } else if e < 0. { [217, 217, 217, 255] } else if (70..130).contains(&x) && (26..46).contains(&y) { if open { [255; 4] } else { [30, 30, 30, 255] } } else if open { blue } else { [244, 244, 244, 255] }
        })).collect() };
        let button = RECT { left: 20, top: 0, right: 180, bottom: 72 };
        for open in [false, true] {
            let f = picture(open).search(button, [217; 3], true, 1.5);
            let s = f.text.unwrap();
            assert_eq!((f.open, f.lens), (open, None));
            assert!((s.rect.top + s.rect.bottom - 73).abs() <= 1, "{:?}", s.rect);
            assert!(s.color.iter().all(|c| *c == 0), "nothing of the blue is taken for an icon");
            let w = (s.rect.right - s.rect.left) as usize;
            let rows: Vec<_> = s.ink.iter().enumerate().filter(|(_, k)| **k > 150).map(|(i, _)| (i % w) as i32 + s.rect.left).collect();
            assert!(!rows.is_empty() && rows.iter().all(|x| (69..131).contains(x)), "only the text, open: {open}");
        }
    }

    /// Seen on another computer, whose taskbar was green: the search was taken for open, and our glass stayed on the text.
    #[test]
    fn on_a_taskbar_with_a_colour_the_box_is_not_taken_for_open() {
        crate::bar::enter("a colour".into());
        set_units(1.5, 1.5);
        let mix = |a: [u8; 3], b: u8, k: f32| a.map(|a| (a as f32 + (b as f32 - a as f32) * k).round() as u8);
        // blue, green, red: olive as it was seen, and others; the box is a bit lighter, or much
        for bg in [[50, 100, 88], [30, 140, 60], [200, 90, 0], [30, 20, 170], [120, 200, 250], [217, 217, 217], [32, 32, 32]] {
            for (light, more, tone) in [(false, 0.06, 255), (true, 0.7, 20)] {
                let own = mix(bg, 255, more);
                let picture = |open: bool| Picture { w: 200, h: 72, px: (0..72i32).flat_map(|y| (0..200i32).flat_map(move |x| {
                    let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5 - 36.5);
                    let e = 22.5 - (25.5 + 22.5 - fx).max(fx - 177.5 + 22.5).max(0.).hypot(fy);
                    // letters with soft edges
                    let ink = if (70..130).contains(&x) && (26..46).contains(&y) { [1., 0.6, 0.25, 0.][(x % 4) as usize] } else { 0. };
                    let filled = if bg[0] > 150 && bg[2] < 50 { [40, 60, 230] } else { [240, 120, 0] };
                    let [b, g, r] = if e < 0. { bg } else if open { mix(filled, 255, ink) } else { mix(own, tone, ink) };
                    [b, g, r, 255]
                })).collect() };
                let button = RECT { left: 20, top: 0, right: 180, bottom: 72 };
                let f = picture(false).search(button, bg, light, 1.5);
                assert!(!f.open, "{bg:?}, light: {light}");
                let s = f.text.unwrap();
                assert!(s.color.iter().all(|c| *c == 0), "text is no icon: {bg:?}, light: {light}");
                let w = (s.rect.right - s.rect.left) as usize;
                let there: Vec<_> = s.ink.iter().enumerate().filter(|(_, k)| **k > 60).map(|(i, _)| (i % w) as i32 + s.rect.left).collect();
                assert!(s.ink.iter().any(|k| *k > 200) && there.iter().all(|x| (69..131).contains(x)), "only the text: {bg:?}, light: {light}");
                assert!(picture(true).search(button, bg, light, 1.5).open, "and it is still seen when it is: {bg:?}, light: {light}");
            }
        }
    }

    #[test]
    fn the_glass_of_windows_is_taken_out_also_when_it_is_half_drawn() {
        // the glass at 10..34, a text at 44..100
        let side = |glass: std::ops::Range<usize>, colour: bool| {
            let mut s = Side { rect: RECT { left: 50, top: 14, right: 170, bottom: 59 }, color: vec![0; 120 * 45 * 4], ink: vec![0; 120 * 45] };
            for y in 10..34 {
                for x in 0..120 {
                    if (44..100).contains(&x) || glass.contains(&x) && !colour {
                        s.ink[y * 120 + x] = 255;
                    } else if glass.contains(&x) {
                        s.color[(y * 120 + x) * 4 + 3] = 255;
                    }
                }
            }
            s
        };
        for (glass, colour, told) in [(10..34, false, true), (10..34, true, true), (10..18, true, false), (0..0, false, false)] {
            let mut s = side(glass.clone(), colour);
            let at = take_lens(&mut s, 1.5);
            assert_eq!(at.map(|r| (r.left, r.top, r.right, r.bottom)), told.then_some((10, 10, 34, 34)), "{glass:?}");
            assert!(s == side(0..0, false), "only the text is left: {glass:?}");
        }
    }
}
