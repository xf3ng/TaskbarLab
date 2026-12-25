//! Original app icons as premultiplied BGRA pixels, and the two pictures the 2.5D effect needs.
use crate::image::Image;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Shell::*;
use windows::core::*;

fn shell(path: &str) -> Result<Image> {
    unsafe {
        let f: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let bmp = f.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_ICONONLY)?;
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        let (w, h) = (b.bmWidth, b.bmHeight.abs());
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        GetDIBits(dc, bmp, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = DeleteObject(bmp.into());
        Ok(square(&px, w as usize, h as usize))
    }
}

/// Cuts off the transparent border and centers the rest in a square.
fn square(px: &[u8], w: usize, h: usize) -> Image {
    let (mut l, mut t, mut r, mut b) = (w, h, 0, 0);
    for y in 0..h {
        for x in 0..w {
            if px[(y * w + x) * 4 + 3] > 8 {
                (l, r, t, b) = (l.min(x), r.max(x + 1), t.min(y), b.max(y + 1));
            }
        }
    }
    if r <= l {
        return Image { size: 1, px: vec![0; 4] };
    }
    let (cw, ch) = (r - l, b - t);
    let n = cw.max(ch);
    let (ox, oy) = ((n - cw) / 2, (n - ch) / 2);
    let mut out = vec![0u8; n * n * 4];
    for y in 0..ch {
        let (s, d) = (((t + y) * w + l) * 4, ((oy + y) * n + ox) * 4);
        out[d..d + cw * 4].copy_from_slice(&px[s..s + cw * 4]);
    }
    Image { size: n, px: out }
}

/// Average over the covered source pixels.
fn resize(i: &Image, n: usize) -> Image {
    let mut px = vec![0u8; n * n * 4];
    let span = |k: usize| (k * i.size / n, (((k + 1) * i.size).div_ceil(n)).min(i.size));
    for y in 0..n {
        let (y0, y1) = span(y);
        for x in 0..n {
            let (x0, x1) = span(x);
            let mut s = [0u32; 4];
            for v in y0..y1 {
                for u in x0..x1 {
                    for c in 0..4 {
                        s[c] += i.px[(v * i.size + u) * 4 + c] as u32;
                    }
                }
            }
            let k = ((y1 - y0) * (x1 - x0)) as u32;
            for c in 0..4 {
                px[(y * n + x) * 4 + c] = (s[c] / k) as u8;
            }
        }
    }
    Image { size: n, px }
}

/// The three system buttons have no shell icon: drawn from simple shapes.
fn system(id: &str) -> Option<Image> {
    let n = 256usize;
    let rr = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, rad: f32| {
        let (dx, dy) = ((l + rad - x).max(x - r + rad).max(0.0), (t + rad - y).max(y - b + rad).max(0.0));
        rad - (dx * dx + dy * dy).sqrt() + 0.5
    };
    let pick = |x: f32, y: f32| -> Vec<(f32, [f32; 3])> {
        let k = (x + y) / 512.0;
        let mix = |a: [f32; 3], b: [f32; 3]| [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k, a[2] + (b[2] - a[2]) * k];
        match id {
            "StartButton" => [(16., 16.), (134., 16.), (16., 134.), (134., 134.)].iter().map(|&(l, t)| (rr(x, y, l, t, l + 106., t + 106., 10.), mix([92., 200., 255.], [10., 102., 208.]))).collect(),
            "TaskViewButton" => vec![(rr(x, y, 84., 30., 240., 176., 24.), [124., 136., 153.]), (rr(x, y, 16., 80., 180., 230., 24.), mix([255.; 3], [196., 206., 222.]))],
            "SearchButton" => {
                let d = ((x - 108.).powi(2) + (y - 108.).powi(2)).sqrt();
                let t = ((x + y - 330.) / 2.).clamp(0., 60.);
                let h = ((x - 165. - t).powi(2) + (y - 165. - t).powi(2)).sqrt();
                vec![(18. - h, [93., 106., 126.]), (84.5 - d, [110., 124., 145.]), (56.5 - d, [200., 232., 255.])]
            }
            _ => vec![],
        }
    };
    if pick(0., 0.).is_empty() {
        return None;
    }
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut o = [0f32; 4];
            for (cov, c) in pick(x as f32 + 0.5, y as f32 + 0.5) {
                let a = cov.clamp(0., 1.);
                for (i, v) in [c[2], c[1], c[0], 255.].into_iter().enumerate() {
                    o[i] = v * a + o[i] * (1. - a);
                }
            }
            for c in 0..4 {
                px[(y * n + x) * 4 + c] = o[c] as u8;
            }
        }
    }
    Some(Image { size: n, px })
}

