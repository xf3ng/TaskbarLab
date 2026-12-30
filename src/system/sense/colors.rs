//! The colours of the bar, and the desktop behind it: one thread that looks at them when there is a reason to.
use super::{Cue, Update, covered, idle, now, since, sleep, wake};
use crate::{bar::here, desktop::Behind, frame::{self, Colors}, native, shadow::{self, Shades}};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

/// Follows the colours of the bar.
pub fn sample(tx: Sender<Update>, scale: f32, turn: u64) {
    let (mut last, mut sent) = (None::<Colors>, 0);
    let mut fading = None::<Instant>; // when the colour last took a step
    let (mut papers, mut behind, mut due) = (0u64, None::<Behind>, vec![]); // the desktop, and when it is to be looked at
    let (mut noted, mut taken) = (0u64, 0u64); // the colours that have led to a look, and when that was
    let mut shades = Shades::default();
    let mut missed = 0; // looks that showed nothing
    while here().turn.load(Relaxed) == turn {
        let began = now();
        let blocked = covered() || !native::at_rest() || native::full_screen() || here().veiled.load(Relaxed);
        let glass = here().glass.load(Relaxed) && !here().bare.load(Relaxed) && behind.is_some(); // it covers the bar, whose colours only tell of another wallpaper then
        let wait = glass && sent > 0 && sent >= here().still.load(Relaxed) && since(&[Cue::Colors]) < 700;
        let look = Instant::now();
        // glass that is to come waits for the desktop: that is first
        let first = here().glass.load(Relaxed) && behind.is_none() && sent > 0;
        let c = (!blocked && !wait && !first).then(|| frame::colors(native::bar_rect(), scale)).flatten();
        // to read from the screen holds up whatever else is about to be drawn: Task View came 0.7 s later when that was done all the time
        let took = look.elapsed().as_millis() as u64;
        if let Some(c) = c {
            // what was taken while the pieces moved does not count, so the first one after that is wanted in any case
            let still = here().still.load(Relaxed);
            let new = last.as_ref().is_none_or(|l| !c.near(l)) || began >= still && sent < still;
            // it may have been covered while the picture was taken
            if new && !covered() && native::at_rest() && !native::full_screen() {
                fading = Some(Instant::now());
                (last, sent) = (Some(c.clone()), began);
                if tx.send(Update::Colors(c, began)).is_err() {
                    return;
                }
                wake();
            }
        }
        if let Some(b) = behind.as_ref().filter(|_| !blocked && here().beside.iter().any(|a| a.load(Relaxed) > 0)) {
            let s = shadow::read(b);
            if !shadow::near(&s, &shades) && !covered() && native::at_rest() {
                shades = s.clone();
                if tx.send(Update::Shades(s)).is_err() {
                    return;
                }
                wake();
            }
        }
        let changed = here().papers.load(Relaxed);
        if !here().glass.load(Relaxed) {
            (papers, behind) = (0, None);
            due.clear();
        } else {
            if behind.is_none() && due.is_empty() {
                // the first look: somebody waits for it
                papers = changed;
                due.push(now());
            } else if changed > papers {
                // another wallpaper is there only after a while
                papers = changed;
                due = vec![now() + 60, now() + 900, now() + 3000];
            } else if sent > noted && due.is_empty() {
                // the colours of the bar change with it too, but mostly for another reason: a look takes the whole desktop, so not often
                noted = sent;
                due.push((now() + 900).max(taken + 5000));
            }
            if due.is_empty() && taken > 0 && now() - taken > 600_000 {
                due.push(now()); // some change without a word
            }
            if due.iter().any(|t| *t <= now()) && !covered() {
                due.retain(|t| *t > now());
                taken = now();
                let b = Behind::take(native::rest(native::bar_rect()), missed > 1);
                missed = if b.is_some() { 0 } else { missed + 1 };
                if let Some(b) = b {
                    if behind.as_ref() != Some(&b) {
                        log!("another desktop, brightness {:.0}{}", b.bright(), if b.plain().is_some() { ", plain" } else { "" });
                        behind = Some(b.clone());
                        here().desks.fetch_add(1, Relaxed);
                        if tx.send(Update::Behind(b)).is_err() {
                            return;
                        }
                        wake();
                    }
                } else {
                    due.push(now() + 2000);
                }
            }
        }
        let quiet = since(&[Cue::Colors]);
        let ms = if wait {
            701 - quiet.min(700)
        } else if glass && quiet >= 700 {
            5000
        } else if fading.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) || quiet < 700 || now() - here().long.load(Relaxed) < 3000 {
            60
        } else if here().dragged.load(Relaxed) {
            40
        } else if blocked || idle() > 60_000 {
            5000
        } else {
            1000 // a window without a frame can be moved behind the taskbar and nobody tells
        };
        let ms = due.iter().min().map_or(ms, |t| ms.min(t.saturating_sub(now()).max(200)));
        let ms = ms.max((2 * took).min(120));
        if ms > 100 && !wait { sleep(&[Cue::Colors], began, ms) } else { std::thread::sleep(Duration::from_millis(ms)) }
    }
}
