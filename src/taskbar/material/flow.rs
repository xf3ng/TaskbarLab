//! How much glass there is, and how much of it is milk. Only numbers: how that looks is up to each kind.
use crate::canvas::step;

/// Seconds glass stays whole when it is to go and the taskbar below was let be seen again: that takes a few pictures.
const HOLD: f32 = 0.1;
/// And at most, whatever is below: something that does not come must not keep it for ever.
const MOST: f32 = 1.;

#[derive(Clone, Copy, Default)]
pub struct Flow {
    pub seen: f32,  // how much glass there is, 0..1
    pub milky: f32, // how much of it is milk
    pub stays: bool, // it is not on its way out
    hold: f32,       // seconds until it goes
    late: f32,       // seconds since it was to go
}

impl Flow {
    /// One step. `glass`: there is to be some. `below`: the taskbar of Windows is not made invisible. True while it changes.
    pub fn step(&mut self, glass: bool, milk: bool, below: bool, dt: f32) -> bool {
        let (goal, milky, before) = (glass as u8 as f32, milk as u8 as f32, self.milky);
        // glass that goes stays the glass it was
        self.milky = if !glass && self.seen > 0. { self.milky } else if self.seen == 0. { milky } else { step(self.milky, milky, 4. * dt) };
        self.stays = glass;
        (self.hold, self.late) = if glass { (HOLD, 0.) } else { (self.hold - if below { dt } else { 0. }, self.late + dt) };
        if glass || self.hold <= 0. || self.late > MOST {
            self.seen = step(self.seen, goal, 4.5 * dt);
        }
        self.seen != goal || self.milky != before
    }

    /// Whether nothing below it is to be seen.
    pub fn covers(&self) -> bool {
        self.seen == 1. && self.stays
    }

    /// Whether it is to go and still waits for the taskbar below.
    pub fn waits(&self) -> bool {
        self.seen == 1. && !self.stays
    }

    /// Whether there is none, and none to come.
    pub fn none(&self) -> bool {
        self.seen == 0. && !self.stays
    }
}
