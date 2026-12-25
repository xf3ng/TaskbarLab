//! What a theme lays on the icons that are not in use: it gathers there while nothing happens, shakes under the pointer, and falls or
//! goes off when the app comes to the front.
use crate::canvas::{soft, step};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::core::*;

const REST: Duration = Duration::from_millis(1200); // until it gathers again
const SHAKE: f32 = 0.55;

pub struct Heap {
    pub v: SpriteVisual,
    pub size: f32, // larger than the icon: it lies on it
    pub lies: Lies,
}

/// How it lies there, only numbers.
pub struct Lies {
    amount: f32, // 0..1
    since: Option<Instant>, // when it was last kept from gathering
    over: bool,
    shaken: f32, // seconds since the pointer came
}

impl Heap {
    pub fn new(v: SpriteVisual, size: f32) -> Result<Self> {
        v.SetBorderMode(CompositionBorderMode::Soft)?;
        v.SetOpacity(0.)?;
        Ok(Self { v, size, lies: Lies::new() })
    }
}

impl Lies {
    fn new() -> Self {
        Self { amount: 0., since: None, over: false, shaken: SHAKE }
    }

    pub fn seen(&self) -> f32 {
        soft(self.amount)
    }

    /// How far it is beside its place, as a share of the most: it swings to both sides.
    pub fn sway(&self) -> f32 {
        let t = self.shaken / SHAKE;
        if t >= 1. { 0. } else { (t * 4. * std::f32::consts::TAU).sin() * (1. - t).powi(2) }
    }

    /// One step: whether it is another one now, and whether it falls off just now. `front`: the app is in front, `over`: the
    /// pointer is on it.
    pub fn step(&mut self, front: bool, over: bool, dt: f32) -> (bool, bool) {
        let (was, moves) = (self.amount, self.shaken < SHAKE);
        self.shaken = (self.shaken + dt).min(SHAKE);
        if over && !self.over && was > 0. {
            self.shaken = 0.;
        }
        self.over = over;
        if front || over {
            self.since = Some(Instant::now());
        }
        let off = front && was > 0.;
        if off {
            self.amount = 0.;
        } else if self.since.is_none_or(|t| t.elapsed() > REST) {
            self.amount = step(was, 1., 0.6 * dt);
        }
        (self.amount != was || moves || self.shaken < SHAKE, off && was > 0.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_shakes_under_the_pointer_and_only_falls_when_the_app_is_opened() {
        let mut h = Lies::new();
        (0..400).for_each(|_| _ = h.step(false, false, 0.007));
        assert_eq!((h.amount, h.sway()), (1., 0.), "it has gathered and lies still");
        let sways: Vec<f32> = (0..200).map(|_| { assert!(!h.step(false, true, 0.007).1); h.sway() }).collect();
        assert!(sways.iter().any(|s| *s > 0.4) && sways.iter().any(|s| *s < -0.3) && sways[199] == 0. && h.amount == 1.);
        assert!(h.step(true, true, 0.007).1 && h.amount == 0.);
        assert!(!h.step(true, false, 0.007).1 && !h.step(false, false, 0.007).1 && h.amount == 0., "not again at once");
    }
}
