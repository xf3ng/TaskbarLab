//! Recognizes what the native taskbar shows in its own picture: badges, running marks, what is in the tray.
//! PrintWindow gives that picture without our overlay and on a plain background instead of the acrylic.
use crate::bar::here;
use crate::image::Image;
use crate::state::{App, Mark, Side, State, TONES, Tone};
use crate::native::{self, Button, Layout, union};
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
fn rows(thick: i32, rim: i32, piece: bool, decor: bool, last: bool) -> [i32; 2] {
    let (first, end) = (rim, thick - 1 - rim);
    match (piece, decor) {
        (true, _) => [if last { first } else { end }; 2],
        (_, true) => [end; 2],
        _ => [first, end],
    }
}

/// Whether the running marks are at the lower or the right side of the icons.
pub fn marks_last(wide: bool) -> bool {
    wide || here().mirror.load(Relaxed)
}

/// The signs in the tray of the main screen, for the other screens, which have none.
pub static SIGNS: std::sync::Mutex<Vec<(String, Image)>> = std::sync::Mutex::new(vec![]);

/// The one in the middle by brightness: something small in front of one place does not count.
fn middle_of(c: &[[u8; 3]]) -> [u8; 3] {
    let mut c = c.to_vec();
    c.sort_by_key(|c| c.iter().map(|v| *v as u32).sum::<u32>());
    c[c.len() / 2]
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
    let rows = rows(thick, rim, here().inset.load(Relaxed) > 0, decor, marks_last(wide));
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
            // what falls in front of one place does not count
            if decor { (0..raw.len()).map(|i| middle_of(&raw[i.saturating_sub(2)..(i + 3).min(raw.len())])).collect() } else { raw }
        }),
    })
}

impl Picture {
    fn at(&self, x: i32, y: i32) -> [u8; 3] {
        let i = ((y.clamp(0, self.h - 1) * self.w + x.clamp(0, self.w - 1)) * 4) as usize;
        [self.px[i], self.px[i + 1], self.px[i + 2]]
    }

    /// Inside the button, above the icon and left of any badge.
    fn tile(&self, b: &Button, bar: RECT, scale: f32) -> [u8; 3] {
        let (x, y) = ((b.rect.left + b.rect.right) / 2 - bar.left, (b.rect.top + b.rect.bottom) / 2 - bar.top);
        self.at(x - (6. * app()) as i32, y - (17. * scale) as i32)
    }

    fn mark(&self, b: &Button, bar: RECT, scale: f32) -> Mark {
        let (x, y) = ((b.rect.left + b.rect.right) / 2 - bar.left, (b.rect.top + b.rect.bottom) / 2 - bar.top);
        let tile = self.tile(b, bar, scale);
        let off = (17.6 * scale) as i32;
        let look = |at: &dyn Fn(i32) -> [u8; 3]| {
            let on = |d: i32| { let p = at(d); (0..3).any(|c| (p[c] as i32 - tile[c] as i32).abs() > 45) };
            Mark { width: (-20..=20).filter(|d| on(*d)).count() as f32, color: at(0) }
        };
        if self.w > self.h {
            return look(&|d| self.at(x + d, y + off));
        }
        // beside the icon, towards the edge of the screen
        let side = if here().mirror.load(Relaxed) { off } else { -off };
        let (one, other) = (look(&|d| self.at(x + side, y + d)), look(&|d| self.at(x - side, y + d)));
        if one.width < 3. && (3. ..30.).contains(&other.width) {
            here().mirror.fetch_xor(true, Relaxed);
            return other;
        }
        one
    }

