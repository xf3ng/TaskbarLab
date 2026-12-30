//! What the mouse does on the taskbar. It is only looked at: every click goes to the system's own taskbar below ours.
use crate::{bar, mouse, native, overlay::Overlay, state::State, window};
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
    ear: Option<mouse::Ear>, // while it is near: that is told at the very moment
    grip: (Instant, Option<String>), // since when, and on which app
    pub carrying: bool, // a button of the taskbar goes with it
    dropped: Option<Instant>, // that was let go
    told: Option<Duration>, // how long after that the system has last told of its order
}

fn down(k: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(k.0 as i32) < 0 && !crate::snap::busy() }
}

fn place() -> Option<POINT> {
    let mut p = POINT::default();
    // on a frozen screen it means no icon
    (unsafe { GetCursorPos(&mut p) }.is_ok() && !crate::snap::busy()).then_some(p)
}

impl Pointer {
    pub fn new() -> Self {
        let now = Instant::now();
        Self { at: POINT::default(), known: false, since: now, on_bar: false, near: false, held: None, ear: None, grip: (now, None), carrying: false, dropped: None, told: None }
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

    /// The taskbar has told of its order.
    pub fn told(&mut self) {
        self.told = self.dropped.map(|t| t.elapsed());
    }

    /// Whether what the taskbar shows counts again. Tells it once. `agreed`: it has every button where ours is. `alike`: or at least in the
    /// same order. As soon as it has told of another order that is the one, so that the next move begins with it; only what comes right
    /// after the button was let go may still be from before.
    pub fn arrived(&mut self, agreed: impl Fn() -> bool, alike: impl Fn() -> bool) -> bool {
        let ms = Duration::from_millis;
        let Some(t) = self.dropped.map(|t| t.elapsed()) else { return false };
        let sure = self.told.is_some_and(|at| at > ms(150) || t > ms(300));
        let done = sure && !alike() || t > ms(600) && (self.told.is_some() || agreed()) || t > ms(1200);
        if done {
            (self.dropped, self.told) = (None, None);
        }
        done
    }

    /// One look. `pull`: icons can be pulled out.
    pub fn step(&mut self, over: &mut Overlay, shown: Option<&State>, ready: bool, pull: bool, dpi: f32) -> Result<()> {
        let p = place();
        self.known = p.is_some();
        let p = p.unwrap_or(POINT { x: -32000, y: -32000 });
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
        // as long as something of ours is there to go with it
        let ear = self.near && !over.bare() || self.carrying;
        if ear != self.ear.is_some() {
            self.ear = ear.then(mouse::Ear::new);
        }
        if down(VK_LBUTTON) { self.hold(over, ready, pull, dpi) } else { self.release(over, shown); Ok(()) }
    }

    /// A button that is held and moved goes with the pointer, and the system's own does the same below it.
    fn hold(&mut self, over: &mut Overlay, ready: bool, pull: bool, dpi: f32) -> Result<()> {
        let p = self.at;
        if self.held.is_none() {
            let now = Instant::now();
            self.held = Some(mouse::press(now).unwrap_or(p));
            self.grip = (now, if ready && pull && self.on_bar { over.at(self.held.unwrap_or(p)) } else { None });
        }
        let from = self.held.unwrap_or(p);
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
            (self.dropped, self.told) = (None, None);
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
            // where it was let go, not where it is by now
            if let Some(p) = mouse::release(self.grip.0) {
                over.carry(p);
            }
            over.drop();
            self.dropped = Some(Instant::now());
            ring(&[Cue::Row]); // read the new order soon
        }
    }
}
