//! Something that swings into its place: several numbers at once.

#[derive(Clone, Copy)]
pub struct Spring<const N: usize> {
    pub at: [f32; N],
    by: [f32; N],
}

impl<const N: usize> Spring<N> {
    pub fn new(at: [f32; N]) -> Self {
        Self { at, by: [0.; N] }
    }

    /// Something hits it: that much faster at once.
    pub fn push(&mut self, by: [f32; N]) {
        (0..N).for_each(|k| self.by[k] += by[k]);
    }

    /// One step to `to`. `quick`: how fast, `damp`: 1 = it does not swing over, less = it does. True while it moves.
    pub fn step(&mut self, to: &[f32; N], quick: f32, damp: f32, dt: f32) -> bool {
        let steps = (dt / 0.004).ceil().max(1.);
        let dt = dt / steps;
        for _ in 0..steps as u32 {
            for k in 0..N {
                self.by[k] += (quick * quick * (to[k] - self.at[k]) - 2. * damp * quick * self.by[k]) * dt;
                self.at[k] += self.by[k] * dt;
            }
        }
        if (0..N).all(|k| (to[k] - self.at[k]).abs() < 0.01 && self.by[k].abs() < 0.2) {
            let moved = self.at != *to;
            (self.at, self.by) = (*to, [0.; N]);
            return moved;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_swings_over_a_little_and_comes_to_rest() {
        let mut s = Spring::new([0., 10.]);
        let mut most = 0f32;
        for n in 0.. {
            if !s.step(&[1., 10.], 24., 0.6, 0.016) {
                assert!(n < 60, "within a second");
                break;
            }
            most = most.max(s.at[0]);
        }
        assert_eq!(s.at, [1., 10.]);
        assert!((1.02..1.2).contains(&most), "{most}");
    }
}
