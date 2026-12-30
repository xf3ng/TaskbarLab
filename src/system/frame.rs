//! The picture of the native taskbar, its colours, and the tools to read it. What is recognized in it: `badge`, `tray`, `search`.
//! PrintWindow gives that picture without our overlay and on a plain background instead of the acrylic.
use crate::badge::colored;
use crate::bar::here;
use crate::image::Image;
use crate::state::{App, State, TONES};
use crate::{badge, native::{self, Button, Layout, union}, search};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};

/// Sizes on the taskbar follow three units: its own height (the `scale` most functions get), the width of an app button
/// and the display scaling. A small taskbar or small icons change the first two.
pub fn set_units(app: f32, dpi: f32) {
    here().app.store(app.to_bits(), Relaxed);
    here().dpi.store(dpi.to_bits(), Relaxed);
}
/// One logical pixel of an app icon.
pub fn app() -> f32 {
    f32::from_bits(here().app.load(Relaxed))
}
/// How big the system draws the app icons: 24, or 16 on narrow buttons.
pub fn icon() -> f32 {
    if app() < dpi() * 0.8 { 16. * dpi() } else { 24. * app() }
}
/// One logical pixel of the display.
pub fn dpi() -> f32 {
    f32::from_bits(here().dpi.load(Relaxed))
}

pub struct Picture {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>, // BGRA
}

impl Picture {
    /// The same once more. It can be large, so it is said where that is done.
    pub fn twin(&self) -> Self {
        Self { w: self.w, h: self.h, px: self.px.clone() }
    }
}

/// Runs `draw` on a fresh 32-bit bitmap and returns its pixels.
pub fn paint(w: i32, h: i32, draw: impl FnOnce(HDC) -> bool) -> Option<Picture> {
    cut(w, h, RECT { left: 0, top: 0, right: w, bottom: h }, draw)
}

/// The same, but only `part` of it is kept.
fn cut(w: i32, h: i32, part: RECT, draw: impl FnOnce(HDC) -> bool) -> Option<Picture> {
    unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0);
        let mut out = None;
        if let Ok(bmp) = bmp {
            let old = SelectObject(dc, bmp.into());
            if draw(dc) {
                let _ = GdiFlush();
                let all = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize);
                let px = (part.top..part.bottom).flat_map(|y| &all[((y * w + part.left) * 4) as usize..((y * w + part.right) * 4) as usize]).copied().collect();
                out = Some(Picture { w: part.right - part.left, h: part.bottom - part.top, px });
            }
            SelectObject(dc, old);
            let _ = DeleteObject(bmp.into());
        }
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        out
    }
}

pub fn native(bar: RECT) -> Option<Picture> {
    crate::shape::TAKEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    picture(native::hwnd()?, bar)
}

pub fn picture(hwnd: HWND, bar: RECT) -> Option<Picture> {
    paint(bar.right - bar.left, bar.bottom - bar.top, |dc| unsafe { PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool() })
}

/// The part `r` of the desktop window at `desk`, both on the screen. None when it is not all inside.
pub fn desktop(hwnd: HWND, desk: RECT, r: RECT) -> Option<Picture> {
    if r.left < desk.left || r.top < desk.top || r.right > desk.right || r.bottom > desk.bottom || r.left >= r.right || r.top >= r.bottom {
        return None;
    }
    let part = RECT { left: r.left - desk.left, top: r.top - desk.top, right: r.right - desk.left, bottom: r.bottom - desk.top };
    cut(desk.right - desk.left, desk.bottom - desk.top, part, |dc| unsafe { PrintWindow(hwnd, dc, PRINT_WINDOW_FLAGS(2)).as_bool() })
}

/// Colours of the native taskbar as they are on the screen, acrylic included, all taken where no icon ever passes.
#[derive(Clone, Default, PartialEq)]
pub struct Colors {
    pub ground: [Vec<[u8; 3]>; 2], // the background along its two edges, every STEP pixels
}
pub const STEP: i32 = 20;

impl Colors {
    /// The same but for the trembling of the material.
    pub fn near(&self, other: &Colors) -> bool {
        (0..2).all(|r| self.ground[r].len() == other.ground[r].len() && self.ground[r].iter().zip(&other.ground[r]).all(|(a, b)| (0..3).all(|c| a[c].abs_diff(b[c]) <= 2)))
    }
}

