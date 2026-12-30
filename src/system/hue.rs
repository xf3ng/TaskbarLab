//! The colour of the glass, and colours that have to be told from what is below them.
//!
//! It is coloured like real glass: how light it is at a place stays, most of the wallpaper is still seen in the middle, and it is deeper at
//! the edges and the foot, where more of it is in the way. Only which colour it is comes from outside, never how strong: Windows may have a
//! very loud one, and the mark of the app in front, which has that very colour, must not drown in it.
use crate::{config::Config, light, settings::words::T};
use std::sync::Mutex;
use std::time::Instant;

/// What there is to choose, and for all but the first two the colour itself.
pub const NAMES: [T; 7] = [T("原色", "原色", "None"), T("跟随系统", "跟隨系統", "Windows"), T("海玻璃", "海玻璃", "Sea"), T("晴空", "晴空", "Sky"), T("琥珀", "琥珀", "Amber"), T("玫瑰", "玫瑰", "Rose"), T("烟灰", "煙灰", "Smoke")];
pub const KEYS: [&str; 7] = ["none", "system", "sea", "sky", "amber", "rose", "smoke"];
const OWN: [[f32; 3]; 5] = [[18., 165., 148.], [31., 122., 224.], [224., 138., 30.], [224., 82., 122.], [128., 128., 128.]];
pub const WINDOWS: usize = 1;
const SMOKE: usize = 6;

/// The colour of a choice, red, green, blue. None = as the material is.
pub fn swatch(k: usize) -> Option<[f32; 3]> {
    if k == WINDOWS { Some(light::accent(true)) } else { OWN.get(k.wrapping_sub(2)).copied() }
}

/// What the glass does to the light, ready to be used for every pixel. All in blue, green, red.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Tint {
    to: [f32; 3], // the colour itself without any light of its own
    much: f32,    // 0 = none
    smoke: f32,   // how much of the light it takes away everywhere
}

fn luma(c: [f32; 3]) -> f32 {
    0.11 * c[0] + 0.59 * c[1] + 0.3 * c[2]
}

impl Tint {
    /// Of a colour, red, green, blue.
    fn of(c: [f32; 3]) -> Self {
        let (_, a, b) = lab(c);
        let strong = a.hypot(b);
        if strong < 0.01 {
            return Self::default();
        }
        // always as strong as this: the eye sees each of them as much
        let k = 0.055 / strong;
        let [r, g, b] = rgb(0.86, a * k, b * k);
        let (c, much) = ([b, g, r], (strong / 0.05).min(1.));
        Self { to: c.map(|v| v - luma(c)), much, smoke: 0. }
    }

    fn choice(k: usize) -> Self {
        if k == SMOKE { Self { to: [0.; 3], much: 0.7, smoke: 1. } } else { swatch(k).map_or_else(Self::default, Self::of) }
    }

    fn blend(a: Self, b: Self, k: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * k;
        // what comes out of nothing has its colour from the start
        let (from, to) = (if a.much == 0. { b.to } else { a.to }, if b.much == 0. { a.to } else { b.to });
        Self { to: std::array::from_fn(|c| mix(from[c], to[c])), much: mix(a.much, b.much), smoke: mix(a.smoke, b.smoke) }
    }

    pub fn none(&self) -> bool {
        self.much == 0. && self.smoke == 0.
    }

    /// How much of a tone that something else gives the glass is left on it, `kept` of it where it has a colour of its own.
    pub fn yields(&self, kept: f32) -> f32 {
        1. - (1. - kept) * self.much.max(self.smoke)
    }

    /// One pixel of glass. `edge`: 1 at its edge, 0 in the middle; `down`: 0 at the top, 1 at the foot.
    pub fn wash(&self, c: [f32; 3], edge: f32, down: f32) -> [f32; 3] {
        if self.none() {
            return c;
        }
        let y = luma(c);
        let k = self.much * (0.5 + 0.28 * edge + 0.1 * down);
        // there is less colour in the dark
        let own = k * (1. + 0.4 * edge + 0.25 * down) * (0.4 + y / 255.).min(1.);
        let less = self.much * (2. + 12. * edge + 3. * down) * (0.25 + 0.75 * y / 255.);
        std::array::from_fn(|i| (y + (c[i] - y) * (1. - k) + self.to[i] * own - less).clamp(0., 255.))
    }

    /// How much light is left everywhere.
    pub fn dim(&self) -> f32 {
        1. - 0.12 * self.smoke
    }

    /// What lies over the edge of a piece whose inside is drawn without one: a colour, and how strong it is at the very edge.
    pub fn rim(&self, light: bool) -> ([f32; 3], f32) {
        let (y, k) = if light { (186., 2.4) } else { (26., 1.1) };
        (self.to.map(|v| (y + v * k).clamp(0., 255.)), 0.32 * self.much)
    }
}

/// From one to the other, and since when.
static NOW: Mutex<Option<(Tint, Tint, Instant)>> = Mutex::new(None);
const LASTS: f32 = 0.5; // seconds
const STEPS: f32 = 12.; // the glass is drawn anew with each

fn at(from: Tint, to: Tint, since: f32) -> Tint {
    let k = ((since / LASTS).min(1.) * STEPS).floor() / STEPS;
    Tint::blend(from, to, k * k * (3. - 2. * k))
}

