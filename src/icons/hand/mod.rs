//! What is done with the buttons, and what their windows do.
//!
//!   order   moving one by hand
//!   pulled  pulling an icon out, to where its window is to be
//!   follow  which button a window belongs to
pub mod follow;
pub mod order;
pub mod pulled;

use super::{Icons, Landing};
use crate::canvas::Look;
use std::sync::{Arc, atomic::AtomicBool};
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;

impl Icons {
    /// The button of an app at a place.
    pub fn at(&self, p: POINT, look: &Look) -> Option<String> {
        let there = |r: &RECT| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom;
        self.pieces.iter().find(|i| i.base.is_some() && i.key.starts_with("Appid: ") && !i.motion.gone && there(&i.area)).filter(|_| !look.labels).map(|i| i.key.clone())
    }

    pub fn pull(&mut self, id: &str, look: &Look) -> Result<()> {
        let Some(i) = self.find(id) else { return Ok(()) };
        let i = &self.pieces[i];
        let Some((face, _)) = i.layers.last() else { return Ok(()) };
        self.hand = Some(pulled::Hand::new(&self.cv, id.into(), i.area, &face.Brush()?, i.size, self.accent, look.paper)?);
        self.faint(id, true);
        Ok(())
    }

    pub(super) fn faint(&mut self, id: &str, on: bool) {
        for i in self.pieces.iter_mut().filter(|i| i.of(id)) {
            (i.motion.faint, i.motion.fresh) = (on, true);
        }
    }

    pub fn pulled(&self) -> bool {
        self.hand.as_ref().is_some_and(|h| !h.landing())
    }

    pub fn let_go(&mut self, back: bool) -> Option<Landing> {
        let h = self.hand.as_mut().filter(|h| !h.landing())?;
        let (id, area, done) = (h.key.clone(), h.area(), Arc::new(AtomicBool::new(false)));
        let zone = h.zone.filter(|_| !back);
        match zone {
            Some(_) => h.land(done.clone()),
            None => self.hand = None,
        }
        self.faint(&id, false);
        Some(Landing { id, zone: zone?, area, done })
    }
}
