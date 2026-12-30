//! What reads the words of a picture reads them from the screen, so one that was taken before is laid there for that moment, as large as it
//! was. Nothing can be done with it.
use super::{parts::{Sheet, Shot}, read, select::screens};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

const CLASS: PCWSTR = w!("taskbar_lab_still");

thread_local! { static OPEN: RefCell<Option<(HWND, Sheet)>> = const { RefCell::new(None) }; }

/// In the middle of the first screen that has room for all of it, else as large as the first one.
fn place((w, h): (i32, i32), screens: &[RECT]) -> Option<RECT> {
    let size = |r: &RECT| (r.right - r.left, r.bottom - r.top);
    let on = screens.iter().find(|r| w <= size(r).0 && h <= size(r).1).or(screens.first())?;
    let (sw, sh) = size(on);
    let k = (sw as f32 / w as f32).min(sh as f32 / h as f32).min(1.);
    let (w, h) = (((w as f32 * k) as i32).max(1), ((h as f32 * k) as i32).max(1));
    let (left, top) = (on.left + (sw - w) / 2, on.top + (sh - h) / 2);
    Some(RECT { left, top, right: left + w, bottom: top + h })
}

/// Shows it, has it read, and takes it away again.
pub fn read(shot: Shot) -> Result<()> {
    close();
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let mut all: Vec<RECT> = screens().into_iter().map(|s| s.0).collect();
        all.sort_by_key(|r| !super::choice::inside(r, (p.x, p.y))); // where the user is looking
        let r = place((shot.w, shot.h), &all).ok_or_else(|| Error::from(E_FAIL))?;
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_still), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() });
        let sheet = Sheet::of(&shot)?;
        // as with the frozen screen: what the taskbar owns stays above it
        let made = |owner| CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, CLASS, w!("taskbar-lab"), WS_POPUP, r.left, r.top, r.right - r.left, r.bottom - r.top, owner, None, Some(inst.into()), None);
        let hwnd = made(FindWindowW(w!("Shell_TrayWnd"), None).ok()).or_else(|_| made(None))?;
        let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _)));
        OPEN.set(Some((hwnd, sheet)));
        SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW)?;
        let _ = UpdateWindow(hwnd);
        read::read(r, shot, Some(hwnd));
    }
    Ok(())
}

pub fn close() {
    if let Some((h, _)) = OPEN.take() {
        let _ = unsafe { DestroyWindow(h) };
    }
}

extern "system" fn on_still(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => unsafe {
            let (mut p, mut r) = (PAINTSTRUCT::default(), RECT::default());
            let dc = BeginPaint(h, &mut p);
            let _ = GetClientRect(h, &mut r);
            OPEN.with(|o| if let Ok(o) = o.try_borrow() && let Some((_, s)) = o.as_ref() {
                SetStretchBltMode(dc, HALFTONE);
                let _ = StretchBlt(dc, 0, 0, r.right, r.bottom, Some(s.dc), 0, 0, s.w, s.h, SRCCOPY);
            });
            let _ = EndPaint(h, &p);
        },
        WM_CLOSE => close(),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_lies_on_one_screen_as_large_as_it_was() {
        let (small, large) = (RECT { left: -1280, top: 0, right: 0, bottom: 720 }, RECT { left: 0, top: 0, right: 2560, bottom: 1440 });
        assert_eq!(place((400, 200), &[small, large]), Some(RECT { left: -840, top: 260, right: -440, bottom: 460 }));
        assert_eq!(place((2560, 1440), &[small, large]), Some(large));
        let r = place((3840, 1440), &[large]).unwrap();
        assert_eq!((r.left, r.right, r.bottom - r.top), (0, 2560, 960), "from two screens");
        assert_eq!(place((1, 1), &[]), None);
    }
}