    /// The highlight of a button, read below its icon.
    fn tones(&self, b: &Button, bar: RECT, bg: [u8; 3], scale: f32) -> ([Tone; TONES], bool) {
        let (x, mid) = ((b.rect.left + b.rect.right) / 2 - bar.left, (b.rect.top + b.rect.bottom) / 2 - bar.top);
        let y = mid + (14.6 * scale) as i32;
        // the system's icon hops when its window comes or goes, and gets into this row. Only a colour that is above it too is
        // that of the button
        let above = |x: i32| colored(self.at(x, mid - (17. * scale) as i32), bg);
        let mut tinted = false;
        let tones = std::array::from_fn(|k| {
            let x = x + ((k as f32 / (TONES - 1) as f32 - 0.5) * 30. * app()) as i32;
            let t = self.at(x, y);
            let by: [f32; 3] = std::array::from_fn(|c| t[c] as f32 - bg[c] as f32);
            // the material is never quite even, and on a strong colour a trace of difference would look like much
            if by.iter().all(|d| d.abs() < 7.) {
                return [255., 255., 255., 0.];
            }
            tinted |= colored(t, bg) && above(x);
            // the thinnest layer of any colour that makes this out of the background
            let share = (0..3).map(|c| { let (t, b) = (t[c] as f32, bg[c] as f32); if t > b { (t - b) / (255. - b).max(1.) } else { (b - t) / b.max(1.) } }).fold(0f32, f32::max);
            if share < 0.015 {
                return [255., 255., 255., 0.];
            }
            let part = |c: usize| ((t[c] as f32 - (1. - share) * bg[c] as f32) / share).clamp(0., 255.);
            [part(2), part(1), part(0), share]
        });
        (tones, tinted)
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
        l.apps.iter().filter(|b| !is_box(b)).any(|b| {
            let (x, y) = ((b.rect.left + b.rect.right) / 2 - l.bar.left, (b.rect.top + b.rect.bottom) / 2 - l.bar.top);
            [-15.5, 15.5].iter().any(|d| {
                let x = x + (d * app()) as i32;
                let bg = self.at(x, y - (13.5 * app()) as i32 * if *d < 0. { 1 } else { -1 }); // the upper right may hold a badge
                (y - (2. * app()) as i32..y + (11. * app()) as i32).filter(|v| { let p = self.at(x, *v); (0..3).any(|c| (p[c] as i32 - bg[c] as i32).abs() > 40) }).count() > 3
            })
        })
    }

    /// The signs of all tray icons, with the names of the programs.
    pub fn signs(&self, tray: &[Button], bar: RECT) -> Vec<(String, Image)> {
        tray.iter().filter(|t| t.id == "NotifyItemIcon" && t.name.chars().count() > 2).filter_map(|t| Some((t.name.clone(), self.sign(t, bar)?))).collect()
    }

    /// The round sign at the lower right of a tray icon, when its colours differ from the icon's.
    fn sign(&self, t: &Button, bar: RECT) -> Option<Image> {
        let r = 4.6 * dpi();
        let (x, y) = ((t.rect.left + t.rect.right) as f32 / 2. - bar.left as f32 + 4.1 * dpi(), (t.rect.top + t.rect.bottom) as f32 / 2. - bar.top as f32 + 4.1 * dpi());
        let ring: Vec<[u8; 3]> = (0..8).map(|k| (k as f32 * 0.785).sin_cos()).map(|(s, c)| self.at((x + c * r * 0.72) as i32, (y + s * r * 0.72) as i32)).collect();
        let c = middle_of(&ring);
        let near = |p: &[u8; 3]| (0..3).all(|i| (p[i] as i32 - c[i] as i32).abs() < 40);
        (c.iter().max().unwrap() - c.iter().min().unwrap() > 60 && ring.iter().filter(|p| near(p)).count() >= 6).then(|| self.disc(x, y, r))
    }

    /// The round part of the picture around `x`, `y`.
    fn disc(&self, x: f32, y: f32, r: f32) -> Image {
        let n = (r * 2.).ceil() as usize + 1;
        let mut px = vec![0u8; n * n * 4];
        for v in 0..n {
            for u in 0..n {
                let (dx, dy) = (u as f32 - n as f32 / 2. + 0.5, v as f32 - n as f32 / 2. + 0.5);
                let a = (r - (dx * dx + dy * dy).sqrt()).clamp(0., 1.);
                let p = self.at((x + dx).round() as i32, (y + dy).round() as i32);
                for c in 0..3 {
                    px[(v * n + u) * 4 + c] = (p[c] as f32 * a) as u8;
                }
                px[(v * n + u) * 4 + 3] = (255. * a) as u8;
            }
        }
        Image { size: n, px }
    }

