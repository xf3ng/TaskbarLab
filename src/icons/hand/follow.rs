//! Knows which button the window in front belongs to, and which one a window goes into or comes out of.
use crate::{state::State, native};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub struct Follow {
    known: HashMap<isize, String>, // the buttons of windows that have been in front
    front: (isize, Instant),
    belongs: (Option<String>, Instant), // the button of the window in front, and when that was last looked up: it takes some ms
}

impl Follow {
    pub fn new() -> Self {
        Self { known: HashMap::new(), front: (0, Instant::now()), belongs: (None, Instant::now()) }
    }

    /// The button of any window.
    pub fn button(&self, h: isize, now: Option<&State>) -> Option<String> {
        self.known.get(&h).cloned().or_else(|| now.and_then(|s| native::button_of(HWND(h as _), s.buttons())))
    }

    /// Whether a window of ours is in front that has no button: a card, a pinned picture. The settings are of the same program, and theirs
    /// would be lit instead.
    pub fn ours(&self) -> bool {
        let h = unsafe { GetForegroundWindow() };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid == std::process::id() && native::front_class() != crate::panel::CLASS
    }

    /// The button of the window in front.
    pub fn look(&mut self, now: Option<&State>) -> Option<String> {
        let h = unsafe { GetForegroundWindow() }.0 as isize;
        // Task View, Start and the taskbar itself belong to the program that shows folders, but are no folder
        if native::of_the_shell() || self.ours() {
            return None;
        }
        if self.front.0 != h {
            self.front = (h, Instant::now());
            self.belongs = (self.known.get(&h).cloned(), Instant::now() - Duration::from_secs(9));
        }
        // the button of a program that has just started comes a moment after its window
        if self.belongs.0.is_none() && self.belongs.1.elapsed() > Duration::from_millis(if self.front.1.elapsed() < Duration::from_secs(3) { 300 } else { 5000 }) {
            self.belongs = (self.button(h, now), Instant::now());
            if let Some(id) = &self.belongs.0 {
                if self.known.len() > 200 {
                    self.known.clear();
                }
                self.known.insert(h, id.clone());
            }
        }
        // on every taskbar the button of the window in front is lit, wherever the window is
        self.belongs.0.clone()
    }
}
