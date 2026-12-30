//! What is around an icon, and what that says about its app. Nothing below it = it does not run. In the way of Windows the mark is taken
//! from its own taskbar as it is, a short grey one or a longer one in its accent colour, with a highlight. Merged, the app in front is on
//! a tab that hangs from the window (see `tab`) with a pill in the accent colour, and the others that run have a grey dot, as short as that of Windows. How many windows an app
//! has is only told when the pointer is on it (see `peek`). A message and the progress of a copy
//! have a colour in any case.
//!
//! These are shapes only. What they are made of is up to the material of the taskbar, see `skin`.
use super::super::icon::motion::Beat;
use crate::canvas::{Canvas, Look, color};
use crate::config::MERGED;
use crate::{bar::here, frame, hue::ink, state::{Mark, TONES, Tone}};
use std::sync::atomic::Ordering::Relaxed;
use windows::UI::{Color, Composition::*};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const PILL: f32 = 12.; // how long it is for the app in front
const DOT: f32 = 6.; // and for others, as that of Windows. It is not measured: a download that does not know its size has a piece of any length there
const NONE: Tone = [255., 255., 255., 0.];

/// On its way from what it was to what it is.
pub struct Base {
    root: ContainerVisual,
    plate: SpriteVisual, // the highlight
    size: Vector2, // of it
    corner: CompositionRoundedRectangleGeometry,
    stops: [CompositionColorGradientStop; TONES],
    tones: [Tone; TONES],
    state: [Tone; TONES], // without the pointer
    pub seen: Mark,       // as the system draws it
    pub tint: Option<[Tone; TONES]>,
    pub windows: u8,
    pub open: bool, // what this button of Windows opens is there
    mark: (SpriteVisual, CompositionRoundedRectangleGeometry),
    ink: CompositionColorBrush,
    fill: (SpriteVisual, CompositionRoundedRectangleGeometry, CompositionColorBrush), // on it: what is done of a download or a copy
    done: (f32, f32, [f32; 3]), // how much that is, how much of it is seen, and its colour
    done_goal: Option<(f32, [f32; 3])>,
    pill: (f32, Tone), // its length and colour
    pill_goal: (f32, Tone),
    quiet: bool, // the pill of an app that only runs
    foot: f32,   // how far from the middle of the bar it is, on its way when the material changes
    pub active: bool,
}

/// What `light` has to know beside the icon itself.
pub struct Signs<'a> {
    pub told: Option<Option<&'a str>>, // which one Windows has said is in front, or that none is
    pub fore: Option<&'a str>, // which one is, as far as it is known
    pub sure: bool, // its mark says so too: then no other one is, however long its mark
    pub pills: [Mark; 2],      // the mark of an app that runs and of the one in front, as last seen
    pub glow: f32,             // how strong the system lights up the button of the window in front
    pub accent: [f32; 3],
}

impl Base {
    pub fn new(cv: &Canvas, plates: &ContainerVisual) -> Result<Self> {
        let c = &cv.c;
        let root = cv.group(plates)?;
        let g = c.CreateLinearGradientBrush()?;
        g.SetEndPoint(Vector2 { X: 1., Y: 0. })?;
        let stops: Vec<_> = (0..TONES).map(|i| {
            let s = c.CreateColorGradientStopWithOffsetAndColor(i as f32 / (TONES - 1) as f32, color(0, 0, 0, 0))?;
            g.ColorStops()?.Append(&s)?;
            Ok(s)
        }).collect::<Result<_>>()?;
        let plate = cv.sprite(&root, &g.cast()?, 0., 0.)?;
        let corner = cv.cut(&plate)?;
        let ink = c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let mark = cv.sprite(&root, &ink.cast()?, 0., 0.)?;
        let mark = (mark.clone(), cv.cut(&mark)?);
        let paint = c.CreateColorBrushWithColor(color(0, 0, 0, 0))?;
        let fill = cv.sprite(&root, &paint.cast()?, 0., 0.)?;
        let fill = (fill.clone(), cv.cut(&fill)?, paint);
        let pill = (0., [128., 128., 128., 0.]);
        Ok(Self { root, size: Vector2::default(), plate, corner, stops: stops.try_into().unwrap(), tones: [NONE; TONES], state: [NONE; TONES], seen: Mark::default(), tint: None, windows: 0, open: false, mark, ink, fill, done: (0., 0., [0.; 3]), done_goal: None, pill, pill_goal: pill, quiet: false, foot: 0., active: false })
    }