/// The row that is never covered, from either edge: between our smooth line and the ground we draw.
pub fn rim(scale: f32) -> i32 {
    (2.4 * scale).ceil() as i32
}

/// The two lines across the bar at which its colours are read. They must be free of what we draw, or we would copy ourselves for ever and
/// never see that it has changed. Of a piece the side with the marks is ours, whatever hangs at the other one.
fn rows(thick: i32, rim: i32, piece: bool, (decor, under): (bool, bool), last: bool) -> [i32; 2] {
    let (first, end) = (rim, thick - 1 - rim);
    match (piece, decor) {
        (true, _) => [if last { first } else { end }; 2],
        (_, true) => [if under { first } else { end }; 2],
        _ => [first, end],
    }
}

/// Whether the running marks are at the lower or the right side of the icons.
pub fn marks_last(wide: bool) -> bool {
    wide || here().mirror.load(Relaxed)
}

/// The one in the middle by brightness: something small in front of one place does not count.
pub(super) fn middle_of(c: &[[u8; 3]]) -> [u8; 3] {
    let mut c = c.to_vec();
    c.sort_by_key(|c| c.iter().map(|v| *v as u32).sum::<u32>());
    c[c.len() / 2]
}

/// Each one as most of those around it are.
fn smooth(c: &[[u8; 3]]) -> Vec<[u8; 3]> {
    (0..c.len()).map(|i| middle_of(&c[i.saturating_sub(2)..(i + 3).min(c.len())])).collect()
}

pub fn colors(bar: RECT, scale: f32) -> Option<Colors> {
    let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
    if w <= 0 || h <= 0 {
        return None;
    }
    let (wide, long, thick) = (w > h, w.max(h), w.min(h));
    // a theme hangs along the upper edge
    let decor = wide && here().decor.load(Relaxed);
    let rim = rim(scale) + here().inset.load(Relaxed);
    let piece = here().inset.load(Relaxed) > 0;
    let rows = rows(thick, rim, piece, (decor, here().under.load(Relaxed)), marks_last(wide));
    let p = paint(if wide { long } else { 2 }, if wide { 2 } else { long }, |dc| unsafe {
        let s = GetDC(None);
        let ok = rows.iter().enumerate().all(|(i, at)| {
            let i = i as i32;
            if wide { BitBlt(dc, 0, i, long, 1, Some(s), bar.left, bar.top + at, SRCCOPY) } else { BitBlt(dc, i, 0, 1, long, Some(s), bar.left + at, bar.top, SRCCOPY) }.is_ok()
        });
        ReleaseDC(None, s);
        ok
    })?;
    Some(Colors {
        ground: [0, 1].map(|r| {
            let raw: Vec<_> = (0..=long / STEP).map(|i| if wide { p.at(i * STEP, r) } else { p.at(r, i * STEP) }).collect();
            // what falls in front of one place does not count, nor a badge: the line across a piece is low enough to meet one
            if decor || piece { smooth(&raw) } else { raw }
        }),
    })
}

