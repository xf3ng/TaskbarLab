//! Milky glass: of the wallpaper only its colours are left, so that whatever lies on it can be read. A quiet band is the base of the
//! long bar; the widgets, the apps and the tray lie on it in a capsule each, and inside of one there are only fine lines. Cut in
//! pieces the bar has no band, and the capsules stay as they are. Text is dark on the light one and white on the dark one, always.
use crate::taskbar::{layout::{APPS, INSET, ROUND, grip, pad, pieces}, plan};
use crate::canvas::{Canvas, Look, PACE, color, ends, soft, step};
use crate::{desktop::Behind, frame, hue::{self, Tint}, light, state::State};
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const COARSE: i32 = 6; // pixels to one: what is that soft needs no more

/// The wallpaper without anything that could be recognized.
pub fn spread(b: &Behind, dpi: f32) -> Behind {
    let (w, h) = (b.w.div_euclid(COARSE) + 1, b.h.div_euclid(COARSE) + 1);
    let small = (0..w * h).map(|i| {
        let (mut sum, mut n) = ([0u32; 3], 0);
        for y in (i / w * COARSE..(i / w + 1) * COARSE).step_by(2) {
            for x in (i % w * COARSE..(i % w + 1) * COARSE).step_by(2) {
                let p = b.px[(y.min(b.h - 1) * b.w + x.min(b.w - 1)) as usize];
                (0..3).for_each(|c| sum[c] += p[c] as u32);
                n += 1;
            }
        }
        sum.map(|s| (s / n) as u8)
    }).collect();
    let small = Behind { w, h, px: small }.soft((2.6 * dpi).round() as i32);
    let px = (0..b.w * b.h).map(|i| {
        let f = |v: i32, n: i32| { let v = ((v as f32 + 0.5) / COARSE as f32 - 0.5).clamp(0., n as f32 - 1.01); (v as i32, v.fract()) };
        let ((x, u), (y, v)) = (f(i % b.w, w), f(i / b.w, h));
        let p = |x: i32, y: i32, c: usize| small.px[(y * w + x) as usize][c] as f32;
        std::array::from_fn(|c| ((p(x, y, c) * (1. - u) + p(x + 1, y, c) * u) * (1. - v) + (p(x, y + 1, c) * (1. - u) + p(x + 1, y + 1, c) * u) * v) as u8)
    }).collect();
    Behind { w: b.w, h: b.h, px }
}

/// Its colour as a part of the band, or of a capsule on it: there the colours of the wallpaper are strong, or it could not be told from
/// the material of Windows, but never so strong that text cannot be read. Blue, green, red.
fn tone(c: [u8; 3], light: bool, capsule: bool) -> [f32; 3] {
    let c = c.map(f32::from);
    let grey = 0.11 * c[0] + 0.59 * c[1] + 0.3 * c[2];
    let mix = |c: [f32; 3], to: [f32; 3], k: f32| -> [f32; 3] { std::array::from_fn(|i| c[i] + (to[i] - c[i]) * k) };
    let rich = |k: f32| c.map(|v| (grey + (v - grey) * k).clamp(0., 255.));
    match (capsule, light) {
        (false, true) => mix(rich(1.5), [244.; 3], 0.4),
        (false, false) => mix(rich(1.3), [27., 24., 23.], 0.5),
        (true, true) => mix(mix(rich(1.75), [244.; 3], 0.33).map(|v| (v * 1.12).min(255.)), [251.; 3], 0.28),
        (true, false) => mix(mix(rich(1.55), [27., 24., 23.], 0.44).map(|v| v * 0.83), [64., 59., 57.], 0.26),
    }
}

/// The whole taskbar as a band, or as the inside of a capsule.
/// `by`: how far a capsule stays away from the edges of the bar, for the colour, which is deeper at its foot.
pub fn clear(b: &Behind, light: bool, capsule: bool, tint: &Tint, by: i32) -> Vec<u8> {
    let (w, h) = b.size();
    let (wide, high) = (w >= h, (h - 2 * by).max(1) as f32);
    (0..w * h).flat_map(|i| {
        let down = if wide { ((i / w - by) as f32 / high).clamp(0., 1.) } else { 0. };
        let c = tint.wash(tone(b.pixel(i % w, i / w), light, capsule), 0., down).map(|v| v * tint.dim());
        [c[0] as u8, c[1] as u8, c[2] as u8, 255]
    }).collect()
}

