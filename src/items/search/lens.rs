//! The magnifying glass in the search box. It is ours, for it moves: it goes with the pointer along the text and makes larger what is below
//! it, leans into the way it goes, and stays on the text while the search is open. The text itself is that of Windows.
use super::super::spring::Spring;
use super::picture::{RING, THICK, ring, sign};
use crate::canvas::{Canvas, color, step};
use crate::{icon, theme::Theme};
use windows::UI::Composition::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const MORE: f32 = 0.85; // how much larger it gets
const ZOOM: f32 = 0.4; // and what is below it: a letter still fits into it

pub struct Lens {
    cv: Canvas,
    glass: SpriteVisual, // round, with the text in it
    fill: CompositionColorBrush,
    round: CompositionRoundedRectangleGeometry,
    text: SpriteVisual,
    rings: [Option<SpriteVisual>; 2], // as the text is, and the one that moves, which is also there at rest when a theme has its own
    root: ContainerVisual,
    made: Option<(bool, i32, &'static str)>,
    dark: bool, // the text is
    home: (f32, f32), // the middle of the ring, in the box
    r: f32, // its outer radius there
    span: (f32, f32), // where the text begins and ends
    size: (f32, f32), // of the box
    x: Spring<1>,
    more: f32, // 0..1
    lean: f32,
    fresh: bool,
}

/// Where it is to be: over the pointer at `p`, but never before its own place or with its edge outside of the box.
fn place(p: Option<f32>, open: bool, home: f32, (from, to): (f32, f32), most: f32) -> f32 {
    match p {
        Some(x) => x.clamp(home, to.min(most).max(home)),
        None if open => ((from + to) / 2.).min(most).max(home),
        None => home,
    }
}

/// How much is seen of the two rings, when it is that far from its rest.
fn shares(m: f32, themed: bool) -> [f32; 2] {
    if themed { [0., 1.] } else { [1. - m, m] }
}

impl Lens {
    pub fn new(cv: &Canvas, to: &ContainerVisual) -> Result<Self> {
        let root = cv.group(to)?;
        let fill = cv.c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let glass = cv.sprite(&root, &fill.cast()?, 0., 0.)?;
        let text = cv.c.CreateSpriteVisual()?;
        glass.Children()?.InsertAtTop(&text)?;
        root.SetIsVisible(false)?;
        Ok(Self { cv: cv.clone(), round: cv.cut(&glass)?, glass, fill, text, rings: [None, None], root, made: None, dark: true, home: (0., 0.), r: 0., span: (0., 0.), size: (0., 0.), x: Spring::new([0.]), more: 0., lean: 0., fresh: false })
    }

    /// Another text, or another place of the glass Windows has there: `at`, with its handle. None = there is none, or it is just drawn.
    pub fn show(&mut self, at: Option<[f32; 4]>, text: &CompositionBrush, span: (f32, f32), size: (f32, f32), dark: bool, t: Option<&'static Theme>) -> Result<()> {
        if let Some([l, t, r, b]) = at {
            // the ring takes most of it, the handle the rest
            let radius = ((r - l) + (b - t)) / 4. * 0.84;
            let home = (l + radius, t + radius);
            if self.made.is_none() {
                self.x = Spring::new([home.0]);
            }
            (self.home, self.r) = (home, radius);
        }
        if self.r == 0. {
            return Ok(());
        }
        self.root.SetIsVisible(true)?;
        (self.span, self.size, self.dark, self.fresh) = (span, size, dark, true);
        self.text.SetBrush(text)?;
        self.text.SetSize(Vector2 { X: size.0, Y: size.1 })?;
        let n = (self.r * 256. / RING * (1. + MORE)).round();
        let made = Some((dark, n as i32, t.map_or("", |t| t.key)));
        if self.made != made {
            for (v, i) in self.rings.iter_mut().zip([sign(if dark { 26. } else { 255. }), ring(super::glass(t))]) {
                let new = self.cv.picture(&self.root, &self.cv.upload(&icon::resize(&i, n as usize))?, n)?;
                new.SetBorderMode(CompositionBorderMode::Soft)?;
                if let Some(old) = v.replace(new) {
                    self.root.Children()?.Remove(&old)?;
                }
            }
            self.made = made;
        }
        Ok(())
    }

