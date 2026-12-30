//! Draws letters, signs and simple shapes on nothing, for whatever lies on glass: the tiles and the island. Lengths are logical pixels.
use crate::{frame::{self, Picture}, image::Image, settings::words};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

pub type Ink = ID2D1SolidColorBrush;
pub type Letters = IDWriteTextFormat;
/// Left, top, right, bottom.
pub type Area = [f32; 4];

#[derive(Clone, Copy, PartialEq)]
pub enum Side {
    Start,
    Middle,
    End,
}

pub struct Pen {
    d2: ID2D1Factory,
    rt: ID2D1DCRenderTarget,
    dw: IDWriteFactory,
}

/// The colours of what lies on glass.
pub struct Inks {
    pub plate: Ink,
    pub rim: Ink,
    pub edge: Ink, // of the whole
    pub text: Ink,
    pub dim: Ink,
    pub accent: Ink,
    pub on: Ink, // on the accent colour
}

/// A picture of this size, painted by `f`. None when that failed, which is told in the log.
pub fn draw(size: (f32, f32), scale: f32, f: impl FnOnce(&Pen) -> Result<()>) -> Option<Picture> {
    let (w, h) = ((size.0 * scale).round() as i32, (size.1 * scale).round() as i32);
    frame::paint(w, h, |dc| {
        let made = || -> Result<()> {
            unsafe {
                let d2: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                // small and seldom drawn: with the driver of the graphics card it took five times as long, and lost handles each time
                let rt = d2.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96. * scale, dpiY: 96. * scale, ..Default::default() })?;
                rt.BindDC(dc, &RECT { left: 0, top: 0, right: w, bottom: h })?;
                rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); // the colours of the other kind need to know what is behind
                let pen = Pen { d2, rt, dw: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
                pen.rt.BeginDraw();
                pen.rt.Clear(Some(&D2D1_COLOR_F::default()));
                let drawn = f(&pen);
                pen.rt.EndDraw(None, None).and(drawn)
            }
        };
        made().map_err(|e| log!("ERROR nothing drawn on the glass: {e}")).is_ok()
    })
}

/// Words over several lines, as wide as there is room.
pub struct Block {
    layout: IDWriteTextLayout,
    pub size: (f32, f32),
    pub end: Area, // where the next letter goes
}

pub fn block(text: &str, size: f32, room: f32) -> Result<Block> {
    unsafe {
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let (font, lang) = words::font();
        let t = dw.CreateTextFormat(font, None, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, lang)?;
        let text: Vec<u16> = text.encode_utf16().collect();
        let layout = dw.CreateTextLayout(&text, &t, room, 100_000.)?;
        let (mut m, mut h, mut x, mut y) = (Default::default(), Default::default(), 0., 0.);
        layout.GetMetrics(&mut m)?;
        layout.HitTestTextPosition(text.len() as u32, false, &mut x, &mut y, &mut h)?;
        Ok(Block { layout, size: (m.widthIncludingTrailingWhitespace, m.height), end: [x, y, x + 2., y + h.height] })
    }
}

fn shape([l, t, r, b]: Area, by: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left: l + by, top: t + by, right: r - by, bottom: b - by }, radiusX: radius - by, radiusY: radius - by }
}

impl Pen {
    fn format(&self, font: PCWSTR, bold: bool, size: f32, to: Side) -> Result<Letters> {
        unsafe {
            let t = self.dw.CreateTextFormat(font, None, if bold { DWRITE_FONT_WEIGHT_SEMI_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL }, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, words::font().1)?;
            t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            t.SetTextAlignment(match to { Side::Start => DWRITE_TEXT_ALIGNMENT_LEADING, Side::Middle => DWRITE_TEXT_ALIGNMENT_CENTER, Side::End => DWRITE_TEXT_ALIGNMENT_TRAILING })?;
            t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            let dots = self.dw.CreateEllipsisTrimmingSign(&t)?;
            t.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            Ok(t)
        }
    }

    /// In the font of the language that is spoken.
    pub fn letters(&self, bold: bool, size: f32, to: Side) -> Result<Letters> {
        self.format(words::font().0, bold, size, to)
    }

    /// Numbers that change: in this font all of them are as wide as each other.
    pub fn numbers(&self, size: f32, to: Side) -> Result<Letters> {
        self.format(w!("Segoe UI"), true, size, to)
    }

    /// In the font of Windows for signs.
    pub fn signs(&self, size: f32, to: Side) -> Result<Letters> {
        self.format(w!("Segoe Fluent Icons"), false, size, to)
    }

