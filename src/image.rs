//! A picture as everything here passes it on, whether it was read off the taskbar or made.
#[derive(Clone, PartialEq)]
pub struct Image {
    pub size: usize, // square
    pub px: Vec<u8>, // BGRA, premultiplied
}

/// A number for what is on it.
pub fn hash(i: &Image) -> u64 {
    i.px.chunks(8).fold(i.size as u64 | 1, |h, c| (h ^ c.iter().fold(0, |v, b| v << 8 | *b as u64)).wrapping_mul(0x100000001b3))
}
