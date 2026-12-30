//! Which part of the screen is meant. Only numbers: places are pixels from the upper left corner of all screens.
use windows::Win32::Foundation::RECT;

pub type At = (i32, i32);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stage {
    Seek,           // the window below the pointer is offered
    Drag(At),       // from there to the pointer
    Set(RECT),
    Move(RECT, At), // what it was, and where it was taken
    Size(RECT, At), // the same, taken at this knob: -1, 0 or 1 along both ways
}

pub struct Choice {
    pub stage: Stage,
    pub at: At, // the pointer
    bounds: RECT,
    windows: Vec<(RECT, String)>, // from the front to the back
    slack: i32, // so little is no way at all
}

pub fn inside(r: &RECT, (x, y): At) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn span(a: At, b: At) -> RECT {
    RECT { left: a.0.min(b.0), top: a.1.min(b.1), right: a.0.max(b.0) + 1, bottom: a.1.max(b.1) + 1 }
}

pub fn meet(a: &RECT, b: &RECT) -> Option<RECT> {
    let r = RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) };
    (r.left < r.right && r.top < r.bottom).then_some(r)
}

/// The eight places at which its size can be changed.
pub fn knobs(r: &RECT) -> impl Iterator<Item = (At, At)> {
    let (x, y) = ([r.left, (r.left + r.right) / 2, r.right], [r.top, (r.top + r.bottom) / 2, r.bottom]);
    (0..9).filter(|k| *k != 4).map(move |k| ((k % 3 - 1, k / 3 - 1), (x[k as usize % 3], y[k as usize / 3])))
}

impl Choice {
    pub fn new(bounds: RECT, windows: Vec<(RECT, String)>, at: At, slack: i32) -> Self {
        let windows = windows.into_iter().filter_map(|(r, n)| Some((meet(&r, &bounds)?, n))).collect();
        Self { stage: Stage::Seek, at, bounds, windows, slack }
    }

    fn window(&self) -> Option<&(RECT, String)> {
        self.windows.iter().find(|w| inside(&w.0, self.at))
    }

    /// Whether the pointer has gone so far from there that it is meant.
    fn far(&self, from: At) -> bool {
        (self.at.0 - from.0).abs().max((self.at.1 - from.1).abs()) > self.slack
    }

    /// What is chosen now, and the name of the window when it is one that is only offered.
    pub fn shown(&self) -> Option<(RECT, Option<&str>)> {
        let ((x, y), b) = (self.at, self.bounds);
        Some((match self.stage {
            Stage::Drag(from) if self.far(from) => span(from, self.at),
            Stage::Seek | Stage::Drag(_) => return self.window().map(|w| (w.0, Some(w.1.as_str()))),
            Stage::Set(r) => r,
            Stage::Move(r, from) => {
                let dx = (x - from.0).clamp(b.left - r.left, b.right - r.right);
                let dy = (y - from.1).clamp(b.top - r.top, b.bottom - r.bottom);
                RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
            }
            Stage::Size(r, (kx, ky)) => {
                // it may be pulled over to the other side
                let along = |k: i32, a: i32, z: i32, p: i32| match k { -1 => (p.min(z), p.max(z)), 1 => (a.min(p), a.max(p)), _ => (a, z) };
                let ((left, right), (top, bottom)) = (along(kx, r.left, r.right, x), along(ky, r.top, r.bottom, y));
                RECT { left, top, right: right.max(left + 1), bottom: bottom.max(top + 1) }
            }
        }, None))
    }

    /// The part that is chosen for good.
    pub fn set(&self) -> Option<RECT> {
        if let Stage::Set(r) = self.stage { Some(r) } else { None }
    }

    /// The knob that is here. `reach`: how far from its middle it can be taken.
    pub fn knob(&self, (x, y): At, reach: i32) -> Option<At> {
        knobs(&self.set()?).filter(|(_, (a, b))| (x - a).abs() <= reach && (y - b).abs() <= reach).min_by_key(|(_, (a, b))| (x - a).abs() + (y - b).abs()).map(|k| k.0)
    }

    pub fn press(&mut self, at: At, reach: i32) {
        self.at = at;
        self.stage = match (self.set(), self.knob(at, reach)) {
            (Some(r), Some(k)) => Stage::Size(r, k),
            (Some(r), _) if inside(&r, at) => Stage::Move(r, at),
            _ => Stage::Drag(at),
        };
    }