    pub fn ink(&self, [r, g, b]: [f32; 3], a: f32) -> Result<Ink> {
        unsafe { self.rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: r / 255., g: g / 255., b: b / 255., a }, None) }
    }

    /// The same colour, less of it.
    pub fn faint(&self, ink: &Ink, a: f32) -> Result<Ink> {
        unsafe { self.rt.CreateSolidColorBrush(&D2D1_COLOR_F { a, ..ink.GetColor() }, None) }
    }

    pub fn inks(&self, light: bool, accent: [f32; 3]) -> Result<Inks> {
        let white = |a: f32| self.ink([255.; 3], a);
        let [plate, rim, edge] = if light { [0.5, 0.55, 0.75] } else { [0.07, 0.09, 0.2] };
        let (text, dim) = if light { ([26., 28., 31.], [74., 80., 88.]) } else { ([245., 246., 248.], [190., 196., 204.]) };
        // whichever can be read better on it
        let bright = 0.3 * accent[0] + 0.59 * accent[1] + 0.11 * accent[2] > 140.;
        Ok(Inks { plate: white(plate)?, rim: white(rim)?, edge: white(edge)?, text: self.ink(text, 1.)?, dim: self.ink(dim, 1.)?, accent: self.ink(accent, 1.)?, on: self.ink(if bright { [20.; 3] } else { [255.; 3] }, 1.)? })
    }

    pub fn say(&self, s: &str, t: &Letters, [l, y, r, b]: Area, ink: &Ink) {
        unsafe { self.rt.DrawText(&s.encode_utf16().collect::<Vec<_>>(), t, &D2D_RECT_F { left: l, top: y, right: r, bottom: b }, ink, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL) }
    }

    pub fn lay(&self, b: &Block, (x, y): (f32, f32), ink: &Ink) {
        unsafe { self.rt.DrawTextLayout(Vector2 { X: x, Y: y }, &b.layout, ink, D2D1_DRAW_TEXT_OPTIONS_NONE) }
    }

    pub fn sign(&self, c: char, t: &Letters, at: Area, ink: &Ink) {
        self.say(c.encode_utf8(&mut [0; 4]), t, at, ink);
    }

    pub fn fill(&self, at: Area, radius: f32, ink: &Ink) {
        unsafe { self.rt.FillRoundedRectangle(&shape(at, 0., radius), ink) }
    }

    /// A line just inside the edge.
    pub fn frame(&self, at: Area, radius: f32, wide: f32, ink: &Ink) {
        unsafe { self.rt.DrawRoundedRectangle(&shape(at, wide / 2., radius), ink, wide, None) }
    }

    /// A groove, filled up to a share.
    pub fn groove(&self, at: Area, share: f32, below: &Ink, ink: &Ink) {
        let (high, wide) = (at[3] - at[1], at[2] - at[0]);
        self.fill(at, high / 2., below);
        if share > 0. {
            self.fill([at[0], at[1], at[0] + (wide * share.min(1.)).max(high), at[3]], high / 2., ink);
        }
    }

    /// A ring around a place, of which only a share is there, from the top on to the right.
    pub fn ring(&self, (x, y): (f32, f32), radius: f32, wide: f32, share: f32, ink: &Ink) -> Result<()> {
        unsafe {
            if share >= 0.999 {
                self.rt.DrawEllipse(&D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: radius, radiusY: radius }, ink, wide, None);
            } else if share > 0. {
                let (path, turn) = (self.d2.CreatePathGeometry()?, share * std::f32::consts::TAU);
                let sink = path.Open()?;
                sink.BeginFigure(Vector2 { X: x, Y: y - radius }, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT { point: Vector2 { X: x + radius * turn.sin(), Y: y - radius * turn.cos() }, size: D2D_SIZE_F { width: radius, height: radius }, rotationAngle: 0., sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE, arcSize: if share > 0.5 { D2D1_ARC_SIZE_LARGE } else { D2D1_ARC_SIZE_SMALL } });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let round = self.d2.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, ..Default::default() }, None)?;
                self.rt.DrawGeometry(&path, ink, wide, &round);
            }
            Ok(())
        }
    }

    fn path(&self, points: &[(f32, f32)]) -> Result<ID2D1PathGeometry> {
        unsafe {
            let path = self.d2.CreatePathGeometry()?;
            let sink = path.Open()?;
            let to: Vec<_> = points.iter().map(|(x, y)| Vector2 { X: *x, Y: *y }).collect();
            sink.BeginFigure(to[0], D2D1_FIGURE_BEGIN_FILLED);
            sink.AddLines(&to[1..]);
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            Ok(path)
        }
    }

    /// What lies within these points.
    pub fn area(&self, points: &[(f32, f32)], ink: &Ink) -> Result<()> {
        unsafe { self.rt.FillGeometry(&self.path(points)?, ink, None) };
        Ok(())
    }

    /// A line through these points.
    pub fn line(&self, points: &[(f32, f32)], wide: f32, ink: &Ink) -> Result<()> {
        unsafe {
            let path = self.d2.CreatePathGeometry()?;
            let sink = path.Open()?;
            let to: Vec<_> = points.iter().map(|(x, y)| Vector2 { X: *x, Y: *y }).collect();
            sink.BeginFigure(to[0], D2D1_FIGURE_BEGIN_HOLLOW);
            sink.AddLines(&to[1..]);
            sink.EndFigure(D2D1_FIGURE_END_OPEN);
            sink.Close()?;
            let round = self.d2.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, ..Default::default() }, None)?;
            self.rt.DrawGeometry(&path, ink, wide, &round);
            Ok(())
        }
    }

    /// The same in a colour that is gone at the right end.
    pub fn fade(&self, points: &[(f32, f32)], (from, to): (f32, f32), [r, g, b]: [f32; 3]) -> Result<()> {
        unsafe {
            let stop = |position: f32, a: f32| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: r / 255., g: g / 255., b: b / 255., a } };
            let stops = self.rt.CreateGradientStopCollection(&[stop(0., 0.95), stop(1., 0.)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: from, Y: 0. }, endPoint: Vector2 { X: to, Y: 0. } };
            self.rt.FillGeometry(&self.path(points)?, &self.rt.CreateLinearGradientBrush(&line, None, &stops)?, None);
            Ok(())
        }
    }

    /// A piece with round corners that goes from one colour at the top to another one below.
    pub fn dusk(&self, at: Area, radius: f32, top: [f32; 3], low: [f32; 3]) -> Result<()> {
        unsafe {
            let stop = |position: f32, [r, g, b]: [f32; 3]| D2D1_GRADIENT_STOP { position, color: D2D1_COLOR_F { r: r / 255., g: g / 255., b: b / 255., a: 1. } };
            let stops = self.rt.CreateGradientStopCollection(&[stop(0., top), stop(0.8, low)], D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let line = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: 0., Y: at[1] }, endPoint: Vector2 { X: 0., Y: at[3] } };
            self.rt.FillRoundedRectangle(&shape(at, 0., radius), &self.rt.CreateLinearGradientBrush(&line, None, &stops)?);
            Ok(())
        }
    }

    /// A picture with round corners.
    pub fn image(&self, i: &Image, at: Area, radius: f32) -> Result<()> {
        unsafe {
            let n = i.size as u32;
            let what = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
            let b = self.rt.CreateBitmap(D2D_SIZE_U { width: n, height: n }, Some(i.px.as_ptr() as _), n * 4, &what)?;
            let k = (at[2] - at[0]) / n as f32;
            let brush = self.rt.CreateBitmapBrush(&b, None, Some(&D2D1_BRUSH_PROPERTIES { opacity: 1., transform: Matrix3x2 { M11: k, M12: 0., M21: 0., M22: k, M31: at[0], M32: at[1] } }))?;
            self.rt.FillRoundedRectangle(&shape(at, 0., radius), &brush);
            Ok(())
        }
    }

    /// A picture of any shape that fills `at`, with round corners.
    pub fn photo(&self, i: &Picture, at: Area, radius: f32) -> Result<()> {
        unsafe {
            let what = D2D1_BITMAP_PROPERTIES { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: 96., dpiY: 96. };
            let b = self.rt.CreateBitmap(D2D_SIZE_U { width: i.w as u32, height: i.h as u32 }, Some(i.px.as_ptr() as _), i.w as u32 * 4, &what)?;
            let to = Matrix3x2 { M11: (at[2] - at[0]) / i.w as f32, M12: 0., M21: 0., M22: (at[3] - at[1]) / i.h as f32, M31: at[0], M32: at[1] };
            let brush = self.rt.CreateBitmapBrush(&b, None, Some(&D2D1_BRUSH_PROPERTIES { opacity: 1., transform: to }))?;
            self.rt.FillRoundedRectangle(&shape(at, 0., radius), &brush);
            Ok(())
        }
    }
}
