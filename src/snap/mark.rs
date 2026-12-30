//! What is drawn on a chosen part before it is copied: boxes, arrows, lines, words, and what must not be read. A mark belongs to what is
//! below it on the screen, so its places are pixels of the frozen screen and it stays there when the part around it gets another size.
use super::{choice::{At, inside, meet}, parts::{HIGH, Sheet}};
use crate::{frame::Picture, light, pen::{self, Area, Side}, settings::words::T};
use std::cell::Cell;
use windows::Win32::Foundation::RECT;
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Box,
    Arrow,
    Pen,
    Glow, // a broad pen what is below can be read through
    Text,
    Veil, // nothing below can be read any more
}
const KINDS: [Kind; 6] = [Kind::Box, Kind::Arrow, Kind::Pen, Kind::Glow, Kind::Text, Kind::Veil];
pub const COLORS: [[f32; 3]; 4] = [[229., 52., 43.], [255., 212., 0.], [23., 163., 74.], [27., 28., 31.]];
/// How many steps the wheel has.
pub const STEPS: usize = 5;
const LETTERS: usize = 1000; // in one text

/// What can be clicked in the second row.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Kind(Kind),
    Color(usize),
    Undo,
}

impl Item {
    pub fn name(self) -> &'static str {
        match self {
            Item::Kind(Kind::Box) => T("方框　　按住 Shift：正方形", "方框　　按住 Shift：正方形", "Box    Shift: a square"),
            Item::Kind(Kind::Arrow) => T("箭头　　按住 Shift：走直线", "箭頭　　按住 Shift：走直線", "Arrow    Shift: straight"),
            Item::Kind(Kind::Pen) => T("画笔", "畫筆", "Pen"),
            Item::Kind(Kind::Glow) => T("荧光笔　　按住 Shift：走直线", "螢光筆　　按住 Shift：走直線", "Highlighter    Shift: straight"),
            Item::Kind(Kind::Text) => T("文字　　单击一处就能打字", "文字　　按一下即可輸入", "Text    click a place and type"),
            Item::Kind(Kind::Veil) => T("马赛克　　拖动遮住一块", "馬賽克　　拖曳遮住一塊", "Mosaic    drag over what to hide"),
            Item::Color(0) => T("红色", "紅色", "Red"),
            Item::Color(1) => T("黄色", "黃色", "Yellow"),
            Item::Color(2) => T("绿色", "綠色", "Green"),
            Item::Color(_) => T("黑色", "黑色", "Black"),
            Item::Undo => T("撤销　　Ctrl+Z", "復原　　Ctrl+Z", "Undo    Ctrl+Z"),
        }.say()
    }
}

/// What the next mark is made with. Every kind keeps its own colour and size.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Brush {
    pub kind: Kind,
    color: [usize; 6],
    step: [usize; 6],
}

// as it was used last, until the program ends
thread_local! { static LAST: Cell<Brush> = const { Cell::new(Brush { kind: Kind::Box, color: [0, 0, 0, 1, 0, 0], step: [1; 6] }) }; }

impl Brush {
    fn color(&self) -> usize {
        self.color[self.kind as usize]
    }

    pub fn step(&self) -> usize {
        self.step[self.kind as usize]
    }

    /// How broad it is, the size of its letters or of its blocks, in logical pixels.
    fn wide(&self) -> f32 {
        let all: [f32; STEPS] = match self.kind {
            Kind::Box | Kind::Arrow | Kind::Pen => [2., 3., 5., 8., 12.],
            Kind::Glow => [12., 18., 24., 34., 48.],
            Kind::Text => [14., 18., 24., 34., 48.],
            Kind::Veil => [6., 9., 13., 18., 26.],
        };
        all[self.step()]
    }
}

type Point = (f32, f32);

#[derive(Clone, PartialEq, Debug)]
pub struct Mark {
    kind: Kind,
    color: [f32; 3],
    wide: f32, // in pixels, as all here
    points: Vec<Point>, // the first and the last one, or the whole way
    text: String,
    room: f32, // for the letters, to the right
}

impl Mark {
    fn ends(&self) -> (Point, Point) {
        (self.points[0], self.points[self.points.len() - 1])
    }