/// A browser keeps an icon per profile, with the profile's badge on it.
fn profile(app: &str) -> Option<Image> {
    let (browser, name) = app.split_once(".UserData.")?;
    let (dir, file) = if browser.starts_with("MSEdge") { (r"Microsoft\Edge", "Edge Profile.ico") } else { (r"Google\Chrome", "Google Profile.ico") };
    let name = name.strip_prefix("Profile").map_or(name.to_string(), |n| format!("Profile {n}"));
    let path = format!(r"{}\{dir}\User Data\{name}\{file}", std::env::var("LOCALAPPDATA").ok()?);
    if std::path::Path::new(&path).is_file() { shell(&path).ok() } else { None }
}

/// The icon of a taskbar button by its automation id, `n` pixels wide, and how much of its real size it has (see `even`).
pub fn load(id: &str, n: usize) -> Option<(Image, f32)> {
    let i = find(id, n);
    if i.is_none() {
        MISSING.lock().unwrap().insert(id.to_string());
    }
    i
}

/// Apps without an icon in the Start menu.
static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// False once it has turned out that there is no icon for an app.
pub fn known(id: &str) -> bool {
    !MISSING.lock().unwrap().contains(id)
}

/// The icon of an app that has none in the Start menu, out of its program file: that is there in every size, while the taskbar only
/// shows a small one. A program can show another icon than its own, so it has to look like the one on the taskbar, `small`.
pub fn from_file(id: &str, path: &str, small: &Image, n: usize) -> Option<(Image, f32)> {
    let full = shell(path).ok()?;
    if !alike(&full, &square(&small.px, small.size, small.size)) {
        return None;
    }
    MISSING.lock().unwrap().remove(id);
    let (i, share) = even(&full, n);
    Some((pad(&i), share))
}

/// Whether two icons are the same, whatever their sizes are.
fn alike(a: &Image, b: &Image) -> bool {
    const N: usize = 12;
    if a.size < N || b.size < N {
        return false;
    }
    let (a, b) = (resize(a, N), resize(b, N));
    a.px.iter().zip(&b.px).map(|(a, b)| a.abs_diff(*b) as u32).sum::<u32>() / (a.px.len() as u32) < 34
}

fn find(id: &str, n: usize) -> Option<(Image, f32)> {
    let full = system(id).or_else(|| {
        let app = id.strip_prefix("Appid: ")?;
        // a browser profile has an id of its own ("MSEdge.UserData.Profile2") without a Start menu entry
        let base = app.split(".UserData").next().unwrap_or(app);
        if std::env::current_exe().is_ok_and(|e| e.as_os_str().eq_ignore_ascii_case(app)) {
            return Some(square(&logo(256).px, 256, 256));
        }
        profile(app)
            .or_else(|| [app, base].iter().find_map(|a| shell(&format!("shell:AppsFolder\\{a}")).ok()))
            .or_else(|| shell(app).ok().filter(|_| app.contains(":\\"))) // a program that is not in the Start menu
    })?;
    let (i, share) = even(&full, n);
    Some((pad(&i), share))
}

