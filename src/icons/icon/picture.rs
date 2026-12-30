//! Original app icons as premultiplied BGRA pixels, and the two pictures the 2.5D effect needs.
//!
//! They are read out of the files of the programs. Asking Windows for them goes through the icons Explorer remembers, which got lost on
//! computers with this program: only for what has no such file, as apps from the Store, it is still asked.
mod links;

use crate::image::Image;
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::{Shell::*, WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW}};
use windows::core::*;

/// What Windows shows for it. Its cache of icons can be damaged: then it gives a blank sheet for a program that has an icon, until the cache
/// is made anew. That one is taken out of the program file.
fn shell(path: &str) -> Result<Image> {
    let i = asked(path)?;
    if blank(&i) && let Some(own) = target(path).and_then(|p| own(&p)).filter(|o| !blank(o)) {
        log!("Windows has only a blank sheet for a program, its icon is taken from its file");
        return Ok(own);
    }
    Ok(i)
}

/// The program file behind an entry of the Start menu, or that itself.
fn target(path: &str) -> Option<String> {
    let exe = |p: &str| p.to_ascii_lowercase().ends_with(".exe");
    if !path.starts_with("shell:") {
        return exe(path).then(|| path.into());
    }
    unsafe {
        let i: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        let p = i.GetString(&PKEY_Link_TargetParsingPath).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| exe(s))
    }
}

/// The first icon in a file, past all that Windows remembers of it.
fn own(path: &str) -> Option<Image> {
    at(path, 0)
}