    fn span(&self) -> Area {
        self.points.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)])
    }

    fn block(&self) -> Option<pen::Block> {
        pen::block(&self.text, self.wide, self.room.max(self.wide)).map_err(|e| log!("ERROR no letters on the picture: {e}")).ok()
    }

    /// Where it can be seen.
    fn reach(&self) -> RECT {
        let [mut l, mut t, mut r, mut b] = self.span();
        let by = match self.kind {
            Kind::Arrow => self.wide * 2.6 + 8.,
            Kind::Veil => 0.,
            Kind::Text => {
                let (w, h) = self.block().map_or((0., 0.), |b| (b.size.0.max(b.end[2]), b.size.1.max(b.end[3])));
                (r, b) = (l + w, t + h);
                6. + self.wide * 0.2
            }
            _ => self.wide / 2. + 2.,
        };
        (l, t, r, b) = (l - by, t - by, r + by, b + by);
        RECT { left: l.floor() as i32, top: t.floor() as i32, right: r.ceil() as i32 + 1, bottom: b.ceil() as i32 + 1 }
    }

    /// Too little to be meant.
    fn slight(&self) -> bool {
        let [l, t, r, b] = self.span();
        match self.kind {
            Kind::Pen | Kind::Glow => false,
            Kind::Text => self.text.trim().is_empty(),
            Kind::Arrow => (r - l).hypot(b - t) < 6.,
            Kind::Box | Kind::Veil => (r - l).max(b - t) < 5.,
        }
    }

    /// The way of a hand, without its smallest corners.
    fn way(&self) -> Vec<Point> {
        let p = &self.points;
        let mut all: Vec<Point> = (0..p.len()).map(|i| if i == 0 || i + 1 == p.len() { p[i] } else {
            ((p[i - 1].0 + 2. * p[i].0 + p[i + 1].0) / 4., (p[i - 1].1 + 2. * p[i].1 + p[i + 1].1) / 4.)
        }).collect();
        if all.len() == 1 {
            all.push((all[0].0 + 0.1, all[0].1)); // a dot
        }
        all
    }

    /// What lies at `r` with it, over what is there now.
    fn over(&self, ground: &mut Sheet, r: &RECT) -> Option<Picture> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let at = |p: Point| (p.0 - r.left as f32, p.1 - r.top as f32);
        let ink = |p: &pen::Pen| p.ink(self.color, 1.);
        let draw = |f: &dyn Fn(&pen::Pen) -> Result<()>| pen::draw((w as f32, h as f32), 1., f);
        match self.kind {
            Kind::Box => draw(&|p| {
                let ([l, t, r, b], by) = (self.span(), self.wide / 2.);
                let ((l, t), (r, b)) = (at((l, t)), at((r, b)));
                p.frame([l - by, t - by, r + by, b + by], by + self.wide, self.wide, &ink(p)?);
                Ok(())
            }),
            Kind::Arrow => draw(&|p| {
                let (from, to) = self.ends();
                let ((x0, y0), (x1, y1)) = (at(from), at(to));
                let long = (x1 - x0).hypot(y1 - y0).max(0.1);
                let (dx, dy) = ((x1 - x0) / long, (y1 - y0) / long);
                let head = (self.wide * 4. + 6.).min(long);
                let half = head * 0.55;
                let foot = (x1 - dx * head, y1 - dy * head);
                let i = ink(p)?;
                p.line(&[(x0, y0), (foot.0 + dx, foot.1 + dy)], self.wide, &i)?;
                p.area(&[(x1, y1), (foot.0 - dy * half, foot.1 + dx * half), (foot.0 + dy * half, foot.1 - dx * half)], &i)
            }),
            Kind::Pen => draw(&|p| p.line(&self.way().into_iter().map(at).collect::<Vec<_>>(), self.wide, &ink(p)?)),
            Kind::Text => {
                let b = self.block()?;
                draw(&|p| { p.lay(&b, at(self.points[0]), &ink(p)?); Ok(()) })
            }
            Kind::Glow => {
                let mask = draw(&|p| p.line(&self.way().into_iter().map(at).collect::<Vec<_>>(), self.wide, &ink(p)?))?;
                let mut out = part(ground, r);
                // on something dark a colour that only takes light away would not be seen
                let (sum, n) = out.px.chunks_exact(4).zip(mask.px.chunks_exact(4)).filter(|(_, m)| m[3] > 0).fold((0u64, 1u64), |(s, n), (p, _)| (s + p[0] as u64 + 4 * p[1] as u64 + 3 * p[2] as u64, n + 8));
                let dark = sum / n < 110;
                for (p, m) in out.px.chunks_exact_mut(4).zip(mask.px.chunks_exact(4)).filter(|(_, m)| m[3] > 0) {
                    let a = m[3] as f32 / 255.;
                    for c in 0..3 {
                        let (is, own) = (p[c] as f32, self.color[2 - c]);
                        let to = if dark { is + (own - is) * 0.42 } else { is * (own + (255. - own) * 0.12) / 255. };
                        p[c] = (is + (to - is) * a).clamp(0., 255.) as u8;
                    }
                }
                Some(out)
            }
            Kind::Veil => Some(self.veil(ground, r)),
        }
    }

    /// Blocks that look like what was there and tell nothing of it: from ordinary ones, each as bright as what it covers, words have been
    /// read again. Here only the colour of a wide patch is true, and what differs from it is made up.
    fn veil(&self, ground: &mut Sheet, r: &RECT) -> Picture {
        let Some(all) = meet(&self.reach(), &RECT { left: 0, top: 0, right: ground.w, bottom: ground.h }) else { return part(ground, r) };
        let was = part(ground, &all);
        let (n, w, h) = ((self.wide.round() as i32).max(4), was.w, was.h);
        let patch = n * 6;
        let mean = |l: i32, t: i32, to: (i32, i32)| {
            let (mut sum, mut square, mut k) = ([0f64; 3], 0f64, 0f64);
            for y in t..to.1.min(h) {
                for p in was.px[((y * w + l) * 4) as usize..((y * w + to.0.min(w)) * 4) as usize].chunks_exact(4) {
                    (0..3).for_each(|c| sum[c] += p[c] as f64);
                    square += (p[1] as f64).powi(2);
                    k += 1.;
                }
            }
            (sum.map(|s| (s / k) as f32), (square / k - (sum[1] / k).powi(2)).max(0.).sqrt() as f32)
        };
        // the same everywhere, or it would tell where there is something
        let rough = mean(0, 0, (w, h)).1.clamp(14., 46.);
        let across = (w + patch - 1) / patch;
        let tones: Vec<[f32; 3]> = (0..(h + patch - 1) / patch).flat_map(|y| (0..across).map(move |x| (x, y))).map(|(x, y)| mean(x * patch, y * patch, ((x + 1) * patch, (y + 1) * patch)).0.map(|v| (v / 12.).round() * 12.)).collect();
        let chance = |x: i32, y: i32| {
            let k = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
            let k = (k ^ k >> 15).wrapping_mul(0x2C1B_3C6D);
            let k = (k ^ k >> 12).wrapping_mul(0x297A_2D39);
            ((k ^ k >> 15) % 1000) as f32 / 500. - 1.
        };
        let mut out = part(ground, r);
        for y in 0..out.h {
            for x in 0..out.w {
                let (ax, ay) = (x + r.left - all.left, y + r.top - all.top);
                if ax < 0 || ay < 0 || ax >= w || ay >= h {
                    continue;
                }
                let tone = tones[(ay / patch * across + ax / patch) as usize];
                let by = chance(ax / n, ay / n) * rough;
                let o = ((y * out.w + x) * 4) as usize;
                // at the end of what a colour can be it goes the other way, so that white paper gets grey blocks too
                (0..3).for_each(|c| out.px[o + c] = { let v = tone[c] + by; if !(0. ..=255.).contains(&v) { tone[c] - by } else { v } }.clamp(0., 255.) as u8);
            }
        }
        out
    }
}

