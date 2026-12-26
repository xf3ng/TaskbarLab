//! A picture as everything here passes it on, whether it was read off the taskbar or made.
#[derive(Clone, PartialEq)]
pub struct Image {
    pub size: usize, // square
    pub px: Vec<u8>, // BGRA, premultiplied
}

impl Image {
    /// How much of it is something else in the other one, 0..1. A trembling of the colours does not count.
    pub fn apart(&self, o: &Image) -> f32 {
        if self.size != o.size {
            return 1.;
        }
        let other = self.px.chunks_exact(4).zip(o.px.chunks_exact(4)).filter(|(a, b)| a.iter().zip(*b).any(|(a, b)| a.abs_diff(*b) > 24)).count();
        other as f32 / (self.size * self.size).max(1) as f32
    }
}

/// A number for what is on it.
pub fn hash(i: &Image) -> u64 {
    i.px.chunks(8).fold(i.size as u64 | 1, |h, c| (h ^ c.iter().fold(0, |v, b| v << 8 | *b as u64)).wrapping_mul(0x100000001b3))
}