/// The icon `n` pixels wide, or a little less. A square that fills its whole box looks bigger than a disc of the same width: what
/// has to be the same is about how much of the box is covered.
fn even(full: &Image, n: usize) -> (Image, f32) {
    let area = full.px.chunks_exact(4).map(|p| p[3] as f32 / 255.).sum::<f32>().sqrt() / full.size as f32;
    let m = ((n as f32 * (0.88 / area.max(0.01)).min(1.)).round() as usize).clamp(1, n);
    let m = m - (n - m) % 2; // it stays in the middle
    let (small, mut px, at) = (resize(full, m), vec![0u8; n * n * 4], (n - m) / 2);
    for y in 0..m {
        let d = ((y + at) * n + at) * 4;
        px[d..d + m * 4].copy_from_slice(&small.px[y * m * 4..(y + 1) * m * 4]);
    }
    (Image { size: n, px }, m as f32 / n as f32)
}

pub const PAD: usize = 2;

/// A clear border, so that the edge of a turned picture is smoothed too.
fn pad(i: &Image) -> Image {
    let n = i.size + 2 * PAD;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..i.size {
        let (s, d) = (y * i.size * 4, ((y + PAD) * n + PAD) * 4);
        px[d..d + i.size * 4].copy_from_slice(&i.px[s..s + i.size * 4]);
    }
    Image { size: n, px }
}

/// The front: the original picture with a light upper edge, a dark lower edge and a soft highlight.
pub fn face(i: &Image) -> Image {
    let n = i.size;
    let mut px = i.px.clone();
    let alpha = |x: usize, y: isize| if y < 0 || y >= n as isize { 0. } else { i.px[(y as usize * n + x) * 4 + 3] as f32 / 255. };
    let e = (n as isize / 34).max(1);
    for y in 0..n {
        for x in 0..n {
            let a = alpha(x, y as isize);
            let top = a * (1. - alpha(x, y as isize - e)) * 0.7;
            let low = a * (1. - alpha(x, y as isize + e)) * 0.25;
            let d = ((x as f32 / n as f32 - 0.5).powi(2) + (y as f32 / n as f32 - 0.12).powi(2)).sqrt();
            let w = (top + a * 0.24 * (1. - d / 0.6).max(0.)).min(a);
            for c in 0..3 {
                let v = &mut px[(y * n + x) * 4 + c];
                *v = ((*v as f32 * (1. - w / a.max(0.001)) + 255. * w) * (1. - low)).min(a * 255.) as u8;
            }
        }
    }
    Image { size: n, px }
}

/// The side: the same outline, darker. It ends a little inside the front, because the soft edges of several layers on
/// top of each other would make a hard one.
pub fn side(i: &Image) -> Image {
    let n = i.size as isize;
    let alpha = |x: isize, y: isize| if x < 0 || y < 0 || x >= n || y >= n { 0 } else { i.px[((y * n + x) * 4 + 3) as usize] };
    let mut px = i.px.clone();
    for (k, p) in px.chunks_exact_mut(4).enumerate() {
        let (x, y) = (k as isize % n, k as isize / n);
        let a = [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)].iter().map(|(u, v)| alpha(x + u, y + v)).min().unwrap() as f32;
        let k = a / p[3].max(1) as f32;
        p[..3].iter_mut().for_each(|c| *c = (*c as f32 * 0.52 * k) as u8);
        p[3] = a as u8;
    }
    Image { size: i.size, px }
}

/// Whether two pictures show something else, and are not only drawn a little differently.
pub fn differ(a: &Image, b: &Image) -> bool {
    a.size != b.size || a.px.chunks_exact(4).zip(b.px.chunks_exact(4)).filter(|(a, b)| (0..4).any(|c| a[c].abs_diff(b[c]) > 60)).count() * 100 > a.size * a.size
}

