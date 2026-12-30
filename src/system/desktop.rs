//! The wallpaper behind the taskbar, taken from the desktop window itself. What is made of it is up to the material.
use crate::{bar::here, frame, native};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{COLOR_BACKGROUND, GetSysColor};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, GetWindowRect, SPI_GETDESKWALLPAPER, SystemParametersInfoW};
use windows::core::*;

/// How far the picture reaches beyond the taskbar: the edges bend in what is beside them.
pub const PAD: i32 = 40;

/// The desktop behind the taskbar.
#[derive(Clone, PartialEq)]
pub struct Behind {
    pub w: i32,
    pub h: i32,
    pub px: Vec<[u8; 3]>, // blue, green, red, a little softer than it is
}

/// The colour of a desktop for which no picture is set. Blue, green, red.
fn colour() -> Option<[u8; 3]> {
    let mut path = [0u16; 520];
    unsafe {
        SystemParametersInfoW(SPI_GETDESKWALLPAPER, path.len() as u32, Some(path.as_mut_ptr() as _), Default::default()).ok()?;
        let [r, g, b, _] = GetSysColor(COLOR_BACKGROUND).to_le_bytes();
        (path[0] == 0).then_some([b, g, r])
    }
}

/// A number for the wallpaper as it is now. Another one is there only a while after that is told, and fades in: whoever took a picture of it
/// before then has to take one more.
pub fn number() -> u64 {
    count(here().papers.load(Relaxed), here().desks.load(Relaxed), crate::sense::now())
}

fn count(told: u64, found: u64, now: u64) -> u64 {
    told + found + (now >= told + 3000) as u64
}

impl Behind {
    /// What is behind a piece of the taskbar, `r` in its coordinates, as the taskbar itself has it.
    pub fn part(&self, r: RECT) -> Self {
        let (w, h) = (r.right - r.left + 2 * PAD, r.bottom - r.top + 2 * PAD);
        Self { w, h, px: (0..w * h).map(|i| self.pixel(r.left - PAD + i % w, r.top - PAD + i / w)).collect() }
    }

    /// Takes it from the desktop window itself, whatever lies over it. That takes some 50 ms. `sure`: it is taken as it is, also when all is black.
    pub fn take(bar: RECT, sure: bool) -> Option<Self> {
        let m = native::screen();
        // beyond the edge of the screen it goes on as in a mirror, so what is needed may reach further in than the pane does
        let near = RECT { left: (bar.left - PAD).max(m.left), top: (bar.top - PAD).max(m.top), right: (bar.right + PAD).min(m.right), bottom: (bar.bottom + PAD).min(m.bottom) };
        let p = unsafe {
            let desk = FindWindowW(w!("Progman"), None).ok()?;
            let mut r = RECT::default();
            GetWindowRect(desk, &mut r).ok()?;
            frame::desktop(desk, r, near)?
        };
        let (w, h) = (bar.right - bar.left + 2 * PAD, bar.bottom - bar.top + 2 * PAD);
        let fold = |v: i32, a: i32, b: i32| if v < a { 2 * a - v } else if v >= b { 2 * b - 1 - v } else { v }.clamp(a, b - 1);
        let mut px: Vec<[u8; 3]> = (0..w * h).map(|i| {
            let (x, y) = (fold(bar.left - PAD + i % w, m.left, m.right) - near.left, fold(bar.top - PAD + i / w, m.top, m.bottom) - near.top);
            let k = ((y.clamp(0, p.h - 1) * p.w + x.clamp(0, p.w - 1)) * 4) as usize;
            [p.px[k], p.px[k + 1], p.px[k + 2]]
        }).collect();
        // nothing was drawn, or it is black
        if px.iter().all(|p| *p == [0; 3]) {
            match colour() {
                Some(c) => px.fill(c),
                None if !sure => return None,
                None => {}
            }
        }
        Some(Self { w, h, px }.soft((1.35 * f32::from_bits(here().dpi.load(Relaxed))).round() as i32))
    }

    /// Three times the mean of the neighbours, which is close to a real blur.
    pub fn soft(mut self, r: i32) -> Self {
        if r < 1 {
            return self;
        }
        let n = (2 * r + 1) as u32;
        let (w, h) = (self.w as usize, self.h as usize);
        let mut line = vec![];
        // along one line the sum loses one and gets one with every step, however wide it is
        let mut run = |px: &mut [[u8; 3]], from: usize, by: usize, len: usize| {
            line.clear();
            line.extend((0..len).map(|i| px[from + i * by]));
            let at = |i: i32| line[i.clamp(0, len as i32 - 1) as usize];
            let mut sum = [0u32; 3];
            (-r..=r).for_each(|k| (0..3).for_each(|c| sum[c] += at(k)[c] as u32));
            for i in 0..len {
                px[from + i * by] = sum.map(|s| ((s + n / 2) / n) as u8);
                let (new, old) = (at(i as i32 + r + 1), at(i as i32 - r));
                (0..3).for_each(|c| sum[c] = sum[c] + new[c] as u32 - old[c] as u32);
            }
        };
        for _ in 0..3 {
            (0..h).for_each(|y| run(&mut self.px, y * w, 1, w));
            (0..w).for_each(|x| run(&mut self.px, x, w, h));
        }
        self
    }

