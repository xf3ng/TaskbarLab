//! How the panel is laid out and drawn. Lengths are logical pixels.
use super::facts::{ALL, Facts};
use crate::{frame::{self, Picture}, settings::words};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::core::*;

pub const ROWS: usize = 2;
pub const ACROSS: usize = 3;
const TILE: (f32, f32) = (138., 92.); // large enough for a finger
const GAP: f32 = 8.;
const PAD: f32 = 12.;
pub const ROUND: f32 = 8.; // of a tile
pub const CORNER: f32 = 12.; // of the panel
pub const SIZE: (f32, f32) = (2. * PAD + ACROSS as f32 * (TILE.0 + GAP) - GAP, 2. * PAD + ROWS as f32 * (TILE.1 + GAP) - GAP);

/// Left, top, right, bottom of a tile.
pub fn tile(k: usize) -> [f32; 4] {
    let (x, y) = (PAD + (k % ACROSS) as f32 * (TILE.0 + GAP), PAD + (k / ACROSS) as f32 * (TILE.1 + GAP));
    [x, y, x + TILE.0, y + TILE.1]
}

pub fn hit(x: f32, y: f32) -> Option<usize> {
    (0..ALL.len()).find(|k| { let [l, t, r, b] = tile(*k); x >= l && x < r && y >= t && y < b })
}

/// The next one with an arrow key: it stays at the edge.
pub fn beside(at: Option<usize>, dx: i32, dy: i32) -> usize {
    let Some(k) = at else { return 0 };
    let (x, y) = ((k % ACROSS) as i32 + dx, (k / ACROSS) as i32 + dy);
    y.clamp(0, ROWS as i32 - 1) as usize * ACROSS + x.clamp(0, ACROSS as i32 - 1) as usize
}

/// Where the panel is on the screen: above the bar, or below one at the upper edge, around the dots as far as there is room.
pub fn place(bar: RECT, screen: RECT, middle: i32, scale: f32) -> RECT {
    let px = |v: f32| (v * scale).round() as i32;
    let (w, h, side, gap) = (px(SIZE.0), px(SIZE.1), px(8.), px(4.));
    let left = (middle - w / 2).min(screen.right - side - w).max(screen.left + side);
    let top = if bar.top <= screen.top { bar.bottom + gap } else { bar.top - gap - h };
    RECT { left, top, right: left + w, bottom: top + h }
}

/// What there is to be drawn.
pub struct Face<'a> {
    pub facts: &'a Facts,
    pub light: bool,
    pub accent: [f32; 3],
    pub keys: bool, // it was opened with the keyboard: the numbers are shown
    pub at: Option<usize>, // the one the keyboard is on
    pub done: Option<usize>, // its text was copied
}

