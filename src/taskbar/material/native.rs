//! The material of Windows. There is nothing to be drawn, but where a layout wants no frames beside the apps: they are drawn by Windows,
//! together with what is in them. To take one away the desktop is shown in its place, live, by the same means as the small pictures of windows:
//! so it is right with every wallpaper, also one that changes or moves. What the frame shows is drawn once more on that (`content`). Clicks go
//! through to Windows.
//!
//! The system puts such a picture above whatever else is in a window, so it is in one of its own, right below that with everything we draw.
use crate::canvas::{Canvas, Look, Sheet, is_above, soft};
use crate::{native, taskbar::layout::APPS};
use windows::UI::{Color, Composition::SpriteVisual};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

/// What lies over the frames.
pub struct Cover {
    sheet: Sheet,
    hwnd: HWND,
    grounds: [SpriteVisual; 3], // the colour of a desktop without a picture: Windows may have nothing in its window then
    plain: Option<[u8; 3]>, // that colour: blue, green, red
    ours: HWND, // the window above it
    shown: bool, // unless everything is hidden
    at: Option<RECT>, // where it is on the screen, while there is something in it
    parts: [Option<isize>; 3],
    now: [Option<(RECT, RECT, u8)>; 3], // where in the window, what of the desktop, and how much is seen
    pub fails: bool, // the system does not do it: the frames have to stay
}

impl Cover {
    pub fn new(cv: &Canvas, ours: HWND) -> Result<Self> {
        let sheet = Sheet::beside(cv.clone(), w!("TaskbarLabDesktop"), native::hwnd())?;
        let one = || -> Result<_> {
            let v = cv.c.CreateSpriteVisual()?;
            sheet.root.Children()?.InsertAtTop(&v)?;
            Ok(v)
        };
        let grounds = [one()?, one()?, one()?];
        Ok(Self { hwnd: sheet.hwnd, sheet, grounds, plain: None, ours, shown: false, at: None, parts: [None; 3], now: [None; 3], fails: false })
    }

    /// There is another desktop, of one colour or not.
    pub fn plain(&mut self, c: Option<[u8; 3]>) -> Result<()> {
        if self.plain != c {
            self.plain = c;
            for v in &self.grounds {
                match c {
                    Some([b, g, r]) => v.SetBrush(&self.sheet.cv.c.CreateColorBrushWithColor(Color { A: 255, R: r, G: g, B: b })?)?,
                    None => v.SetBrush(None)?,
                }
            }
        }
        Ok(())
    }

    /// The pieces as they are now, and how much is seen of the frame of each. `wanted`: there may be something to be covered.
    pub fn show(&mut self, slots: [RECT; 3], sides: [f32; 3], wanted: bool, look: &Look) -> Result<()> {
        let mut to = [None; 3];
        let desk = if wanted && self.shown && !self.fails { unsafe { FindWindowW(w!("Progman"), None) }.ok() } else { None };
        let mut from = RECT::default();
        if desk.is_some_and(|d| unsafe { GetWindowRect(d, &mut from) }.is_ok()) {
            // a little more, for the line around it
            let more = (3. * look.scale).ceil() as i32;
            let (w, h) = (look.at.right - look.at.left, look.at.bottom - look.at.top);
            for k in (0..3).filter(|k| *k != APPS) {
                let (r, seen) = (slots[k], (255. * (1. - soft(sides[k]))).round() as u8);
                if r.right > r.left && seen > 0 {
                    let r = RECT { left: (r.left - more).max(0), top: (r.top - more).max(0), right: (r.right + more).min(w), bottom: (r.bottom + more).min(h) };
                    to[k] = Some((r, there(r, look.at, from), seen));
                }
            }
        }
        let at = to.iter().any(Option::is_some).then_some(look.at);
        if let Some(desk) = desk {
            for k in 0..3 {
                if let Some((r, of, seen)) = to[k].filter(|_| self.now[k] != to[k]) {
                    let p = DWM_THUMBNAIL_PROPERTIES { dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_RECTSOURCE | DWM_TNP_OPACITY | DWM_TNP_VISIBLE, rcDestination: r, rcSource: of, opacity: seen, fVisible: true.into(), ..Default::default() };
                    let done = self.part(k, desk).and_then(|t| unsafe { DwmUpdateThumbnailProperties(t, &p) });
                    if let Err(e) = done {
                        log!("ERROR the desktop cannot be shown: {e}");
                        self.fails = true;
                    }
                }
            }
        }
        if self.at != at {
            self.at = at;
            let _ = unsafe {
                match at {
                    Some(r) => SetWindowPos(self.hwnd, Some(self.ours), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW),
                    None => ShowWindow(self.hwnd, SW_HIDE).ok().or(Ok(())),
                }
            };
        }
        for k in (0..3).filter(|k| self.now[*k] != to[*k]) {
            let (r, _, seen) = to[k].unwrap_or_default();
            self.grounds[k].SetOffset(Vector3 { X: r.left as f32, Y: r.top as f32, Z: 0. })?;
            self.grounds[k].SetSize(Vector2 { X: (r.right - r.left) as f32, Y: (r.bottom - r.top) as f32 })?;
            self.grounds[k].SetOpacity(seen as f32 / 255.)?;
        }
        (0..3).filter(|k| to[*k].is_none()).for_each(|k| self.uncover(k));
        self.now = to;
        Ok(())
    }

    /// What is covered: where in the bar, and how much of the desktop is seen there.
    pub fn parts(&self) -> [Option<(RECT, u8)>; 3] {
        self.now.map(|n| n.map(|(r, _, seen)| (r, seen)))
    }

    fn part(&mut self, k: usize, desk: HWND) -> Result<isize> {
        if self.parts[k].is_none() {
            self.parts[k] = Some(unsafe { DwmRegisterThumbnail(self.hwnd, desk) }?);
        }
        Ok(self.parts[k].unwrap_or_default())
    }

    fn uncover(&mut self, k: usize) {
        if let Some(t) = self.parts[k].take() {
            let _ = unsafe { DwmUnregisterThumbnail(t) };
        }
    }

    /// Shows or hides everything. What there is to be seen comes with the next step.
    pub fn visible(&mut self, on: bool) {
        self.shown = on;
        if !on {
            (0..3).for_each(|k| self.uncover(k));
            (self.at, self.now) = (None, [None; 3]);
            let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        }
    }

    /// Between the taskbar and what we draw.
    pub fn raise(&self, bar: HWND) {
        if self.at.is_some() && !(is_above(self.ours, self.hwnd) && is_above(self.hwnd, bar)) {
            let _ = unsafe { SetWindowPos(self.hwnd, Some(self.ours), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER | SWP_NOSENDCHANGING) };
        }
    }
}

/// Where a part of the taskbar lies in the window of the desktop, which spans all screens.
fn there(r: RECT, bar: RECT, desk: RECT) -> RECT {
    let (x, y) = (bar.left - desk.left, bar.top - desk.top);
    RECT { left: r.left + x, top: r.top + y, right: r.right + x, bottom: r.bottom + y }
}

impl Drop for Cover {
    fn drop(&mut self) {
        self.visible(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_desktop_begins_at_the_leftmost_screen_and_not_at_ours() {
        let r = there(RECT { left: 10, top: 4, right: 300, bottom: 68 }, RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, RECT { left: -1920, top: -200, right: 2560, bottom: 1440 });
        assert_eq!((r.left, r.top, r.right, r.bottom), (1930, 1572, 2220, 1636));
    }
}