    /// The round badge at the upper right of an icon, if there is one there.
    fn badge(&self, b: &Button, l: &Layout) -> Option<Image> {
        let bar = l.bar;
        let (cx, cy) = ((b.rect.left + b.rect.right) as f32 / 2. - bar.left as f32, (b.rect.top + b.rect.bottom) as f32 / 2. - bar.top as f32);
        let bg = self.at((cx - 8. * app()) as i32, (cy - 15. * app()) as i32); // above the icon, the highlight included
        if app() < dpi() * 0.8 {
            // next to small icons a badge is only a dot
            let (x, y) = ((cx + 8. * dpi()) as i32, (cy - 9. * dpi()) as i32);
            let c = self.at(x, y);
            let strong = |p: [u8; 3]| p.iter().max().unwrap() - p.iter().min().unwrap() > 70;
            if ![(0, 0), (1, 0), (0, 1), (-1, 0)].iter().all(|(i, j)| strong(self.at(x + i, y + j))) {
                return None;
            }
            // the dot only says that there is a badge; the icon of the same program in the tray may show which one
            let twin = l.tray.iter().find(|t| t.id == "NotifyItemIcon" && t.name.chars().count() > 2 && b.name.starts_with(&t.name));
            let there = || SIGNS.lock().unwrap().iter().find(|s| b.name.starts_with(&s.0)).map(|s| s.1.clone());
            return twin.and_then(|t| self.sign(t, bar)).or_else(there).or_else(|| Some(dot(c, 2.3 * dpi())));
        }
        let scale = app();
        let (x, y) = (cx + 9.7 * scale, cy - 11. * scale);
        let r = 8.4 * scale;
        let off = |p: [u8; 3]| (0..3).map(|c| (p[c] as i32 - bg[c] as i32).abs()).max().unwrap() > 24;
        // only a badge reaches past the icon's upper right corner
        let out = (0..12).filter(|i| {
            let t = (-85. + *i as f32 * 80. / 11.).to_radians();
            off(self.at((x + t.cos() * r * 0.6) as i32, (y + t.sin() * r * 0.6) as i32))
        }).count();
        if out < 9 {
            return None;
        }
        Some(self.disc(x, y, r))
    }
}

/// Whether `t` is `bg` with a colour on it, and not only lighter or darker, as below a highlight.
fn colored(t: [u8; 3], bg: [u8; 3]) -> bool {
    let by: [f32; 3] = std::array::from_fn(|c| t[c] as f32 - bg[c] as f32);
    let white = (0..3).map(|c| by[c] / (255. - bg[c] as f32).max(1.)).sum::<f32>() / 3.;
    let black = (0..3).map(|c| -by[c] / (bg[c] as f32).max(1.)).sum::<f32>() / 3.;
    let left = |full: &dyn Fn(usize) -> f32| (0..3).map(|c| (by[c] - full(c)).abs()).fold(0f32, f32::max);
    left(&|c| white * (255. - bg[c] as f32)).min(left(&|c| -black * bg[c] as f32)) > 16.
}

fn dot(c: [u8; 3], r: f32) -> Image {
    let n = (r * 2.).ceil() as usize + 2;
    let mid = n as f32 / 2.;
    let px = (0..n * n).flat_map(|i| {
        let (x, y) = ((i % n) as f32 + 0.5 - mid, (i / n) as f32 + 0.5 - mid);
        let a = (r - (x * x + y * y).sqrt() + 0.5).clamp(0., 1.);
        [(c[0] as f32 * a) as u8, (c[1] as f32 * a) as u8, (c[2] as f32 * a) as u8, (255. * a) as u8]
    }).collect();
    Image { size: n, px }
}

impl Picture {
    /// What is behind the text of a button: the bar, or its highlight.
    fn around(&self, r: RECT) -> [u8; 3] {
        let d = (3. * dpi()) as i32;
        let (y, x) = ((r.top + r.bottom) / 2, (r.left + r.right) / 2);
        middle_of(&if self.w > self.h {
            [self.at(r.left + d, y - 3 * d), self.at(r.left + d, y), self.at(r.right - d, y), self.at(r.right - d, y - 3 * d), self.at(r.left + d, y + 3 * d)]
        } else {
            [self.at(x - 3 * d, r.top + d), self.at(x, r.top + d), self.at(x, r.bottom - d), self.at(x - 3 * d, r.bottom - d), self.at(x + 3 * d, r.top + d)]
        })
    }