fn at(path: &str, index: i32) -> Option<Image> {
    const N: usize = 256;
    let mut name = [0u16; 260];
    let w: Vec<u16> = path.encode_utf16().collect();
    name.get_mut(..w.len()).filter(|_| w.len() < 260)?.copy_from_slice(&w);
    unsafe {
        let mut icon = [HICON::default()];
        PrivateExtractIconsW(&name, index, N as i32, N as i32, Some(&mut icon), None, 0);
        if icon[0].is_invalid() {
            return None;
        }
        let mut parts = ICONINFO::default();
        let got = GetIconInfo(icon[0], &mut parts);
        let _ = DestroyIcon(icon[0]);
        got.ok()?;
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: N as i32, biHeight: -(N as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = vec![0u8; N * N * 4];
        let dc = GetDC(None);
        let rows = GetDIBits(dc, parts.hbmColor, 0, N as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        let _ = (DeleteObject(parts.hbmColor.into()), DeleteObject(parts.hbmMask.into()));
        // very old ones say with a mask what can be seen through: they stay as Windows shows them
        if rows == 0 || px.chunks_exact(4).all(|p| p[3] == 0) {
            return None;
        }
        px.chunks_exact_mut(4).for_each(|p| { let a = p[3] as u32; p[..3].iter_mut().for_each(|c| *c = (*c as u32 * a / 255) as u8) });
        Some(square(&px, N, N))
    }
}

/// Whether it is the sheet Windows has for what it does not know. A small one can lie in the middle of a frame.
fn blank(i: &Image) -> bool {
    static SHEET: LazyLock<Option<Image>> = LazyLock::new(|| at(&format!(r"{}\System32\imageres.dll", std::env::var("WINDIR").ok()?), 2));
    let Some(sheet) = SHEET.as_ref() else { return false };
    let n = i.size / 2;
    let row = |y: usize| { let k = ((y + n / 2) * i.size + n / 2) * 4; &i.px[k..k + n * 4] };
    alike(i, sheet) || alike(&square(&(0..n).flat_map(row).copied().collect::<Vec<_>>(), n, n), sheet)
}

fn asked(path: &str) -> Result<Image> {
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
pub fn resize(i: &Image, n: usize) -> Image {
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

/// How far a place is inside a rectangle (left, top, right, bottom) with round corners.
pub fn rounded(x: f32, y: f32, [l, t, r, b]: [f32; 4], round: f32) -> f32 {
    let (dx, dy) = ((l + round - x).max(x - r + round).max(0.0), (t + round - y).max(y - b + round).max(0.0));
    round - (dx * dx + dy * dy).sqrt() + 0.5
}

pub fn mix(a: [f32; 3], b: [f32; 3], k: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * k)
}

/// A picture from simple shapes, 256 wide: how much of each covers a place, and its colour, from the back to the front.
pub fn drawn<const N: usize>(shapes: impl Fn(f32, f32) -> [(f32, [f32; 3]); N]) -> Image {
    let n = 256usize;
    let mut px = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let mut o = [0f32; 4];
            for (cov, c) in shapes(x as f32 + 0.5, y as f32 + 0.5) {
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
    Image { size: n, px }
}

/// Start has no icon that could be asked for.
fn system(id: &str) -> Option<Image> {
    (id == "StartButton").then(|| drawn(|x, y| [(16., 16.), (134., 16.), (16., 134.), (134., 134.)].map(|(l, t)| (rounded(x, y, [l, t, l + 106., t + 106.], 10.), mix([92., 200., 255.], [10., 102., 208.], (x + y) / 512.)))))
}

/// A browser keeps an icon per profile, with the profile's badge on it.
fn profile(app: &str) -> Option<Image> {
    let (browser, name) = app.split_once(".UserData.")?;
    let (dir, file) = if browser.starts_with("MSEdge") { (r"Microsoft\Edge", "Edge Profile.ico") } else { (r"Google\Chrome", "Google Profile.ico") };
    let name = name.strip_prefix("Profile").map_or(name.to_string(), |n| format!("Profile {n}"));
    let path = format!(r"{}\{dir}\User Data\{name}\{file}", std::env::var("LOCALAPPDATA").ok()?);
    if std::path::Path::new(&path).is_file() { own(&path).or_else(|| shell(&path).ok()) } else { None }
}

/// The icon of a taskbar button by its automation id, `n` pixels wide, and how much of its real size it has (see `even`).
pub fn load(id: &str, n: usize) -> Option<(Image, f32)> {
    // Windows takes 30 ms for each: with another theme they are the same
    let i = HAD.lock().unwrap().get(&(id.to_string(), n)).filter(|h| h.0.elapsed() < STALE).map(|h| h.1.clone());
    let i = i.or_else(|| {
        let i = find(id, n)?;
        HAD.lock().unwrap().insert((id.into(), n), (Instant::now(), i.clone()));
        Some(i)
    });
    if i.is_none() {
        MISSING.lock().unwrap().insert(id.to_string());
    }
    i
}

type Had = HashMap<(String, usize), (Instant, (Image, f32))>;
static HAD: LazyLock<Mutex<Had>> = LazyLock::new(Default::default);
pub const STALE: Duration = Duration::from_secs(3600); // a program can get another icon with its next version

/// Apps without an icon in the Start menu.
static MISSING: std::sync::Mutex<std::collections::BTreeSet<String>> = std::sync::Mutex::new(std::collections::BTreeSet::new());

/// False once it has turned out that there is no icon for an app.
pub fn known(id: &str) -> bool {
    !MISSING.lock().unwrap().contains(id)
}

/// The icon of an app that has none in the Start menu, out of its program file: that is there in every size, while the taskbar only
/// shows a small one. A program can show another icon than its own, so it has to look like the one on the taskbar, `small`.
pub fn from_file(id: &str, path: &str, small: &Image, n: usize) -> Option<(Image, f32)> {
    let full = own(path).or_else(|| shell(path).ok())?;
    let small = square(&small.px, small.size, small.size);
    if !alike(&full, &small) && !cut(&full, &small) {
        return None;
    }
    MISSING.lock().unwrap().remove(id);
    let (i, share) = even(&full, n);
    let i = (pad(&i), share);
    HAD.lock().unwrap().insert((id.into(), n), (Instant::now(), i.clone()));
    Some(i)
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

/// Whether the second one is the first in a single tone, with holes where that is light or where it is dark. A program gives Windows such a one
/// for a dark taskbar, white all over: on a light one it is hardly seen, and on glass it looks as if there was something over it.
fn cut(full: &Image, small: &Image) -> bool {
    const N: usize = 16;
    if full.size < N || small.size < N {
        return false;
    }
    // of one tone, and grey
    let solid = || small.px.chunks_exact(4).filter(|p| p[3] > 230);
    let (lo, hi) = solid().flat_map(|p| p[..3].iter()).fold((255, 0), |(a, b), v| (a.min(*v), b.max(*v)));
    if solid().count() == 0 || hi - lo > 40 {
        return false;
    }
    let (a, b) = (resize(full, N), resize(small, N));
    let pairs: Vec<(f32, f32)> = a.px.chunks_exact(4).zip(b.px.chunks_exact(4)).filter(|(a, _)| a[3] > 230)
        .map(|(a, b)| (0.11 * a[0] as f32 + 0.59 * a[1] as f32 + 0.3 * a[2] as f32, b[3] as f32)).collect();
    if pairs.len() < N * N / 3 {
        return false;
    }
    let n = pairs.len() as f32;
    let (x, y) = pairs.iter().fold((0., 0.), |s, p| (s.0 + p.0 / n, s.1 + p.1 / n));
    let (xy, xx, yy) = pairs.iter().fold((0., 0., 0.), |s, p| (s.0 + (p.0 - x) * (p.1 - y), s.1 + (p.0 - x).powi(2), s.2 + (p.1 - y).powi(2)));
    xy.abs() > 0.75 * (xx * yy).sqrt() && xx > n * 400. && yy > n * 400.
}

/// The icon of an app out of a file: the one its entry in the Start menu names, or that of its program.
fn read(app: &str) -> Option<Image> {
    if app.contains(":\\") {
        return own(app);
    }
    // an app from the Store has pictures instead, and Windows chooses among them
    if app.contains('!') {
        return None;
    }
    let (file, index) = links::icon(app, || target(&format!("shell:AppsFolder\\{app}")))?;
    at(&file, index)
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
            .or_else(|| [app, base].iter().find_map(|a| read(a)))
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

/// The front: the original picture with a light upper edge, a dark lower edge and a soft highlight. That makes the colours stronger and mixes no
/// white into them, or they would be paler than those of Windows.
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
            let w = (top * 0.75).min(a);
            // as far as the strongest part of the colour can go
            let k = (y * n + x) * 4;
            let most = px[k].max(px[k + 1]).max(px[k + 2]) as f32;
            let gain = (1. + 0.32 * (1. - d / 0.6).max(0.)).min(a * 255. / most.max(1.)).max(1.);
            for c in 0..3 {
                let v = &mut px[k + c];
                *v = ((*v as f32 * gain * (1. - w / a.max(0.001)) + 255. * w) * (1. - low)).min(a * 255.) as u8;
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

/// The program's own icon.
pub fn logo(n: usize) -> Image {
    Image { size: n, px: super::logo::pixels(n) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_sheet_is_known_and_a_program_has_its_own_icon() {
        let dir = std::env::var("WINDIR").unwrap();
        let sheet = at(&format!(r"{dir}\System32\imageres.dll"), 2).unwrap();
        // a small one in a frame, as Windows gives it
        let (small, mut px) = (resize(&sheet, 64), vec![0u8; 256 * 256 * 4]);
        for y in 0..256usize {
            for x in 0..256usize {
                let k = (y * 256 + x) * 4;
                if (96..160).contains(&x) && (96..160).contains(&y) {
                    let s = ((y - 96) * 64 + x - 96) * 4;
                    px[k..k + 4].copy_from_slice(&small.px[s..s + 4]);
                } else if x < 3 || y < 3 || x > 252 || y > 252 {
                    px[k..k + 4].copy_from_slice(&[255; 4]);
                }
            }
        }
        assert!(blank(&sheet) && blank(&square(&px, 256, 256)));
        let exe = format!(r"{dir}\explorer.exe");
        let own = own(&exe).unwrap();
        assert!(!blank(&own) && own.px.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
        assert!(target(&exe).is_some() && target(r"C:\a\b.txt").is_none() && at(r"C:\none.exe", 0).is_none());
        // with colours, or in one tone: none of those is a sheet
        assert!(!blank(&logo(256)) && !blank(&Image { size: 256, px: vec![255; 256 * 256 * 4] }));
    }

    /// For the computer on which that has happened: BARALLAX_ICON is the id of an app.
    #[test]
    #[ignore]
    fn an_app_whose_icon_is_lost_has_it() {
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        // as the program itself: Windows keeps other icons for those that know nothing of the scale, and they can be good
        let _ = unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let path = format!("shell:AppsFolder\\{}", std::env::var("BARALLAX_ICON").unwrap());
        println!("Windows gives a blank sheet: {}, we show one: {}", blank(&asked(&path).unwrap()), blank(&shell(&path).unwrap()));
        assert!(!blank(&shell(&path).unwrap()));
    }

    /// For looking at them: BARALLAX_ICONS holds ids of apps with a line between them, BARALLAX_FACES the folder for the pictures.
    #[test]
    #[ignore]
    fn the_icons_out_of_the_files_are_those_of_windows() {
        let _ = unsafe { windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let dir = std::env::var("BARALLAX_FACES").unwrap();
        for (k, id) in std::env::var("BARALLAX_ICONS").unwrap().lines().enumerate() {
            let app = id.trim().trim_start_matches("Appid: ");
            let t = Instant::now();
            let new = profile(app).or_else(|| read(app)).or_else(|| read(app.split(".UserData").next().unwrap()));
            let ms = t.elapsed().as_millis();
            let old = if app.contains(":\\") { asked(app) } else { asked(&format!("shell:AppsFolder\\{app}")) }.ok();
            println!("{k} {app}: {}, {ms} ms", match (&new, &old) { (None, _) => "asked".into(), (_, None) => "only from its file".into(), (Some(n), Some(o)) => format!("alike {}", alike(n, o)) });
            for (what, i) in [("new", &new), ("old", &old)] {
                let Some(i) = i.as_ref().map(|i| even(i, 96).0) else { continue };
                let mut out = vec![b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0];
                out.extend(96i32.to_le_bytes());
                out.extend((-96i32).to_le_bytes());
                out.extend([1, 0, 32, 0]);
                out.resize(54, 0);
                out.extend(i.px.chunks_exact(4).flat_map(|p| { let r = 255 - p[3] as u32; [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (p[c] as u32 + 200 * r / 255) as u8 }) }));
                std::fs::write(format!("{dir}/icon-{k:02}-{what}.bmp"), out).unwrap();
            }
        }
    }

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
    fn an_icon_in_one_tone_is_known_by_its_holes() {
        // dark with a light disc and a dark bar on that, and the same in white with a hole for the disc
        let of = |n: usize, dark: [u8; 4], disc: [u8; 4]| Image { size: n, px: (0..n * n).flat_map(|i| {
            let (x, y) = ((i % n) as f32 / n as f32 - 0.5, (i / n) as f32 / n as f32 - 0.5);
            if x.hypot(y) < 0.4 && !(y.abs() < 0.07 && x.abs() < 0.3) { disc } else { dark }
        }).collect() };
        let full = of(256, [82, 10, 5, 255], [255; 4]);
        assert!(cut(&full, &of(42, [255; 4], [0; 4])));
        assert!(!alike(&full, &of(42, [255; 4], [0; 4])));
        // another sign in one tone, and one with colours
        let bar = Image { size: 42, px: (0..42 * 42).flat_map(|i| if i % 42 < 14 { [255; 4] } else { [0; 4] }).collect() };
        assert!(!cut(&full, &bar) && !cut(&full, &of(42, [20, 200, 90, 255], [0; 4])));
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

    #[test]
    fn the_light_on_a_solid_icon_does_not_make_its_colours_paler() {
        let n = 68;
        for c in [[40u8, 90, 220], [180, 120, 0], [30, 200, 255], [70, 100, 60]] {
            let i = Image { size: n, px: [c[0], c[1], c[2], 255].repeat(n * n) };
            let lit = face(&i);
            let pale = |p: &[u8]| *p[..3].iter().min().unwrap() as f32 / *p[..3].iter().max().unwrap() as f32;
            let at = |x: usize, y: usize| &lit.px[(y * n + x) * 4..(y * n + x) * 4 + 4];
            for y in 4..n - 4 {
                assert!((pale(at(n / 2, y)) - pale(&c)).abs() < 0.03, "{c:?} at {y}");
            }
            assert!(at(n / 2, 8)[..3].iter().zip(&c).all(|(v, c)| v >= c), "nowhere darker below the light");
            assert!(pale(at(n / 2, 0)) > pale(&c), "the edge is lit");
        }
    }
}