/// Everything on the glass, on nothing.
pub fn draw(f: &Face, scale: f32) -> Option<Picture> {
    let (w, h) = ((SIZE.0 * scale).round() as i32, (SIZE.1 * scale).round() as i32);
    frame::paint(w, h, |dc| {
        let made = || -> Result<()> {
            unsafe {
                let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let rt = d2.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96. * scale, dpiY: 96. * scale, ..Default::default() })?;
                rt.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); // the colours of the other kind need to know what is behind
                let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
                let (font, locale) = words::font();
                let format = |font: PCWSTR, weight: DWRITE_FONT_WEIGHT, size: f32, end: bool| -> Result<IDWriteTextFormat> {
                    let t = dw.CreateTextFormat(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale)?;
                    t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                    t.SetTextAlignment(if end { DWRITE_TEXT_ALIGNMENT_TRAILING } else { DWRITE_TEXT_ALIGNMENT_LEADING })?;
                    t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    let dots = dw.CreateEllipsisTrimmingSign(&t)?;
                    t.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
                    Ok(t)
                };
                let (sign, large, small, key) = (format(w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL, 20., false)?, format(font, DWRITE_FONT_WEIGHT_SEMI_BOLD, 14., false)?, format(font, DWRITE_FONT_WEIGHT_NORMAL, 12., false)?, format(font, DWRITE_FONT_WEIGHT_NORMAL, 11., true)?);
                let ink = |[r, g, b]: [f32; 3], a: f32| rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: r / 255., g: g / 255., b: b / 255., a }, None);
                let (plate, rim, edge) = if f.light { (ink([255.; 3], 0.5)?, ink([255.; 3], 0.55)?, ink([255.; 3], 0.75)?) } else { (ink([255.; 3], 0.07)?, ink([255.; 3], 0.09)?, ink([255.; 3], 0.2)?) };
                let (text, dim) = if f.light { (ink([26., 28., 31.], 1.)?, ink([74., 80., 88.], 1.)?) } else { (ink([245., 246., 248.], 1.)?, ink([190., 196., 204.], 1.)?) };
                let accent = ink(f.accent, 1.)?;
                let round = |[l, t, r, b]: [f32; 4], by: f32, radius: f32| D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: l + by, top: t + by, right: r - by, bottom: b - by }, radiusX: radius - by, radiusY: radius - by };
                let say = |s: &str, t: &IDWriteTextFormat, l: f32, y: f32, r: f32, b: f32, ink: &ID2D1SolidColorBrush| rt.DrawText(&s.encode_utf16().collect::<Vec<_>>(), t, &D2D_RECT_F { left: l, top: y, right: r, bottom: b }, ink, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
                rt.BeginDraw();
                rt.Clear(Some(&D2D1_COLOR_F::default()));
                rt.DrawRoundedRectangle(&round([0., 0., SIZE.0, SIZE.1], 0.5, CORNER), &edge, 1., None);
                for (k, kind) in ALL.iter().enumerate() {
                    let at = tile(k);
                    let [l, t, r, b] = at;
                    rt.FillRoundedRectangle(&round(at, 0., ROUND), &plate);
                    rt.DrawRoundedRectangle(&round(at, 0.5, ROUND), &rim, 1., None);
                    let done = f.done == Some(k);
                    let (line, below) = kind.says(f.facts);
                    let below = if done { words::T("已复制", "已複製", "Copied").say().to_string() } else { below };
                    say(&String::from(if done { '\u{E73E}' } else { kind.sign() }), &sign, l + 12., t + 10., r - 34., t + 34., &accent);
                    say(&line, &large, l + 12., b - 46., r - 8., b - 26., &text);
                    say(&below, &small, l + 12., b - 27., r - 8., b - 9., &dim);
                    if f.keys {
                        say(&(k + 1).to_string(), &key, r - 34., t + 9., r - 11., t + 25., &dim);
                    }
                    if f.at == Some(k) {
                        rt.DrawRoundedRectangle(&round(at, 1., ROUND), &accent, 2., None);
                    }
                }
                rt.EndDraw(None, None)
            }
        };
        made().map_err(|e| log!("ERROR the tiles cannot be drawn: {e}")).is_ok()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tile_is_hit_and_the_arrows_stay_on_them() {
        for k in 0..ALL.len() {
            let [l, t, r, b] = tile(k);
            assert_eq!(hit((l + r) / 2., (t + b) / 2.), Some(k));
            assert!(r <= SIZE.0 - PAD && b <= SIZE.1 - PAD && r - l >= 44. && b - t >= 44.);
        }
        assert_eq!(hit(PAD + TILE.0 + 2., 30.), None);
        assert_eq!([(None, 1, 0), (Some(0), 1, 0), (Some(2), 1, 0), (Some(1), 0, 1), (Some(4), 0, 1), (Some(3), -1, 0)].map(|(a, x, y)| beside(a, x, y)), [0, 1, 2, 4, 4, 3]);
    }

    #[test]
    fn it_stays_on_the_screen_and_off_the_bar() {
        let screen = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let low = RECT { left: 0, top: 1368, right: 2560, bottom: 1440 };
        let r = place(low, screen, 1800, 1.5);
        assert!(r.bottom < low.top && (r.left + r.right) / 2 == 1800);
        assert_eq!(place(low, screen, 2550, 1.5).right, 2560 - 12);
        assert_eq!(place(low, screen, 3, 1.5).left, 12);
        let high = RECT { left: 0, top: 0, right: 2560, bottom: 72 };
        assert!(place(high, screen, 1800, 1.5).top > 72);
    }

    #[test]
    fn it_is_drawn_in_every_language_and_light() {
        for lang in 1..4 {
            words::speak(lang);
            for light in [true, false] {
                let f = Facts { address: Some("192.0.2.118".into()), free: Some(92 << 30), hungry: Some(("A program with quite a long name".into(), 5 << 29)), known: true };
                let p = draw(&Face { facts: &f, light, accent: [0., 95., 184.], keys: true, at: Some(1), done: Some(0) }, 1.5).unwrap();
                let there = |k: usize| { let [l, t, r, b] = tile(k).map(|v| (v * 1.5) as i32); (t..b).flat_map(|y| (l..r).map(move |x| (x, y))).filter(|(x, y)| p.px[((y * p.w + x) * 4 + 3) as usize] > 200).count() };
                assert!((0..6).all(|k| there(k) > 150), "text and a sign on each");
                assert!(p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])), "premultiplied");
            }
        }
        words::speak(1);
    }
}
