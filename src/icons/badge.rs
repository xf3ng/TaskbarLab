//! The badge of an app: how many messages there are, or whether somebody is there. Windows has no way to ask for it, so it is taken off the
//! picture of the taskbar (`system/badge`). It is in a layer of its button above the icon: whatever becomes of that, it is never covered.
use super::{Icons, icon::{motion::Motion, piece::Piece}};
use crate::{frame, icon, image::{Image, hash}, state::App};
use windows::core::*;

impl Icons {
    /// The badge `i` of the button at `x`, `y`.
    pub(super) fn badge(&mut self, b: &App, i: &Image, (x, y): (f32, f32), rise: (f32, f32, f32), first: bool) -> Result<()> {
        let u = frame::app();
        let key = format!("{} badge", b.id);
        let small = u < frame::dpi() * 0.8;
        let to = if small { (x + 8. * frame::dpi(), y - 9. * frame::dpi()) } else { (x + 9.7 * u, y - 11. * u) };
        let (old, face) = (self.find(&key), hash(i));
        // the highlight of the button shines through its edge: that is no other badge
        let same = self.badges.get(&b.id).is_some_and(|o| !icon::differ(i, o));
        if let Some(o) = old.filter(|o| self.pieces[*o].face == face || same) {
            self.pieces[o].area = b.rect;
            self.pieces[o].motion.go(to);
            return Ok(());
        }
        let n = (i.size as f32 * 1.06).min(if small { 10. * frame::dpi() } else { f32::MAX });
        let to_layer = self.spot(&b.id)?.above;
        let layers = self.stack(&to_layer, i, 2, n * 0.05, n)?;
        self.badges.insert(b.id.clone(), i.clone());
        let mut motion = Motion::new(to, if first { 1. } else { 0. }, rise);
        // another one in place of the old goes on with what that was doing
        if let Some(o) = old {
            let m = &self.pieces[o].motion;
            motion = Motion { seen: 1., at: m.at, tilt: m.tilt, rise: m.rise, hop: m.hop, dip: m.dip, kick: m.kick, ..motion };
            self.discard(o)?;
        }
        self.pieces.push(Piece { key, to: to_layer, face, area: b.rect, size: n, plain: 1. / 1.06, swing: 0.6, layers, heap: None, string: None, motion, base: None });
        Ok(())
    }
}