/// The edge of a capsule without its inside, to be drawn out to any length: a line around it, and light at the top, at the foot and
/// at the sides, and a soft one that comes in from above. Where the glass has a colour it is deeper there, as far in as `deep`.
/// Premultiplied, `n` pixels square with `out` pixels around the capsule.
#[allow(clippy::too_many_arguments)]
fn edge(n: i32, out: i32, radius: f32, scale: f32, light: bool, tint: &Tint, deep: f32) -> Vec<u8> {
    let (own, strong) = tint.rim(light);
    let a = (n - 2 * out) as f32;
    let (line, top, low, side, glow, above) = if light { (0.3, 0.86, 0.56, 0.34, 0.2, 0.24) } else { (0.6, 0.38, 0.14, 0.14, 0.05, 0.09) };
    (0..n * n).flat_map(|i| {
        let (cx, cy) = ((i % n - out) as f32 + 0.5 - a / 2., (i / n - out) as f32 + 0.5 - a / 2.);
        let (qx, qy) = (cx.abs() - a / 2. + radius, cy.abs() - a / 2. + radius);
        let e = radius - (qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.));
        let (cover, far) = ((e + 0.5).clamp(0., 1.), e / scale);
        let black = line * (1. - (far + 0.4).abs() / 0.85).clamp(0., 1.) * (1. - cover);
        let ny = if qx > 0. && qy > 0. { qy / qx.hypot(qy).max(0.001) * cy.signum() } else if qx > qy { 0. } else { cy.signum() };
        let at = (-((far - 0.75) / 0.6).powi(2)).exp();
        let white = (at * (top * (-ny).max(0.) + low * ny.max(0.) + side * (1. - ny.abs())) + glow * (-far.max(0.) / 3.).exp()).min(1.);
        let down = (1. - (cy + a / 2.) / (13. * scale)).clamp(0., 1.);
        let white = (white + (1. - white) * above * down) * cover;
        // the colour lies below the light
        let stain = strong * (-far.max(0.) / 7.).exp() * (1. - e.max(0.) / deep).clamp(0., 1.) * cover * (1. - white);
        let v = own.map(|c| (255. * white + c * stain) as u8);
        [v[0], v[1], v[2], (255. * (white + black + stain)).ceil().min(255.) as u8]
    }).collect()
}

/// The same as a brush for any length: it is drawn once and its middle is drawn out. What wears it reaches `out` beyond the capsule.
/// `high`: how thick the capsule is, pixels.
pub fn rim(cv: &Canvas, scale: f32, light: bool, tint: &Tint, high: i32) -> Result<CompositionBrush> {
    let (out, round) = (out(scale), ROUND * scale);
    // what is drawn out begins behind the colour of the edge, which reaches as far as there is room for
    let deep = if tint.none() { 0 } else { ((17. * scale) as i32).min(high / 2 - 2) };
    let keep = (round.ceil() as i32 + 2).max(deep);
    let n = 2 * (keep + out) + 5;
    let e = cv.surface(n as f32, n as f32)?;
    cv.fill(&e, n, n, &edge(n, out, round, scale, light, tint, keep as f32))?;
    let grid = cv.c.CreateNineGridBrush()?;
    grid.SetInsets((keep + out) as f32)?;
    let brush = cv.c.CreateSurfaceBrushWithSurface(&e)?;
    brush.SetStretch(CompositionStretch::Fill)?;
    grid.SetSource(&brush)?;
    grid.cast()
}

/// A picture of the whole bar, of which only a part is seen.
struct Part {
    v: SpriteVisual,
    shape: CompositionRoundedRectangleGeometry,
}

impl Part {
    fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let v = cv.c.CreateSpriteVisual()?;
        to.Children()?.InsertAtTop(&v)?;
        Ok(Self { shape: cv.cut(&v)?, v })
    }

    fn put(&self, r: RECT, radius: f32) -> Result<()> {
        self.shape.SetOffset(Vector2 { X: r.left as f32, Y: r.top as f32 })?;
        self.shape.SetSize(Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 })?;
        self.shape.SetCornerRadius(Vector2 { X: radius, Y: radius })
    }
}