    /// One step. `p`: where the pointer is along the box, None = not on it.
    pub fn step(&mut self, p: Option<f32>, open: bool, swift: f32) -> Result<bool> {
        let Some((_, n, theme)) = self.made else { return Ok(false) };
        let (was, goal) = ((self.x.at[0], self.more, self.lean), if p.is_some() || open { 1. } else { 0. });
        let most = self.size.0 - self.r * (1. + MORE) - 3.;
        let to = place(p, open, self.home.0, self.span, most);
        let moves = self.x.step(&[to], 20., 0.8, swift);
        self.more = step(self.more, goal, 7. * swift);
        // it leans back from where it goes
        let by = if swift > 0. { (self.x.at[0] - was.0) / swift / self.r } else { 0. };
        self.lean += ((-by * 1.1).clamp(-22., 22.) - self.lean) * (1. - (-16. * swift).exp());
        if !moves && self.lean.abs() < 0.2 {
            self.lean = 0.;
        }
        if !std::mem::take(&mut self.fresh) && !moves && was == (self.x.at[0], self.more, self.lean) {
            return Ok(false);
        }
        let (m, x, y) = (crate::canvas::soft(self.more), self.x.at[0], self.home.1 + (self.size.1 / 2. - self.home.1) * self.more);
        let (k, z, n) = (1. + MORE * m, 1. + ZOOM * m, n as f32);
        // what is in the glass
        let r = self.r * k * (1. - THICK * 0.7 / RING);
        let d = Vector2 { X: 2. * r, Y: 2. * r };
        self.glass.SetSize(d)?;
        self.glass.SetOffset(Vector3 { X: x - r, Y: y - r, Z: 0. })?;
        self.round.SetSize(d)?;
        self.round.SetCornerRadius(Vector2 { X: r, Y: r })?;
        let (tone, a) = (if self.dark { (246, 250, 255) } else { (46, 52, 62) }, (240. * m) as u8);
        self.fill.SetColor(color(a, tone.0, tone.1, tone.2))?;
        self.text.SetOpacity(m)?;
        self.text.SetScale(Vector3 { X: z, Y: z, Z: 1. })?;
        self.text.SetOffset(Vector3 { X: r - x * z, Y: r - self.size.1 / 2. * z + (self.size.1 / 2. - y), Z: 0. })?;
        for (v, seen) in self.rings.iter().flatten().zip(shares(m, !theme.is_empty())) {
            let s = k / (1. + MORE);
            v.SetCenterPoint(Vector3 { X: n / 2., Y: n / 2., Z: 0. })?;
            v.SetScale(Vector3 { X: s, Y: s, Z: 1. })?;
            v.SetRotationAngleInDegrees(self.lean)?;
            v.SetOffset(Vector3 { X: x - n / 2., Y: y - n / 2., Z: 0. })?;
            v.SetOpacity(seen)?;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_with_the_pointer_but_never_out_of_the_box() {
        let at = |p, open| place(p, open, 20., (40., 90.), 80.);
        assert_eq!([at(None, false), at(Some(5.), false), at(Some(55.), false), at(Some(500.), false), at(None, true)], [20., 20., 55., 80., 65.]);
        // a box without any room
        assert_eq!(place(Some(50.), true, 20., (40., 90.), 10.), 20.);
    }

    #[test]
    fn a_theme_is_seen_at_rest_too() {
        assert_eq!((shares(0., true), shares(1., true)), ([0., 1.], [0., 1.]));
        assert_eq!((shares(0., false), shares(1., false)), ([1., 0.], [0., 1.]));
    }
}
