//! The layout of the taskbar: up to three pieces, for the widgets, the apps and the tray. They are always the same three
//! places, so a piece that comes grows out of its end of the bar and one that goes shrinks back into it. Joined together
//! they are the plain long bar of Windows: that is where every fold begins and ends.
//!
//! They move like drops: the ends swell while they are on their way, two that meet melt together, and one that has parted
//! swings a little before it rests.
use crate::{bar::here, native, state::State};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::RECT;

pub const APPS: usize = 1;
pub const INSET: f32 = 4.; // how far a piece stays away from the edges of the bar
pub const ROUND: f32 = 12.; // and the radius of its corners

#[derive(Clone, Copy, Default)]
struct Move {
    at: f32,
    speed: f32,
    goal: f32,
    loose: f32, // how the spring is held: 1 = it comes to rest without swinging over, less = it swings
}

impl Move {
    fn step(&mut self, dt: f32, quick: f32, damp: f32) {
        let steps = (dt / 0.002).ceil().max(1.);
        let dt = dt / steps;
        for _ in 0..steps as u32 {
            self.speed -= (quick * quick * (self.at - self.goal) + 2. * damp * quick * self.speed) * dt;
            self.at += self.speed * dt;
        }
        if (self.at - self.goal).abs() < 0.3 && self.speed.abs() < 12. {
            (self.at, self.speed) = (self.goal, 0.);
        }
    }
    fn put(&mut self, v: f32) {
        *self = Move { at: v, speed: 0., goal: v, loose: 1. };
    }
    /// Another goal. `swing` = how far it may go past it, in pixels.
    fn aim(&mut self, goal: f32, swing: Option<f32>) {
        if let Some(most) = swing {
            // the weaker the spring is held, the further it swings: held so that a long way does not end in the icons
            let way = (self.at - goal).abs();
            let k = (way / most.min(way * 0.05).max(0.01)).max(1.01).ln();
            self.loose = k / (std::f32::consts::PI.powi(2) + k * k).sqrt();
        } else if goal != self.goal {
            self.loose = 1.;
        }
        self.goal = goal;
    }
    /// How far from resting, in pixels a second.
    fn unrest(&self) -> f32 {
        self.speed.abs() + 16. * (self.at - self.goal).abs()
    }
}

pub struct Stage {
    wide: bool,
    long: f32,
    thick: i32,
    scale: f32,
    pad: f32,
    round: f32,
    slots: [(Move, Move, bool); 3], // from, to, and whether there is anything in it
    joined: bool,
    radius: Move,
    lower: f32,  // the pieces are that much lower than the bar at both sides, and away from its ends
    reach: bool, // the taskbar itself reaches to the edge of the screen nevertheless: it cannot be seen just now
    sent: std::collections::VecDeque<(u64, [RECT; 3], f32, std::time::Instant)>, // on their way to Explorer
}

impl Stage {
    pub fn new(bar: RECT, scale: f32) -> Self {
        let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
        let wide = w >= h;
        Self { wide, long: w.max(h) as f32, thick: w.min(h), scale, pad: pad(scale), round: (ROUND * scale).floor(), slots: Default::default(), joined: false, radius: Move::default(), lower: (INSET * scale).round(), reach: false, sent: Default::default() }
    }

    /// Where everything belongs for this content. `joined` = the long bar, else the pieces.
    pub fn aim(&mut self, l: &State, joined: bool) {
        let cut = pieces(l, self.scale);
        let apps = cut[APPS].unwrap_or((0., self.long));
        let beside = cut[0].is_some_and(|w| w.0 > apps.0);
        // where the long bar is divided: the outer pieces come a part of the way
        let first = cut[0].map_or(0., |c| c.1 + (apps.0 - c.1).max(0.) * 0.3);
        let last = cut[2].map_or(self.long, |c| c.0 - (c.0 - apps.1).max(0.) * 0.3);
        // only parting and joining have a swing: a button that comes or goes must not shake the others
        let swing = (joined != self.joined).then_some(self.pad * 0.7);
        self.joined = joined;
        let goal = if joined {
            match (cut[0], cut[2]) {
                (Some(w), t) if beside => {
                    let (a, b) = (w.0 - (w.0 - apps.1).max(0.) * 0.3, t.map_or(self.long, |t| (w.1 + t.0) / 2.));
                    [(a, b), (0., a), (b, self.long)]
                }
                _ => [(0., first), (first, last), (last, self.long)],
            }
        } else {
            [cut[0].unwrap_or((0., 0.)), apps, cut[2].unwrap_or((self.long, self.long))]
        };
        for (s, (g, c)) in self.slots.iter_mut().zip(goal.iter().zip(&cut)) {
            s.0.aim(g.0, swing);
            s.1.aim(g.1, swing);
            s.2 = c.is_some();
        }
        self.radius.aim(if joined { 0. } else { self.round }, None);
    }