    pub fn remove(&self, plates: &ContainerVisual) -> Result<()> {
        plates.Children()?.Remove(&self.root)
    }

    /// Makes the plate as big as it is on this material.
    fn fit(&mut self, look: &Look) -> Result<()> {
        let (room, along, round) = (look.skin().room() * look.scale, 40. * frame::app(), 4. * look.scale);
        let s = if look.wide() { Vector2 { X: along, Y: room } } else { Vector2 { X: room, Y: along } };
        if s != self.size {
            self.size = s;
            self.plate.SetSize(s)?;
            self.corner.SetSize(s)?;
            self.corner.SetCornerRadius(Vector2 { X: round, Y: round })?;
        }
        Ok(())
    }

    /// Sets the goals: what it is to say from now on.
    pub fn light(&mut self, key: &str, s: &Signs, look: &Look) {
        let u = frame::app();
        let long = leads(&self.seen, self.tint.is_some(), key, s, u);
        self.active = s.told.map_or(long, |id| id == Some(key));
        let mark = if self.active == long || self.seen.progress(u) { self.seen } else {
            let m = s.pills[self.active as usize];
            let other = Mark { width: if self.active { 16. } else { 6. } * u, ..self.seen };
            if m.width > 0. { m } else { other }
        };
        let merged = look.config.mark == MERGED;
        let lit = self.open || self.active && !merged;
        // on the tab of the app in front there is no room for another colour, and it is seen anyway
        self.state = self.tint.filter(|_| !(merged && self.active)).unwrap_or([[255., 255., 255., if lit { s.glow * look.skin().calm() } else { 0. }]; TONES]);
        // a message and the progress of a copy keep the length and the colour the system gives them
        let own = merged && self.tint.is_none() && !self.seen.progress(u);
        let line = self.seen.progress(u);
        self.done_goal = line.then(|| (self.seen.done, [2, 1, 0].map(|c| self.seen.color[c] as f32)));
        let ([red, green, blue], strong) = if line {
            // what is still to be done
            quiet(if merged && self.active { look.skin().bright() } else { look.lit })
        } else if !own {
            ([mark.color[2] as f32, mark.color[1] as f32, mark.color[0] as f32], 1.)
        } else if self.active {
            (ink(s.accent, if look.paper { [246.; 3] } else { [30.; 3] }), 1.)
        } else {
            quiet(look.lit)
        };
        // a theme has a colour of its own for the app in front, but not for a message or the progress of a copy
        let gold = look.config.theme().and_then(|t| t.pill).filter(|_| self.active && self.tint.is_none() && !self.seen.progress(u));
        let on = if merged { look.skin().bright() } else { look.lit };
        let [red, green, blue] = gold.map_or([red, green, blue], |g| g[on as usize]);
        self.quiet = (own || line) && !self.active;
        let runs = mark.width > 2.;
        self.pill_goal = (if !runs { 0. } else if !own { mark.width } else if self.active { PILL * u } else { DOT * u }, [red, green, blue, if runs { strong } else { 0. }]);
    }

