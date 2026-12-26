//! What comes first when the taskbar changes its look. Ours and that of Windows are never quite at the same picture, so whatever is half there on
//! both sides is seen as a flash: only one thing goes on at a time, and one of the two always shows everything.
use crate::taskbar::plan::{self, PLANS};

/// The layout to go on to on the way from one to another, if that can be now. `glass`: there is to be some in the end. `framed`: every piece has
/// all of its frame. `clean`: nothing is left of glass. `near`: the pieces are as good as at rest.
///
/// Before the pieces become one they have their frames, and those of Windows when that is to be the material: its taskbar is only seen again when
/// it rests. Frames come and go on pieces that stand still.
pub fn next(from: usize, to: usize, glass: bool, framed: bool, clean: bool, near: bool) -> Option<usize> {
    let next = plan::next(from, to);
    let can = match (PLANS[from].parts, PLANS[next].parts) {
        (true, false) => framed && (glass || clean),
        (false, true) => true,
        _ => near,
    };
    (next != from && can).then_some(next)
}

/// Whether the taskbar of Windows is to be made invisible (true) or seen again. None = it stays as it is. `covers`: ours shows everything.
/// `trimmed`: it has the shape it is to have, for it is seen again only with that.
pub fn veil(covers: bool, trimmed: bool) -> Option<bool> {
    (covers || trimmed).then_some(covers)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::{Look, PACE, soft};
    use crate::taskbar::{layout::{Stage, tests::{app, state}}, material::flow::Flow, plan::Sides as Beside, sides::Sides};
    use crate::state::State;

    const TICK: f32 = 0.008;

    /// A taskbar in numbers. What moves is the real thing; what Windows does takes as long here as it was seen to take.
    struct Bar {
        want: (usize, usize), // the layout, and the kind of glass: 0 = none
        plan: usize,
        on: State,
        stage: Stage,
        sides: Sides,
        flow: Flow,
        cover: f32, // how much of ours is seen at all
        behind: f32, // seconds until the desktop is there, 0 = it is
        shaped: bool,
        sent: u32, // pictures since the last shape was asked for
        reach: bool,
        veiled: (bool, f32), // and since when, s
        time: f32,
        still: bool, // Windows is to show no animations
    }

    impl Bar {
        /// One that has had this look for long.
        fn with(want: (usize, usize), still: bool) -> Self {
            let mut on = state(true);
            on.apps = vec![app(600, 1300)];
            let mut b = Self { want: (0, 0), plan: 0, stage: Stage::new(on.bar, 1.), on, sides: Sides([1.; 3]), flow: Flow::default(), cover: 0., behind: 1., shaped: false, sent: 9, reach: false, veiled: (false, -1.), time: 0., still };
            b.stage.aim(&b.on, true);
            b.stage.arrive();
            b.turn(want);
            (0..400).for_each(|_| b.tick());
            assert!(b.there(), "{want:?} is reached");
            b
        }

        fn turn(&mut self, want: (usize, usize)) {
            self.want = want;
            self.go();
        }

        /// The next layout, as soon as that can be.
        fn go(&mut self) {
            if let Some(k) = next(self.plan, self.want.0, self.want.1 > 0, self.sides.0 == [1.; 3], self.flow.seen == 0., self.stage.near()) {
                self.plan = k;
                self.stage.aim(&self.on, !PLANS[k].parts);
            }
        }

        fn glass(&self) -> bool {
            self.want.1 > 0 && self.behind == 0.
        }

        /// As in the loop of a session, one after the other.
        fn tick(&mut self) {
            self.time += TICK;
            self.go();
            if !self.stage.resting() || std::mem::take(&mut self.shaped) {
                self.stage.step(if self.still { 1. } else { TICK * PACE });
                self.sent = 0;
            } else {
                self.sent += 1;
            }
            let covers = self.cover == 1. && self.flow.covers();
            self.shaped |= std::mem::replace(&mut self.reach, covers) != covers;
            if let Some(on) = veil(covers, !self.shaped && self.sent > 1).filter(|on| *on != self.veiled.0) {
                self.veiled = (on, self.time);
            }
            // the desktop takes a while
            let wanted = self.want.1 > 0 || PLANS[self.want.0].sides == Beside::Pointer;
            self.behind = if wanted { (self.behind - TICK).max(0.) } else if self.flow.none() { 0.1 } else { self.behind };
            let goal = if !PLANS[self.plan].parts && !self.glass() { 0. } else { 1. };
            let free = PLANS[self.plan].sides == Beside::Pointer && self.behind == 0.;
            self.sides.step(self.stage.slots(), free, None, &Look::default(), TICK);
            self.flow.step(self.glass(), self.want.1 == 1, !self.veiled.0, TICK);
            let d = if goal == 0. && self.flow.waits() { 0. } else { goal - self.cover };
            self.cover = if d == 0. { self.cover } else if d > 0. { if d < 0.02 { 1. } else { self.cover + d * (1. - (-20. * TICK * PACE).exp()) } } else { (self.cover - 4.5 * TICK * PACE).max(goal) };
        }

        fn there(&self) -> bool {
            let bare = self.want == (0, 0);
            let (seen, side) = ((self.want.1 > 0) as u8 as f32, if PLANS[self.want.0].sides == Beside::Pointer { 0. } else { 1. });
            self.plan == self.want.0 && self.stage.resting() && self.flow.seen == seen && self.sides.0 == [side, 1., side] && self.cover == if bare { 0. } else { 1. } && self.veiled.0 == (seen == 1.)
        }

        /// Whatever moves, this has to be so in every picture.
        fn check(&self, what: &str) {
            let ms = (self.time * 1000.) as u32;
            // that of Windows is on the screen two pictures after it was asked for
            let native = !self.veiled.0 && self.time - self.veiled.1 > 2.5 * TICK;
            let ours = soft(self.cover) * soft(self.flow.seen);
            assert!(native || ours > 0.95, "{what}: at {ms} ms the bar of Windows is not seen, and only {ours:.2} of ours");
            let framed = self.sides.0 == [1.; 3];
            assert!(framed || PLANS[self.plan].parts, "{what}: at {ms} ms the pieces become one without their frames");
            assert!(self.sides.0.iter().all(|s| *s == 0. || *s == 1.) || self.stage.near(), "{what}: at {ms} ms frames come or go on pieces that move");
        }
    }

    fn looks() -> impl Iterator<Item = (usize, usize)> + Clone {
        (0..PLANS.len()).flat_map(|l| (0..3).map(move |g| (l, g)))
    }

    #[test]
    fn from_every_look_to_every_other_there_is_no_flash() {
        crate::bar::enter("an order of looks".into());
        for (a, b, still) in looks().flat_map(|a| looks().flat_map(move |b| [(a, b, false), (a, b, true)])) {
            let (mut bar, what) = (Bar::with(a, still), format!("{a:?} to {b:?}, still: {still}"));
            bar.time = 0.;
            bar.veiled.1 = -1.;
            bar.turn(b);
            while !bar.there() {
                bar.tick();
                bar.check(&what);
                // the way out goes on without the rest after that
                assert!(bar.time < 1.2, "{what} takes too long");
            }
        }
    }

    #[test]
    fn nor_when_one_thinks_better_of_it_on_the_way() {
        crate::bar::enter("another mind".into());
        for (a, b) in looks().flat_map(|a| looks().map(move |b| (a, b))) {
            let start = Bar::with(a, false);
            for (k, ms) in [40, 110, 180, 260, 350].into_iter().enumerate() {
                let c = looks().nth((a.0 * 5 + a.1 * 3 + b.0 * 7 + b.1 + k * 2) % 9).unwrap();
                let (mut bar, what) = (Bar { on: start.on.clone(), ..Bar::with(a, k % 2 == 1) }, format!("{a:?} to {b:?}, after {ms} ms to {c:?}"));
                (bar.time, bar.veiled.1) = (0., -1.);
                bar.turn(b);
                while !bar.there() || bar.want != c {
                    bar.tick();
                    bar.check(&what);
                    if bar.want == b && bar.time * 1000. > ms as f32 {
                        bar.turn(c);
                    }
                    assert!(bar.time < 2., "{what} does not arrive");
                    if b == c && bar.there() {
                        break;
                    }
                }
            }
        }
    }
}
