//! What a theme puts on the icons. How it is drawn is said in `theme`, here is where it is and how it moves.
//!
//!   heap      what lies on those that are not in use, and falls off
//!   crackers  or a string of them that hangs there, and goes off
//!   the hat   on the Start button: only a picture that goes along with it
pub mod crackers;
pub mod heap;

use super::{Icons, icon::{motion::Motion, piece::Piece}};
use crate::{canvas::Look, frame, image::Image, native::Button, theme::Hat};
use windows::UI::Composition::*;
use windows::core::*;

impl Icons {
    /// What the theme lays on an icon.
    pub(super) fn heap(&self, i: &Image, look: &Look) -> Option<(CompositionSurfaceBrush, f32)> {
        let (h, more) = (look.config.theme()?.heap?)(i, i.size as f32 * 0.155);
        Some((self.cv.upload(&h).ok()?, (i.size + 2 * more) as f32 / i.size as f32))
    }

    /// The string the theme hangs on the icon of an app.
    pub(super) fn string(&mut self, id: &str, to: &ContainerVisual, corner: (f32, f32), look: &Look) -> Result<Option<crackers::Crackers>> {
        let Some(c) = look.config.theme().and_then(|t| t.crackers.as_ref()).filter(|_| id.starts_with("Appid: ") && !look.labels) else { return Ok(None) };
        let (theme, u) = (look.config.theme as usize, frame::app());
        if self.parts.as_ref().is_none_or(|p| (p.0, p.1) != (theme, u)) {
            self.parts = Some((theme, u, crackers::Parts::new(&self.cv, c, u)?));
        }
        self.parts.as_ref().map(|p| crackers::Crackers::new(&self.cv, to, &p.2, id, corner, u)).transpose()
    }

    /// The wind blows along the bar, from the left to the right.
    pub fn stir(&mut self, far: f32) {
        let from = self.pieces.iter().map(|p| p.motion.at.0).fold(f32::MAX, f32::min);
        for p in &mut self.pieces {
            let after = (p.motion.at.0 - from) / (900. * frame::app());
            if let Some(s) = &mut p.string {
                s.rope.blow(after, -far);
            }
        }
    }

    /// The hat of Start, whose middle is at `x`, `y`.
    pub(super) fn hat(&mut self, b: &Button, t: &Hat, theme: usize, (x, y): (f32, f32), rise: f32) -> Result<()> {
        let u = frame::app();
        let (to, face) = ((x + t.at.0 * u, y + t.at.1 * u), 1 + theme as u64);
        if let Some(o) = self.find("hat").filter(|o| self.pieces[*o].face == face) {
            self.pieces[o].area = b.rect;
            self.pieces[o].motion.go(to);
        } else {
            if let Some(o) = self.find("hat") {
                self.pieces[o].motion.gone = true;
            }
            let n = (t.size * u).round();
            let above = self.spot(&b.id)?.above;
            let layers = self.stack(&above, &(t.draw)(n as usize * 2), 2, n * 0.03, n)?;
            self.pieces.push(Piece { key: "hat".into(), to: above, face, area: b.rect, size: n, plain: 1., swing: 0.6, layers, heap: None, string: None, motion: Motion::new(to, 0., (rise, rise, 0.)), base: None });
        }
        Ok(())
    }
}