fn part(s: &mut Sheet, r: &RECT) -> Picture {
    let wide = s.w as usize * 4;
    let px = s.px();
    Picture { w: r.right - r.left, h: r.bottom - r.top, px: (r.top as usize..r.bottom as usize).flat_map(|y| &px[y * wide + r.left as usize * 4..y * wide + r.right as usize * 4]).copied().collect() }
}

/// All marks on the frozen screen, and the one that is being made.
pub struct Art {
    pub on: bool, // the second row is there, and the pointer draws
    pub sheet: Sheet, // the screen with those that are done
    marks: Vec<Mark>,
    now: Option<Mark>,
    pub brush: Brush,
    half: Option<u16>, // of a letter that comes in two
    pub dirty: Vec<RECT>, // has to be painted again
}

impl Art {
    pub fn new(bright: &Sheet) -> Result<Self> {
        let sheet = Sheet::new(bright.w, bright.h)?;
        sheet.take(bright, &RECT { left: 0, top: 0, right: bright.w, bottom: bright.h });
        Ok(Self { on: true, sheet, marks: vec![], now: None, brush: LAST.get(), half: None, dirty: vec![] })
    }

    pub fn any(&self) -> bool {
        !self.marks.is_empty() || self.now.as_ref().is_some_and(|m| m.kind == Kind::Text)
    }