struct Capsule {
    inside: Part,
    edge: SpriteVisual,
    at: (f32, f32), // its ends along the bar
    seen: f32,
}

/// The same capsules at the same places, whether the bar is long or in pieces. Below them there is a band on the long bar and nothing
/// between pieces: the taskbar itself reaches to the edge of the screen there, so that a click at the very edge still finds it, but it is
/// not seen (`shape::veil`). So from one layout to the other nothing changes but the band, which fades.
pub struct Milk {
    cv: Canvas,
    pub root: ContainerVisual,
    band: ContainerVisual,
    bands: [Part; 3],
    caps: [Capsule; 3],
    rules: Vec<(SpriteVisual, RECT)>,
    sides: [f32; 3], // how much is seen of each of them
    drawn: Option<(u32, bool, (i32, i32), Tint)>, // for which desktop, light, size and colour
    spread: Option<(u32, Behind)>, // of which desktop, only while the colour changes
    parted: f32, // 0 = the long bar, 1 = pieces
    fresh: bool,
}

impl Milk {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let root = cv.group(to)?;
        let part = |to: &ContainerVisual| Part::new(cv, to);
        let band = cv.group(&root)?;
        let bands = [part(&band)?, part(&band)?, part(&band)?];
        let one = || -> Result<Capsule> {
            let inside = part(&root)?;
            let edge = cv.c.CreateSpriteVisual()?;
            root.Children()?.InsertAtTop(&edge)?;
            Ok(Capsule { inside, edge, at: (0., 0.), seen: 0. })
        };
        let caps = [one()?, one()?, one()?];
        Ok(Self { cv: cv.clone(), root, band, bands, caps, rules: vec![], sides: [1.; 3], drawn: None, spread: None, parted: -1., fresh: true })
    }

    /// Draws it for another desktop, light or size.
    pub fn draw(&mut self, b: &Behind, taken: u32, look: &Look) -> Result<()> {
        let size = b.size();
        let tint = hue::now();
        let now = Some((taken, look.light, size, tint));
        if self.drawn == now {
            return Ok(());
        }
        let m = self.spread.take().filter(|s| s.0 == taken && s.1.size() == size).map_or_else(|| spread(b, frame::dpi()), |s| s.1);
        let (w, h) = (size.0 as f32, size.1 as f32);
        let by = (INSET * look.scale).round() as i32;
        let picture = |px: &[u8], to: &[Part; 3]| -> Result<()> {
            let s = self.cv.surface(w, h)?;
            self.cv.fill(&s, size.0, size.1, px)?;
            for p in to {
                p.v.SetSize(Vector2 { X: w, Y: h })?;
                p.v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)?;
            }
            Ok(())
        };
        picture(&clear(&m, look.light, false, &tint, 0), &self.bands)?;
        let s = self.cv.surface(w, h)?;
        self.cv.fill(&s, size.0, size.1, &clear(&m, look.light, true, &tint, by))?;
        let edge = rim(&self.cv, look.scale, look.light, &tint, size.0.min(size.1) - 2 * by)?;
        self.spread = hue::moves().then_some((taken, m));
        for c in &self.caps {
            c.inside.v.SetSize(Vector2 { X: w, Y: h })?;
            c.inside.v.SetBrush(&self.cv.c.CreateSurfaceBrushWithSurface(&s)?)?;
            c.edge.SetBrush(&edge)?;
        }
        (self.drawn, self.fresh) = (now, true);
        self.rules.iter_mut().for_each(|r| r.1 = RECT::default());
        Ok(())
    }

    /// The pieces of the taskbar as they are now.
    pub fn open(&self, parts: &[RECT; 3], radius: f32) -> Result<()> {
        for (b, r) in self.bands.iter().zip(parts) {
            b.put(*r, radius)?;
        }
        Ok(())
    }

    /// The capsules as they are now.
    pub fn shown(&self, look: &Look) -> [Option<RECT>; 3] {
        let deep = look.at.bottom - look.at.top;
        let by = (INSET * look.scale).round() as i32;
        self.caps.each_ref().map(|c| (c.seen > 0.5).then(|| RECT { left: c.at.0.round() as i32, top: by, right: c.at.1.round() as i32, bottom: deep - by }))
    }

    /// One step. True while something moves. `sides`: how much is to be seen of each capsule.
    pub fn step(&mut self, g: &Groups, sides: [f32; 3], look: &Look, dt: f32) -> Result<bool> {
        let (wide, trim) = (look.wide(), plan::now().parts);
        let goal = if trim { 1. } else { 0. };
        let first = self.parted < 0.;
        let mut busy = std::mem::take(&mut self.fresh);
        let other = std::mem::replace(&mut self.sides, sides) != sides;
        busy |= other;
        if self.parted != goal {
            self.parted = if first { goal } else { step(self.parted, goal, 3.5 * dt) };
            self.band.SetOpacity(1. - soft(self.parted))?;
            busy = true;
        }
        let near = 1. - (-16. * light::pace(dt) * PACE).exp();
        let (out, round) = (out(look.scale), ROUND * look.scale);
        for (k, (c, r)) in self.caps.iter_mut().zip(g.caps).enumerate() {
            let to = r.map(|r| {
                let (a, b) = ends(&r, wide);
                // the strip for the taskbar's own menu, only there in pieces
                (a as f32, b as f32 + if k == APPS && trim { grip(look.scale) - pad(look.scale) } else { 0. })
            });
            let seen = step(c.seen, if r.is_some() { 1. } else { 0. }, 5. * dt);
            let go = |v: f32, to: f32| if (to - v).abs() < 0.3 { to } else { v + (to - v) * near };
            let at = to.map_or(c.at, |t| if c.seen == 0. || first { t } else { (go(c.at.0, t.0), go(c.at.1, t.1)) });
            if (c.at, c.seen) == (at, seen) && !busy {
                continue;
            }
            busy |= (c.at, c.seen) != (at, seen);
            (c.at, c.seen) = (at, seen);
            let (x, y) = ((INSET * look.scale).round(), if wide { look.at.bottom - look.at.top } else { look.at.right - look.at.left } as f32);
            let (a, b) = (at.0.round() as i32, at.1.round() as i32);
            let (top, low) = (x as i32, (y - x) as i32);
            let r = if wide { RECT { left: a, top, right: b, bottom: low } } else { RECT { left: top, top: a, right: low, bottom: b } };
            c.inside.put(r, round)?;
            c.edge.SetOffset(Vector3 { X: (r.left - out) as f32, Y: (r.top - out) as f32, Z: 0. })?;
            c.edge.SetSize(Vector2 { X: (r.right - r.left + 2 * out).max(0) as f32, Y: (r.bottom - r.top + 2 * out).max(0) as f32 })?;
            c.inside.v.SetOpacity(soft(seen) * soft(sides[k]))?;
            c.edge.SetOpacity(soft(seen) * soft(sides[k]))?;
        }
        let anew = self.rules.len() != g.rules.len() || self.rules.iter().zip(&g.rules).any(|(a, b)| a.1 != *b);
        if anew {
            for (v, _) in self.rules.drain(..) {
                self.root.Children()?.Remove(&v)?;
            }
            let ink = self.cv.c.CreateColorBrushWithColor(if look.light { color(43, 0, 0, 0) } else { color(43, 255, 255, 255) })?;
            for r in &g.rules {
                let v = self.cv.sprite(&self.root, &ink.cast()?, (r.right - r.left) as f32, (r.bottom - r.top) as f32)?;
                v.SetOffset(Vector3 { X: r.left as f32, Y: r.top as f32, Z: 0. })?;
                self.rules.push((v, *r));
            }
        }
        if anew || other {
            for (v, r) in &self.rules {
                let on = g.caps.iter().zip(sides).find(|(c, _)| c.is_some_and(|c| { let ((a, b), x) = (ends(&c, wide), ends(r, wide).0); a <= x && x < b }));
                v.SetOpacity(soft(on.map_or(1., |o| o.1)))?;
            }
        }
        Ok(busy)
    }
}

