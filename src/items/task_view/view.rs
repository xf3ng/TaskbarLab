//! What Task View and Start do to the taskbar while they are open, and when they come and go. Windows puts it above everything else then,
//! ours included, and takes the front from the app: neither must be seen. While glass covers all of it, the taskbar is invisible anyway
//! (`shape::veil`).
use crate::{bar::here, native, overlay::Overlay, sense};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};

pub struct TaskView {
    raised: Instant, // when ours was last put above the taskbar
    nobody: Option<Instant>, // the taskbar itself has come to the front
}

impl TaskView {
    pub fn new() -> Self {
        Self { raised: Instant::now(), nobody: None }
    }

    /// Another window is in front. A click on Task View takes the light from the app at once. On the way from one app to the other it is only
    /// a moment.
    pub fn front(&mut self) {
        self.nobody = native::itself().then(Instant::now);
    }

    /// Takes the light from the app, when the taskbar itself has stayed in front.
    pub fn settle(&mut self, over: &mut Overlay) {
        if self.nobody.is_some_and(|t| t.elapsed() > Duration::from_millis(50)) {
            self.nobody = None;
            if native::itself() {
                over.front(None);
            }
        }
    }

    /// The taskbar climbs over ours when they come and go: that must not be seen.
    pub fn above(&mut self, over: &Overlay) {
        if !here().veiled.load(Relaxed) && self.raised.elapsed() > Duration::from_millis(if self.climbs() { 6 } else { 200 }) {
            over.raise();
            self.raised = Instant::now();
        }
    }

    /// Whether the taskbar may change its place among the windows just now.
    pub fn climbs(&self) -> bool {
        sense::now() - here().climbed.load(Relaxed) < 250
    }
}
