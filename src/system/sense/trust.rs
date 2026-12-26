//! Whether to believe where the buttons are read. Windows tells their places while it slides them, so what is read can be half way, in another
//! order, or still that of before. A click goes to what is really there: ours must be neither too early nor wrong for long.
//!
//! Nothing is read here. What was read comes in, with the time, and out comes what to do with it.
use crate::{image::Image, native::Layout, row, state::App};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;

/// How long ours may be ahead of Windows after a switch in its settings: in that time it has gone there too, or it will not.
const AHEAD: Duration = Duration::from_millis(1000);
/// How long buttons overtake each other after some came or went.
const SLIDE: Duration = Duration::from_millis(1500);
/// How long places are refused in a row: a wrong picture must not stay.
const PATIENCE: Duration = Duration::from_secs(2);
/// How much of an icon may be something else from one look to the next while it stands still: its edges tremble with what is below.
const STILL: f32 = 0.02;
/// After so many looks one that never does is taken as it is: something runs in it.
const RESTLESS: u32 = 12;
/// How often something else may be found afterwards, one time after the other.
const TIMES: u32 = 3;

/// What came of a reading.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Verdict {
    Behind, // Windows has not begun with what we show already
    Passing, // they overtake each other: not even their order is told
    Moving, // they are on their way
    Early,  // buttons came or went, and the final places are worked out: Windows is still sliding there
    There,  // it is as it was read
}

/// The row as it is thought to be.
#[derive(Default)]
pub struct Row {
    layout: Layout,
    before: Vec<RECT>, // where the buttons were read the last time, and how often in a row
    same: u32,
    refused: Option<Instant>, // since when places are not believed
    slid: Option<Instant>,    // when buttons last came or went: the others slide then
    ahead: Option<(Instant, Layout)>, // since when ours are ahead of Windows, and what it had until then
    wrong: u32, // how often in a row it was another one when it was compared
}

impl Row {
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// One of the buttons of Windows was switched on or off, and this is what will come of it.
    pub fn switched(&mut self, l: Layout, now: Instant) {
        self.ahead = Some((now, std::mem::replace(&mut self.layout, l)));
        (self.slid, self.refused) = (Some(now), None);
        (self.before, self.same) = (vec![], 0);
    }

    /// The buttons were read. `held`: the button of the mouse is down. `moving`: whether the picture shows icons where none of these is.
    /// `unit`: pixels to a logical one.
    pub fn read(&mut self, mut l: Layout, held: bool, moving: impl Fn(&Layout) -> bool, unit: f32, now: Instant) -> Verdict {
        let within = |t: &Instant, long: Duration| now.duration_since(*t) < long;
        if self.ahead.as_ref().is_some_and(|(t, old)| within(t, AHEAD) && row::alike(&l, old) && !row::alike(&l, &self.layout)) {
            return Verdict::Behind;
        }
        self.ahead = None;
        let places: Vec<_> = l.apps.iter().map(|b| b.rect).collect();
        let other = row::ids(&l) != row::ids(&self.layout);
        if !row::alike(&l, &self.layout) {
            self.slid = Some(now);
        } else if other && self.slid.is_some_and(|t| within(&t, SLIDE)) && !row::in_line(&l.apps) {
            return Verdict::Passing;
        }
        let mut verdict = Verdict::There;
        if !self.layout.apps.is_empty() && other && row::in_line(&self.layout.apps) {
            // buttons came or went: go to the final places at once
            l = row::arranged(l, &self.layout, unit);
            (self.before, self.same) = (vec![], 0);
            verdict = Verdict::Early;
        } else if !self.layout.apps.is_empty() {
            self.same = if places == self.before { self.same + 1 } else { 0 };
            // what is trimmed off is black in the picture, and so a button there seems to be on its way for ever: what is read again
            // and again the same is true, whatever the picture says
            let sure = self.same >= 3 && !held;
            if row::near(&l, &self.layout) {
                l.apps.iter_mut().zip(&self.layout.apps).for_each(|(a, b)| a.rect = b.rect);
            } else if (places != self.before || (row::in_line(&self.layout.apps) && !row::in_line(&l.apps)) || moving(&l)) && !sure && within(self.refused.get_or_insert(now), PATIENCE) {
                self.before = places; // other places count once they are read twice the same
                return Verdict::Moving;
            }
        }
        self.refused = None;
        self.layout = l;
        verdict
    }

    /// Some time after a change it is read once more. What was wrong about ours, and whether what is there was taken over.
    pub fn compared(&mut self, l: Layout) -> Option<(&'static str, bool)> {
        let what = if row::ids(&l) != row::ids(&self.layout) {
            "another order"
        } else if !row::near(&l, &self.layout) {
            "other places"
        } else if !row::sides(&l, &self.layout) {
            "beside them"
        } else {
            self.wrong = 0;
            return None;
        };
        self.wrong += 1;
        if self.wrong > TIMES {
            return None;
        }
        let there = row::in_line(&l.apps);
        if there {
            self.layout = l; // at once: a click goes to what is really there
        }
        Some((what, there))
    }
}