    /// One step. `at` = the middle of its button, `over` = the pointer is there, `dip` = how far the icon is pushed into it.
    /// `leaf`: with the pointer a tab comes below it instead of a light. `waits`: the tab still goes back from
    /// another one, and the mark comes with it.
    /// True when something changed.
    #[allow(clippy::too_many_arguments)]
    pub fn step(&mut self, b: &Beat, look: &Look, at: (f32, f32), there: bool, over: bool, dip: f32, hover: f32, leaf: bool, waits: bool, moved: bool) -> Result<bool> {
        let fade = 1. - (-34. * b.dt).exp();
        let light = 1. - (if over { -45. } else { -26. } * b.swift()).exp(); // there at once
        let mut changed = moved;
        let foot = look.skin().foot();
        if self.foot != foot {
            let d = foot - self.foot;
            self.foot = if d.abs() < 0.05 || self.foot == 0. { foot } else { self.foot + d * (1. - (-12. * b.dt).exp()) };
            changed = true;
        }
        // the light: what the button says, and the pointer on top of it
        let is = if there { 1. } else { 0. };
        let hover = if leaf { 0. } else { hover };
        let goal: [Tone; TONES] = std::array::from_fn(|k| {
            let s = self.state[k];
            let more = if over { hover * (1. - s[3]).max(0.3) } else { 0. };
            if s[3] < 0.004 { [255., 255., 255., more * is] } else { [s[0] + (255. - s[0]) * more, s[1] + (255. - s[1]) * more, s[2] + (255. - s[2]) * more, (s[3] + more).min(1.) * is] }
        });
        for k in 0..TONES {
            if self.tones[k] != goal[k] {
                self.tones[k] = blend(self.tones[k], goal[k], light);
                self.stops[k].SetColor(paint(self.tones[k]))?;
                changed = true;
            }
        }
        // on that tab it has to be told from the tab
        let goal = if leaf && over && self.quiet && self.pill_goal.0 > 0. { let ([r, g, b], a) = quiet(look.skin().bright()); (self.pill_goal.0, [r, g, b, a]) } else { self.pill_goal };
        let [red, green, blue, _] = goal.1;
        let to = if there && !(waits && self.active) { goal } else { (0., [red, green, blue, 0.]) };
        if self.pill != to {
            let d = to.0 - self.pill.0;
            self.pill = (if d.abs() < 0.3 { to.0 } else { self.pill.0 + d * b.near() }, blend(self.pill.1, to.1, fade));
            self.ink.SetColor(paint(self.pill.1))?;
            changed = true;
        }
        let was = self.done;
        if let Some((share, c)) = self.done_goal.filter(|_| there) {
            // it is there at once as far as it is, and grows from then on
            let d = share - was.0;
            let at = if was.1 == 0. || d.abs() < 0.004 { share } else { was.0 + d * b.near() };
            self.done = (at, 1f32.min(was.1 + 6. * b.dt), c);
        } else {
            self.done.1 = (was.1 - 6. * b.dt).max(0.);
        }
        if self.done != was {
            let [r, g, b] = self.done.2;
            self.fill.2.SetColor(paint([r, g, b, self.done.1]))?;
            changed = true;
        }
        if changed {
            self.fit(look)?;
            self.place(look, at, dip)?;
        }
        Ok(changed)
    }

