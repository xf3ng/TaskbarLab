//! What the window is painted with: colours, letters, and a few strokes.
use crate::{light, settings::words};
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::*;
use windows_numerics::{Matrix3x2, Vector2};

pub type Ink = ID2D1SolidColorBrush;

pub struct Art {
    pub to: ID2D1HwndRenderTarget,
    factory: ID2D1Factory,
    made: (bool, usize), // light, and the language
    pub light: bool,
    pub bold: IDWriteTextFormat,
    pub body: IDWriteTextFormat,
    pub name: IDWriteTextFormat,
    pub small: IDWriteTextFormat,
    pub sky: ID2D1LinearGradientBrush, // behind the little taskbar: without it one kind of glass could not be told from another
    pub text: Ink,
    pub dim: Ink,
    pub window: Ink,
    pub card: Ink,
    pub line: Ink,
    pub shape: Ink, // what is not chosen
    pub accent: Ink,
    pub on: Ink, // what is written on that
    pub red: Ink,
    pub white: Ink,
    pub black: Ink,
    pub native: Ink,
    pub glass: Ink,
    pub sun: Ink,
    pub gold: Ink,
    pub petal: Ink,
    pub apps: Vec<Ink>,
}

pub fn rect(l: f32, t: f32, r: f32, b: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: l, top: t, right: r, bottom: b }
}

/// That much larger at every side.
pub fn more(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    rect(r.left - by, r.top - by, r.right + by, r.bottom + by)
}

pub fn tone(v: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F { r: (v >> 16 & 255) as f32 / 255., g: (v >> 8 & 255) as f32 / 255., b: (v & 255) as f32 / 255., a: 1. }
}

/// The ground of the window, in the light mode and in the dark one.
pub const GROUND: [u32; 2] = [0xf6f7f9, 0x1f2126];

impl Art {
    /// Whether it is still right for the colours and the language there are.
    pub fn fits(&self) -> bool {
        self.made == (light::apps(), words::now())
    }

    pub fn new(h: HWND) -> Result<Self> {
        let light = light::apps();
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let mut r = RECT::default();
            GetClientRect(h, &mut r)?;
            let to = factory.CreateHwndRenderTarget(
                // without the graphics card, whose driver takes a lot of memory for such a small window
                &D2D1_RENDER_TARGET_PROPERTIES { r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE, dpiX: 96., dpiY: 96., ..Default::default() },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: h, pixelSize: D2D_SIZE_U { width: r.right.max(1) as u32, height: r.bottom.max(1) as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY | D2D1_PRESENT_OPTIONS_RETAIN_CONTENTS },
            )?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let (font, locale) = words::font();
            let format = |size: f32, weight| -> Result<IDWriteTextFormat> {
                let f = dw.CreateTextFormat(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale)?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(f)
            };
            let ink = |l: u32, d: u32| to.CreateSolidColorBrush(&tone(if light { l } else { d }), None);
            let sky = (if light { [0xa9c8ea, 0xd3c0de, 0xf3cfae] } else { [0x35507a, 0x7a5a86, 0xc07a5c] }).map(tone);
            let stops = to.CreateGradientStopCollection(&[0., 0.55, 1.].into_iter().zip(sky).map(|(position, color)| D2D1_GRADIENT_STOP { position, color }).collect::<Vec<_>>(), D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            Ok(Self {
                made: (light, words::now()),
                light,
                bold: format(16., DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
                body: format(14., DWRITE_FONT_WEIGHT_NORMAL)?,
                name: format(13., DWRITE_FONT_WEIGHT_NORMAL)?,
                small: format(12., DWRITE_FONT_WEIGHT_NORMAL)?,
                sky: to.CreateLinearGradientBrush(&D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { X: 20., Y: 0. }, endPoint: Vector2 { X: 380., Y: 70. } }, None, &stops)?,
                text: ink(0x1b1c1f, 0xf3f4f6)?,
                dim: ink(0x626872, 0x9aa0aa)?,
                window: ink(GROUND[0], GROUND[1])?,
                card: ink(0xffffff, 0x2a2d33)?,
                line: ink(0xe1e4e9, 0x383c44)?,
                shape: ink(0xb4bac4, 0x5b616c)?,
                accent: ink(0x0067c0, 0x4cc2ff)?,
                on: ink(0xffffff, 0x0b1a24)?,
                red: ink(0xb3261e, 0xff9d94)?,
                white: ink(0xffffff, 0xffffff)?,
                black: ink(0x000000, 0x000000)?,
                native: ink(0xedf1f6, 0x20242b)?,
                glass: ink(0xffffff, 0x20242c)?,
                sun: ink(0xffb52e, 0xffb52e)?,
                gold: ink(0xd9a441, 0xe8bd62)?,
                petal: ink(0xff9dba, 0xffb3c9)?,
                apps: [0x4aa8f5, 0xffc53d, 0x36b58a, 0x8b74ea, 0xf2776b].into_iter().map(|c| ink(c, c)).collect::<Result<_>>()?,
                factory,
                to,
            })
        }
    }