/// The icons that can only be taken off the taskbar. Windows lets a new one rise from below, and one that was taken on the way is cut off.
#[derive(Default)]
pub struct Icons(HashMap<String, (Image, u32)>); // each as it was seen last, and how often in a row it was another one

impl Icons {
    /// Leaves only those that were seen twice the same; the others stay what they were in `old`. True when it has to be looked at once more.
    pub fn stand(&mut self, apps: &mut [App], old: &[App]) -> bool {
        let mut again = false;
        self.0.retain(|id, _| apps.iter().any(|a| a.id == *id));
        for a in apps {
            let Some(i) = &a.native else { continue };
            let (last, moved) = self.0.entry(a.button.id.clone()).or_insert_with(|| (Image { size: 0, px: vec![] }, 0));
            *moved = if last.apart(i) <= STILL { 0 } else { *moved + 1 };
            *last = i.clone();
            if *moved > 0 && *moved < RESTLESS {
                a.native = old.iter().find(|o| o.button.id == a.button.id).and_then(|o| o.native.clone());
                again = true;
            }
        }
        again
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{frame::set_units, native::Button};

    const BAR: RECT = RECT { left: 0, top: 1368, right: 2560, bottom: 1440 };

    /// Buttons at these places, 66 wide: 150 %.
    fn at(all: &[(&str, i32)]) -> Layout {
        Layout { bar: BAR, apps: all.iter().map(|(id, x)| Button { id: format!("Appid: {id}"), name: String::new(), rect: RECT { left: *x, top: 1368, right: x + 66, bottom: 1440 } }).collect(), ..Default::default() }
    }

    fn line(ids: &str, from: i32) -> Layout {
        at(&ids.split(' ').enumerate().map(|(k, id)| (id, from + 66 * k as i32)).collect::<Vec<_>>())
    }

    struct Now(Row, Instant);

    impl Now {
        /// One that is known already.
        fn with(l: Layout) -> Self {
            crate::bar::enter("trust".into());
            set_units(1.5, 1.5);
            let mut n = Self(Row::default(), Instant::now());
            assert_eq!(n.read(0, l), Verdict::There, "the first one always counts");
            n
        }

        /// What comes of this one, so many ms later, when the picture shows nothing on its way.
        fn read(&mut self, ms: u64, l: Layout) -> Verdict {
            self.1 += Duration::from_millis(ms);
            self.0.read(l, false, |_| false, 1.5, self.1)
        }

        fn places(&self) -> Vec<i32> {
            self.0.layout.apps.iter().map(|b| b.rect.left).collect()
        }

        fn ids(&self) -> String {
            self.0.layout.apps.iter().map(|b| &b.id[7..]).collect::<Vec<_>>().join(" ")
        }
    }

    #[test]
    fn a_button_that_comes_is_at_its_place_before_windows_has_slid_there() {
        let mut n = Now::with(line("a b c d", 1148));
        // the others have gone a part of the way, and two of them overtake each other
        assert_eq!(n.read(30, at(&[("a", 1140), ("c", 1251), ("b", 1262), ("d", 1338), ("new", 1379)])), Verdict::Early);
        assert_eq!((n.ids().as_str(), n.places()), ("a b c d new", vec![1115, 1181, 1247, 1313, 1379]));
        // what is read on the way there changes nothing
        assert_eq!(n.read(60, at(&[("a", 1120), ("c", 1240), ("b", 1200), ("d", 1320), ("new", 1379)])), Verdict::Passing);
        assert_eq!(n.ids(), "a b c d new");
        assert_eq!(n.read(200, line("a b c d new", 1115)), Verdict::There);
    }

    #[test]
    fn an_order_that_stands_in_line_counts_at_once() {
        let mut n = Now::with(line("a b c d", 1148));
        n.read(100, line("a c b d", 1148));
        assert_eq!(n.ids(), "a c b d", "one was dragged");
        // also when buttons have just come: they stand side by side, so nothing is on its way
        n.read(100, line("a c b d new", 1115));
        n.read(100, line("a c b new d", 1115));
        assert_eq!(n.ids(), "a c b new d");
    }

    #[test]
    fn places_count_when_they_are_read_twice() {
        let mut n = Now::with(line("a b c", 1181));
        assert_eq!(n.read(100, line("a b c", 1150)), Verdict::Moving);
        assert_eq!(n.read(100, line("a b c", 1120)), Verdict::Moving);
        assert_eq!(n.places()[0], 1181, "nothing goes along half way");
        assert_eq!(n.read(100, line("a b c", 1120)), Verdict::There);
        assert_eq!(n.places()[0], 1120);
    }

    #[test]
    fn rounding_moves_nothing() {
        let mut n = Now::with(line("a b c", 1181));
        assert_eq!(n.read(100, line("a b c", 1183)), Verdict::There);
        assert_eq!(n.places()[0], 1181);
    }

    #[test]
    fn a_wrong_picture_does_not_stay() {
        // the picture says all the time that something moves
        let (l, new) = (line("a b c", 1181), line("a b c", 1120));
        let read = |n: &mut Now, held| { n.1 += Duration::from_millis(100); n.0.read(new.clone(), held, |_| true, 1.5, n.1) };
        let mut n = Now::with(l.clone());
        assert_eq!((0..5).map(|_| read(&mut n, false)).collect::<Vec<_>>(), [Verdict::Moving, Verdict::Moving, Verdict::Moving, Verdict::There, Verdict::There], "the same four times is true");
        // one that is held may stand still as long as the hand does
        let mut n = Now::with(l);
        let until = (0..40).position(|_| read(&mut n, true) == Verdict::There);
        assert_eq!(until, Some(20), "but not for more than two seconds");
    }

    #[test]
    fn after_a_switch_what_windows_still_has_is_waited_for() {
        let (with, without) = (line("view a b", 1181), line("a b", 1214));
        let mut n = Now::with(with.clone());
        n.0.switched(without.clone(), n.1);
        assert_eq!(n.read(300, with.clone()), Verdict::Behind);
        assert_eq!(n.ids(), "a b");
        assert_eq!(n.read(300, without.clone()), Verdict::There);
        // a rule of the company keeps the button: then it stays
        let mut n = Now::with(with.clone());
        n.0.switched(without, n.1);
        assert_eq!(n.read(900, with.clone()), Verdict::Behind);
        assert_eq!(n.read(200, with.clone()), Verdict::Early);
        assert_eq!((n.ids().as_str(), n.places()), ("view a b", vec![1181, 1247, 1313]));
    }

    /// An icon of 20 with a clear border, as much of it as has risen so far; `light`: how much its colour trembles.
    fn risen(rows: usize, light: u8) -> App {
        let button = Button { id: "Appid: new".into(), name: String::new(), rect: RECT::default() };
        let px = (0..24 * 24).flat_map(|i| { let (x, y) = (i % 24, i / 24); if (2..22).contains(&x) && y >= 22 - rows && y < 22 { [90, 20, 230 + light, 255] } else { [0; 4] } }).collect();
        App { button, windows: 1, mark: Default::default(), lit: 0., tint: None, badge: None, empty: false, native: Some(Image { size: 24, px }) }
    }

    #[test]
    fn an_icon_that_rises_is_not_taken_on_its_way() {
        let (mut icons, mut told) = (Icons::default(), vec![]);
        // as Windows brought in one that was then seen without its lower third
        for (rows, light) in [(6, 0), (13, 0), (18, 2), (20, 0), (20, 3), (20, 1)] {
            let mut now = vec![risen(rows, light)];
            let again = icons.stand(&mut now, &told);
            let there = now[0].native.as_ref().map(|i| i.px.chunks_exact(4).filter(|p| p[3] > 0).count());
            assert_eq!((again, there), if (rows, light) == (20, 3) || (rows, light) == (20, 1) { (false, Some(400)) } else { (true, None) }, "{rows} {light}");
            told = now;
        }
        // it changes later on: the old one stays until the new one stands still
        let mut now = vec![risen(10, 0)];
        assert!(icons.stand(&mut now, &told) && now[0].native == told[0].native);
        assert!(!icons.stand(&mut { let mut again = vec![risen(10, 0)]; again.truncate(1); again }, &told));
    }

    #[test]
    fn an_icon_that_never_stands_still_is_shown_all_the_same() {
        let mut icons = Icons::default();
        let until = (0..40).position(|k| !icons.stand(&mut [risen(8 + k % 2 * 6, 0)], &[]));
        assert_eq!(until, Some(RESTLESS as usize - 1));
    }

    #[test]
    fn what_is_found_afterwards_is_taken_over_but_not_for_ever() {
        let mut n = Now::with(line("a b c", 1181));
        assert_eq!(n.0.compared(line("a b c", 1181)), None);
        assert_eq!(n.0.compared(line("b a c", 1181)), Some(("another order", true)));
        assert_eq!(n.ids(), "b a c");
        assert_eq!(n.0.compared(at(&[("b", 1181), ("a", 1290), ("c", 1313)])), Some(("other places", false)), "something is on its way: ours stay");
        assert_eq!(n.places(), [1181, 1247, 1313]);
        // two things that never agree must not go on for ever
        assert!(n.0.compared(line("a b c", 1181)).is_some());
        assert_eq!(n.0.compared(line("c b a", 1181)), None);
        assert_eq!(n.0.compared(line("a b c", 1181)), None, "it is right again");
        assert!(n.0.compared(line("c b a", 1181)).is_some());
    }
}