    fn place(&self, look: &Look, at: (f32, f32), dip: f32) -> Result<()> {
        let (wide, scale, s) = (look.wide(), look.scale, self.size);
        // a press pushes it down with the icon
        let k = 1. - 0.07 * dip.clamp(-0.4, 1.);
        self.plate.SetOffset(Vector3 { X: at.0 - s.X / 2., Y: at.1 - s.Y / 2., Z: 0. })?;
        self.plate.SetCenterPoint(Vector3 { X: s.X / 2., Y: s.Y / 2., Z: 0. })?;
        self.plate.SetScale(Vector3 { X: k, Y: k, Z: 1. })?;
        let (thin, off) = ((3. * scale).round(), self.foot * scale);
        let (x, y) = if wide { (at.0, at.1 + off) } else { (at.0 + if here().mirror.load(Relaxed) { off } else { -off }, at.1) };
        let (w, h) = if wide { (self.pill.0, thin) } else { (thin, self.pill.0) };
        let (v, shape) = &self.mark;
        v.SetSize(Vector2 { X: w, Y: h })?;
        v.SetOffset(Vector3 { X: x - w / 2., Y: y - h / 2., Z: 0. })?;
        shape.SetSize(Vector2 { X: w, Y: h })?;
        shape.SetCornerRadius(Vector2 { X: w.min(h) / 2., Y: w.min(h) / 2. })?;
        // below what is done the rest is only a thin line
        let slim = 1. - 0.6 * self.done.1;
        v.SetCenterPoint(Vector3 { X: w / 2., Y: h / 2., Z: 0. })?;
        v.SetScale(if wide { Vector3 { X: 1., Y: slim, Z: 1. } } else { Vector3 { X: slim, Y: 1., Z: 1. } })?;
        let (v, shape, _) = &self.fill;
        let long = if self.done.1 > 0. { self.pill.0 * self.done.0 } else { 0. };
        let s = if wide { Vector2 { X: long, Y: h } } else { Vector2 { X: w, Y: long } };
        v.SetSize(s)?;
        v.SetOffset(Vector3 { X: x - w / 2., Y: y - h / 2., Z: 0. })?;
        shape.SetSize(s)?;
        shape.SetCornerRadius(Vector2 { X: s.X.min(s.Y) / 2., Y: s.X.min(s.Y) / 2. })
    }
}

/// Whether an app is in front, as its mark tells it. That of a message or of the progress of a copy is long too, wherever the window is, and so is
/// the piece that runs to and fro while a program does not know how much there is to be fetched.
fn leads(seen: &Mark, tinted: bool, key: &str, s: &Signs, u: f32) -> bool {
    if tinted || s.sure || seen.progress(u) { s.fore == Some(key) } else { seen.width > 9. * u }
}

/// The colour of a pill that is not to draw the eye, on something light or dark, and how strong it is.
fn quiet(light: bool) -> ([f32; 3], f32) {
    if light { ([0.; 3], 0.45) } else { ([255.; 3], 0.58) }
}

fn paint(t: Tone) -> Color {
    let v = |x: f32| x.clamp(0., 255.).round() as u8;
    color(v(t[3] * 255.), v(t[0]), v(t[1]), v(t[2]))
}

/// A step from one tone to the other. One that was not there has no colour of its own to start from.
fn blend(a: Tone, b: Tone, k: f32) -> Tone {
    if b[3] < 0.004 && a[3] < 0.008 {
        return b; // neither can be seen, whatever their colours are: it has arrived
    }
    let a = if a[3] < 0.004 { [b[0], b[1], b[2], a[3]] } else { a };
    let b = if b[3] < 0.004 { [a[0], a[1], a[2], b[3]] } else { b };
    std::array::from_fn(|i| { let d = b[i] - a[i]; if d.abs() < if i == 3 { 0.004 } else { 1. } { b[i] } else { a[i] + d * k } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_app_is_in_front_whatever_the_marks_say() {
        let mark = |width: f32| Mark { width, ..Default::default() };
        let signs = |fore: Option<&'static str>, sure| Signs { told: None, fore, sure, pills: Default::default(), glow: 0., accent: [0.; 3] };
        let s = signs(Some("a"), true);
        assert!(leads(&mark(16.), false, "a", &s, 1.) && leads(&mark(24.), false, "a", &s, 1.), "also while it fetches something itself");
        assert!([6., 13., 16., 24.].iter().all(|w| !leads(&mark(*w), false, "b", &s, 1.)));
        // it is not known, or the picture says something else: the picture counts, but for a download
        for s in [signs(None, false), signs(Some("a"), false)] {
            assert!(leads(&mark(16.), false, "b", &s, 1.) && !leads(&mark(24.), false, "b", &s, 1.) && !leads(&mark(6.), false, "a", &s, 1.));
        }
    }
}