/// What is chosen, or the colour of Windows, may be another one.
pub fn choose(c: &Config) {
    // the bar of Windows has its own, and so has what stands with it
    let to = if c.glass == 0 { Tint::default() } else { Tint::choice(c.color) };
    let mut now = NOW.lock().unwrap();
    match *now {
        Some((_, was, _)) if was == to => {}
        Some((a, b, t)) if !light::still() => *now = Some((at(a, b, t.elapsed().as_secs_f32()), to, Instant::now())),
        // at the start it is there at once
        _ => *now = Some((to, to, Instant::now())),
    }
}

/// The glass as it is at this moment.
pub fn now() -> Tint {
    NOW.lock().unwrap().map_or_else(Tint::default, |(a, b, t)| if a == b { b } else { at(a, b, t.elapsed().as_secs_f32()) })
}

/// Whether it is on its way to another colour. A little longer than that, so that the last step is drawn as well.
pub fn moves() -> bool {
    NOW.lock().unwrap().is_some_and(|(a, b, t)| a != b && t.elapsed().as_secs_f32() < LASTS + 0.1)
}

/// A colour by how light it is for the eye and where it lies between green and red, and blue and yellow.
fn lab(c: [f32; 3]) -> (f32, f32, f32) {
    let [r, g, b] = c.map(|v| v / 255.).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    (0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s)
}

fn rgb(l: f32, a: f32, b: f32) -> [f32; 3] {
    let (x, y, z) = ((l + 0.396_337_78 * a + 0.215_803_76 * b).powi(3), (l - 0.105_561_346 * a - 0.063_854_17 * b).powi(3), (l - 0.089_484_18 * a - 1.291_485_5 * b).powi(3));
    [4.076_741_7 * x - 3.307_711_6 * y + 0.230_969_94 * z, -1.268_438 * x + 2.609_757_4 * y - 0.341_319_38 * z, -0.004_196_086_3 * x - 0.703_418_6 * y + 1.707_614_7 * z]
        .map(|v| if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }).map(|v| (v * 255.).clamp(0., 255.))
}

fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k)
}

/// How bright it is for the eye, 0..1.
fn shine(c: [f32; 3]) -> f32 {
    let [r, g, b] = c.map(|v| (v / 255.).clamp(0., 1.)).map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
    let (a, b) = (shine(a), shine(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// The mark on a tab of this tone: the colour itself, no lighter or darker than it takes to stand out.
pub fn ink(c: [f32; 3], sheet: [f32; 3]) -> [f32; 3] {
    let to = if shine(sheet) > 0.2 { [0.; 3] } else { [255.; 3] };
    (0..=20).map(|k| mix(c, to, k as f32 / 20.)).find(|m| apart(*m, sheet) >= 4.5).unwrap_or(to)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_theme_keeps_the_colour_and_gives_way_with_its_own() {
        let c = Config { theme: 2, color: 5, glass: 1, ..Config::default() };
        choose(&c);
        assert!(!now().none() || moves(), "it is coloured, or on its way there");
        assert_eq!(Tint::default().yields(0.5), 1.);
        assert!((1..NAMES.len()).filter(|k| *k != WINDOWS).all(|k| (Tint::choice(k).yields(0.5) - 0.5).abs() < 0.01 && Tint::choice(k).yields(1.) == 1.));
    }

    #[test]
    fn tinted_glass_keeps_the_light_and_is_deeper_at_the_edge() {
        for (k, name) in KEYS.iter().enumerate().filter(|k| k.0 != WINDOWS) {
            let t = Tint::choice(k);
            for v in (0..=255).step_by(15).map(|v| v as f32) {
                let (middle, edge) = (t.wash([v; 3], 0., 0.), t.wash([v; 3], 1., 0.));
                assert!((luma(middle) - v).abs() < 7., "{name} {v} {middle:?}");
                assert!(luma(edge) <= luma(middle) + 2., "{name} {v} {middle:?} {edge:?}");
                let strong = |c: [f32; 3]| c.iter().fold(0f32, |a, c| a.max((c - luma(edge)).abs()));
                assert!(strong(middle) < 60., "never loud: {name} {middle:?}");
            }
            assert_eq!(t.none(), k == 0);
        }
        assert!(Tint::default().wash([1., 2., 3.], 1., 1.) == [1., 2., 3.]);
        assert!(Tint::of([128.; 3]).none(), "a grey accent colour is none");
    }

    #[test]
    fn one_colour_turns_into_the_other_and_arrives() {
        let (a, b) = (Tint::choice(2), Tint::choice(5));
        assert_eq!((at(a, b, 0.), at(a, b, 9.)), (a, b));
        assert_eq!(at(Tint::default(), b, 9.), b);
        assert!(at(b, Tint::default(), 9.).none());
        let half = at(a, b, LASTS / 2.);
        assert!(half != a && half != b);
    }

    #[test]
    fn a_colour_comes_back_from_how_the_eye_sees_it() {
        for c in OWN {
            let (l, a, b) = lab(c);
            assert!(rgb(l, a, b).iter().zip(c).all(|(x, y)| (x - y).abs() < 1.), "{c:?}");
        }
    }

    #[test]
    fn a_mark_stands_out_from_the_tab_whatever_its_colour() {
        for n in 0..125 {
            let c = [n / 25, n / 5 % 5, n % 5].map(|v| v as f32 * 63.75);
            for tone in [30., 246.] {
                assert!(apart(ink(c, [tone; 3]), [tone; 3]) >= 4.5, "{c:?} {tone}");
            }
        }
    }
}
