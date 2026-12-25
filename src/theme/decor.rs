//! What falls over the taskbar.
use super::Fall;
use crate::{canvas::Canvas, image::Image};
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const EVERY: f32 = 52.; // there is one, along the bar

struct Flake {
    v: SpriteVisual,
    from: f32, // the stretch of the bar it needs
    to: f32,
    shown: bool,
    x: f32,
    sway: f32,
    at: f32, // 0 = above the bar, 1 = below it
    seconds: f32,
    n: f32,
    turns: f32,
    flips: bool,
}

pub struct Decor {
    pub root: ContainerVisual,
    flakes: Vec<Flake>,
    height: f32,
}

impl Decor {
    pub fn new(cv: &Canvas, f: &Fall, (w, h): (f32, f32), scale: f32, light: bool) -> Result<Self> {
        let root = cv.c.CreateContainerVisual()?;
        let up = |i: &Image| cv.upload(i)?.cast::<CompositionBrush>();
        let pictures = f.kinds.iter().map(|k| up(&(k.draw)((k.size.1 * scale * 2.).ceil() as usize, light))).collect::<Result<Vec<_>>>()?;
        // a simple row of numbers that looks random and is the same every time
        let mut seed = 7u32;
        let mut random = || { seed = seed.wrapping_mul(1103515245).wrapping_add(12345); (seed >> 16 & 0x7FFF) as f32 / 32768. };
        let between = |(a, b): (f32, f32), t: f32| a + (b - a) * t;
        let mut flakes = vec![];
        for i in 0..(w / (EVERY * scale)) as usize {
            let k = &f.kinds[i % f.kinds.len()];
            let x = (i as f32 + random()) * EVERY * scale;
            let (n, sway, at, seconds) = (between(k.size, random()) * scale, (random() - 0.5) * 26. * scale, random(), k.slow * (0.8 + 0.4 * random()));
            let v = cv.c.CreateSpriteVisual()?;
            v.SetSize(Vector2 { X: n, Y: n })?;
            v.SetCenterPoint(Vector3 { X: n / 2., Y: n / 2., Z: 0. })?;
            v.SetBrush(&pictures[i % pictures.len()])?;
            v.SetOpacity(between(k.seen, random()))?;
            v.SetIsVisible(false)?;
            root.Children()?.InsertAtTop(&v)?;
            flakes.push(Flake { v, from: x.min(x + sway), to: x.max(x + sway) + n, shown: false, x, sway, at, seconds, n, turns: (random() - 0.5) * 2., flips: k.flips });
        }
        let mut d = Self { root, flakes, height: h };
        d.fall(0.)?;
        Ok(d)
    }

    /// Shows what falls over one of `parts`, the rest is over the desktop.
    pub fn over(&mut self, parts: &[RECT], margin: f32) -> Result<()> {
        for f in &mut self.flakes {
            let on = parts.iter().any(|r| f.from >= r.left as f32 + margin && f.to <= r.right as f32 - margin);
            if on != f.shown {
                f.shown = on;
                f.v.SetIsVisible(on)?;
            }
        }
        Ok(())
    }

    /// Lets everything fall for `dt` seconds.
    pub fn fall(&mut self, dt: f32) -> Result<()> {
        for f in &mut self.flakes {
            f.at = (f.at + dt / f.seconds).fract();
            if f.shown || dt == 0. {
                f.v.SetOffset(Vector3 { X: f.x + f.sway * f.at, Y: -f.n + (self.height + f.n) * f.at, Z: 0. })?;
                f.v.SetRotationAngleInDegrees(f.turns * 200. * f.at)?;
                if f.flips {
                    f.v.SetScale(Vector3 { X: (f.at * 9. + f.turns).cos().abs().max(0.25), Y: 1., Z: 1. })?;
                }
            }
        }
        Ok(())
    }
}