/// Room around a capsule for the line.
pub fn out(scale: f32) -> i32 {
    scale.ceil() as i32 + 1
}

/// What lies together: a place for the widgets, the apps and the tray each, and the lines in them. In taskbar coordinates.
#[derive(Clone, Default, PartialEq)]
pub struct Groups {
    pub caps: [Option<RECT>; 3],
    pub rules: Vec<RECT>,
}

impl Groups {
    pub fn of(f: &State, scale: f32) -> Self {
        let (long, thick) = (f.bar.right - f.bar.left, f.bar.bottom - f.bar.top);
        let wide = long > thick;
        let (long, thick) = (long.max(thick), long.min(thick));
        let span = |r: RECT| if wide { (r.left - f.bar.left, r.right - f.bar.left) } else { (r.top - f.bar.top, r.bottom - f.bar.top) };
        let make = |a: i32, b: i32, c: i32, d: i32| if wide { RECT { left: a, top: c, right: b, bottom: d } } else { RECT { left: c, top: a, right: d, bottom: b } };
        let inset = (INSET * scale).round() as i32;
        // "show desktop" at the very end is no button to draw a line at
        let seen = |r: RECT| { let (a, b) = span(r); (b - a) as f32 > 14. * frame::dpi() };
        let tray: Vec<_> = f.tray.iter().filter(|b| seen(b.rect)).cloned().collect();
        // the same as the pieces of the other materials, only that the long bar needs no strip for the menu
        let mut k = 0;
        let caps = pieces(f, scale).map(|r| {
            k += 1;
            r.map(|(a, b)| make((a.round() as i32).max(inset), (b.round() as i32).min(long - inset) - if k - 1 == APPS { (grip(scale) - pad(scale)) as i32 } else { 0 }, inset, thick - inset))
        });
        let first = f.buttons().skip_while(|b| !b.id.starts_with("Appid: ")).next().filter(|_| f.apps.first().is_some_and(|a| !a.id.starts_with("Appid: ")));
        // after the icons of programs, and before the clock
        let system = tray.get(tray.iter().rposition(|b| b.id == "NotifyItemIcon").map_or(1, |i| i + 1));
        let clock = tray.last().filter(|b| { let (a, z) = span(b.rect); !wide || (z - a) as f32 > 60. * frame::dpi() });
        let (thin, half) = ((scale * 0.75).round().max(1.) as i32, (10. * scale) as i32);
        let mut at: Vec<i32> = [first, system, clock].into_iter().flatten().map(|b| span(b.rect).0).collect();
        at.dedup();
        // no line where a capsule begins
        at.retain(|a| caps.iter().flatten().all(|c| { let b = ends(c, wide).0; *a < b || *a > b + 2 * pad(scale) as i32 }));
        let rules = at.into_iter().map(|a| make(a, a + thin, thick / 2 - half, thick / 2 + half)).collect();
        Self { caps, rules }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// White and black in turn, the hardest wallpaper there is.
    fn stripes() -> Behind {
        let (w, h) = (300 + 80, 48 + 80);
        Behind { w, h, px: (0..w * h).map(|i| [if i % w / 26 % 2 == 0 { 255 } else { 10 }; 3]).collect() }
    }

    #[test]
    fn a_restless_wallpaper_is_told_from_a_quiet_one() {
        let r = RECT { left: 0, top: 0, right: 300, bottom: 48 };
        let slope = Behind { px: (0..380 * 128).map(|i| [60 + (i % 380 / 16) as u8; 3]).collect(), ..stripes() };
        assert_eq!((stripes().rough(r), slope.rough(r)), (1., 0.));
    }

    #[test]
    fn text_can_be_read_over_any_wallpaper() {
        let b = spread(&stripes(), 1.);
        for light in [true, false] {
            let px = clear(&b, light, true, &Tint::default(), 0);
            let (lo, hi) = px.chunks_exact(4).fold((255, 0), |(a, z), p| (a.min(p[1]), z.max(p[1])));
            assert!(hi - lo < 14, "nothing of the stripes is left: {lo} to {hi}");
            assert!(if light { lo > 200 } else { hi < 95 }, "{light}: {lo} to {hi}");
        }
    }

    #[test]
    fn text_can_be_read_on_a_capsule_over_black_and_over_white() {
        let shine = |c: [f32; 3]| [0.0722, 0.7152, 0.2126].iter().zip(c).map(|(k, v)| k * { let v = v / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f32>();
        for light in [true, false] {
            let ink = shine([if light { 18. } else { 255. }; 3]);
            for c in [[0; 3], [255; 3], [255, 0, 0], [0, 255, 0], [0, 0, 255], [0, 200, 255]] {
                let on = shine(tone(c, light, true));
                assert!((on.max(ink) + 0.05) / (on.min(ink) + 0.05) >= 4.5, "{light} {c:?} {on}");
            }
        }
    }

    #[test]
    fn a_capsule_has_a_dark_line_outside_and_light_inside() {
        for light in [true, false] {
            let px = edge(53, 3, 18., 1.5, light, &Tint::default(), 20.);
            let at = |x: usize, y: usize| [px[(y * 53 + x) * 4], px[(y * 53 + x) * 4 + 3]];
            assert!(at(26, 3)[0] > 40 && at(26, 26)[1] < 20, "light at the edge, nothing in the middle");
            assert!(at(26, 2)[0] == 0 && at(26, 2)[1] > 20 && at(0, 0)[1] == 0);
            assert!(px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
        }
    }

    #[test]
    fn a_piece_made_by_itself_is_the_very_same_as_that_place_in_the_bar() {
        let (pad, w, h) = (crate::desktop::PAD, 300, 48);
        let b = Behind { w: w + 2 * pad, h: h + 2 * pad, px: (0..(w + 2 * pad) * (h + 2 * pad)).map(|i| [(i % 251) as u8, (i / 380 * 2 % 256) as u8, (i % 380 / 2) as u8]).collect() };
        let (by, soft) = (4, spread(&b, 1.));
        let r = RECT { left: 120, top: by, right: 200, bottom: h - by };
        for (light, tint) in [(true, Tint::default()), (false, hue::now())] {
            let (bar, one) = (clear(&soft, light, true, &tint, by), clear(&soft.part(r), light, true, &tint, 0));
            for y in 0..h - 2 * by {
                let at = ((y + by) * w + r.left) as usize * 4;
                assert_eq!(bar[at..at + 320], one[y as usize * 320..][..320], "line {y}");
            }
        }
    }

    #[test]
    fn a_capsule_is_where_a_piece_of_any_other_material_is() {
        use crate::{native::Button, taskbar::layout::Stage};
        crate::bar::enter("places".into());
        frame::set_units(1.5, 1.5);
        let b = |id: &str, a, z| Button { id: id.into(), name: String::new(), rect: RECT { left: a, top: 0, right: z, bottom: 72 } };
        let app = |a, z| crate::state::App { button: b("Appid: x", a, z), windows: 0, mark: Default::default(), lit: 0., tint: None, badge: None, empty: false, native: None };
        let tray = vec![b("SystemTrayIcon", 2289, 2337), b("SystemTrayIcon", 2433, 2536), b("SystemTrayIcon", 2542, 2560)]; // the last one shows the desktop
        let bar = RECT { left: 0, top: 0, right: 2560, bottom: 72 };
        for (widgets, apps) in [((9, 237), (654, 1911)), ((2040, 2268), (17, 1200))] {
            let f = State { bar, apps: vec![app(apps.0, apps.1)], widgets: vec![b("WidgetsButton", widgets.0, widgets.1)], tray: tray.clone(), ..Default::default() };
            let mut s = Stage::new(bar, 1.5);
            s.aim(&f, false);
            s.arrive();
            let more = (grip(1.5) - pad(1.5)) as i32;
            for (k, (c, p)) in Groups::of(&f, 1.5).caps.iter().zip(s.slots()).enumerate() {
                let c = c.unwrap();
                assert_eq!(RECT { right: c.right + if k == APPS { more } else { 0 }, ..c }, p, "piece {k}");
            }
        }
    }

    #[test]
    fn a_clock_alone_has_no_line_before_it() {
        crate::bar::enter("alone".into());
        frame::set_units(1., 1.);
        let b = |id: &str, a, z| crate::native::Button { id: id.into(), name: String::new(), rect: RECT { left: a, top: 0, right: z, bottom: 48 } };
        let f = State { bar: RECT { left: 0, top: 0, right: 1000, bottom: 48 }, tray: vec![b("SystemTrayIcon", 880, 990)], ..Default::default() };
        let g = Groups::of(&f, 1.);
        assert!(g.caps[2].is_some() && g.rules.is_empty());
        let f = State { tray: vec![b("NotifyItemIcon", 700, 730), b("SystemTrayIcon", 730, 770), b("SystemTrayIcon", 880, 990)], ..f };
        assert_eq!(Groups::of(&f, 1.).rules.len(), 2);
    }
}
