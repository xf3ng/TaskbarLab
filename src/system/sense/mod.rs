//! Finds out what is on the taskbar and fills in the table (`state`). It does not keep looking: Windows tells when
//! something changes, one of the two threads here looks then, follows until all is still, and goes back to sleep. A slow
//! look now and then is there for what nobody tells.
//!
//!   told     what Windows tells of its windows and of the taskbar
//!   kept     what it only writes down: its settings and the wallpaper
//!   colors   one thread: the colours of the bar, and the desktop behind it
//!   buttons  the other: the buttons and all that is seen on them
//!   trust    whether to believe where they are read, for they are read while they move
mod buttons;
mod colors;
mod kept;
mod told;
mod trust;

pub use buttons::watch;
pub use colors::sample;
pub use kept::{settings_changed, watch_settings};
pub use told::{Hooks, on_shell};

use crate::{bar::here, desktop::Behind, frame::Colors, shadow::Shades, state::State};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows::Win32::System::{SystemInformation::{GetLocalTime, GetTickCount64}, Threading::GetCurrentThreadId};
use windows::Win32::UI::{Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, WindowsAndMessaging::{PostThreadMessageW, WM_NULL}};

pub enum Update {
    Behind(Behind),
    Shades(Shades),
    State(State),
    Colors(Colors, u64), // and when they were taken, ms
}

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// How long the mouse and the keyboard have not been used, ms.
pub fn idle() -> u64 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetLastInputInfo(&mut i) };
    (now() as u32).wrapping_sub(i.dwTime) as u64
}

// ---------------------------------------------------------------- the bell

/// What to look at again.
#[derive(Clone, Copy, PartialEq)]
pub enum Cue {
    Marks = 0,  // a badge, a mark, a highlight
    Row = 1,    // buttons come, go or move
    Colors = 2, // of the bar itself
}

#[derive(Default)]
pub struct Bell {
    rung: Mutex<[u64; 3]>, // when last, ms
    call: Condvar,
}

impl Bell {
    fn ring(&self, cues: &[Cue]) {
        let mut r = self.rung.lock().unwrap();
        cues.iter().for_each(|c| r[*c as usize] = now());
        drop(r);
        self.call.notify_all();
    }
}

pub fn ring(cues: &[Cue]) {
    here().bell.ring(cues);
}

/// How long ago one of these was rung, ms.
pub fn since(cues: &[Cue]) -> u64 {
    let r = here().bell.rung.lock().unwrap();
    now() - cues.iter().map(|c| r[*c as usize]).max().unwrap_or(0)
}

/// Sleeps until one of the cues is rung after `last`, at most `ms`.
fn sleep(cues: &[Cue], last: u64, ms: u64) {
    let new = |r: &[u64; 3]| cues.iter().any(|c| r[*c as usize] > last);
    let r = here().bell.rung.lock().unwrap();
    drop(here().bell.call.wait_timeout_while(r, Duration::from_millis(ms), |r| !new(r)));
}

/// How long it is until the clock shows another minute, ms.
fn minute() -> u64 {
    let t = unsafe { GetLocalTime() };
    60_150 - (t.wSecond as u64 * 1000 + t.wMilliseconds as u64)
}

// ---------------------------------------------------------------- who hears of it

/// Something else is in place of the taskbar on the screen, or not any more.
pub fn cover(on: bool) {
    if here().cover.swap(on, Relaxed) && !on {
        here().uncovered.store(now(), Relaxed);
        ring(&[Cue::Marks, Cue::Colors]);
    }
}

pub fn covered() -> bool {
    crate::snap::busy() || here().cover.load(Relaxed) || now() - here().uncovered.load(Relaxed) < 200
}

/// To be called by the main loop: it is woken when there is news.
pub fn wakes_me() {
    here().thread.store(unsafe { GetCurrentThreadId() }, Relaxed);
}

fn wake() {
    wake_up(here().thread.load(Relaxed));
}

pub fn wake_up(thread: u32) {
    let _ = unsafe { PostThreadMessageW(thread, WM_NULL, Default::default(), Default::default()) };
}