    /// The colour of all of it, when it has only one.
    pub fn plain(&self) -> Option<[u8; 3]> {
        self.px.first().copied().filter(|c| self.px.iter().all(|p| p == c))
    }

    /// The mean colour of a part, in the coordinates of the taskbar. Blue, green, red.
    pub fn mean(&self, r: RECT) -> [f32; 3] {
        let (mut sum, mut n) = ([0f32; 3], 0f32);
        for y in ((r.top + PAD).max(0)..(r.bottom + PAD).min(self.h)).step_by(5) {
            for x in ((r.left + PAD).max(0)..(r.right + PAD).min(self.w)).step_by(5) {
                let p = self.px[(y * self.w + x) as usize];
                (0..3).for_each(|c| sum[c] += p[c] as f32);
                n += 1.;
            }
        }
        sum.map(|s| s / n.max(1.))
    }

    /// How bright it is, 0 to 255.
    pub fn bright(&self) -> f32 {
        self.px.iter().step_by(37).map(|p| 0.11 * p[0] as f32 + 0.59 * p[1] as f32 + 0.3 * p[2] as f32).sum::<f32>() / self.px.len().div_ceil(37) as f32
    }

    /// How restless a part of it is, 0 = something thin can be read on it, 1 = hardly.
    pub fn rough(&self, r: RECT) -> f32 {
        let grey = |p: [u8; 3]| 0.11 * p[0] as f32 + 0.59 * p[1] as f32 + 0.3 * p[2] as f32;
        let all: Vec<f32> = (r.top..r.bottom).step_by(2).flat_map(|y| (r.left..r.right).step_by(2).map(move |x| (x, y))).map(|(x, y)| grey(self.pixel(x, y))).collect();
        let mean = all.iter().sum::<f32>() / all.len().max(1) as f32;
        let by = (all.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / all.len().max(1) as f32).sqrt();
        ((by - 14.) / 24.).clamp(0., 1.)
    }

    /// Whether a part of it is so light that what lies on it has to be dark.
    pub fn pale(&self, r: RECT) -> bool {
        self.shaded(r, 0.)
    }

    /// The same when it is made darker by this share.
    pub fn shaded(&self, r: RECT, by: f32) -> bool {
        let [b, g, r] = self.mean(r);
        (0.11 * b + 0.59 * g + 0.3 * r) * (1. - by) > 140.
    }

    pub fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        self.px[((y + PAD).clamp(0, self.h - 1) * self.w + (x + PAD).clamp(0, self.w - 1)) as usize]
    }

    /// Between the pixels, in the coordinates of the taskbar.
    pub fn at(&self, x: f32, y: f32, c: usize) -> f32 {
        let (x, y) = ((x + PAD as f32).clamp(0., self.w as f32 - 1.01), (y + PAD as f32).clamp(0., self.h as f32 - 1.01));
        let (i, j) = (x as usize, y as usize);
        let (u, v) = (x - i as f32, y - j as f32);
        let p = |i: usize, j: usize| self.px[j * self.w as usize + i][c] as f32;
        (p(i, j) * (1. - u) + p(i + 1, j) * u) * (1. - v) + (p(i, j + 1) * (1. - u) + p(i + 1, j + 1) * u) * v
    }

    /// How big the taskbar is that it was taken for.
    pub fn size(&self) -> (i32, i32) {
        (self.w - 2 * PAD, self.h - 2 * PAD)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_wallpaper_is_looked_at_once_more_when_it_is_there() {
        let (at_once, later, next) = (count(5000, 2, 5010), count(5000, 2, 8000), count(9000, 2, 9000));
        assert!(at_once < later && later < next && count(5000, 3, 8000) > later);
        assert_eq!(count(5000, 2, 7999), at_once);
        assert_eq!(count(5000, 2, 99999), later, "and then it is not taken again and again");
    }

    #[test]
    fn one_colour_is_told_from_a_picture_also_when_it_is_black() {
        let (w, h) = (100 + 2 * PAD, 40 + 2 * PAD);
        let of = |f: fn(i32) -> [u8; 3]| Behind { w, h, px: (0..w * h).map(f).collect() }.soft(2).plain();
        assert_eq!(of(|_| [0; 3]), Some([0; 3]));
        assert_eq!(of(|_| [120, 60, 10]), Some([120, 60, 10]));
        assert_eq!(of(|i| [(i % 200) as u8; 3]), None);
    }
}
