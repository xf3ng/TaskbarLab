//! What lies on the frozen screen and on the pictures that stay, and the tools to paint both.
use crate::{frame::Picture, light, pen::{self, Pen, Side}, settings::words::{T, wide}};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;
use windows::core::*;

/// A picture nothing can be seen through.
pub type Shot = Picture;

/// Pixels Windows can paint with.
pub struct Sheet {
    pub dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl Sheet {
    pub fn new(w: i32, h: i32) -> Result<Self> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut i = BITMAPINFO::default();
            i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &i, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bmp) => Ok(Self { dc, bmp, old: SelectObject(dc, bmp.into()), bits: bits as _, w, h }),
                Err(e) => {
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }

    pub fn of(p: &Picture) -> Result<Self> {
        let mut s = Self::new(p.w, p.h)?;
        s.px().copy_from_slice(&p.px);
        Ok(s)
    }

    pub fn px(&mut self) -> &mut [u8] {
        unsafe {
            let _ = GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize)
        }
    }

    /// Puts a part of another one at the same place.
    pub fn take(&self, from: &Sheet, r: &RECT) {
        let _ = unsafe { BitBlt(self.dc, r.left, r.top, r.right - r.left, r.bottom - r.top, Some(from.dc), r.left, r.top, SRCCOPY) };
    }

    /// Lays a picture on it that can be seen through.
    pub fn lay(&self, p: &Picture, x: i32, y: i32) {
        let how = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8, ..Default::default() };
        if let Ok(s) = Sheet::of(p) {
            let _ = unsafe { AlphaBlend(self.dc, x, y, p.w, p.h, s.dc, 0, 0, p.w, p.h, how) };
        }
    }

    pub fn fill(&self, r: &RECT, [red, green, blue]: [f32; 3]) {
        unsafe {
            let brush = CreateSolidBrush(COLORREF(red as u32 | (green as u32) << 8 | (blue as u32) << 16));
            FillRect(self.dc, r, brush);
            let _ = DeleteObject(brush.into());
        }
    }

    /// A line around `r`, just outside of it.
    pub fn frame(&self, r: &RECT, wide: i32, [red, green, blue]: [f32; 3]) {
        let o = RECT { left: r.left - wide, top: r.top - wide, right: r.right + wide, bottom: r.bottom + wide };
        unsafe {
            let brush = CreateSolidBrush(COLORREF(red as u32 | (green as u32) << 8 | (blue as u32) << 16));
            for s in [RECT { bottom: r.top, ..o }, RECT { top: r.bottom, ..o }, RECT { right: r.left, ..o }, RECT { left: r.right, ..o }] {
                FillRect(self.dc, &s, brush);
            }
            let _ = DeleteObject(brush.into());
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

use windows::Win32::Foundation::COLORREF;

/// The colour of whatever is chosen or meant.
pub const MARK: [f32; 3] = [47., 143., 240.];

/// A few words on something dark: they can be read over anything.
pub fn chip(text: &str, scale: f32) -> Option<Picture> {
    let w = (wide(text, 12.) + 22.).min(420.);
    pen::draw((w, 24.), scale, |p| {
        p.fill([0., 0., w, 24.], 6., &p.ink([27., 28., 31.], 0.88)?);
        p.say(text, &p.letters(false, 12., Side::Middle)?, [6., 0., w - 6., 24.], &p.ink([255.; 3], 1.)?);
        Ok(())
    })
}

pub fn knob(scale: f32) -> Option<Picture> {
    pen::draw((12., 12.), scale, |p| {
        p.fill([0., 0., 12., 12.], 6., &p.ink(MARK, 1.)?);
        p.fill([2., 2., 10., 10.], 4., &p.ink([255.; 3], 1.)?);
        Ok(())
    })
}

/// The button that closes a picture. `hot`: the pointer is on it.
pub const CROSS: f32 = 28.;
pub fn cross(scale: f32, hot: bool) -> Option<Picture> {
    pen::draw((CROSS, CROSS), scale, |p| {
        p.fill([0., 0., CROSS, CROSS], CROSS / 2., &if hot { p.ink([196., 43., 28.], 1.)? } else { p.ink([27., 28., 31.], 0.82)? });
        p.sign('\u{E711}', &p.signs(11., Side::Middle)?, [0., 0., CROSS, CROSS], &p.ink([255.; 3], 1.)?);
        Ok(())
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tool {
    Copy,
    Pin,
    Read,
    Mark, // opens the second row, or shuts it
    Save,
    Leave,
}
const TOOLS: [(Tool, char, T); 6] = [
    (Tool::Copy, '\u{E8C8}', T("复制", "複製", "Copy")),
    (Tool::Pin, '\u{E718}', T("贴图", "貼圖", "Pin")),
    (Tool::Read, '\u{E8D2}', T("取字", "取字", "Text")),
    (Tool::Mark, '\u{E70F}', T("标注", "標註", "Draw")),
    (Tool::Save, '\u{E74E}', T("另存", "另存", "Save")),
    (Tool::Leave, '\u{E711}', T("取消", "取消", "Cancel")),
];
pub const HIGH: f32 = 44.;

/// Those there are. `reads`: Windows can read the words in a picture.
pub fn offered(reads: bool) -> impl Iterator<Item = &'static (Tool, char, T)> {
    TOOLS.iter().filter(move |t| reads || t.0 != Tool::Read)
}

/// Where each of them is, and how wide the row is, in logical pixels.
pub fn tools(reads: bool) -> (Vec<[f32; 4]>, f32) {
    let mut x = 5.;
    let all = offered(reads).map(|(t, _, name)| {
        if *t == Tool::Leave {
            x += 9.; // a line before it
        }
        let l = x;
        x += wide(name.say(), 13.) + 44.;
        let r = x;
        x += 2.;
        [l, 5., r, HIGH - 5.]
    }).collect();
    (all, x + 3.)
}

/// `marks`: the second row is open.
pub fn row(scale: f32, hot: Option<Tool>, reads: bool, marks: bool) -> Option<Picture> {
    let (at, w) = tools(reads);
    let pale = light::apps();
    pen::draw((w, HIGH), scale, |p| {
        let i = p.inks(pale, light::accent(pale))?;
        let line = p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.14)?;
        p.fill([0., 0., w, HIGH], 10., &p.ink(if pale { [247., 248., 250.] } else { [43., 47., 55.] }, 1.)?);
        p.frame([0., 0., w, HIGH], 10., 1., &line);
        for ((t, sign, name), at) in offered(reads).zip(at) {
            let ink = if *t == Tool::Copy { &i.on } else { &i.text };
            if *t == Tool::Copy {
                p.fill(at, 7., &i.accent);
            }
            if *t == Tool::Mark && marks {
                p.fill(at, 7., &p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.12)?);
            }
            if *t == Tool::Leave {
                p.fill([at[0] - 6., 12., at[0] - 5., HIGH - 12.], 0., &line);
            }
            if hot == Some(*t) {
                p.fill(at, 7., &p.ink(if *t == Tool::Copy || !pale { [255.; 3] } else { [0.; 3] }, 0.1)?);
            }
            write(p, *sign, name.say(), at, ink)?;
        }
        Ok(())
    })
}

/// A sign and a word, both in the middle of a button.
pub fn write(p: &Pen, sign: char, word: &str, at: pen::Area, ink: &pen::Ink) -> Result<()> {
    let l = (at[0] + at[2] - wide(word, 13.) - 22.) / 2.;
    p.sign(sign, &p.signs(15., Side::Middle)?, [l, at[1], l + 16., at[3]], ink);
    p.say(word, &p.letters(true, 13., Side::Start)?, [l + 22., at[1], at[2], at[3]], ink);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::words;

    #[test]
    fn the_tools_lie_side_by_side_in_every_language() {
        for lang in 1..4 {
            words::speak(lang);
            for reads in [true, false] {
                let (all, w) = tools(reads);
                assert!(all.windows(2).all(|p| p[0][2] < p[1][0]) && all.len() == 5 + reads as usize && all.last().unwrap()[2] < w && w < 560., "{w}");
                assert!(offered(reads).any(|t| t.0 == Tool::Read) == reads);
            }
            for p in [row(1.5, Some(Tool::Pin), true, true), row(1.5, Some(Tool::Read), false, false), chip("428 × 182", 1.5), knob(1.5), cross(1.5, true)] {
                let p = p.unwrap();
                assert!(p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])) && p.px.chunks_exact(4).any(|q| q[3] > 200));
            }
        }
        words::speak(1);
    }

    #[test]
    fn what_is_laid_on_a_sheet_is_seen_through() {
        let mut s = Sheet::new(4, 1).unwrap();
        s.px().fill(200);
        s.lay(&Picture { w: 1, h: 1, px: vec![50, 0, 0, 128] }, 2, 0);
        assert!(s.px()[4] == 200 && (149..=151).contains(&s.px()[8]) && (98..=101).contains(&s.px()[9]));
    }
}