    pub fn typing(&self) -> bool {
        self.now.as_ref().is_some_and(|m| m.kind == Kind::Text)
    }

    /// Something is being pulled.
    pub fn pulls(&self) -> bool {
        self.now.is_some() && !self.typing()
    }

    fn soil(&mut self) {
        self.dirty.extend(self.now.as_ref().map(Mark::reach));
    }

    pub fn press(&mut self, at: At, on: &RECT, scale: f32) {
        self.settle();
        if !inside(on, at) {
            return;
        }
        let b = self.brush;
        let mut p = (at.0 as f32, at.1 as f32);
        if b.kind == Kind::Text {
            p.1 -= b.wide() * scale * 0.7; // the pointer is in the middle of the first line
        }
        self.now = Some(Mark { kind: b.kind, color: COLORS[b.color()], wide: b.wide() * scale, points: vec![p], text: String::new(), room: on.right as f32 - p.0 });
        self.soil();
    }

    /// `straight`: only along lines that lie flat, stand upright or go half between, or a square.
    pub fn pull(&mut self, at: At, on: &RECT, straight: bool) {
        self.soil();
        let Some(m) = &mut self.now else { return };
        let mut p = (at.0.clamp(on.left, on.right - 1) as f32, at.1.clamp(on.top, on.bottom - 1) as f32);
        let from = m.points[0];
        let (dx, dy) = (p.0 - from.0, p.1 - from.1);
        match m.kind {
            Kind::Text => return,
            Kind::Box if straight => {
                let n = dx.abs().min(dy.abs());
                p = (from.0 + n.copysign(dx), from.1 + n.copysign(dy));
            }
            Kind::Arrow | Kind::Glow if straight => {
                let turn = (dy.atan2(dx) / std::f32::consts::FRAC_PI_4).round() * std::f32::consts::FRAC_PI_4;
                let long = dx * turn.cos() + dy * turn.sin();
                p = (from.0 + long * turn.cos(), from.1 + long * turn.sin());
            }
            Kind::Pen | Kind::Glow => {
                let last = m.points[m.points.len() - 1];
                if (p.0 - last.0).hypot(p.1 - last.1) >= 2. {
                    m.points.push(p);
                }
                return self.soil();
            }
            _ => {}
        }
        m.points.truncate(1);
        m.points.push(p);
        self.soil();
    }

    /// What is being made is done. Whether it was anything.
    pub fn settle(&mut self) -> bool {
        self.soil();
        self.half = None;
        let Some(mut m) = self.now.take() else { return false };
        m.text.truncate(m.text.trim_end().len());
        if m.slight() {
            return false;
        }
        self.bake(&m);
        self.marks.push(m);
        true
    }

    /// The letters that are being typed are not wanted.
    pub fn drop(&mut self) {
        self.soil();
        self.now = None;
    }

