//! Every taskbar has a thread of its own that keeps it, and a `Bar` with all that is different from one to the next: they
//! differ in size, scaling, colours and buttons. Whatever such a thread calls, and every thread it starts with `spawn`,
//! finds its own taskbar with `here`.
use crate::sense::Bell;
use std::cell::Cell;
use std::sync::{Condvar, Mutex, Once, OnceLock, atomic::*};
use std::time::Instant;
use windows::Win32::Foundation::RECT;

/// A number, the pieces and the radius of their corners.
pub type Shape = (u64, Vec<RECT>, i32);

#[derive(Default)]
pub struct Bar {
    pub screen: Option<String>, // the name of the screen; None = the main one, with the tray

    pub stop: AtomicBool,
    pub again: AtomicBool, // it stops only to be measured anew
    pub turn: AtomicU64,   // counts how often everything was set up
    pub thread: AtomicU32, // of the main loop
    pub missing: Mutex<Option<Instant>>, // since when there is no such taskbar

    // where it is
    pub hwnd: AtomicIsize,
    pub monitor: AtomicIsize,
    pub veiled: AtomicBool, // it is there but cannot be seen: ours shows all of it
    pub climbed: AtomicU64, // when Windows last moved it, and ours with it, to another place among the windows, ms
    pub away: AtomicBool, // it has hidden itself but for a line of two pixels, or is on its way back

    // its shape
    pub wanted: Mutex<Option<Shape>>,
    pub call: Condvar,
    pub busy: Mutex<()>,
    pub round: AtomicI32, // the radius of a piece that rests
    pub inset: AtomicI32, // how much lower than the bar the pieces are, at every side
    pub plan: AtomicUsize, // which layout it has: `taskbar/plan`
    pub tail: AtomicI32,  // the room for what a theme hangs there, in logical pixels
    pub asked: AtomicU64, // the number of the last shape
    pub done: AtomicU64,  // of the last one Explorer has taken
    pub worker: Once,

    // how it looks
    pub app: AtomicU32, // the units of `frame`
    pub dpi: AtomicU32,
    pub light: AtomicBool,
    pub mirror: AtomicBool, // the running marks of a bar at the side are at the right of the icons
    pub under: AtomicBool,  // and that is along the lower edge of the long one
    pub decor: AtomicBool,  // a theme hangs over the places colours are usually read at

    // what there is to look at
    pub bell: Bell,
    pub long: AtomicU64, // when something was changed that takes a while to show, ms
    pub theme: AtomicBool,
    pub still: AtomicU64, // since when the pieces of the bar have stood where they are, ms
    pub cover: AtomicBool,
    pub uncovered: AtomicU64, // ms
    pub narrow: AtomicBool,   // the width of the buttons has changed
    pub glass: AtomicBool,    // the desktop behind the taskbar is wanted, and what the widgets and the tray show
    pub bare: AtomicBool,     // for that alone: the material is that of Windows, only the frames beside the apps are to go
    pub beside: [AtomicI32; 2], // where along the bar the desktop is seen beside what covers a frame, pixels, 0 = nowhere
    pub papers: AtomicU64,    // when it may have changed, ms
    pub desks: AtomicU64,     // how often it was found to be another one
    pub front: AtomicBool,    // another window has come to the front
    pub dragged: AtomicBool,  // a window is being moved: it may be behind the taskbar
    pub minimized: Mutex<Vec<(isize, bool)>>, // the window, and whether it comes back
}

static ALL: Mutex<Vec<&'static Bar>> = Mutex::new(vec![]);
static MAIN: OnceLock<&'static Bar> = OnceLock::new();
thread_local! { static HERE: Cell<Option<&'static Bar>> = const { Cell::new(None) }; }

/// The one for a screen. There are only ever a few, so they stay.
fn of(screen: Option<String>) -> &'static Bar {
    let mut all = ALL.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(b) = all.iter().find(|b| b.screen == screen) {
        return b;
    }
    let b: &'static Bar = Box::leak(Box::new(Bar { screen, ..Default::default() }));
    all.push(b);
    b
}

pub fn here() -> &'static Bar {
    HERE.get().unwrap_or_else(|| MAIN.get_or_init(|| of(None)))
}

/// From now on this thread is about the taskbar of that screen.
pub fn enter(screen: String) {
    HERE.set(Some(of(Some(screen))));
}

/// Starts a thread for the same taskbar.
pub fn spawn(f: impl FnOnce() + Send + 'static) {
    let b = here();
    std::thread::spawn(move || {
        HERE.set(Some(b));
        f();
    });
}

pub static QUIT: AtomicBool = AtomicBool::new(false);

/// Ends for good, on all screens, even when a new start was about to come.
pub fn quit() {
    QUIT.store(true, Ordering::Relaxed);
    all().iter().for_each(|b| b.stop.store(true, Ordering::Relaxed));
}

/// Sets everything up anew: it is measured for one size of the taskbar.
pub fn again() {
    here().again.store(true, Ordering::Relaxed);
    here().stop.store(true, Ordering::Relaxed);
}

pub fn all() -> Vec<&'static Bar> {
    here();
    ALL.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_thread_finds_its_own() {
        assert!(here().screen.is_none());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            enter("second".into());
            here().app.store(7, Ordering::Relaxed);
            spawn(move || tx.send((here().screen.clone(), here().app.load(Ordering::Relaxed))).unwrap());
        });
        assert_eq!(rx.recv().unwrap(), (Some("second".into()), 7));
        assert_eq!(here().app.load(Ordering::Relaxed), 0);
        assert!(std::ptr::eq(of(Some("second".into())), of(Some("second".into()))));
    }
}
