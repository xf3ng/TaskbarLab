//! An icon that is pulled out of the taskbar: it shakes loose, goes with the pointer, and the place its window would take lights up.
//! Only our picture of it moves. For Windows the button is held all the time, and let go somewhere else, which is nothing.
use crate::canvas::{Canvas, Sheet, color, step};
use crate::{frame, native, system::window::{Zone, screen_at}};
use std::sync::{Arc, atomic::{AtomicBool, Ordering::Relaxed}};
use std::time::Instant;
use windows::UI::Composition::*;
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const CELL: (f32, f32) = (66., 44.); // the small screens on the strip
const EDGE: f32 = 9.;

pub struct Hand {
    pub key: String,
    sheet: Sheet,
    screen: RECT, // the one the sheet lies on
    area: RECT,   // without the taskbar
    icon: SpriteVisual,
    size: f32,
    place: (CompositionRoundedRectangleGeometry, ShapeVisual),
    rect: [f32; 4], // of the place, on its way
    seen: (f32, f32), // of the place, and of the strip
    strip: (ContainerVisual, RECT), // and where it is on the screen
    cells: Vec<(Zone, RECT, CompositionColorBrush)>,
    accent: [f32; 3],
    since: Instant,
    pub zone: Option<Zone>,
    landing: Option<(Arc<AtomicBool>, Instant)>, // let go: until its window is there
}

impl Hand {
    /// Takes the icon of the button \`r\`. \`picture\` is \`n\` pixels wide.
    pub fn new(cv: &Canvas, key: String, r: RECT, picture: &CompositionBrush, n: f32, accent: [f32; 3], paper: bool) -> Result<Self> {
        let u = frame::dpi();
        let sheet = Sheet::with(cv.clone(), w!("taskbar_lab_hand"))?;
        let c = &cv.c;
        let (screen, area) = screen_at(POINT { x: (r.left + r.right) / 2, y: (r.top + r.bottom) / 2 });
        let ink = |a: u8| color(a, accent[0] as u8, accent[1] as u8, accent[2] as u8);
        // the place its window will take
        let shape = c.CreateRoundedRectangleGeometry()?;
        shape.SetCornerRadius(Vector2 { X: 9. * u, Y: 9. * u })?;
        let body = c.CreateSpriteShapeWithGeometry(&shape)?;
        body.SetFillBrush(&c.CreateColorBrushWithColor(ink(74))?)?;
        body.SetStrokeBrush(&c.CreateColorBrushWithColor(ink(220))?)?;
        body.SetStrokeThickness(2. * u)?;
        let v = c.CreateShapeVisual()?;
        v.Shapes()?.Append(&body)?;
        v.SetOpacity(0.)?;
        sheet.root.Children()?.InsertAtTop(&v)?;
        // the strip beside the button, for those who do not want to go far
        let strip = cv.group(&sheet.root)?;
        let (w, h) = ((2. * CELL.0 + 3. * EDGE) * u, (CELL.1 + 2. * EDGE) * u);
        let gap = 13. * u;
        let bar = native::rest(native::bar_rect());
        let (x, y) = ((r.left + r.right) as f32 / 2., (r.top + r.bottom) as f32 / 2.);
        let (x, y) = match native::edge() {
            (false, false) => (x - w / 2., bar.top as f32 - gap - h),
            (false, true) => (x - w / 2., bar.bottom as f32 + gap),
            (true, true) => (bar.right as f32 + gap, y - h / 2.),
            (true, false) => (bar.left as f32 - gap - w, y - h / 2.),
        };
        let (x, y) = (x.clamp(screen.left as f32 + gap, screen.right as f32 - gap - w).round(), y.clamp(screen.top as f32 + gap, screen.bottom as f32 - gap - h).round());
        strip.SetOffset(Vector3 { X: x - screen.left as f32, Y: y - screen.top as f32, Z: 0. })?;
        strip.SetOpacity(0.)?;
        let block = |x: f32, y: f32, w: f32, h: f32, round: f32, b: &CompositionColorBrush| -> Result<SpriteVisual> {
            let v = cv.sprite(&strip, &b.cast()?, w, h)?;
            v.SetOffset(Vector3 { X: x, Y: y, Z: 0. })?;
            let s = cv.cut(&v)?;
            s.SetSize(Vector2 { X: w, Y: h })?;
            s.SetCornerRadius(Vector2 { X: round, Y: round })?;
            Ok(v)
        };
        let (card, line) = if paper { (color(246, 249, 249, 249), color(46, 0, 0, 0)) } else { (color(246, 44, 44, 44), color(56, 255, 255, 255)) };
        block(-1., -1., w + 2., h + 2., 9. * u + 1., &c.CreateColorBrushWithColor(line)?)?;
        block(0., 0., w, h, 9. * u, &c.CreateColorBrushWithColor(card)?)?;
        let mut cells = vec![];
        for (k, z) in Zone::ALL.into_iter().enumerate() {
            let from = (EDGE + if k < 2 { 0. } else { CELL.0 + EDGE }) * u;
            let all = RECT { left: from as i32, top: (EDGE * u) as i32, right: (from + CELL.0 * u) as i32, bottom: ((EDGE + CELL.1) * u) as i32 };
            let (r, m) = (z.of(all), 1.5 * u);
            let b = c.CreateColorBrushWithColor(rest(paper))?;
            block(r.left as f32 + if r.left > all.left { m } else { 0. }, r.top as f32 + if r.top > all.top { m } else { 0. }, (r.right - r.left) as f32 - m, (r.bottom - r.top) as f32 - if r.bottom - r.top < all.bottom - all.top { m } else { 0. }, 3.5 * u, &b)?;
            cells.push((z, RECT { left: r.left + x as i32, top: r.top + y as i32, right: r.right + x as i32, bottom: r.bottom + y as i32 }, b));
        }
        let icon = cv.picture(&sheet.root, &picture.cast()?, n)?;
        icon.SetCenterPoint(Vector3 { X: n / 2., Y: n / 2., Z: 0. })?;
        let strip = (strip, RECT { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 });
        let me = Self { key, sheet, screen, area, icon, size: n, place: (shape, v), rect: [0.; 4], seen: (0., 0.), strip, cells, accent, since: Instant::now(), zone: None, landing: None };
        me.lie()?;
        Ok(me)
    }