    fn bake(&mut self, m: &Mark) {
        let all = RECT { left: 0, top: 0, right: self.sheet.w, bottom: self.sheet.h };
        if let Some(r) = meet(&m.reach(), &all) && let Some(p) = m.over(&mut self.sheet, &r) {
            self.sheet.lay(&p, r.left, r.top);
        }
    }

    pub fn undo(&mut self, bright: &Sheet) {
        if self.now.is_some() {
            return self.drop();
        }
        // one may have been drawn over another: all of them once more
        for m in &self.marks {
            self.sheet.take(bright, &m.reach());
        }
        if let Some(m) = self.marks.pop() {
            self.dirty.push(m.reach());
        }
        let all = std::mem::take(&mut self.marks);
        all.iter().for_each(|m| self.bake(m));
        self.marks = all;
    }

    pub fn pick(&mut self, i: Item, scale: f32) {
        match i {
            Item::Kind(k) => {
                self.settle();
                self.brush.kind = k;
            }
            Item::Color(c) => self.brush.color[self.brush.kind as usize] = c,
            Item::Undo => return,
        }
        self.renew(scale);
    }

    pub fn wheel(&mut self, up: bool, scale: f32) {
        let s = &mut self.brush.step[self.brush.kind as usize];
        *s = if up { (*s + 1).min(STEPS - 1) } else { s.saturating_sub(1) };
        self.renew(scale);
    }

    /// Letters that are being typed become as the brush is now.
    fn renew(&mut self, scale: f32) {
        LAST.set(self.brush);
        self.soil();
        if let Some(m) = &mut self.now {
            (m.color, m.wide) = (COLORS[self.brush.color()], self.brush.wide() * scale);
        }
        self.soil();
    }

    /// A unit of text from the keyboard.
    pub fn key(&mut self, u: u16) {
        let half = self.half.take();
        match u {
            0xD800..=0xDBFF => self.half = Some(u),
            0xDC00..=0xDFFF => if let Some(h) = half { self.write(&String::from_utf16_lossy(&[h, u])) },
            8 => {
                self.soil();
                if let Some(m) = &mut self.now { m.text.pop(); }
                self.soil();
            }
            10 => self.write("\n"),
            32..=126 | 160.. => self.write(&String::from_utf16_lossy(&[u])),
            _ => {}
        }
    }

    pub fn write(&mut self, s: &str) {
        self.soil();
        if let Some(m) = self.now.as_mut().filter(|m| m.kind == Kind::Text) {
            // a whole book may be on the clipboard, and all of it is laid out again with every letter
            let room = LETTERS.saturating_sub(m.text.chars().count());
            m.text.extend(s.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).take(room));
        }
        self.soil();
    }

    /// Where the next letter goes, and how high it is.
    pub fn caret(&self) -> Option<(Point, f32)> {
        let m = self.now.as_ref().filter(|m| m.kind == Kind::Text)?;
        let b = m.block()?;
        Some(((m.points[0].0 + b.end[0], m.points[0].1 + b.end[1]), b.end[3] - b.end[1]))
    }

    /// The one that is being made, only within `on`.
    pub fn show(&mut self, on: &RECT) -> Option<(Picture, At)> {
        let m = self.now.as_ref()?;
        let r = meet(&meet(&m.reach(), on)?, &RECT { left: 0, top: 0, right: self.sheet.w, bottom: self.sheet.h })?;
        Some((m.over(&mut self.sheet, &r)?, (r.left, r.top)))
    }
}

// ---------------------------------------------------------------- the second row

const CELL: f32 = 36.;
const DROP: f32 = 30.;

/// What there is, where it is, and how wide the row is, in logical pixels. What hides something has no colour.
pub fn items(kind: Kind) -> (Vec<(Item, Area)>, f32) {
    let (mut x, mut all) = (5., vec![]);
    let mut add = |i: Item, w: f32, gap: f32| {
        x += gap;
        all.push((i, [x, 5., x + w, HIGH - 5.]));
        x += w + 2.;
    };
    KINDS.iter().for_each(|k| add(Item::Kind(*k), CELL, 0.));
    if kind != Kind::Veil {
        (0..COLORS.len()).for_each(|c| add(Item::Color(c), DROP, if c == 0 { 9. } else { 0. }));
    }
    add(Item::Undo, CELL, 9.);
    (all, x + 3.)
}