    /// While the taskbar itself cannot be seen it may take the room around the pieces, so that a click at the very edge of the screen
    /// finds it. True when that is something new.
    pub fn reach(&mut self, on: bool) -> bool {
        std::mem::replace(&mut self.reach, on) != on
    }

    /// How much lower than the bar the pieces are now, at every side.
    pub fn inset(&self) -> i32 {
        (self.lower * (self.radius.at / self.round).clamp(0., 1.)).round() as i32
    }

    /// Goes there without a way.
    pub fn arrive(&mut self) {
        for s in &mut self.slots {
            s.0.put(s.0.goal);
            s.1.put(s.1.goal);
        }
        self.radius.put(self.radius.goal);
    }

    pub fn step(&mut self, dt: f32) {
        if dt >= 1. {
            return self.arrive();
        }
        for s in &mut self.slots {
            for m in [&mut s.0, &mut s.1] {
                m.step(dt, 16., m.loose);
            }
        }
        self.radius.step(dt, 16., 1.);
    }

    /// The radius of a piece that rests.
    pub fn round(&self) -> f32 {
        self.round
    }

    pub fn resting(&self) -> bool {
        self.slots.iter().flat_map(|s| [&s.0, &s.1]).chain([&self.radius]).all(|m| m.at == m.goal)
    }

    /// Whether it is as good as there: what comes next can begin.
    pub fn near(&self) -> bool {
        let far = |m: &Move| (m.at - m.goal).abs();
        self.slots.iter().flat_map(|s| [&s.0, &s.1]).all(|m| far(m) < 6. * self.scale) && far(&self.radius) < 1.5 * self.scale
    }

    pub fn radius(&self) -> i32 {
        self.bend().round() as i32
    }

    /// The radius now. On the way the ends are as round as they can be; close to each other they flatten, so that the cut
    /// between two pieces closes like a drop.
    fn bend(&self) -> f32 {
        let fast = self.slots.iter().flat_map(|s| [&s.0, &s.1]).map(|m| m.speed.abs()).fold(0., f32::max);
        let full = (self.thick as f32 / 2.).max(self.round);
        let round = self.round + (full - self.round) * (fast / 900.).min(1.);
        // from left to right, whichever comes first
        let mut ends = self.slots.map(|s| (s.0.at, s.1.at));
        ends.sort_by(|a, b| a.0.total_cmp(&b.0));
        let gap = ends.windows(2).map(|w| w[1].0 - w[0].1).fold(f32::MAX, f32::min).max(0.);
        round.min((gap * 0.6).max(self.radius.at))
    }

    /// How much is going on at each piece: 0 = it rests.
    pub fn unrest(&self) -> [f32; 3] {
        std::array::from_fn(|i| self.slots[i].0.unrest().max(self.slots[i].1.unrest()))
    }

    /// All three pieces, empty ones included, in taskbar coordinates.
    pub fn slots(&self) -> [RECT; 3] {
        let by = self.inset();
        self.slots.map(|(a, b, _)| {
            let on = |v: f32| (v.round() as i32).clamp(by, self.long as i32 - by);
            let (a, b) = (on(a.at), on(b.at));
            let b = if b - a < 4 { a } else { b };
            if self.wide { RECT { left: a, top: by, right: b, bottom: self.thick - by } } else { RECT { left: by, top: a, right: self.thick - by, bottom: b } }
        })
    }