    /// Spreads the sheet over the screen it is on.
    fn lie(&self) -> Result<()> {
        // something that covers the whole screen is taken for a full-screen program, and the taskbar would go down behind the windows
        let s = RECT { right: self.screen.right - 1, bottom: self.screen.bottom - 1, ..self.screen };
        self.place.1.SetSize(Vector2 { X: (s.right - s.left) as f32, Y: (s.bottom - s.top) as f32 })?;
        self.sheet.place(s)
    }

    pub fn area(&self) -> RECT {
        self.area
    }

    /// It was let go over a place: that stays lit until \`done\`.
    pub fn land(&mut self, done: Arc<AtomicBool>) {
        self.landing = Some((done, Instant::now()));
    }

    pub fn landing(&self) -> bool {
        self.landing.is_some()
    }

    /// One step. False when it is over and can go.
    pub fn step(&mut self, p: POINT, paper: bool, dt: f32) -> Result<bool> {
        let u = frame::dpi();
        let t = self.since.elapsed().as_secs_f32();
        let near = |q: f32| 1. - (-q * dt).exp();
        if let Some((done, since)) = &self.landing {
            // it waits in the middle of its place, breathing
            let over = done.load(Relaxed);
            self.seen = (step(self.seen.0, if over { 0. } else { 1. }, 6. * dt), step(self.seen.1, 0., 8. * dt));
            let w = since.elapsed().as_secs_f32();
            let k = 1.9 - 0.16 * (w * 5.).sin().abs();
            let (x, y) = (self.rect[0] + self.rect[2] / 2., self.rect[1] + self.rect[3] / 2.);
            self.icon.SetOffset(Vector3 { X: x - self.size / 2., Y: y - self.size / 2., Z: 0. })?;
            self.icon.SetScale(Vector3 { X: k, Y: k, Z: 1. })?;
            self.icon.SetOpacity(self.seen.0 * (w * 5.).min(1.))?;
        } else {
            let (screen, area) = screen_at(p);
            if screen != self.screen {
                // to another screen: the strip stays behind
                (self.screen, self.area) = (screen, area);
                self.strip.0.SetIsVisible(false)?;
                self.strip.1 = RECT::default();
                self.seen.0 = 0.;
                self.lie()?;
            }
            let cell = self.cells.iter().find(|c| self.strip.1.right > 0 && inside(p, c.1)).map(|c| c.0);
            // back over the taskbar means: leave it
            self.zone = cell.or_else(|| (!native::on_bar(p) && inside(p, self.screen)).then(|| Zone::at(p, self.screen)));
            for (z, _, b) in &self.cells {
                b.SetColor(if cell == Some(*z) { color(255, self.accent[0] as u8, self.accent[1] as u8, self.accent[2] as u8) } else { rest(paper) })?;
            }
            if let Some(z) = self.zone {
                let (r, m) = (z.of(self.area), 6. * u);
                let to = [(r.left - self.screen.left) as f32 + m, (r.top - self.screen.top) as f32 + m, (r.right - r.left) as f32 - 2. * m, (r.bottom - r.top) as f32 - 2. * m];
                // the first one opens out of its own middle
                if self.seen.0 == 0. {
                    self.rect = [to[0] + to[2] * 0.02, to[1] + to[3] * 0.02, to[2] * 0.96, to[3] * 0.96];
                }
                (0..4).for_each(|k| self.rect[k] += (to[k] - self.rect[k]) * near(20.));
            }
            self.seen = (step(self.seen.0, if self.zone.is_some() { 1. } else { 0. }, 7. * dt), step(self.seen.1, 1., 7. * dt));
            // it comes loose with a shake
            let shake = if t < 0.5 { 10. * (t * 26.).sin() * (1. - t / 0.5) } else { 0. };
            let big = 1. + 0.55 * (t * 9.).min(1.) + if native::on_bar(p) { 0. } else { 0.25 };
            let k = self.icon.Scale()?.X;
            let k = k + (big - k) * near(18.);
            self.icon.SetOffset(Vector3 { X: (p.x - self.screen.left) as f32 - self.size / 2., Y: (p.y - self.screen.top) as f32 - self.size / 2., Z: 0. })?;
            self.icon.SetScale(Vector3 { X: k, Y: k, Z: 1. })?;
            self.icon.SetRotationAngleInDegrees(shake)?;
        }
        self.place.0.SetOffset(Vector2 { X: self.rect[0], Y: self.rect[1] })?;
        self.place.0.SetSize(Vector2 { X: self.rect[2].max(0.), Y: self.rect[3].max(0.) })?;
        self.place.1.SetOpacity(self.seen.0)?;
        self.strip.0.SetOpacity(self.seen.1)?;
        Ok(!self.landing.as_ref().is_some_and(|l| l.0.load(Relaxed) && self.seen.0 == 0. || l.1.elapsed().as_secs() > 13))
    }
}

fn rest(paper: bool) -> windows::UI::Color {
    if paper { color(28, 0, 0, 0) } else { color(44, 255, 255, 255) }
}

fn inside(p: POINT, r: RECT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}