    /// Takes the icon of the button `r` as it is and puts it into the picture `out` of the place `at`. All that is inside its outline
    /// belongs to it, in whatever colour: also a white that is hardly to be told from the bar.
    pub fn whole(&self, r: RECT, out: &mut [u8], at: RECT) {
        let own = self.around(r);
        // a highlight ends further out
        let (x, y, m) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2, (12. * dpi()) as i32);
        let r = RECT { left: (x - m).max(r.left).max(0), top: (y - m).max(r.top).max(0), right: (x + m).min(r.right).min(self.w), bottom: (y + m).min(r.bottom).min(self.h) };
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        if w < 3 || h < 3 {
            return;
        }
        let d: Vec<f32> = (0..w * h).map(|i| { let p = self.at(r.left + i % w, r.top + i / w); (0..3).map(|c| p[c].abs_diff(own[c])).max().unwrap() as f32 }).collect();
        // what can be reached from the edge is not the icon
        let mut outside = vec![false; d.len()];
        let mut todo: Vec<i32> = (0..w * h).filter(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1).collect();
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
    fn pick(&self, r: RECT, own: [u8; 3], bg: [u8; 3], light: bool, counts: impl Fn(i32, i32) -> bool, rect: RECT, color: &mut [u8], ink: &mut [u8]) {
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
        let strong = |p: [u8; 3]| p.iter().max().unwrap() - p.iter().min().unwrap() > 40;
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
            for (p, _, d) in (from..to).flat_map(|a| (b0..b1).map(move |b| (a, b))).map(|(a, b)| look(a, b)) {
                there += (d > 14.) as u32;
                bright += (d > 14. && strong(p)) as u32;
            }
            let icon = bright * 8 > there;
            for (a, b) in (from - 1..to + 1).flat_map(|a| (b0..b1).map(move |b| (a, b))) {
                let (p, base, d) = look(a, b);
                let (x, y) = at(a, b);
                if d < 6. || x < rect.left || x >= rect.right || y < rect.top || y >= rect.bottom {
                    continue;
                }
                let i = ((y - rect.top) * w + x - rect.left) as usize;
                if icon || strong(p) {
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

    /// Where the box is in the search button at `r`: with a label or on a small taskbar the button is larger than what is drawn.
    fn pill(&self, r: RECT, bg: [u8; 3]) -> Option<RECT> {
        let on = |x: i32, y: i32| { let p = self.at(x, y); p != [0; 3] && (0..3).any(|c| p[c].abs_diff(bg[c]) > 5) };
        // nearly all of the line: a sign or text alone is no box
        let full = |n: usize, all: i32| n as i32 * 20 > all * 17;
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (a, z) = (r.left + h / 2, r.right - h / 2);
        let rows = |y: &i32| full((a..z).filter(|x| on(*x, *y)).count(), z - a);
        let (top, bottom) = ((r.top..r.bottom).find(rows)?, (r.top..r.bottom).rev().find(rows)? + 1);
        let (b, y) = (bottom - top, (top * 5 + bottom * 3) / 8..(top * 3 + bottom * 5) / 8); // the ends are round
        let columns = |x: &i32| full(y.clone().filter(|y| on(*x, *y)).count(), y.end - y.start);
        let (left, right) = ((r.left..r.right).find(columns)?, (r.left..r.right).rev().find(columns)? + 1);
        (b as f32 > 16. * dpi() && right - left > w / 2).then_some(RECT { left, top, right, bottom })
    }

    /// What is in the search box at `r`, without the box itself, for a well that is `tall`. The text keeps its size: it would blur.
    fn inside(&self, r: RECT, tall: i32, light: bool) -> Side {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let less = ((h - tall) / 2).clamp(0, h / 3);
        let rect = RECT { left: r.left + less, top: r.top + less, right: r.right - less, bottom: r.bottom - less };
        let n = ((w - 2 * less) * (h - 2 * less)) as usize;
        let (mut color, mut ink) = (vec![0u8; n * 4], vec![0u8; n]);
        let round = w.min(h) as f32 / 2.;
        let own = self.at(r.left + round as i32, r.top + (4. * dpi()) as i32);
        // its own edge is not wanted
        let counts = |x: i32, y: i32| {
            let (x, y) = ((x - r.left) as f32 + 0.5, (y - r.top) as f32 + 0.5);
            let (dx, dy) = ((round - x).max(x - w as f32 + round).max(0.), (round - y).max(y - h as f32 + round).max(0.));
            round - dx.hypot(dy) > 3.2 * dpi()
        };
        self.pick(rect, own, own, light, counts, rect, &mut color, &mut ink);
        Side { rect, color, ink }
    }

    /// Takes what these buttons show off the bar. Signs and text of one colour are kept apart: on glass they need another one.
    fn side(&self, buttons: &[Button], bar: RECT, bg: [u8; 3], light: bool, scale: f32) -> Option<Side> {
        let wide = self.w > self.h;
        let long = |r: RECT| if wide { r.right - r.left } else { r.bottom - r.top };
        let all = union(buttons)?;
        let rect = RECT { left: (all.left - bar.left).max(0), top: (all.top - bar.top).max(0), right: (all.right - bar.left).min(self.w), bottom: (all.bottom - bar.top).min(self.h) };
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < 1 || h < 1 {
            return None;
        }
        let (mut color, mut ink) = (vec![0u8; (w * h * 4) as usize], vec![0u8; (w * h) as usize]);
        // the corners of the bar are cut off in the picture, and nothing is shown as far out
        // farther at the side away from the edge of the screen, where the taskbar itself can be cut
        let (rim, free) = ((5. * scale) as i32, (8. * scale) as i32);
        let (rim, end) = if native::edge().1 { (rim, free) } else { (free, rim) };
        // the narrow one at the very end shows nothing
        for b in buttons.iter().filter(|b| long(b.rect) as f32 > 14. * dpi()) {
            let r = RECT { left: b.rect.left - bar.left, top: b.rect.top - bar.top, right: b.rect.right - bar.left, bottom: b.rect.bottom - bar.top };
            // the icon of a program is its own affair: nothing of it is changed
            if b.id == "NotifyItemIcon" {
                self.whole(r, &mut color, rect);
                continue;
            }
            let own = self.around(r);
            let r = if wide { RECT { top: r.top.max(rim), bottom: r.bottom.min(self.h - end), ..r } } else { RECT { left: r.left.max(rim), right: r.right.min(self.w - end), ..r } };
            self.pick(r, own, bg, light, |_, _| true, rect, &mut color, &mut ink);
        }
        Some(Side { rect, color, ink })
    }

    /// Whether nothing is to be seen where the icon of a button should be.
    fn plain(&self, r: RECT) -> bool {
        let (x, y, m) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2, (icon() * 0.4) as i32);
        let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
        for p in (-m..=m).step_by(2).flat_map(|b| (-m..=m).step_by(2).map(move |a| (a, b))).map(|(a, b)| self.at(x + a, y + b)) {
            (0..3).for_each(|c| (lo[c], hi[c]) = (lo[c].min(p[c]), hi[c].max(p[c])));
        }
        (0..3).all(|c| hi[c] - lo[c] < 12)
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
            let native = (settled && !known(&b.id)).then(|| {
                let (x, y, h) = ((b.rect.left + b.rect.right) / 2, (b.rect.top + b.rect.bottom) / 2, (14. * app()) as i32);
                let mut px = vec![0u8; (h * h * 16) as usize];
                self.whole(local(b.rect), &mut px, local(RECT { left: x - h, top: y - h, right: x + h, bottom: y + h }));
                Image { size: 2 * h as usize, px }
            }).filter(|i| i.px.chunks_exact(4).filter(|p| p[3] > 128).count() * 25 > i.size * i.size); // a new one comes a moment after its button
            App { button: b.clone(), windows: windows(&b.name), mark: self.mark(b, bar, scale), lit: tones[TONES / 2][3], tint: tinted.then_some(tones), badge: self.badge(b, layout), empty: settled && !is_box(b) && self.plain(local(b.rect)), native }
        }).collect();
        let search = layout.apps.iter().find(|b| settled && is_box(b)).map(|b| {
            let r = local(b.rect);
            // on a taskbar of any height the well is as high as on the usual one, in proportion
            self.inside(self.pill(r, bg).unwrap_or(r), (32. * scale).round() as i32, light)
        });
        // one that is still trimmed off is black
        let whole = |r: &Vec<Button>| r.iter().all(|b| self.around(local(b.rect)).iter().any(|c| *c > 6));
        let settled = settled && (!glass || whole(&layout.widgets) && whole(&layout.tray));
        let sides = glass.then(|| [&layout.widgets, &layout.tray].map(|b| self.side(b, bar, bg, light, scale)));
        (State { bar, apps, widgets: layout.widgets.clone(), tray: layout.tray.clone(), search, sides }, settled)
    }
}