    pub fn lift(&mut self) {
        if self.stage != Stage::Seek {
            self.take();
        }
    }

    /// What is offered is chosen.
    pub fn take(&mut self) {
        self.stage = self.shown().map_or(Stage::Seek, |s| Stage::Set(s.0));
    }

    /// With the arrows: all of it, or only its far corner.
    pub fn nudge(&mut self, dx: i32, dy: i32, size: bool) {
        let (Some(r), b) = (self.set(), self.bounds) else { return };
        let to = if size {
            RECT { right: (r.right + dx).clamp(r.left + 1, b.right), bottom: (r.bottom + dy).clamp(r.top + 1, b.bottom), ..r }
        } else {
            let (dx, dy) = (dx.clamp(b.left - r.left, b.right - r.right), dy.clamp(b.top - r.top, b.bottom - r.bottom));
            RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
        };
        self.stage = Stage::Set(to);
    }
}

/// Where the row of tools goes: below, else above, else in it. All on the screen `on`. And whether the size still has room above.
pub fn beside(r: &RECT, on: &RECT, (w, h): (i32, i32), gap: i32) -> (At, bool) {
    let x = ((r.left + r.right - w) / 2).min(on.right - gap - w).max(on.left + gap);
    if r.bottom + gap + h + gap <= on.bottom {
        ((x, r.bottom + gap), true)
    } else if r.top - gap - h >= on.top + gap {
        ((x, r.top - gap - h), false)
    } else {
        ((x, r.bottom.min(on.bottom) - gap - h), true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }
    const ALL: RECT = r(0, 0, 1000, 800);

    fn choice() -> Choice {
        Choice::new(ALL, vec![(r(100, 100, 300, 300), "front".into()), (r(-50, 50, 600, 900), "back".into())], (200, 200), 4)
    }

    #[test]
    fn a_click_takes_the_window_in_front_and_a_way_takes_what_it_goes_over() {
        let mut c = choice();
        assert_eq!(c.shown(), Some((r(100, 100, 300, 300), Some("front"))));
        c.at = (400, 400);
        assert_eq!(c.shown().unwrap().0, r(0, 50, 600, 800), "only what is on the screen");
        c.at = (900, 20);
        assert_eq!(c.shown(), None);
        c.press((200, 200), 8);
        c.at = (202, 199);
        c.lift();
        assert_eq!(c.set(), Some(r(100, 100, 300, 300)), "a trembling hand is no way");
        let mut c = choice();
        c.press((250, 250), 8);
        c.at = (50, 40);
        assert_eq!(c.shown(), Some((r(50, 40, 251, 251), None)));
        c.lift();
        assert_eq!(c.set(), Some(r(50, 40, 251, 251)));
    }

    #[test]
    fn what_is_chosen_can_be_moved_and_sized_and_stays_on_the_screen() {
        let mut c = choice();
        c.stage = Stage::Set(r(100, 100, 300, 200));
        c.press((150, 150), 8);
        c.at = (-500, 160);
        c.lift();
        assert_eq!(c.set(), Some(r(0, 110, 200, 210)));
        assert_eq!((c.knob((203, 212), 8), c.knob((100, 105), 8), c.knob((150, 150), 8)), (Some((1, 1)), Some((0, -1)), None));
        c.press((200, 210), 8);
        c.at = (500, 50);
        c.lift();
        assert_eq!(c.set(), Some(r(0, 50, 500, 110)), "over to the other side");
        c.press((250, 50), 8);
        c.at = (999, 20);
        c.lift();
        assert_eq!(c.set(), Some(r(0, 20, 500, 110)), "only that edge");
        c.nudge(-5, 1, false);
        assert_eq!(c.set(), Some(r(0, 21, 500, 111)));
        c.nudge(1, -500, true);
        assert_eq!(c.set(), Some(r(0, 21, 501, 22)));
        c.press((800, 700), 8);
        c.lift();
        assert_eq!(c.stage, Stage::Seek, "a click on nothing begins again");
    }

    #[test]
    fn the_tools_are_always_on_the_screen() {
        let of = |a: RECT| beside(&a, &ALL, (300, 44), 10);
        assert_eq!(of(r(400, 100, 600, 200)), ((350, 210), true));
        assert_eq!(of(r(0, 600, 60, 790)), ((10, 546), false));
        assert_eq!(of(ALL), ((350, 746), true));
    }
}
