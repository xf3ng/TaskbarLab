//! What the mouse does on the taskbar. It is only looked at: every click goes to the system's own taskbar below ours.
use crate::{bar, native, overlay::Overlay, state::State, window};
use crate::sense::{Cue, ring};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::*;
use windows::Win32::UI::{Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_ESCAPE, VK_LBUTTON}, WindowsAndMessaging::GetCursorPos};
use windows::core::*;

pub struct Pointer {
    at: POINT,
    known: bool, // the last look at it has worked
    pub since: Instant, // when it came there
    pub on_bar: bool,
    pub near: bool, // or not far from it, and may be there in a moment
    held: Option<POINT>, // where its button went down
    grip: (Instant, Option<String>), // since when, and on which app
    pub carrying: bool, // a button of the taskbar goes with it
    dropped: Option<Instant>, // that was let go
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 }
}

fn place() -> Option<POINT> {
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p) }.is_ok().then_some(p)
}

impl Pointer {
    pub fn new() -> Self {
        let now = Instant::now();
        Self { at: POINT::default(), known: false, since: now, on_bar: false, near: false, held: None, grip: (now, None), carrying: false, dropped: None }
    }

    /// Whether it is somewhere else than at the last step, or its button went down or up on the bar.
    pub fn moved(&self) -> bool {
        place().is_some_and(|p| p != self.at) || self.on_bar && down(VK_LBUTTON) != self.held.is_some()
    }

    /// Where it is, for whatever answers to it: not while it carries a button.
    pub fn free(&self) -> Option<POINT> {
        (self.known && !self.carrying).then_some(self.at)
    }

    /// Whether a button is on its way to another place.
    pub fn moving(&self) -> bool {
        self.carrying || self.dropped.is_some()
    }

    /// Whether that button is at its place now. Tells it once.
    pub fn arrived(&mut self) -> bool {
        self.dropped.take_if(|t| t.elapsed() > Duration::from_millis(600)).is_some()
    }

    /// One look. `pull`: icons can be pulled out.
    pub fn step(&mut self, over: &mut Overlay, shown: Option<&State>, ready: bool, pull: bool, dpi: f32) -> Result<()> {
        let p = place();
        self.known = p.is_some();
        let p = p.unwrap_or_default();
        let on_bar = native::on_bar(p);
        if p != self.at {
            if on_bar && !self.on_bar {
                ring(&[Cue::Marks]); // how strong the system lights up what is under the pointer
            }
            (self.at, self.since) = (p, Instant::now());
        }
        let (r, far) = (native::bar_rect(), (150. * dpi) as i32);
        self.near = p.x >= r.left - far && p.x < r.right + far && p.y >= r.top - far && p.y < r.bottom + far;
        self.on_bar = on_bar;
        if down(VK_LBUTTON) { self.hold(over, ready, pull, dpi) } else { self.release(over, shown); Ok(()) }
    }

    /// A button that is held and moved goes with the pointer, and the system's own does the same below it.
    fn hold(&mut self, over: &mut Overlay, ready: bool, pull: bool, dpi: f32) -> Result<()> {
        let p = self.at;
        if self.held.is_none() {
            self.grip = (Instant::now(), if ready && pull && self.on_bar { over.at(p) } else { None });
        }
        let from = *self.held.get_or_insert(p);
        if self.grip.1.is_some() && self.loose(from, dpi) {
            if std::mem::take(&mut self.carrying) {
                over.drop();
                self.dropped = Some(Instant::now());
            }
            if let Some(id) = self.grip.1.take() {
                over.pull(&id)?;
            }
        }
        if over.pulled() && down(VK_ESCAPE) {
            over.let_go(true);
        }
        let began = native::on_bar(from);
        if (p.x - from.x).abs() + (p.y - from.y).abs() > (4. * dpi) as i32 && began && !self.carrying && !over.pulled() {
            self.carrying = ready && over.grab(from)?;
        }
        over.press(!self.carrying && !over.pulled() && began);
        if self.carrying {
            over.carry(p);
            self.dropped = None;
        }
        Ok(())
    }

    /// Whether the icon comes loose: pulled out towards the screen, or held still for a moment. For Windows that is a click that ends
    /// somewhere else: nothing.
    fn loose(&self, from: POINT, dpi: f32) -> bool {
        let (side, near) = native::edge();
        let (dx, dy) = (self.at.x - from.x, self.at.y - from.y);
        let (far, along) = if side { (if near { dx } else { -dx }, dy.abs()) } else { (if near { dy } else { -dy }, dx.abs()) };
        let still = dx.abs() + dy.abs() < (6. * dpi) as i32 && self.grip.0.elapsed() > Duration::from_millis(320);
        !self.on_bar || far > (9. * dpi) as i32 && far * 2 > along || still
    }

    fn release(&mut self, over: &mut Overlay, shown: Option<&State>) {
        self.held = None;
        over.press(false);
        if let (Some(l), Some(f)) = (over.let_go(false), shown) {
            let apps: Vec<_> = f.buttons().cloned().collect();
            bar::spawn(move || {
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                window::land(&l.id, &apps, l.zone, l.area);
                l.done.store(true, Relaxed);
            });
        }
        if std::mem::take(&mut self.carrying) {
            over.drop();
            self.dropped = Some(Instant::now());
            ring(&[Cue::Row]); // read the new order soon
        }
    }
}