    /// The window has another size.
    pub fn resize(&self, w: u32, h: u32) -> Result<()> {
        unsafe { self.to.Resize(&D2D_SIZE_U { width: w.max(1), height: h.max(1) }) }
    }

    pub fn fill(&self, r: D2D_RECT_F, round: f32, b: &Ink, much: f32) {
        if much <= 0.004 || r.right <= r.left || r.bottom <= r.top {
            return;
        }
        unsafe {
            b.SetOpacity(much.min(1.));
            self.to.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }, b);
            b.SetOpacity(1.);
        }
    }

    /// A line around something, inside its edge.
    pub fn frame(&self, r: D2D_RECT_F, round: f32, wide: f32, b: &Ink, much: f32) {
        if much <= 0.004 || r.right - r.left <= wide {
            return;
        }
        unsafe {
            b.SetOpacity(much.min(1.));
            let round = (round - wide / 2.).max(0.);
            self.to.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: more(r, -wide / 2.), radiusX: round, radiusY: round }, b, wide, None);
            b.SetOpacity(1.);
        }
    }

    pub fn disc(&self, x: f32, y: f32, r: f32, b: &Ink, much: f32) {
        self.fill(rect(x - r, y - r, x + r, y + r), r, b, much);
    }

    /// A brush in a colour that is not one of the window, each 0 to 1.
    pub fn own(&self, [r, g, b]: [f32; 3]) -> Option<Ink> {
        unsafe { self.to.CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a: 1. }, None) }.ok()
    }

    pub fn write(&self, s: &str, f: &IDWriteTextFormat, middle: bool, r: D2D_RECT_F, b: &Ink) {
        unsafe {
            let _ = f.SetTextAlignment(if middle { DWRITE_TEXT_ALIGNMENT_CENTER } else { DWRITE_TEXT_ALIGNMENT_LEADING });
            self.to.DrawText(&s.encode_utf16().collect::<Vec<_>>(), f, &r, b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
    }

    /// Draws only inside a place with round corners.
    pub fn inside(&self, r: D2D_RECT_F, round: f32, draw: impl FnOnce()) {
        unsafe {
            let Ok(shape) = self.factory.CreateRoundedRectangleGeometry(&D2D1_ROUNDED_RECT { rect: r, radiusX: round, radiusY: round }) else { return };
            let mut p = D2D1_LAYER_PARAMETERS {
                contentBounds: r,
                geometricMask: ManuallyDrop::new(shape.cast().ok()),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2::identity(),
                opacity: 1.,
                opacityBrush: ManuallyDrop::new(None),
                layerOptions: D2D1_LAYER_OPTIONS_NONE,
            };
            self.to.PushLayer(&p, None);
            draw();
            self.to.PopLayer();
            ManuallyDrop::drop(&mut p.geometricMask);
        }
    }

    pub fn clip(&self, r: D2D_RECT_F, draw: impl FnOnce()) {
        unsafe {
            self.to.PushAxisAlignedClip(&r, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            draw();
            self.to.PopAxisAlignedClip();
        }
    }

    pub fn rule(&self, from: f32, to: f32, y: f32) {
        unsafe { self.to.DrawLine(Vector2 { X: from, Y: y }, Vector2 { X: to, Y: y }, &self.line, 1., None) };
    }
}
