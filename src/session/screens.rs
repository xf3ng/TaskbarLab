//! The taskbars of the other screens. Whether there are any, and what is on them, is up to the settings of Windows: every
//! one that is there is kept, by a thread that comes and goes with it.
use crate::{bar, native};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Screens {
    kept: Vec<(String, JoinHandle<()>, Instant)>, // with the time of the start
    looked: Option<Instant>,
}

impl Screens {
    /// Only the thread of the main screen does this.
    pub fn look(&mut self, mode: &str) {
        if bar::here().screen.is_some() || self.looked.is_some_and(|t| t.elapsed() < Duration::from_millis(1000)) {
            return;
        }
        self.looked = Some(Instant::now());
        for (_, name) in native::others() {
            if let Some(i) = self.kept.iter().position(|k| k.0 == name) {
                if !self.kept[i].1.is_finished() || self.kept[i].2.elapsed() < Duration::from_secs(3) {
                    continue;
                }
                self.kept.remove(i);
            }
            let (screen, mode) = (name.clone(), mode.to_string());
            let thread = std::thread::spawn(move || {
                bar::enter(screen);
                if let Err(e) = super::keep(&mode, 0) {
                    log!("ERROR this taskbar is given up: {e}");
                }
            });
            self.kept.push((name, thread, Instant::now()));
        }
    }

    /// Waits until the others have put their taskbars back, but not for ever.
    pub fn end(self) {
        let began = Instant::now();
        while self.kept.iter().any(|k| !k.1.is_finished()) && began.elapsed() < Duration::from_millis(2500) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
