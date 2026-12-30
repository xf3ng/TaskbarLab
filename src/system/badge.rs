//! What the taskbar tells of an app, read from its picture: the running mark, the highlight, the badge, the number of its windows.
use crate::bar::here;
use crate::frame::{Picture, app, dpi, icon, middle_of};
use crate::image::Image;
use crate::native::{Button, Layout};
use crate::state::{Mark, TONES, Tone};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::RECT;

/// The signs in the tray of the main screen, for the other screens, which have none.
pub static SIGNS: std::sync::Mutex<Vec<(String, Image)>> = std::sync::Mutex::new(vec![]);

impl Mark {
    /// Reads how far it is, off the pixels of its line: what is done has a colour, the rest is grey.
    fn with(self, line: &[[u8; 3]]) -> Self {
        let bright = |c: &[u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap() > 40;
        let all: Vec<usize> = (0..line.len()).filter(|k| bright(&line[*k])).collect();
        let Some(color) = all.get(all.len() / 2).map(|k| line[*k]) else { return self };
        // one that does not know how far it is has a piece that runs to and fro: that would never come to rest here
        let runs = all[0] > line.len() / 8;
        Self { color, done: if runs { 1. } else { all.len() as f32 / line.len() as f32 }, ..self }
    }
}

impl Picture {
    pub(super) fn mark(&self, b: &Button, bar: RECT, scale: f32) -> Mark {
        let (x, y) = ((b.rect.left + b.rect.right) / 2 - bar.left, (b.rect.top + b.rect.bottom) / 2 - bar.top);
        let tile = self.tile(b, bar, scale);
        let off = (17.6 * scale) as i32;
        let far = ((14. * scale) as i32).max(20);
        let look = |at: &dyn Fn(i32) -> [u8; 3]| {
            let on = |d: i32| { let p = at(d); (0..3).any(|c| (p[c] as i32 - tile[c] as i32).abs() > 45) };
            let line: Vec<_> = (-far..=far).filter(|d| on(*d)).map(at).collect();
            let m = Mark { width: line.len() as f32, color: at(0), done: 0. };
            if m.progress(app()) { m.with(&line) } else { m }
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
    pub(super) fn tones(&self, b: &Button, bar: RECT, bg: [u8; 3], scale: f32) -> ([Tone; TONES], bool) {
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
        let bg = self.at((t.rect.left + t.rect.right) / 2 - bar.left, (t.rect.top + t.rect.bottom) / 2 - bar.top - (13. * dpi()) as i32); // above the icon
        (c.iter().max().unwrap() - c.iter().min().unwrap() > 60 && colored(c, bg) && ring.iter().filter(|p| near(p)).count() >= 6).then(|| self.disc(x, y, r, r))
    }

    /// How far a badge really goes, up to `most`: looked for where the icon is not below it.
    fn reach(&self, x: f32, y: f32, most: f32, bg: [u8; 3]) -> f32 {
        let end = |a: f32| (0..16).map(|k| most - k as f32 * 0.25).find(|d| {
            let p = self.at((x + a.cos() * d).round() as i32, (y + a.sin() * d).round() as i32);
            (0..3).any(|c| p[c].abs_diff(bg[c]) > 26)
        });
        let mut ends: Vec<f32> = (0..15).filter_map(|k| end((-100. + k as f32 * 9.).to_radians())).collect();
        ends.sort_by(f32::total_cmp);
        ends.get(ends.len() / 2).map_or(most, |d| (d + 0.3).min(most))
    }

    /// The round part of the picture around `x`, `y`, in a box for one of the size `most`.
    fn disc(&self, x: f32, y: f32, most: f32, r: f32) -> Image {
        let n = (most * 2.).ceil() as usize + 1;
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
    pub(super) fn badge(&self, b: &Button, l: &Layout) -> Option<Image> {
        let bar = l.bar;
        let (cx, cy) = ((b.rect.left + b.rect.right) as f32 / 2. - bar.left as f32, (b.rect.top + b.rect.bottom) as f32 / 2. - bar.top as f32);
        let bg = self.at((cx - 8. * app()) as i32, (cy - 15. * app()) as i32); // above the icon, the highlight included
        if app() < dpi() * 0.8 {
            // next to small icons a badge is only a dot
            let (x, y) = ((cx + 8. * dpi()) as i32, (cy - 9. * dpi()) as i32);
            let c = self.at(x, y);
            let strong = |p: [u8; 3]| p.iter().max().unwrap() - p.iter().min().unwrap() > 70 && colored(p, bg);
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
        Some(self.disc(x, y, r, self.reach(x, y, r, bg)))
    }

    /// Whether nothing is to be seen where the icon of a button should be.
    pub(super) fn plain(&self, r: RECT) -> bool {
        let (x, y, m) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2, (icon() * 0.4) as i32);
        let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
        for p in (-m..=m).step_by(2).flat_map(|b| (-m..=m).step_by(2).map(move |a| (a, b))).map(|(a, b)| self.at(x + a, y + b)) {
            (0..3).for_each(|c| (lo[c], hi[c]) = (lo[c].min(p[c]), hi[c].max(p[c])));
        }
        (0..3).all(|c| hi[c] - lo[c] < 12)
    }
}

/// Whether `t` is `bg` with a colour on it, and not only lighter or darker, as below a highlight. How strong its colour is says nothing by
/// itself: Windows can show the whole taskbar in one.
pub fn colored(t: [u8; 3], bg: [u8; 3]) -> bool {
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

/// "Chrome - 2 个运行窗口 已固定": the number behind the name, in whatever language.
pub(super) fn windows(name: &str) -> u8 {
    let Some((_, told)) = name.rsplit_once(" - ") else { return 0 };
    told.split(|c: char| !c.is_ascii_digit()).find_map(|n| n.parse::<u32>().ok()).unwrap_or(0).min(99) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::set_units;

    #[test]
    fn the_system_tells_how_many_windows_there_are() {
        for (name, n) in [("文件资源管理器 - 2 个运行窗口 已固定", 2), ("工作 - Edge - 1 个运行窗口", 1), ("Chrome - 12 running windows pinned", 12), ("Slack 已固定", 0), ("Studio 2026 - pinned", 0), ("", 0)] {
            assert_eq!(windows(name), n, "{name}");
        }
    }

    #[test]
    fn a_taskbar_with_a_colour_is_no_sign_on_a_tray_icon() {
        crate::bar::enter("a sign".into());
        set_units(1., 1.);
        let (bar, t) = (RECT { left: 0, top: 0, right: 40, bottom: 48 }, Button { id: "NotifyItemIcon".into(), name: "a program".into(), rect: RECT { left: 0, top: 0, right: 40, bottom: 48 } });
        for bg in [[50u8, 100, 88], [30, 140, 60], [200, 90, 0], [217, 217, 217]] {
            let picture = |sign: bool| Picture { w: 40, h: 48, px: (0..48).flat_map(|y| (0..40).flat_map(move |x| {
                let [b, g, r] = if sign && (x as f32 - 24.).hypot(y as f32 - 28.) < 5.5 { [40, 30, 220] } else { bg };
                [b, g, r, 255]
            })).collect() };
            assert!(picture(false).sign(&t, bar).is_none() && picture(true).sign(&t, bar).is_some(), "{bg:?}");
        }
    }

    #[test]
    fn a_badge_is_cut_where_it_ends() {
        // 11 pixels from its middle to its edge, where it is mixed with the bar
        let px = (0..40).flat_map(|y| (0..40).flat_map(move |x| {
            let a = (11.5 - (x as f32 - 20.).hypot(y as f32 - 20.)).clamp(0., 1.);
            [16., 160., 16.].map(|c: f32| (c * a + 217. * (1. - a)) as u8).into_iter().chain([255])
        })).collect();
        let p = Picture { px, w: 40, h: 40 };
        let r = p.reach(20., 20., 12.6, [217; 3]);
        assert!((10.9..=12.).contains(&r), "{r}");
        assert_eq!(p.disc(20., 20., 12.6, r).size, p.disc(20., 20., 12.6, 12.6).size, "the box stays the same");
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
