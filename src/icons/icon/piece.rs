//! How an icon looks: layers with a thickness, seen from the front, that turn.
use super::motion::Motion;
use super::super::{state::base::Base, wears::{crackers::Crackers, heap::Heap}};
use crate::canvas::{Canvas, Look};
use crate::frame;
use windows::UI::Composition::*;
use windows::Win32::Foundation::RECT;
use windows::core::*;
use windows_numerics::{Matrix4x4, Vector3};

pub const DEPTH: usize = 6; // layers of an icon's side

/// Something with a thickness that turns towards the pointer: an icon, its badge, the hat on it.
pub struct Piece {
    pub key: String,
    pub to: ContainerVisual, // the layer of its button it is in
    pub face: u64, // which pictures it is made of
    pub area: RECT,
    pub size: f32,
    pub plain: f32, // its size when it looks like the system's own, as a share
    pub swing: f32, // how far it turns, 1 = an app icon
    pub layers: Vec<(SpriteVisual, f32)>, // back to front with their depth in pixels
    pub heap: Option<Heap>, // what a theme lays on it
    pub string: Option<Crackers>, // or hangs on it
    pub motion: Motion,
    pub base: Option<Base>, // what it stands on
}

impl Piece {
    /// Whether it belongs to the button: the icon or its badge.
    pub fn of(&self, id: &str) -> bool {
        self.key.strip_suffix(" badge").unwrap_or(&self.key) == id
    }

    /// Whether it is the icon of an app, which can have windows.
    pub fn leaf(&self) -> bool {
        self.key.starts_with("Appid: ") && self.base.is_some()
    }

    /// Places everything for this moment. `grown`: while it is carried it is a little larger. `room`: there is some above the bar.
    pub fn place(&mut self, look: &Look, grown: f32, room: bool) -> Result<()> {
        let m = &self.motion;
        // how high they jump and how far that may go: at the upper edge of the screen there is little room
        let (lift, most) = if room { (8., 22.) } else { (5., 8.) };
        let (lift, most) = (lift * frame::app(), most * frame::app());
        let (spring, swell) = (1.7, 0.09);

        let (up, t) = (m.rise.0, m.seen.clamp(0., 1.) - 1.);
        // a flat one stays on the bar: it hardly rises, and a press is seen by its size, as Windows does it
        let flat = |k: f32| k + (1. - k) * up;
        let (lift, squeeze) = (lift * flat(0.3), 0.13 / flat(0.72));
        // up from below and a little past its size, then back; closing is the plain way down
        let pop = if m.gone { 1. + 0.65 * t } else { 1. + (spring + 1.) * t * t * t + spring * t * t };
        let now = pop * grown * (1. + swell * m.hop.0 - squeeze * m.dip.0);
        // on a low piece of the bar the mark is close to the icon: a thick one makes room
        let close = if look.skin().low { up } else { 0. };
        let size = now * (self.plain + (1. - self.plain) * up) * if self.base.is_some() { 1. - 0.05 * close } else { 1. };
        // from where it hovers a press brings it most of the way down again
        let push = if m.dip.0 > 0. { 3.5 * frame::app() + 0.6 * lift * m.hop.0.max(0.) } else { 6. * frame::app() } * flat(0.3);
        let drop = if m.gone { -t * 0.3 } else { t * t * 0.35 } * self.size - if self.swing > 0. { look.scale * (up + close) } else { 0. } - (lift * m.hop.0 - push * m.dip.0).min(most);
        let (ax, ay) = (((20. - m.tilt.1 * 16.) * up).to_radians(), (m.tilt.0 * 24. * self.swing * up).to_radians());
        let put = |v: &SpriteVisual, w: f32, h: f32, y: f32| v.SetOffset(Vector3 { X: m.at.0 - w / 2., Y: m.at.1 + y - h / 2., Z: 0. });
        let seen = (m.seen * 1.6).clamp(0., 1.) * if m.faint { 0.25 } else { 1. };
        for (v, depth) in &self.layers {
            put(v, self.size, self.size, drop)?;
            v.SetCenterPoint(Vector3 { X: self.size / 2., Y: self.size / 2., Z: 0. })?;
            v.SetScale(Vector3 { X: size, Y: size, Z: 1. })?;
            v.SetOpacity(seen)?;
            v.SetTransformMatrix(project(ax, ay, -depth * up, self.size))?;
        }
        if let Some(h) = &self.heap {
            put(&h.v, h.size, h.size, drop)?;
            let sway = h.lies.sway();
            h.v.SetRotationAngleInDegrees(6. * sway)?; // around the middle of the icon: to the side, and askew
            h.v.SetCenterPoint(Vector3 { X: h.size / 2., Y: h.size / 2., Z: 0. })?;
            h.v.SetScale(Vector3 { X: size, Y: size, Z: 1. })?;
            h.v.SetOpacity(seen * h.lies.seen())?;
            h.v.SetTransformMatrix(project(ax, ay, 0., h.size))?;
        }
        if let Some(s) = &mut self.string {
            s.place((m.at.0, m.at.1 + drop), self.size * size, now * (1. + 0.12 * up), seen, frame::app())?;
        }
        Ok(())
    }

    /// Every visual of it.
    pub fn visuals(&self) -> impl Iterator<Item = Visual> {
        self.layers.iter().map(|l| l.0.cast()).chain(self.heap.iter().map(|h| h.v.cast())).chain(self.string.iter().map(|s| s.root.cast())).flatten()
    }
}

/// `n` copies of the side under the face, `step` pixels apart.
pub fn stack(cv: &Canvas, to: &ContainerVisual, face: &CompositionSurfaceBrush, side: &CompositionSurfaceBrush, n: usize, step: f32, s: f32) -> Result<Vec<(SpriteVisual, f32)>> {
    (0..=n).rev().map(|k| {
        let v = cv.picture(to, if k == 0 { face } else { side }, s)?;
        v.SetBorderMode(CompositionBorderMode::Soft)?;
        Ok((v, k as f32 * step))
    }).collect()
}

/// One layer at depth `z`, turned around the middle of an icon `s` wide, seen from a distance of five icons.
fn project(ax: f32, ay: f32, z: f32, s: f32) -> Matrix4x4 {
    let (sx, cx, sy, cy) = (ax.sin(), ax.cos(), ay.sin(), ay.cos());
    let (c, d) = (s / 2., s * 5.);
    // row vectors: (x-c, y-c, z) * rotY * rotX, then perspective, then back by c. Positive ax tips the upper edge away.
    let rot = [[cy, sy * sx, -sy * cx], [0., cx, sx], [sy, -cy * sx, cy * cx]];
    let start = |a: usize| -c * rot[0][a] - c * rot[1][a] + z * rot[2][a];
    let row = |r: [f32; 3], w0: f32| {
        let w = w0 - r[2] / d;
        [r[0] + c * w, r[1] + c * w, r[2], w]
    };
    let (a, b, e, t) = (row(rot[0], 0.), row(rot[1], 0.), row(rot[2], 0.), row([start(0), start(1), start(2)], 1.));
    Matrix4x4 { M11: a[0], M12: a[1], M13: a[2], M14: a[3], M21: b[0], M22: b[1], M23: b[2], M24: b[3], M31: e[0], M32: e[1], M33: e[2], M34: e[3], M41: t[0], M42: t[1], M43: t[2], M44: t[3] }
}
