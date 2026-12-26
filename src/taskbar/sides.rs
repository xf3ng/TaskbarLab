//! The glass below the widgets and the tray, where the layout lets it come and go with the pointer.
use super::layout::APPS;
use crate::canvas::{Look, step};
use windows::Win32::Foundation::{POINT, RECT};

/// How much of the glass of each piece is seen.
pub struct Sides(pub [f32; 3]);

impl Sides {
    /// One step for the pieces as they are now. True while it changes. `free`: those beside the apps have no glass without the pointer.
    pub fn step(&mut self, pieces: [RECT; 3], free: bool, p: Option<POINT>, look: &Look, dt: f32) -> bool {
        let at = p.map(|p| look.local(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }));
        let goal = goal(pieces, at.map(|r| (r.left, r.top)), free);
        if goal == self.0 {
            return false;
        }
        for (v, to) in self.0.iter_mut().zip(goal) {
            *v = step(*v, to, if to > *v { 7. } else { 3.5 } * dt);
        }
        true
    }
}

/// `free`: those beside the apps have none without the pointer.
fn goal(pieces: [RECT; 3], p: Option<(i32, i32)>, free: bool) -> [f32; 3] {
    std::array::from_fn(|k| {
        let (r, on) = (pieces[k], |(x, y): (i32, i32)| x >= pieces[k].left && x < pieces[k].right && y >= pieces[k].top && y < pieces[k].bottom);
        if !free || k == APPS || r.right > r.left && p.is_some_and(on) { 1. } else { 0. }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_side_under_the_pointer_gets_its_glass() {
        let r = |left, right| RECT { left, top: 6, right, bottom: 66 };
        let all = [r(6, 240), r(700, 1900), r(2130, 2554)];
        assert_eq!(goal(all, None, false), [1.; 3], "in the other layouts they always have it");
        assert_eq!([None, Some((100, 30)), Some((1000, 30)), Some((2300, 30)), Some((100, 2))].map(|p| goal(all, p, true)), [[0., 1., 0.], [1., 1., 0.], [0., 1., 0.], [0., 1., 1.], [0., 1., 0.]]);
    }
}
