//! What is to be seen of the native taskbar: its empty parts are cut off with a window region, or all of it is made invisible. And how it
//! gets everything back.
use crate::bar::{self, here};
use crate::native::{bar_rect, hwnd, others, rest, screen};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::*;
use std::sync::atomic::AtomicU64;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

/// What is left of a taskbar that has hidden itself. The line keeps its whole length then: touching it anywhere brings the
/// taskbar back.
const LINE: i32 = 2;

fn region(parts: &[RECT], radius: i32) -> HRGN {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for r in parts {
            // a region has no soft edges: it ends a pixel earlier, below the smooth edge the overlay draws where a piece rests
            let i = if radius > 0 && radius == here().round.load(Relaxed) { 1 } else { 0 };
            let one = CreateRoundRectRgn(r.left + i, r.top + i, r.right + 1 - i, r.bottom + 1 - i, (radius - i) * 2, (radius - i) * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        all
    }
}

/// What is left of the taskbar: `parts`, and while it is hidden the line that brings it back.
fn shape(parts: &[RECT], radius: i32) -> HRGN {
    let all = region(parts, radius);
    if here().away.load(Relaxed) {
        let (r, m) = (rest(bar_rect()), screen());
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = if w >= h { (0, if r.top <= m.top { h - LINE } else { 0 }) } else { (if r.left <= m.left { w - LINE } else { 0 }, 0) };
        unsafe {
            let line = if w >= h { CreateRectRgn(0, y, w, y + LINE) } else { CreateRectRgn(x, 0, x + LINE, h) };
            CombineRgn(Some(all), Some(all), Some(line), RGN_OR);
            let _ = DeleteObject(line.into());
        }
    }
    all
}

/// When the taskbar was last cut and when it was last made visible or invisible, and how often its picture was taken: for the log, in case
/// Explorer loses something.
pub static CUT: AtomicU64 = AtomicU64::new(0);
pub static SEEN: AtomicU64 = AtomicU64::new(0);
pub static TAKEN: AtomicU64 = AtomicU64::new(0);

/// What was done to it lately.
pub fn lately() -> String {
    let ago = |a: &AtomicU64| match a.load(Relaxed) { 0 => "never".into(), t => format!("{} ms ago", crate::sense::now().saturating_sub(t)) };
    format!("cut {}, shown or hidden {}, {} pictures so far", ago(&CUT), ago(&SEEN), TAKEN.load(Relaxed))
}

/// Cuts the taskbar down to `parts`. The system owns the region afterwards.
pub fn clip(parts: &[RECT], radius: i32) -> bool {
    CUT.store(crate::sense::now(), Relaxed);
    hwnd().is_some_and(|b| unsafe { SetWindowRgn(b, Some(shape(parts, radius)), true) != 0 })
}

/// The same without waiting: Explorer has to agree, and that takes long while it is busy with a window that opens. Only
/// the latest shape counts. Gives it a number.
pub fn clip_soon(parts: Vec<RECT>, radius: i32) -> u64 {
    let b = here();
    let n = b.asked.fetch_add(1, Relaxed) + 1;
    b.worker.call_once(|| {
        bar::spawn(move || loop {
            let mut w = b.wanted.lock().unwrap();
            while w.is_none() {
                w = b.call.wait(w).unwrap();
            }
            let (n, parts, radius) = w.take().unwrap();
            let _busy = b.busy.lock();
            drop(w);
            clip(&parts, radius);
            b.done.store(n, Relaxed);
        });
    });
    *b.wanted.lock().unwrap() = Some((n, parts, radius));
    b.call.notify_one();
    n
}

/// The number of the shape the taskbar has now.
pub fn clipped_to() -> u64 {
    here().done.load(Relaxed)
}

/// Makes a taskbar invisible, or lets it be seen again. It keeps its place, its clicks and its picture (`frame`); only the screen
/// does not show it.
fn see_through(b: HWND, on: bool) -> bool {
    SEEN.store(crate::sense::now(), Relaxed);
    unsafe {
        let style = GetWindowLongW(b, GWL_EXSTYLE);
        let layer = WS_EX_LAYERED.0 as i32;
        if on {
            SetWindowLongW(b, GWL_EXSTYLE, style | layer);
            // without a trace of it the clicks would go through as well
            SetLayeredWindowAttributes(b, COLORREF(0), 1, LWA_ALPHA).is_ok()
        } else {
            if style & layer != 0 {
                let _ = SetLayeredWindowAttributes(b, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongW(b, GWL_EXSTYLE, style & !layer);
                // a window that was a layer has to be drawn once more, with all that is in it. Nobody waits for that
                let _ = RedrawWindow(Some(b), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
            }
            true
        }
    }
}

/// While ours shows everything the system's own taskbar is not to be seen: Windows puts it above ours for Task View, Start and more,
/// and whichever is on top then makes no difference. Explorer may take that back, so it is looked after.
pub fn veil(on: bool) {
    let b = here();
    let was = b.veiled.load(Relaxed);
    if !on && !was {
        return;
    }
    let Some(h) = hwnd() else { return };
    if on && was && unsafe { GetWindowLongW(h, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as i32 != 0 {
        return;
    }
    b.veiled.store(on, Relaxed);
    if !see_through(h, on) {
        log!("ERROR the taskbar cannot be made invisible");
    }
    if !on {
        // its colours can be seen again
        b.still.store(crate::sense::now() + 40, Relaxed);
        crate::sense::ring(&[crate::sense::Cue::Colors]);
    }
}

/// Whether the taskbar still has the shape `clip` gave it: Explorer sets a region of its own.
pub fn clipped(parts: &[RECT], radius: i32) -> bool {
    let Some(bar) = hwnd() else { return false };
    unsafe {
        let (want, now) = (shape(parts, radius), CreateRectRgn(0, 0, 0, 0));
        let same = GetWindowRgn(bar, now) != RGN_ERROR && EqualRgn(want, now).as_bool();
        let _ = DeleteObject(want.into());
        let _ = DeleteObject(now.into());
        same
    }
}

/// Gives the taskbar its full shape back: Windows 11 itself keeps a region the size of the whole bar on it.
pub fn restore() -> bool {
    // nothing that was asked for before may come after it. A crash does not wait
    if let Ok(mut w) = here().wanted.try_lock() {
        *w = None;
    }
    for _ in 0..40 {
        if here().busy.try_lock().is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    hwnd().is_some_and(whole)
}

/// The same for every taskbar there is, without waiting for anything.
pub fn restore_all() -> bool {
    let main = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(whole);
    others().into_iter().fold(main, |ok, o| whole(o.0) && ok)
}

fn whole(b: HWND) -> bool {
    see_through(b, false);
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(b, &mut r).is_ok() && SetWindowRgn(b, Some(CreateRectRgn(0, 0, r.right - r.left, r.bottom - r.top)), true) != 0
    }
}