pub fn row(scale: f32, b: &Brush, hot: Option<Item>, any: bool) -> Option<Picture> {
    let (all, w) = items(b.kind);
    let pale = light::apps();
    pen::draw((w, HIGH), scale, |p| {
        let i = p.inks(pale, light::accent(pale))?;
        let base = if pale { [247., 248., 250.] } else { [43., 47., 55.] };
        let line = p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.14)?;
        p.fill([0., 0., w, HIGH], 10., &p.ink(base, 1.)?);
        p.frame([0., 0., w, HIGH], 10., 1., &line);
        for (k, (item, at)) in all.iter().enumerate() {
            if k > 0 && at[0] - all[k - 1].1[2] > 5. {
                p.fill([at[0] - 6., 12., at[0] - 5., HIGH - 12.], 0., &line);
            }
            let on = *item == Item::Kind(b.kind);
            if on {
                p.fill(*at, 7., &p.ink(light::accent(pale), 0.14)?);
                p.frame(*at, 7., 1.5, &i.accent);
            }
            if hot == Some(*item) && (any || *item != Item::Undo) {
                p.fill(*at, 7., &p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.08)?);
            }
            let (x, y) = ((at[0] + at[2]) / 2., HIGH / 2.);
            let ink = if on { &i.accent } else { &i.text };
            let to = |all: &[Point]| all.iter().map(|q| (x - 9. + q.0, y - 9. + q.1)).collect::<Vec<_>>();
            match item {
                Item::Kind(Kind::Box) => p.frame([x - 8., y - 6.5, x + 8., y + 6.5], 2., 1.5, ink),
                Item::Kind(Kind::Arrow) => { p.line(&to(&[(3., 15.), (15., 3.)]), 1.5, ink)?; p.line(&to(&[(8., 3.), (15., 3.), (15., 10.)]), 1.5, ink)? }
                Item::Kind(Kind::Pen) => p.line(&to(&[(1.5, 13.5), (3.2, 9.), (5.4, 5.6), (7.4, 4.4), (8.3, 5.4), (7.8, 8.), (7., 11.), (7.4, 13.), (8.8, 12.8), (10.6, 10.4), (12.4, 8.8), (13.4, 9.2), (13.2, 11.2), (13.8, 12.6), (16.5, 12.)]), 1.5, ink)?,
                Item::Kind(Kind::Glow) => { p.line(&to(&[(6., 10.5), (13., 2.5), (16., 5.5), (8.5, 13.), (6., 10.5), (5.5, 13.), (3., 15.5), (7., 15.), (8.5, 13.)]), 1.5, ink)? }
                Item::Kind(Kind::Text) => { p.line(&to(&[(3., 5.5), (3., 3.), (15., 3.), (15., 5.5)]), 1.5, ink)?; p.line(&to(&[(9., 3.), (9., 15.5)]), 1.5, ink)?; p.line(&to(&[(6.5, 15.5), (11.5, 15.5)]), 1.5, ink)? }
                Item::Kind(Kind::Veil) => {
                    p.frame([x - 7.5, y - 7.5, x + 7.5, y + 7.5], 1.5, 1.5, ink);
                    p.fill([x - 6., y - 6., x, y], 0., ink);
                    p.fill([x, y, x + 6., y + 6.], 0., ink);
                }
                Item::Color(c) => {
                    if *c == b.color() {
                        p.fill([x - 12., y - 12., x + 12., y + 12.], 12., &i.text);
                        p.fill([x - 10., y - 10., x + 10., y + 10.], 10., &p.ink(base, 1.)?);
                    }
                    p.fill([x - 8., y - 8., x + 8., y + 8.], 8., &p.ink(COLORS[*c], 1.)?);
                    p.frame([x - 8., y - 8., x + 8., y + 8.], 8., 1., &p.ink(if pale { [0.; 3] } else { [255.; 3] }, 0.25)?);
                }
                Item::Undo => p.sign('\u{E7A7}', &p.signs(15., Side::Middle)?, *at, if any { &i.text } else { &line }),
            }
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::words;

    const ON: RECT = RECT { left: 10, top: 10, right: 290, bottom: 190 };

    /// White paper with some black lines on it.
    fn paper() -> Sheet {
        let mut s = Sheet::new(300, 200).unwrap();
        for (i, p) in s.px().chunks_exact_mut(4).enumerate() {
            let (x, y) = (i % 300, i / 300);
            p.copy_from_slice(if y % 20 < 3 && x % 7 < 4 { &[0, 0, 0, 255] } else { &[255; 4] });
        }
        s
    }

    fn art(s: &Sheet, k: Kind) -> Art {
        LAST.set(Brush { kind: k, color: [0, 0, 0, 1, 0, 0], step: [1; 6] });
        Art::new(s).unwrap()
    }

    fn at(s: &mut Sheet, x: i32, y: i32) -> [u8; 3] {
        let o = ((y * s.w + x) * 4) as usize;
        s.px()[o..o + 3].try_into().unwrap()
    }

    #[test]
    fn each_kind_leaves_its_mark_and_undo_takes_it_away() {
        let mut white = paper();
        let was = white.px().to_vec();
        for k in KINDS {
            let mut a = art(&white, k);
            a.press((50, 50), &ON, 1.);
            a.pull((90, 70), &ON, false);
            a.pull((150, 90), &ON, false);
            if k == Kind::Text {
                "a好".encode_utf16().chain("😀".encode_utf16()).for_each(|u| a.key(u));
                assert_eq!(a.now.as_ref().unwrap().text, "a好😀");
            }
            assert!(a.show(&ON).is_some() && a.sheet.px() == was, "{k:?} is only shown until it is done");
            assert!(a.settle() && a.any() && a.now.is_none());
            assert!(a.sheet.px() != was, "{k:?}");
            assert!(a.sheet.px().chunks_exact(4).all(|p| p[3] == 255), "{k:?}: nothing can be seen through");
            let r = a.marks[0].reach();
            assert!(a.sheet.px().chunks_exact(4).zip(was.chunks_exact(4)).enumerate().all(|(i, (p, q))| p == q || inside(&r, (i as i32 % 300, i as i32 / 300))), "{k:?} stays where it says it is");
            a.undo(&white);
            assert!(a.sheet.px() == was && !a.any(), "{k:?}");
            a.undo(&white);
        }
    }

    #[test]
    fn a_click_is_no_box_and_nothing_is_drawn_outside() {
        let white = paper();
        for k in [Kind::Box, Kind::Arrow, Kind::Veil, Kind::Text] {
            let mut a = art(&white, k);
            a.press((50, 50), &ON, 1.);
            assert!(!a.settle(), "{k:?}");
            a.press((5, 50), &ON, 1.);
            assert!(a.now.is_none());
        }
        let mut a = art(&white, Kind::Pen);
        a.press((50, 50), &ON, 1.);
        a.pull((900, -50), &ON, false);
        assert_eq!(a.now.as_ref().unwrap().points[1], (289., 10.));
        let mut a = art(&white, Kind::Pen);
        a.press((55, 50), &ON, 1.);
        assert!(a.settle() && at(&mut a.sheet, 55, 50) == [43, 52, 229], "a dot");
    }

    #[test]
    fn a_long_text_from_the_clipboard_is_cut() {
        let mut a = art(&paper(), Kind::Text);
        a.press((50, 50), &ON, 1.);
        a.write("a\tb\r\n");
        assert_eq!(a.now.as_ref().unwrap().text, "a b\n");
        (0..2).for_each(|_| a.write(&"好".repeat(100_000)));
        a.key(65);
        assert_eq!(a.now.as_ref().unwrap().text.chars().count(), LETTERS);
        assert!(a.show(&ON).is_some() && a.settle());
    }

    #[test]
    fn with_shift_it_is_a_square_and_a_straight_line() {
        let white = paper();
        let mut a = art(&white, Kind::Box);
        a.press((50, 50), &ON, 1.);
        a.pull((20, 150), &ON, true);
        assert_eq!(a.now.as_ref().unwrap().points[1], (20., 80.));
        let mut a = art(&white, Kind::Arrow);
        a.press((50, 50), &ON, 1.);
        a.pull((150, 58), &ON, true);
        let p = a.now.as_ref().unwrap().points[1];
        assert!((p.0 - 150.).abs() < 0.1 && (p.1 - 50.).abs() < 0.1, "{p:?}");
    }

    #[test]
    fn what_is_veiled_tells_nothing_of_the_letters() {
        // the same amount of ink at other places
        let two = [0, 3].map(|by| {
            let mut s = Sheet::new(300, 200).unwrap();
            for (i, p) in s.px().chunks_exact_mut(4).enumerate() {
                p.copy_from_slice(if (i % 300 + by) % 6 < 3 { &[0, 0, 0, 255] } else { &[255; 4] });
            }
            let mut a = art(&s, Kind::Veil);
            a.press((60, 60), &ON, 1.);
            a.pull((239, 119), &ON, false);
            assert!(a.settle());
            let r = a.marks[0].reach();
            assert!(r.left <= 60 && r.top <= 60 && r.right >= 240 && r.bottom >= 120, "all that was dragged over");
            part(&mut a.sheet, &r).px
        });
        assert!(two[0] == two[1]);
        assert!(two[0].chunks_exact(4).any(|p| p[1] != two[0][1]), "it is seen that something is hidden");
    }

    #[test]
    fn the_highlighter_leaves_letters_readable_on_light_and_dark() {
        for (paper, ink) in [(255u8, 0u8), (30, 240)] {
            let mut s = Sheet::new(300, 200).unwrap();
            for (i, p) in s.px().chunks_exact_mut(4).enumerate() {
                let v = if i % 300 % 10 < 2 { ink } else { paper };
                p.copy_from_slice(&[v, v, v, 255]);
            }
            let mut a = art(&s, Kind::Glow);
            a.press((50, 50), &ON, 1.);
            a.pull((200, 50), &ON, true);
            a.settle();
            let (letter, ground) = (at(&mut a.sheet, 101, 50), at(&mut a.sheet, 105, 50));
            assert!((letter[1] as i32 - ground[1] as i32).abs() > 80, "{letter:?} on {ground:?}");
            assert!(ground[2] as i32 - ground[0] as i32 > 40, "it is yellow: {ground:?}");
        }
    }

    #[test]
    fn letters_take_the_brush_while_they_are_typed() {
        let white = paper();
        let mut a = art(&white, Kind::Text);
        a.press((50, 50), &ON, 1.);
        a.write("one\r\ntwo");
        let (p, h) = a.caret().unwrap();
        assert!(p.0 > 60. && p.1 > 50. && h > 12., "{p:?} {h}");
        a.pick(Item::Color(2), 1.);
        a.wheel(true, 1.);
        let m = a.now.as_ref().unwrap();
        assert_eq!((m.color, m.wide, m.text.as_str()), (COLORS[2], 24., "one\ntwo"));
        a.key(8);
        a.key(13);
        assert_eq!(a.now.as_ref().unwrap().text, "one\ntw");
        a.pick(Item::Kind(Kind::Box), 1.);
        assert!(a.now.is_none() && a.marks.len() == 1, "another tool: they are done");
        (0..9).for_each(|_| a.wheel(false, 1.));
        assert_eq!((a.brush.step(), LAST.get().step()), (0, 0));
    }

    #[test]
    fn the_second_row_is_in_order_and_drawn() {
        for lang in 1..4 {
            words::speak(lang);
            assert!(items(Kind::Box).0.iter().all(|i| !i.0.name().is_empty()));
        }
        words::speak(1);
        for (k, n) in [(Kind::Box, 11), (Kind::Veil, 7)] {
            let (all, w) = items(k);
            assert!(all.len() == n && all.windows(2).all(|p| p[0].1[2] < p[1].1[0]) && all[n - 1].1[2] < w);
            let p = row(1.5, &Brush { kind: k, color: [1; 6], step: [2; 6] }, Some(Item::Undo), true).unwrap();
            assert!(p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])) && p.px.chunks_exact(4).any(|q| q[3] > 200));
        }
    }
}