    /// Asks for the shape of this moment and gives the one the taskbar has by now, for our picture of it: the two must not
    /// come apart. When Explorer is busy ours goes ahead after a while.
    pub fn trim(&mut self) -> ([RECT; 3], f32) {
        let n = crate::shape::clip_soon(self.parts(), self.radius());
        self.sent.push_back((n, self.slots(), self.bend(), std::time::Instant::now()));
        let done = crate::shape::clipped_to();
        while self.sent.len() > 1 && (self.sent[1].0 <= done || self.sent[0].3.elapsed() > std::time::Duration::from_millis(250)) {
            self.sent.pop_front();
        }
        (self.sent[0].1, self.sent[0].2)
    }

    /// Whether the last shape asked for is there.
    pub fn trimmed(&self) -> bool {
        self.sent.back().is_none_or(|s| s.0 <= crate::shape::clipped_to())
    }

    /// The pieces there are, as the taskbar is to be cut.
    pub fn parts(&self) -> Vec<RECT> {
        let by = if self.reach { self.inset() } else { 0 };
        self.slots().into_iter().filter(|r| r.right > r.left && r.bottom > r.top).map(|r| reach(r, by, (self.long as i32, self.thick), native::edge())).collect()
    }
}

/// The room beside what lies in a piece.
pub fn pad(scale: f32) -> f32 {
    (6. * scale).floor()
}

/// And beside the apps, for the strip of the taskbar's own menu.
pub fn grip(scale: f32) -> f32 {
    (20. * scale).floor()
}

fn ends(l: &State) -> [Option<(f32, f32)>; 3] {
    let wide = l.bar.right - l.bar.left >= l.bar.bottom - l.bar.top;
    l.spans().map(|r| r.map(|r| if wide { (r.left as f32, r.right as f32) } else { (r.top as f32, r.bottom as f32) }))
}

/// How much there is room for behind the last app, up to the next piece: the strip, or less of it.
pub fn behind(l: &State, scale: f32) -> f32 {
    let (grip, ends) = (grip(scale), ends(l));
    let Some(apps) = ends[APPS] else { return grip };
    let next = [ends[0], ends[2]].into_iter().flatten().map(|e| e.0).filter(|a| *a >= apps.1).fold(f32::MAX, f32::min);
    grip.min((next - apps.1 - pad(scale) * 1.45).max(pad(scale)))
}

/// Where a theme hangs something: behind the widgets, or where there are none before the tray. Never beside the apps, where buttons come and
/// go. Which piece that is, where its room begins along the screen, and how wide that is. None = nothing hangs, or there is no room for it.
pub fn hook(l: &State, scale: f32) -> Option<(usize, f32, f32)> {
    let (tail, free, ends) = ((here().tail.load(Relaxed) as f32 * scale).floor(), pad(scale) * 1.45, ends(l));
    if tail == 0. {
        return None;
    }
    if let Some(w) = ends[0] {
        let next = [ends[APPS], ends[2]].into_iter().flatten().map(|e| e.0).filter(|a| *a >= w.1).fold(f32::MAX, f32::min);
        return (next - w.1 >= tail + free).then_some((0, w.1, tail));
    }
    let (t, before) = (ends[2]?, ends[APPS].map_or(0., |a| a.1 + behind(l, scale)));
    (t.0 - before >= tail + free).then_some((2, t.0 - tail, tail))
}

/// Where the pieces for the widgets, the apps and the tray begin and end along the bar, whatever they are made of.
pub fn pieces(l: &State, scale: f32) -> [Option<(f32, f32)>; 3] {
    let (w, h) = (l.bar.right - l.bar.left, l.bar.bottom - l.bar.top);
    let (long, pad, grip) = (w.max(h) as f32, pad(scale), grip(scale));
    let (strip, hook) = (behind(l, scale), hook(l, scale));
    let more = |k: usize| hook.filter(|h| h.0 == k).map_or(0., |h| h.2);
    let ends = |r: RECT| if w >= h { ((r.left - l.bar.left) as f32, (r.right - l.bar.left) as f32) } else { ((r.top - l.bar.top) as f32, (r.bottom - l.bar.top) as f32) };
    let mut room = [(pad, pad + more(0)), (pad, strip), (pad + more(2), pad)].into_iter();
    let mut cut = l.spans().map(|g| (g, room.next().unwrap())).map(|(g, (start, end))| g.map(ends).map(|(a, b)| {
        // close to the end of the bar it reaches it: the corner of the screen is the easiest place to hit
        let a = a - start;
        (if a < grip { 0. } else { a }, (b + end).min(long))
    }));
    // with the apps at the start of the bar Windows puts the widgets beside the tray
    let beside = cut[0].zip(cut[APPS]).is_some_and(|(w, a)| w.0 > a.0);
    if let ([Some(w), _, Some(t)], true) = (&mut cut, beside) {
        // the space between them is small, and there has to be a gap
        let (middle, gap) = ((w.1 + t.0) / 2., pad * 0.45);
        (w.1, t.0) = (w.1.min(middle - gap), t.0.max(middle + gap));
    }
    cut
}

