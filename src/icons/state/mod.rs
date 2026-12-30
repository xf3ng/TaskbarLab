//! What a button says about its app: whether it runs, is in front, has a message or more than one window.
//!
//!   base  what the icon stands on: the highlight, the mark or the pill
//!   tab   the piece of a window that holds the icon of the app in front
//!   peek  the same for the app under the pointer, and one more behind it when it has more than one window
pub mod base;
pub mod peek;
pub mod tab;

use super::Icons;
use crate::{canvas::Look, frame, state::App};
use base::Signs;
use std::time::Instant;

impl Icons {
    /// How the button of an app is lit. The window in front and the pointer follow a rule, the same for every button; only
    /// what has a colour (a message, the progress of a copy) is taken from the system as it is.
    pub(super) fn state(&mut self, a: &App, look: &Look) {
        let u = frame::app();
        let active = a.mark.width > 9. * u;
        let Some(i) = self.find(&a.id) else { return };
        let r = self.pieces[i].area;
        let over = self.pace.0.is_some_and(|p| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom);
        let Some(l) = &mut self.pieces[i].base else { return };
        if a.tint.is_none() && !over && active && (0.03..0.85).contains(&a.lit) {
            self.glow.0 = a.lit;
        } else if a.tint.is_none() && over && !active && (0.02..0.7).contains(&a.lit) {
            self.glow.1 = a.lit;
        }
        // on its way from long to short a mark has a colour of its own, which is neither the one nor the other
        let whole = if active { a.mark.width > 15.2 * u } else { a.mark.width < 7. * u };
        if a.tint.is_none() && a.mark.width > 2. && !a.mark.progress(u) && whole {
            self.pills[active as usize] = a.mark;
        }
        (l.seen, l.tint, l.windows) = (a.mark, a.tint, a.windows);
        // Start is lit while what it opens is there. Under the pointer that is more than its own light
        let open = !a.id.starts_with("Appid: ") && a.tint.is_none() && a.lit > if over { (self.glow.0 + self.glow.1) / 2. } else { 0.02 };
        l.open = open;
        self.relight(look);
    }

    pub fn relight(&mut self, look: &Look) {
        let u = frame::app();
        let sure = self.fore.as_ref().is_some_and(|id| self.pieces.iter().any(|p| !p.motion.gone && p.key == *id && p.base.as_ref().is_some_and(|b| b.seen.width > 9. * u)));
        let s = Signs { sure, told: if self.alone { Some(None) } else { self.front.as_ref().map(|f| f.0.as_deref()) }, fore: self.fore.as_deref(), pills: self.pills, glow: self.glow.0, accent: self.accent };
        for p in self.pieces.iter_mut().filter(|p| !p.motion.gone) {
            if let Some(b) = &mut p.base {
                b.light(&p.key, &s, look);
            }
        }
    }

    /// The accent colour of Windows. It is not read from the marks: they pass through other colours on their way.
    pub fn accent(&mut self, c: [f32; 3], look: &Look) {
        self.accent = c;
        self.relight(look);
    }

    /// Windows has told which app is in front. It is shown at once, and for a moment counts more than the picture.
    pub fn front(&mut self, id: Option<String>, look: &Look) {
        if id.as_ref().is_none_or(|id| self.find(id).is_some()) {
            self.front = Some((id, Instant::now()));
            self.relight(look);
        }
    }

    /// None of them is in front, or it is as Windows tells it again.
    pub fn alone(&mut self, yes: bool, look: &Look) {
        if std::mem::replace(&mut self.alone, yes) != yes {
            self.relight(look);
        }
    }

    /// Which one is in front. For most the mark of Windows tells it.
    pub fn fore(&mut self, id: Option<String>, look: &Look) {
        if self.fore != id {
            self.fore = id;
            self.relight(look);
        }
    }

    /// Where the bar is hidden just below its edge.
    pub fn covers(&self) -> Vec<(f32, f32)> {
        let tabs = match (self.tab.covers(), self.peek.covers()) {
            (Some(a), Some(b)) => Some((a.0.min(b.0), a.1.max(b.1))),
            (a, b) => a.or(b),
        };
        // and what stands up at the upper edge: a badge, or the hat
        let high = self.pieces.iter().filter(|p| p.key.ends_with(" badge") || p.key == "hat").map(|p| (p.motion.to.0 - p.size / 2., p.motion.to.0 + p.size / 2.));
        tabs.into_iter().chain(high).collect()
    }
}