/// "Chrome - 2 个运行窗口 已固定": the number behind the name, in whatever language.
fn windows(name: &str) -> u8 {
    let Some((_, told)) = name.rsplit_once(" - ") else { return 0 };
    told.split(|c: char| !c.is_ascii_digit()).find_map(|n| n.parse::<u32>().ok()).unwrap_or(0).min(99) as u8
}

/// Whether a button is the search box and not only its icon.
pub fn is_box(b: &Button) -> bool {
    b.id == "SearchButton" && (b.rect.right - b.rect.left) as f32 > (66. * app()).max(50. * dpi())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_comes_off_the_bar_as_ink_and_an_icon_in_its_colours() {
        crate::bar::enter("a side".into());
        set_units(1., 1.);
        let bar = RECT { left: 0, top: 0, right: 200, bottom: 48 };
        let b = |a, z| Button { id: "SystemTrayIcon".into(), name: String::new(), rect: RECT { left: a, top: 0, right: z, bottom: 48 } };
        // an orange icon at 20..40, text at 60..64, the second button highlighted with text at 130..134
        let px = (0..48).flat_map(|y| (0..200).flat_map(move |x| {
            let row = (16..32).contains(&y);
            if row && (20..40).contains(&x) { [20, 140, 250, 255] } else if row && ((60..64).contains(&x) || (130..134).contains(&x)) { [26, 26, 26, 255] } else if x >= 100 { [240, 240, 240, 255] } else { [217, 217, 217, 255] }
        })).collect();
        let s = Picture { px, w: 200, h: 48 }.side(&[b(0, 100), b(100, 200)], bar, [217; 3], true, 1.).unwrap();
        let at = |x: usize| (24 * 200 + x, s.ink[24 * 200 + x], s.color[(24 * 200 + x) * 4 + 3]);
        assert_eq!((at(30).1, &s.color[at(30).0 * 4..at(30).0 * 4 + 4]), (0, &[20, 140, 250, 255][..]));
        assert!(at(61).1 > 240 && at(61).2 == 0 && at(131).1 > 240 && at(131).2 == 0);
        assert!([5, 50, 80, 105, 160, 195].iter().all(|x| (at(*x).1, at(*x).2) == (0, 0)), "neither the bar nor a highlight");
    }

    #[test]
    fn colours_are_never_read_off_our_own_ground() {
        for decor in [false, true] {
            assert_eq!(rows(72, 10, true, decor, true), [10; 2], "of a piece the lower side is covered");
            assert_eq!(rows(72, 10, true, decor, false), [61; 2]);
        }
        assert_eq!((rows(72, 4, false, false, true), rows(72, 4, false, true, true)), ([4, 67], [67, 67]));
    }

    #[test]
    fn the_search_box_is_found_at_any_size() {
        crate::bar::enter("a box".into());
        // the bar, the button, the box in it, the display scaling: usual, small with a small button, small with one as high as the bar
        for (h, button, (top, bottom), dpi) in [(72, (12, 60), (12, 60), 1.5), (48, (6, 42), (6, 42), 1.5), (48, (0, 48), (6, 42), 1.5), (60, (0, 60), (10, 50), 1.25), (32, (0, 32), (4, 28), 1.)] {
            set_units(h as f32 / 48., dpi);
            let round = (bottom - top) as f32 / 2.;
            let px = (0..h).flat_map(|y: i32| (0..300).flat_map(move |x: i32| {
                let (fx, fy) = (x as f32 + 0.5, (y - top) as f32 + 0.5 - round);
                let e = round - (14. + round - fx).max(fx - 286. + round).max(0.).hypot(fy);
                if e < 0. { [217, 217, 217, 255] } else if e < 1.5 { [205, 205, 205, 255] } else if (60..90).contains(&x) && fy.abs() < 5. { [30, 30, 30, 255] } else { [244, 244, 244, 255] }
            })).collect();
            let p = Picture { px, w: 300, h };
            let r = p.pill(RECT { left: 10, top: button.0, right: 290, bottom: button.1 }, [217; 3]).unwrap();
            assert!((r.top, r.bottom) == (top, bottom) && r.left.abs_diff(14) < 2 && r.right.abs_diff(286) < 2, "{h}: {r:?}");
            // only the text is left of it
            let s = p.inside(r, h * 2 / 3, true);
            let w = s.rect.right - s.rect.left;
            assert!((s.rect.bottom - s.rect.top - (h * 2 / 3).min(bottom - top)).abs() < 2, "{h}");
            assert!(s.ink.iter().enumerate().all(|(i, a)| *a < 30 || (59..91).contains(&(i as i32 % w + s.rect.left))) && s.ink.iter().any(|a| *a > 200), "{h}");
        }
    }

    #[test]
    fn the_icon_of_a_program_keeps_its_white() {
        crate::bar::enter("whole".into());
        set_units(1., 1.);
        // a grey outline from 10 to 22 around white, on a light bar
        let px = (0..48).flat_map(|y| (0..32).flat_map(move |x| {
            let (dx, dy) = ((x as i32 - 16).abs(), (y as i32 - 24).abs());
            match dx.max(dy) { 0..=4 => [255, 255, 255, 255], 5..=6 => [120, 120, 120, 255], _ => [250, 250, 250, 255] }
        })).collect();
        let at = RECT { left: 0, top: 0, right: 32, bottom: 48 };
        let mut out = vec![0u8; 32 * 48 * 4];
        Picture { px, w: 32, h: 48 }.whole(at, &mut out, at);
        let at = |x: usize, y: usize| &out[(y * 32 + x) * 4..(y * 32 + x) * 4 + 4];
        assert_eq!((at(16, 24), at(11, 24), at(2, 24)), (&[255u8; 4][..], &[120, 120, 120, 255][..], &[0u8; 4][..]));
    }

    #[test]
    fn the_system_tells_how_many_windows_there_are() {
        for (name, n) in [("文件资源管理器 - 2 个运行窗口 已固定", 2), ("工作 - Edge - 1 个运行窗口", 1), ("Chrome - 12 running windows pinned", 12), ("Slack 已固定", 0), ("Studio 2026 - pinned", 0), ("", 0)] {
            assert_eq!(windows(name), n, "{name}");
        }
    }

    #[test]
    fn a_button_without_an_icon_is_noticed() {
        crate::bar::enter("holes".into());
        set_units(1., 1.);
        let r = RECT { left: 0, top: 0, right: 44, bottom: 48 };
        let picture = |icon: bool| Picture { px: (0..48).flat_map(|y: i32| (0..44).flat_map(move |x: i32| if icon && (x - 22).abs() < 5 && (y - 24).abs() < 5 { [200, 90, 10, 255] } else { [217, 217, 217, 255] })).collect(), w: 44, h: 48 };
        assert!(picture(false).plain(r) && !picture(true).plain(r));
    }

    #[test]
    fn an_icon_that_hops_does_not_colour_its_button() {
        let bg = [217, 217, 217];
        // a highlight is no colour, red and the green of an icon are
        assert!(!colored([240, 240, 240], bg) && !colored([190, 190, 190], bg) && colored([150, 150, 230], bg));
        let b = Button { id: "x".into(), name: String::new(), rect: RECT { left: 0, top: 0, right: 44, bottom: 48 } };
        crate::bar::enter("a test".into()); // the units are those of a taskbar
        set_units(1., 1.);
        let bar = RECT { left: 0, top: 0, right: 44, bottom: 48 };
        let picture = |from: i32| Picture { px: (0..48).flat_map(|y| (0..44).flat_map(move |_| if y >= from { [90, 190, 7, 255] } else { [240, 240, 240, 255] })).collect(), w: 44, h: 48 };
        assert!(!picture(30).tones(&b, bar, bg, 1.).1, "only below: the icon");
        assert!(picture(0).tones(&b, bar, bg, 1.).1, "everywhere: the button");
    }
}