/// A piece that goes on to the edge of the screen, and to the end of the bar where it is the last one.
fn reach(mut r: RECT, by: i32, (long, thick): (i32, i32), (side, near): (bool, bool)) -> RECT {
    if by == 0 {
        return r;
    }
    let (a, b, low, high) = if side { (&mut r.top, &mut r.bottom, &mut r.left, &mut r.right) } else { (&mut r.left, &mut r.right, &mut r.top, &mut r.bottom) };
    if *a <= by {
        *a = 0;
    }
    if *b >= long - by {
        *b = long;
    }
    if near { *low = 0 } else { *high = thick }
    r
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::taskbar::plan;
    use crate::native::Button;

    pub fn state(widgets: bool) -> State {
        let b = |a, z| Button { id: "x".into(), name: String::new(), rect: RECT { left: a, top: 1000, right: z, bottom: 1048 } };
        State { bar: RECT { left: 0, top: 1000, right: 2000, bottom: 1048 }, widgets: if widgets { vec![b(6, 150)] } else { vec![] }, tray: vec![b(1700, 2000)], ..Default::default() }
    }

    pub fn app(left: i32, right: i32) -> crate::state::App {
        let button = Button { id: "x".into(), name: String::new(), rect: RECT { left, top: 1000, right, bottom: 1048 } };
        crate::state::App { button, windows: 0, mark: Default::default(), lit: 0., tint: None, badge: None, empty: false, native: None }
    }

    fn settle(s: &mut Stage) {
        for _ in 0..400 {
            s.step(0.016);
        }
        assert!(s.resting());
    }

    #[test]
    fn where_it_is_crowded_the_apps_stay_away_from_the_tray() {
        crate::bar::enter("a full bar".into());
        here().tail.store(22, Relaxed);
        let of = |right: i32| { let mut l = state(true); l.apps = vec![app(400, right)]; (behind(&l, 1.), pieces(&l, 1.)) };
        assert_eq!((of(1500).0, of(1662).0), (20., 20.));
        assert!(of(1690).0 < 10., "there is no room for the strip");
        for right in [1500, 1600, 1640, 1660, 1680] {
            let [_, a, t] = of(right).1;
            assert!(a.unwrap().1 < t.unwrap().0 && a.unwrap().1 > right as f32, "{right}");
        }
    }

    #[test]
    fn from_one_layout_in_pieces_to_another_nothing_moves() {
        crate::bar::enter("in focus".into());
        let l = { let mut l = state(true); l.apps = vec![app(700, 1300)]; l };
        let of = |k: usize| { plan::set(k); let mut s = Stage::new(l.bar, 1.); s.aim(&l, !plan::now().parts); settle(&mut s); (s.slots(), s.radius()) };
        let all: Vec<_> = (0..plan::PLANS.len()).filter(|k| plan::PLANS[*k].parts).map(of).collect();
        assert!(all.len() > 1 && all.iter().all(|a| *a == all[0]));
    }

    #[test]
    fn what_hangs_there_is_behind_the_widgets_or_before_the_tray_and_never_beside_the_apps() {
        crate::bar::enter("a lantern".into());
        let of = |widgets: bool, apps: (i32, i32)| { let mut l = state(widgets); l.apps = vec![app(apps.0, apps.1)]; (hook(&l, 1.), pieces(&l, 1.)) };
        assert_eq!(of(true, (400, 1500)).0, None, "a theme that has nothing to hang");
        here().tail.store(22, Relaxed);
        let (h, p) = of(true, (400, 1500));
        assert_eq!((h, p[0].unwrap().1), (Some((0, 150., 22.)), 150. + 6. + 22.));
        assert_eq!(p[APPS].unwrap().1, 1500. + 20., "nothing is kept free behind the apps");
        assert_eq!(of(true, (170, 1500)).0, None, "the apps come too close");
        let (h, p) = of(false, (400, 1500));
        assert_eq!((h, p[2].unwrap().0), (Some((2, 1678., 22.)), 1700. - 6. - 22.));
        assert_eq!(of(false, (400, 1670)).0, None);
    }

    #[test]
    fn joined_it_is_the_whole_bar_without_gaps() {
        let mut s = Stage::new(state(true).bar, 1.);
        s.aim(&state(true), true);
        s.arrive();
        let p = s.parts();
        assert_eq!((p[0].left, p[p.len() - 1].right, s.radius()), (0, 2000, 0));
        assert!(p.windows(2).all(|w| w[0].right == w[1].left));
    }

    #[test]
    fn a_piece_close_to_the_corner_reaches_it() {
        let l = State { apps: vec![app(17, 900)], ..state(false) };
        let mut s = Stage::new(l.bar, 1.);
        s.aim(&l, false);
        s.arrive();
        assert_eq!(s.slots()[APPS].left, INSET as i32);
        // the corner of the screen is the easiest place to hit
        let r = reach(s.slots()[APPS], s.inset(), (2000, 48), (false, false));
        assert_eq!((r.left, r.top, r.bottom), (0, 4, 48));
    }

    #[test]
    fn widgets_beside_the_tray_are_a_piece_of_their_own() {
        let b = |a, z| Button { id: "x".into(), name: String::new(), rect: RECT { left: a, top: 1000, right: z, bottom: 1048 } };
        let l = State { apps: vec![app(17, 900)], widgets: vec![b(1540, 1690)], ..state(false) };
        let mut s = Stage::new(l.bar, 1.);
        s.aim(&l, false);
        s.arrive();
        let [w, a, t] = s.slots();
        assert!(a.right < w.left && w.right < t.left && w.right >= 1690 && t.left <= 1700, "{w:?} {t:?}");
        assert_eq!(s.radius(), 12);
        s.aim(&l, true);
        s.arrive();
        let [w, a, t] = s.slots();
        assert_eq!((a.left, a.right, w.right, t.right), (0, w.left, t.left, 2000), "one bar without gaps");
        assert!(a.right >= 900 && w.left <= 1540);
    }

    #[test]
    fn parting_never_swings_into_the_icons() {
        let l = State { apps: vec![app(800, 1200)], ..state(false) };
        let mut s = Stage::new(l.bar, 1.);
        s.aim(&l, true);
        s.arrive();
        s.aim(&l, false);
        let end = s.slots[APPS].0.goal;
        let mut most = 0f32;
        for _ in 0..200 {
            s.step(0.007);
            most = most.max(s.slots[APPS].0.at - end);
        }
        assert!(s.resting() && most > 1. && most < s.pad, "{most}");
        assert_eq!(s.radius(), 12);
    }

    #[test]
    fn once_the_pieces_have_met_they_stay_together() {
        let l = State { apps: vec![app(800, 1200)], ..state(true) };
        let mut s = Stage::new(l.bar, 1.);
        s.aim(&l, false);
        s.arrive();
        s.aim(&l, true);
        let (mut met, mut time) = (false, 0.);
        while !s.resting() {
            s.step(0.007);
            time += 0.007;
            let gap = s.slots().windows(2).map(|w| w[1].left - w[0].right).max().unwrap();
            assert!(!met || gap <= 0, "it opens again by {gap}");
            met |= gap <= 0;
        }
        assert!(met && time < 0.8, "{time}");
    }

    #[test]
    fn a_piece_that_goes_leaves_nothing_and_comes_back_where_it_was() {
        let mut s = Stage::new(state(true).bar, 1.);
        s.aim(&state(true), false);
        s.arrive();
        let full = s.slots();
        s.aim(&state(false), false);
        settle(&mut s);
        assert_eq!(s.slots()[0].left, s.slots()[0].right);
        s.aim(&state(true), false);
        settle(&mut s);
        assert_eq!(s.slots(), full);
    }
}