/// The program's own icon: a blue tile with a thickness, a window on it and a taskbar with three apps.
pub fn logo(n: usize) -> Image {
    let big = 256usize;
    let rr = |x: f32, y: f32, l: f32, t: f32, r: f32, b: f32, rad: f32| {
        let (dx, dy) = ((l + rad - x).max(x - r + rad).max(0.0), (t + rad - y).max(y - b + rad).max(0.0));
        (rad - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0., 1.)
    };
    let mut px = vec![0u8; big * big * 4];
    for y in 0..big {
        for x in 0..big {
            let (u, v) = (x as f32 + 0.5, y as f32 + 0.5);
            let k = v / 256.;
            let sky = [84. - 66. * k, 176. - 84. * k, 255. - 40. * k];
            let shapes = [
                (rr(u, v, 8., 26., 248., 252., 52.), [9., 48., 110.]),    // side
                (rr(u, v, 8., 4., 248., 230., 52.), [170., 216., 255.]),  // light edge
                (rr(u, v, 8., 10., 248., 230., 50.), sky),
                (rr(u, v, 58., 44., 198., 128., 16.) * 0.42, [255.; 3]),  // window
                (rr(u, v, 58., 44., 198., 66., 14.) * 0.5, [255.; 3]),
                (rr(u, v, 32., 156., 224., 214., 20.), [150., 172., 200.]), // taskbar, side and top
                (rr(u, v, 32., 146., 224., 204., 20.), [255.; 3]),
                (rr(u, v, 50., 158., 88., 194., 9.), [22., 108., 220.]),
                (rr(u, v, 109., 158., 147., 194., 9.), [28., 166., 106.]),
                (rr(u, v, 168., 158., 206., 194., 9.), [245., 158., 28.]),
            ];
            let mut o = [0f32; 4];
            for (a, c) in shapes {
                for (i, w) in [c[2], c[1], c[0], 255.].into_iter().enumerate() {
                    o[i] = w * a + o[i] * (1. - a);
                }
            }
            (0..4).for_each(|c| px[(y * big + x) * 4 + c] = o[c] as u8);
        }
    }
    resize(&Image { size: big, px }, n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_icon_is_known_in_another_size() {
        let disc = |n: usize, c: [u8; 4]| Image { size: n, px: (0..n * n).flat_map(|i| {
            let (x, y) = ((i % n) as f32 + 0.5 - n as f32 / 2., (i / n) as f32 + 0.5 - n as f32 / 2.);
            if x.hypot(y) < n as f32 * 0.3 { [255; 4] } else { c }
        }).collect() };
        let blue = [90, 20, 10, 255];
        assert!(alike(&disc(256, blue), &disc(36, blue)) && !alike(&disc(256, blue), &disc(36, [20, 40, 240, 255])));
    }

    #[test]
    fn a_full_square_gets_smaller_and_a_thin_icon_does_not() {
        let wide = |i: &Image| (0..i.size).filter(|x| i.px[(i.size / 2 * i.size + x) * 4 + 3] > 128).count();
        let square = Image { size: 100, px: vec![255; 40000] };
        assert_eq!(wide(&even(&square, 100).0), 88);
        let thin = Image { size: 100, px: (0..100).flat_map(|y| vec![if y > 20 && y < 80 { 255 } else { 0 }; 400]).collect() };
        assert_eq!(wide(&even(&thin, 100).0), 100);
    }

    #[test]
    fn a_badge_is_another_one_only_when_it_shows_something_else() {
        // a disc of 27 pixels, its edge mixed with what is behind it, and a figure on it
        let badge = |behind: u8, figure: usize| Image { size: 27, px: (0..27 * 27).flat_map(|i| {
            let (x, y) = ((i % 27) as f32 - 13., (i / 27) as f32 - 13.);
            let a = (12.5 - (x * x + y * y).sqrt()).clamp(0., 1.);
            let white = i % 27 > 11 && i % 27 < 15 && i / 27 > 6 && i / 27 < 6 + figure;
            let c = if white { 255. } else { 40. } * a + behind as f32 * (1. - a);
            [c as u8, c as u8, c as u8, 255]
        }).collect() };
        assert!(!differ(&badge(215, 6), &badge(240, 6)), "the highlight of its button");
        assert!(differ(&badge(215, 6), &badge(215, 12)), "another figure");
    }
}
