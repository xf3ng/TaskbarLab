//! What Windows tells of its windows and of the taskbar. Nothing is looked at here: it only rings.
use super::{Cue, now, ring, since};
use crate::{bar::here, native};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::{Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent}, WindowsAndMessaging::*};

/// Something that tells of itself all the time says little: an icon in the tray that blinks changes its name every second.
fn chatter(key: (u32, isize, i32)) -> bool {
    thread_local! { static HEARD: RefCell<HashMap<(u32, isize, i32), (u64, u32)>> = RefCell::default(); }
    HEARD.with_borrow_mut(|h| {
        if h.len() > 500 {
            h.clear();
        }
        let t = now();
        let e = h.entry(key).or_insert((t, 0));
        if t - e.0 > 10_000 {
            *e = (t, 0);
        }
        e.1 += 1;
        e.1 > 4
    })
}

/// What the shell tells every taskbar about program windows.
pub fn on_shell(code: usize, h: isize) {
    match code & 0x7FFF {
        1 | 2 => {
            ring(&[Cue::Row]); // one comes or goes, a killed one included
        }
        4 => ring(&[Cue::Marks]),   // another one is in front
        6 if code > 0x7FFF || !chatter((6, h, 0)) => ring(&[Cue::Marks]), // it flashes, or has another title or no longer flashes
        _ => {}
    }
}

unsafe extern "system" fn on_window(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            here().front.store(true, Relaxed);
            ring(&[Cue::Marks, Cue::Colors]);
        }
        EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND if object == 0 => {
            here().minimized.lock().unwrap().push((h.0 as isize, event == EVENT_SYSTEM_MINIMIZEEND));
            ring(&[Cue::Marks]);
        }
        EVENT_SYSTEM_MOVESIZESTART => {
            here().dragged.store(true, Relaxed);
            ring(&[Cue::Colors]);
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            here().dragged.store(false, Relaxed);
            ring(&[Cue::Colors]);
        }
        _ => {}
    }
}

/// From the thread of the taskbar: every element of it that comes, goes, moves or gets another name or value.
unsafe extern "system" fn on_bar(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    let Some(bar) = native::hwnd() else { return };
    if h == bar {
        thread_local! { static AT: RefCell<RECT> = RefCell::default(); }
        let r = native::bar_rect();
        if event == EVENT_OBJECT_LOCATIONCHANGE && object == 0 && AT.replace(r) != r {
            ring(&[Cue::Marks, Cue::Colors]); // it slides in or out
        }
        return;
    }
    if unsafe { GetAncestor(h, GA_ROOT) } != bar {
        return;
    }
    match event {
        EVENT_OBJECT_CREATE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_REORDER | EVENT_OBJECT_LOCATIONCHANGE => {
            if !chatter((event, h.0 as isize, 0)) || since(&[Cue::Row]) > 300 {
                ring(&[Cue::Row]);
            }
        }
        EVENT_OBJECT_VALUECHANGE => ring(&[Cue::Marks]), // the progress of a copy
        EVENT_OBJECT_STATECHANGE | EVENT_OBJECT_NAMECHANGE | EVENT_OBJECT_HELPCHANGE if !chatter((event, h.0 as isize, object)) || here().glass.load(Relaxed) && since(&[Cue::Marks]) > 350 => ring(&[Cue::Marks]),
        _ => {}
    }
}

/// They need a thread with a message loop.
pub struct Hooks([HWINEVENTHOOK; 2]);
impl Hooks {
    pub fn new(bar: Option<HWND>) -> Self {
        unsafe {
            let mut pid = 0;
            let tid = bar.map_or(0, |h| GetWindowThreadProcessId(h, Some(&mut pid)));
            Self([
                SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_HELPCHANGE, None, Some(on_bar), pid, tid, WINEVENT_OUTOFCONTEXT),
                SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_window), 0, 0, WINEVENT_OUTOFCONTEXT),
            ])
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0 {
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}