impl Picture {
    pub fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let i = ((y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    /// Inside the button, above the icon and left of any badge.
    pub(super) fn tile(&self, b: &Button, bar: RECT, scale: f32) -> [u8; 3] {
        let (x, y) = ((b.rect.left + b.rect.right) / 2 - bar.left, (b.rect.top + b.rect.bottom) / 2 - bar.top);
        self.at(x - (6. * app()) as i32, y - (17. * scale) as i32)
    }

    /// A number for what is in these parts of the picture.
    pub fn hash_in(&self, parts: &[RECT]) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for r in parts {
            let (a, b) = (r.left.clamp(0, self.w), r.right.clamp(0, self.w));
            for y in r.top.clamp(0, self.h)..r.bottom.clamp(0, self.h) {
                for c in self.px[((y * self.w + a) * 4) as usize..((y * self.w + b) * 4) as usize].chunks_exact(8) {
                    h = (h ^ u64::from_le_bytes(c.try_into().unwrap())).wrapping_mul(0x100000001b3);
                }
            }
        }
        h
    }

    /// Whether native icons stand where none should be, that is, they are on their way to a new place.
    pub fn moving(&self, l: &Layout) -> bool {
        // the text of the search box is no icon
        l.apps.iter().filter(|b| !search::is_box(b)).any(|b| {
            let (x, y) = ((b.rect.left + b.rect.right) / 2 - l.bar.left, (b.rect.top + b.rect.bottom) / 2 - l.bar.top);
            [-15.5, 15.5].iter().any(|d| {
                let x = x + (d * app()) as i32;
                let bg = self.at(x, y - (13.5 * app()) as i32 * if *d < 0. { 1 } else { -1 }); // the upper right may hold a badge
                (y - (2. * app()) as i32..y + (11. * app()) as i32).filter(|v| { let p = self.at(x, *v); (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 40) }).count() > 3
            })
        })
    }

    /// What is behind the text of a button: the bar, or its highlight.
    pub(super) fn around(&self, r: RECT) -> [u8; 3] {
        let d = (3. * dpi()) as i32;
        let (y, x) = ((r.top + r.bottom) / 2, (r.left + r.right) / 2);
        middle_of(&if self.w > self.h {
            [self.at(r.left + d, y - 3 * d), self.at(r.left + d, y), self.at(r.right - d, y), self.at(r.right - d, y - 3 * d), self.at(r.left + d, y + 3 * d)]
        } else {
            [self.at(x - 3 * d, r.top + d), self.at(x, r.top + d), self.at(x, r.bottom - d), self.at(x - 3 * d, r.bottom - d), self.at(x + 3 * d, r.top + d)]
        })
    }

    /// What is behind the icon of a button, taken close to it. The highlight grows out of the middle when an app is opened: further out there
    /// is still the bar, and all of the highlight would be taken for a part of the icon. The upper right may hold a badge.
    fn beside(&self, r: RECT) -> [u8; 3] {
        let ((x, y), d) = (((r.left + r.right) / 2, (r.top + r.bottom) / 2), (13.5 * dpi()).round() as i32);
        let (d, near) = (d.min((r.right - r.left) / 2 - 1).min((r.bottom - r.top) / 2 - 1), (6. * dpi()) as i32);
        middle_of(&[(-d, -near), (-d, 0), (-d, near), (d, 0), (d, near), (-near, -d), (0, -d)].map(|(a, b)| self.at(x + a, y + b)))
    }

    /// Takes the icon of the button `r` as it is and puts it into the picture `out` of the place `at`. All that is inside its outline
    /// belongs to it, in whatever colour: also a white that is hardly to be told from the bar.
    pub fn whole(&self, r: RECT, out: &mut [u8], at: RECT) {
        let own = self.beside(r);
        // a highlight ends further out
        let (x, y, m) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2, (12. * dpi()) as i32);
        let r = RECT { left: (x - m).max(r.left).max(0), top: (y - m).max(r.top).max(0), right: (x + m).min(r.right).min(self.w), bottom: (y + m).min(r.bottom).min(self.h) };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 3 || h < 3 {
            return;
        }
        let d: Vec<f32> = (0..w * h).map(|i| { let p = self.at(r.left + i % w, r.top + i / w); (0..3).map(|c| p[c].abs_diff(own[c])).max().unwrap() as f32 }).collect();
        // what can be reached from the edge is not the icon, nor is a hole in it, through which the bar is seen just as it is
        let mut outside = vec![false; d.len()];
        let hole = |i: i32| (-1..=1).all(|y| (-1..=1).all(|x| d[(i + y * w + x) as usize] <= 3.));
        let mut todo: Vec<i32> = (0..w * h).filter(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1 || hole(*i)).collect();
        while let Some(i) = todo.pop() {
            if outside[i as usize] || d[i as usize] > 10. {
                continue;
            }
            outside[i as usize] = true;
            let (x, y) = (i % w, i / w);
            todo.extend([(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().filter(|(x, y)| *x >= 0 && *y >= 0 && *x < w && *y < h).map(|(x, y)| y * w + x));
        }
        let wide = at.right - at.left;
        for i in (0..w * h).filter(|i| !outside[*i as usize]) {
            let (x, y) = (i % w, i / w);
            let rim = [(x - 1, y), (x + 1, y), (x, y - 1), (x, y + 1)].iter().any(|(x, y)| *x < 0 || *y < 0 || *x >= w || *y >= h || outside[(y * w + x) as usize]);
            // its outermost pixels are mixed with what is behind
            let k = if rim { ((d[i as usize] - 6.) / 60.).clamp(0., 1.) } else { 1. };
            let (p, x, y) = (self.at(r.left + x, r.top + y), r.left + x - at.left, r.top + y - at.top);
            if x < 0 || y < 0 || x >= wide || y >= at.bottom - at.top {
                continue;
            }
            let o = ((y * wide + x) * 4) as usize;
            for c in 0..3 {
                out[o + c] = (p[c] as f32 - own[c] as f32 * (1. - k)).clamp(0., 255. * k) as u8;
            }
            out[o + 3] = (255. * k) as u8;
        }
    }

    /// Takes what is at `r`, on `own` or `bg`, into the pictures of the place `rect`: icons as they are, signs and text as ink. Only
    /// where it `counts`.
    #[allow(clippy::too_many_arguments)]
    pub fn pick(&self, r: RECT, own: [u8; 3], bg: [u8; 3], light: bool, counts: impl Fn(i32, i32) -> bool, rect: RECT, color: &mut [u8], ink: &mut [u8]) {
        let (wide, w) = (self.w > self.h, rect.right - rect.left);
        let ((a0, a1), (b0, b1)) = if wide { ((r.left, r.right), (r.top, r.bottom)) } else { ((r.top, r.bottom), (r.left, r.right)) };
        let at = |a: i32, b: i32| if wide { (a, b) } else { (b, a) };
        let far = |p: [u8; 3], q: [u8; 3]| (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap() as f32;
        // how much is there, and what it lies on
        let look = |a: i32, b: i32| {
            let (x, y) = at(a, b);
            let p = self.at(x, y);
            // what is cut off the taskbar is black
            if !counts(x, y) || p == [0; 3] {
                return (p, p, 0.);
            }
            let base = if far(p, own) <= far(p, bg) { own } else { bg };
            (p, base, far(p, base))
        };
        // the edge of a letter on a bar with a colour has some of that, but is no icon
        let strong = |p: [u8; 3], base: [u8; 3]| p.iter().max().unwrap() - p.iter().min().unwrap() > 40 && colored(p, base);
        // an icon and the text beside it are looked at one by one
        let gap = (3. * dpi()) as i32;
        let mut runs: Vec<(i32, i32)> = vec![];
        for a in a0..a1 {
            if (b0..b1).any(|b| look(a, b).2 > 14.) {
                match runs.last_mut() {
                    Some(r) if a - r.1 <= gap => r.1 = a + 1,
                    _ => runs.push((a, a + 1)),
                }
            }
        }
        for (from, to) in runs {
            let (mut there, mut bright) = (0, 0);
            for (p, base, d) in (from..to).flat_map(|a| (b0..b1).map(move |b| (a, b))).map(|(a, b)| look(a, b)) {
                there += (d > 14.) as u32;
                bright += (d > 14. && strong(p, base)) as u32;
            }
            let icon = bright * 8 > there;
            for (a, b) in (from - 1..to + 1).flat_map(|a| (b0..b1).map(move |b| (a, b))) {
                let (p, base, d) = look(a, b);
                let (x, y) = at(a, b);
                if d < 6. || x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom {
                    continue;
                }
                let i = ((y - rect.top) * w + x - rect.left) as usize;
                if icon || strong(p, base) {
                    let k = ((d - 6.) / 26.).min(1.);
                    for c in 0..3 {
                        color[i * 4 + c] = (p[c] as f32 - base[c] as f32 * (1. - k)).clamp(0., 255. * k) as u8;
                    }
                    color[i * 4 + 3] = (255. * k) as u8;
                } else {
                    // only what is on the side of the ink
                    let k = (0..3).map(|c| { let (p, g) = (p[c] as f32, base[c] as f32); if light { (g - p - 5.) / (g * 0.86) } else { (p - g - 5.) / ((255. - g) * 0.95) } }).fold(0f32, f32::max);
                    ink[i] = (255. * k.clamp(0., 1.)) as u8;
                }
            }
        }
    }

    /// Fills in the table for these buttons. The bool: nothing was moving, so badges and marks can be trusted.
    /// `known`: whether there is an icon for an app; for others the one the taskbar shows is taken.
    pub fn table(&self, layout: &Layout, scale: f32, light: bool, glass: bool, known: fn(&str) -> bool) -> (State, bool) {
        let bar = layout.bar;
        let local = |r: RECT| RECT { left: r.left - bar.left, top: r.top - bar.top, right: r.right - bar.left, bottom: r.bottom - bar.top };
        // inside a part that is never trimmed: the rest of the picture is black
        let bg = union(&layout.tray).or(union(&layout.apps)).map_or([217; 3], |u| {
            let (r, rim) = (local(u), (3.3 * scale) as i32 + here().inset.load(Relaxed));
            // at the edge of the screen: the other side can be cut off
            let at = |n: i32| if native::edge().1 { rim } else { n - 1 - rim };
            if self.w > self.h { self.at((r.left + r.right) / 2, at(self.h)) } else { self.at(at(self.w), (r.top + r.bottom) / 2) }
        });
        // a button that is still trimmed off is black in the picture
        let settled = !self.moving(layout) && layout.apps.iter().all(|b| self.tile(b, bar, scale).iter().any(|c| *c > 6));
        let apps = layout.apps.iter().map(|b| {
            let (tones, tinted) = self.tones(b, bar, bg, scale);
            let (badge, empty) = (self.badge(b, layout), settled && !search::is_box(b) && self.plain(local(b.rect)));
            let native = (settled && !known(&b.id)).then(|| {
                let (x, y, h) = ((b.rect.left + b.rect.right) / 2, (b.rect.top + b.rect.bottom) / 2, (14. * app()) as i32);
                let mut px = vec![0u8; (h * h * 16) as usize];
                self.whole(local(b.rect), &mut px, local(RECT { left: x - h, top: y - h, right: x + h, bottom: y + h }));
                Image { size: 2 * h as usize, px }
            }).filter(|i| i.px.chunks_exact(4).filter(|p| p[3] > 128).count() * 25 > i.size * i.size); // a new one comes a moment after its button
            App { button: b.clone(), windows: badge::windows(&b.name), mark: self.mark(b, bar, scale), lit: tones[TONES / 2][3], tint: tinted.then_some(tones), badge, empty, native }
        }).collect();
        let search = layout.apps.iter().find(|b| settled && search::is_box(b)).map(|b| self.search(local(b.rect), bg, light, scale)).unwrap_or_default();
        // one that is still trimmed off is black
        let whole = |r: &Vec<Button>| r.iter().all(|b| self.around(local(b.rect)).iter().any(|c| *c > 6));
        let settled = settled && (!glass || whole(&layout.widgets) && whole(&layout.tray));
        let sides = glass.then(|| [self.widgets(layout, bg, light, scale), self.side(&layout.tray, bar, bg, light, scale)]);
        (State { bar, apps, widgets: layout.widgets.clone(), tray: layout.tray.clone(), search, sides }, settled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_badge_does_not_colour_the_ground_behind_it() {
        let ground = |k: usize| [200 + k as u8, 210 + k as u8, 215 + k as u8];
        for (at, wide) in (0..20).flat_map(|k| [(k, 1), (k, 2)]) {
            let line: Vec<_> = (0..20).map(|k| if (at..at + wide).contains(&k) { [16, 124, 16] } else { ground(k) }).collect();
            assert!(smooth(&line).iter().enumerate().all(|(k, c)| (0..3).all(|n| c[n].abs_diff(ground(k)[n]) <= 3) || k + 2 >= 20 || k < 2), "{at}, {wide}");
        }
    }

    #[test]
    fn colours_are_never_read_off_our_own_ground() {
        for decor in [false, true] {
            assert_eq!(rows(72, 10, true, (decor, false), true), [10; 2], "of a piece the lower side is covered");
            assert_eq!(rows(72, 10, true, (decor, false), false), [61; 2]);
        }
        assert_eq!((rows(72, 4, false, (false, false), true), rows(72, 4, false, (true, false), true), rows(72, 4, false, (true, true), true)), ([4, 67], [67, 67], [4, 4]));
    }

    /// The button of an app that has just been opened, seen on another computer: a white square was left behind the icon.
    #[test]
    fn a_highlight_that_is_still_growing_is_no_part_of_the_icon() {
        crate::bar::enter("growing".into());
        set_units(1., 1.);
        // an icon like a bird: a cross of blue. The highlight reaches 15 pixels from the middle so far, of 20
        let px = (0..48).flat_map(|y| (0..44).flat_map(move |x| {
            let (dx, dy) = ((x as i32 - 22).abs(), (y as i32 - 24).abs());
            if dx.max(dy) < 11 && dx.min(dy) < 4 { [255, 90, 0, 255] } else if dx.max(dy) <= 15 { [238, 238, 238, 255] } else { [217, 217, 217, 255] }
        })).collect();
        let at = RECT { left: 0, top: 0, right: 44, bottom: 48 };
        let mut out = vec![0u8; 44 * 48 * 4];
        Picture { px, w: 44, h: 48 }.whole(at, &mut out, at);
        let there = |x: usize, y: usize| out[(y * 44 + x) * 4 + 3];
        assert_eq!((there(22, 24), there(22, 15), there(14, 16), there(30, 32)), (255, 255, 0, 0));
    }

    #[test]
    fn the_icon_of_a_program_keeps_its_white() {
        crate::bar::enter("whole".into());
        set_units(1., 1.);
        // a grey outline from 10 to 22 around white, on a light bar
        let picture = |hole: bool| (0..48).flat_map(|y| (0..32).flat_map(move |x| {
            let (dx, dy) = ((x as i32 - 16).abs(), (y as i32 - 24).abs());
            match dx.max(dy) { 0..=2 if hole => [250, 250, 250, 255], 0..=4 => [255, 255, 255, 255], 5..=6 => [120, 120, 120, 255], _ => [250, 250, 250, 255] }
        })).collect::<Vec<u8>>();
        let at = RECT { left: 0, top: 0, right: 32, bottom: 48 };
        for hole in [false, true] {
            let mut out = vec![0u8; 32 * 48 * 4];
            Picture { px: picture(hole), w: 32, h: 48 }.whole(at, &mut out, at);
            let at = |x: usize, y: usize| out[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4].to_vec();
            assert_eq!((at(16, 24), at(11, 24), at(2, 24)), (if hole { vec![0u8; 4] } else { vec![255; 4] }, vec![120, 120, 120, 255], vec![0; 4]));
        }
    }

    /// While Edge fetched a file it was taken for the app in front, beside the one that was.
    #[test]
    fn a_download_is_not_the_mark_of_the_app_in_front() {
        for u in [1f32, 1.25, 1.5, 2., 2.5] {
            crate::bar::enter(format!("download {u}"));
            set_units(u, u);
            let (w, h) = ((132. * u) as i32, (48. * u) as i32); // wider than high, as the bar is
            // so many units of it are green, the rest is a thin grey line
            let mark = |long: f32, done: f32| {
                let px = (0..h).flat_map(|y| (0..w).flat_map(move |x| {
                    let at = (x - w / 2) as f32 / u + long / 2.;
                    if (y - h / 2 - (17.6 * u) as i32).abs() > 1 || !(0. ..long).contains(&at) { [217, 217, 217, 255] } else if at < done { [90, 178, 0, 255] } else { [121, 121, 121, 255] }
                })).collect();
                let rect = RECT { left: 0, top: 0, right: w, bottom: h };
                Picture { px, w, h }.mark(&native::Button { id: "a".into(), name: "a".into(), rect }, rect, u)
            };
            for done in [0., 3., 11., 20., 24.] {
                let m = mark(24., done);
                assert!(m.progress(u) && (m.done - done / 24.).abs() < 0.06 && (done == 0. || m.color == [90, 178, 0]), "{u}, {done}: {m:?}");
            }
            assert_eq!(mark(16., 16.).done, 0.);
            assert!(!mark(16., 16.).progress(u) && mark(16., 16.).width > 9. * u && mark(6., 0.).width < 9. * u, "{u}");
        }
    }
}
