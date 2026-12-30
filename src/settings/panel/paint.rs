//! How the window looks: one little picture of the taskbar, the two choices that count most with a drawing each, and the others as lines.
use super::{art::{Art, GROUND, more, rect, tone}, input, place::{self, *}, rows::*, scene::{Look, WAYS}, state::{S, Spot, config}, view};
use crate::{config::Config, hue, settings::{keys::Keys, words::{T, wide}}, snap};
use std::rc::Rc;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::core::*;
use windows_numerics::Matrix3x2;

struct Painter {
    a: Rc<Art>,
    hot: Option<Spot>,
    look: Look,
    ways: [f32; WAYS],
    time: f32,
}

pub const REFUSED: T = T("要配合 Ctrl 或 Alt", "要搭配 Ctrl 或 Alt", "Only with Ctrl or Alt");

/// What is said below the name of the keys.
pub fn pressed(k: usize, record: Option<(usize, bool)>) -> T {
    match record.filter(|r| r.0 == k) {
        Some((_, true)) => REFUSED,
        Some(_) => T("Esc 取消，退格键清空", "Esc 取消，Backspace 清空", "Esc: cancel, Backspace: none"),
        None if snap::taken(k) => T("被别的程序占用，点这里换一个", "被別的程式占用，點這裡換一個", "Another program has it: click to change"),
        None if k == 0 => T("选中窗口或一块画面，点这里更改", "選取視窗或一塊畫面，點這裡更改", "Pick a window or a part of the screen"),
        None if k == 2 => T("打开或收起卡片，岛开着才有用", "開啟或收起卡片，島開著才有用", "Its card, when the island is on"),
        None => T("把复制的图片贴到屏幕上", "把複製的圖片貼到螢幕上", "The copied picture stays on the screen"),
    }
}

/// `part`: only the picture, all else is there and has not changed.
pub fn paint(h: HWND, part: bool) -> Result<()> {
    let (art, part) = match S.with_borrow(|s| s.art.clone()).filter(|a| a.fits()) {
        Some(a) => (a, part),
        None => (Rc::new(Art::new(h)?), false),
    };
    S.with_borrow_mut(|s| s.art = Some(art.clone()));
    let (hot, focus, open) = S.with_borrow(|s| (s.hot, s.focus, s.more));
    let p = S.with_borrow(|s| Painter { a: art.clone(), hot, look: s.scene.look(), ways: s.scene.ways(), time: s.scene.time });
    let (k, x, y) = view(h);
    unsafe {
        art.to.SetDpi(96. * k, 96. * k);
        art.to.BeginDraw();
        art.to.SetTransform(&Matrix3x2 { M11: 1., M12: 0., M21: 0., M22: 1., M31: x, M32: y });
        let ground = tone(GROUND[!art.light as usize]);
        if part && !open {
            art.clip(AROUND, || {
                art.to.Clear(Some(&ground));
                p.picture();
            });
            return art.to.EndDraw(None, None);
        }
        art.to.Clear(Some(&ground));
        if open {
            p.rest();
        } else {
            p.picture();
            p.tiles();
            p.lines();
        }
        p.foot(open);
        if let Some((_, r)) = focus.and_then(|f| spots().into_iter().find(|s| s.0 == f)) {
            art.frame(more(r, 3.), 10., 2., &art.text, 1.);
        }
        art.to.EndDraw(None, None)
    }
}

impl Painter {
    /// The taskbar with everything that is chosen. It is only looked at: what changes it is below.
    fn picture(&self) {
        let (a, r, look) = (&*self.a, PICTURE, &self.look);
        let (top, foot, mid) = (r.bottom - 42., r.bottom, (r.left + r.right) / 2.);
        a.inside(r, 12., || {
            unsafe { a.to.FillRectangle(&r, &a.sky) };
            a.fill(rect(mid - 61., r.top + 14., mid + 61., r.top + 62.), 7., &a.window, 1.);
            a.fill(rect(mid - 61., r.top + 40., mid + 61., top - 6.), 0., &a.window, 1.);
            // ---- the pieces and what they are made of
            let parted = look.parted.min(1.);
            let p = look.pieces(r.right - r.left);
            let whole = look.parted < 0.01;
            let round = 9. * parted;
            let piece = |k: usize| rect(r.left + p[k].0, top + 4. * parted, r.left + p[k].1, foot - 5. * parted);
            let all = if whole { vec![(rect(r.left, top, r.right, foot), 1.)] } else { vec![(piece(0), look.sides), (piece(1), 1.), (piece(2), look.sides)] };
            let glass = if a.light { [0.6, 0.24] } else { [0.56, 0.] };
            let edge = if a.light { [0.7, 1.] } else { [0.16, 0.55] };
            let [red, green, blue, much] = look.tint;
            let stain = a.own([red, green, blue]);
            for (g, seen) in &all {
                a.fill(*g, round, &a.native, look.glass[0] * seen);
                a.fill(*g, round, &a.glass, glass[0] * look.glass[1] * seen);
                a.fill(*g, round, &a.glass, glass[1] * look.glass[2] * seen);
                a.fill(*g, round, &a.white, 0.12 * look.glass[2] * seen);
                stain.iter().for_each(|b| a.fill(*g, round, b, 0.26 * much * seen));
                // the long bar ends at the screen: only its upper edge is seen
                let line = if whole { more(D2D_RECT_F { top: g.top + 2., ..*g }, 2.) } else { *g };
                (0..2).for_each(|k| a.frame(line, round, 1., &a.white, edge[k] * look.glass[k + 1] * seen));
            }
            // ---- a theme
            let ([snow, gold], main) = (look.theme, all[if whole { 0 } else { 1 }].0);
            a.fill(rect(main.left + round * 0.4, main.top - 1.5, main.right - round * 0.4, main.top + 2.), 1.7, &a.white, snow);
            if whole {
                a.fill(rect(main.left, main.top, main.right, main.top + 2.), 0., &a.gold, gold);
            } else {
                all.iter().for_each(|(g, seen)| a.frame(*g, round, 1.6, &a.gold, gold * seen));
            }
            // ---- the apps, the one in the middle in front
            let y = (top + foot) / 2. - 2.;
            for (k, ink) in a.apps.iter().enumerate() {
                let x = mid + (k as f32 - 2.) * 31.;
                if k == 2 {
                    a.fill(rect(x - 15.5, y - 15., x + 15.5, foot - 6.), 7., &a.text, 0.14 * (1. - look.merged));
                    a.fill(rect(x - 15.5, top - 12., x + 15.5, foot - 6.), 8., &a.window, look.merged);
                }
                let (s, up) = (8.5 + 1.5 * look.depth, y - 1.5 * look.depth);
                a.fill(rect(x - s, up - s + 2.6, x + s, up + s + 2.6), 5., &a.black, 0.5 * look.depth);
                a.fill(rect(x - s, up - s, x + s, up + s), 5., ink, 1.);
                let mark = |half: f32| rect(x - half, foot - 9.6, x + half, foot - 7.4);
                if k == 2 {
                    a.fill(mark(6.), 1.1, &a.accent, 1. - gold);
                    a.fill(mark(6.), 1.1, &a.gold, gold);
                } else {
                    a.fill(mark(2.5), 1.1, &a.text, 0.5);
                }
            }
            // ---- beside them
            let m = (top + foot) / 2.;
            a.disc(r.left + 20.5, m, 4.8, &a.sun, 1.);
            a.fill(rect(r.left + 30., m - 2., r.left + 52., m + 2.), 2., &a.text, 0.8);
            a.fill(rect(r.right - 47., m - 3.5, r.right - 40., m + 3.5), 2., &a.text, 0.8);
            a.fill(rect(r.right - 36., m - 2., r.right - 16., m + 2.), 2., &a.text, 0.8);
            // ---- what falls: always the same ones, spread evenly
            for (kind, much) in look.fall.into_iter().enumerate().filter(|f| f.1 > 0.01) {
                for i in 0..14 {
                    let of = |k: usize| ((i * k) as f32 * 0.618_034 + k as f32 * 0.37).fract();
                    let (x, y) = (r.left + (r.right - r.left) * of(1) + 5. * (self.time * 0.9 + i as f32).sin(), r.top - 6. + 116. * (self.time / (4.5 + 2. * of(5)) + of(3)).fract());
                    let seen = much * (0.6 + 0.4 * of(7));
                    if kind == 0 { a.disc(x, y, 1.6 + 1.2 * of(5), &a.white, seen) } else { a.fill(rect(x - 3.4, y - 2.3, x + 3.4, y + 2.3), 2.3, &a.petal, seen) }
                }
            }
        });
    }

    /// What counts most: a drawing for each choice. Only the chosen one has a colour.
    fn tiles(&self) {
        let (a, now) = (&*self.a, config());
        for (n, row) in MAIN.into_iter().enumerate() {
            let h = head(n, false);
            a.write(ROWS[row].label.say(), &a.bold, false, h, &a.text);
            if let Some(why) = off(row, &now) {
                a.write(why.say(), &a.small, false, D2D_RECT_F { left: h.right - wide(why.say(), 12.) - 3., ..h }, &a.dim);
            }
            let names = (ROWS[row].names)();
            for (k, name) in names.iter().enumerate() {
                let (r, on) = (tile(n, k, names.len()), (ROWS[row].get)(&now) == k);
                let t = D2D_RECT_F { bottom: r.top + TILE, ..r };
                a.fill(t, 10., &a.card, 1.);
                a.fill(t, 10., &a.line, if self.hot == Some(Spot::Choice(row, k)) { 0.6 } else { 0. });
                a.frame(t, 10., if on { 2. } else { 1. }, if on { &a.accent } else { &a.line }, 1.);
                let (ink, w, m) = (if on { &a.accent } else { &a.shape }, t.right - t.left, (t.top + t.bottom) / 2.);
                if row == LAYOUT {
                    let bar = |from: f32, to: f32, round: f32| a.fill(rect(t.left + w * from, m - 6., t.left + w * to, m + 6.), round, ink, 1.);
                    match k {
                        0 => bar(0.1, 0.9, 0.),
                        1 => [(0.09, 0.26), (0.32, 0.68), (0.74, 0.91)].into_iter().for_each(|(x, y)| bar(x, y, 4.)),
                        _ => {
                            bar(0.29, 0.71, 4.);
                            [0.17, 0.83].into_iter().for_each(|x| a.disc(t.left + w * x, m, 2.5, ink, 1.));
                        }
                    }
                } else {
                    let pill = rect(t.left + 14., m - 11., t.right - 14., m + 11.);
                    match k {
                        0 => a.fill(pill, 11., ink, 1.),
                        1 => a.fill(pill, 11., ink, 0.45),
                        _ => a.frame(pill, 11., 1.6, ink, 1.),
                    }
                }
                a.write(name.say(), &a.name, true, D2D_RECT_F { top: t.bottom + 4., ..r }, if on { &a.text } else { &a.dim });
            }
        }
    }

    /// Names side by side, and a piece that slides to the chosen one. What it lies on is seen in its own colour there.
    fn slider(&self, names: &[&str], of: impl Fn(f32) -> D2D_RECT_F, at: f32, spot: impl Fn(usize) -> Spot) {
        let (a, on) = (&*self.a, of(at));
        for (k, name) in names.iter().enumerate() {
            let r = of(k as f32);
            if self.hot == Some(spot(k)) {
                a.fill(r, 7., &a.line, 0.8);
            }
            a.write(name, &a.name, true, r, &a.dim);
        }
        a.fill(on, 7., &a.accent, 1.);
        a.clip(on, || names.iter().enumerate().for_each(|(k, n)| a.write(n, &a.name, true, of(k as f32), &a.on)));
    }

    fn lines(&self) {
        let (a, now) = (&*self.a, config());
        for (k, row) in LINES.into_iter().enumerate() {
            let r = line(k);
            a.rule(r.left, r.right, r.top);
            if let Some(why) = off(row, &now) {
                a.write(ROWS[row].label.say(), &a.body, false, D2D_RECT_F { top: r.top + 4., bottom: r.top + 25., ..r }, &a.text);
                a.write(why.say(), &a.small, false, D2D_RECT_F { top: r.top + 23., bottom: r.top + 42., ..r }, &a.dim);
            } else {
                a.write(ROWS[row].label.say(), &a.body, false, r, &a.text);
            }
            if row == COLOR {
                self.dots(k, &now);
                continue;
            }
            let names: Vec<_> = (ROWS[row].names)().into_iter().map(T::say).collect();
            self.slider(&names, |at| place::name(k, at), self.ways[k], |c| Spot::Choice(row, c));
        }
    }

    /// The colours of the glass, with a ring that goes to the chosen one, whose name is beside the label.
    fn dots(&self, k: usize, now: &Config) {
        let (a, r) = (&*self.a, line(k));
        let label = D2D_RECT_F { left: r.left + wide(ROWS[COLOR].label.say(), 14.) + 10., ..r };
        let label = if off(COLOR, now).is_some() { D2D_RECT_F { top: r.top + 4., bottom: r.top + 25., ..label } } else { label };
        a.write(hue::NAMES[now.color].say(), &a.name, false, label, &a.dim);
        let middle = |r: D2D_RECT_F| ((r.left + r.right) / 2., (r.top + r.bottom) / 2.);
        for c in 0..hue::NAMES.len() {
            let (x, y) = middle(place::name(k, c as f32));
            if self.hot == Some(Spot::Choice(COLOR, c)) {
                a.disc(x, y, 12., &a.line, 1.);
            }
            match hue::swatch(c).and_then(|s| a.own(s.map(|v| v / 255.))) {
                Some(b) => a.disc(x, y, 7.5, &b, 1.),
                // glass without a colour
                None => { a.disc(x, y, 7.5, &a.card, 1.); a.frame(rect(x - 7.5, y - 7.5, x + 7.5, y + 7.5), 7.5, 1.4, &a.shape, 1.) }
            }
            // the four panes of Windows
            if c == hue::WINDOWS {
                [(-3.4, -3.4), (0.4, -3.4), (-3.4, 0.4), (0.4, 0.4)].into_iter().for_each(|(l, t)| a.fill(rect(x + l, y + t, x + l + 3., y + t + 3.), 0.5, &a.white, 1.));
            }
        }
        let (x, y) = middle(place::name(k, self.ways[k]));
        a.frame(rect(x - 11.5, y - 11.5, x + 11.5, y + 11.5), 11.5, 2., &a.accent, 1.);
    }

    fn rest(&self) {
        let a = &*self.a;
        a.write(MORE[0].say(), &a.bold, false, head(0, true), &a.text);
        let error = S.with_borrow(|s| s.error.clone());
        let none = T("", "", "");
        let (own, record) = (config().keys, S.with_borrow(|s| s.record));
        let others = [
            (T("截图快捷键", "截圖快速鍵", "Capture keys"), pressed(0, record)),
            (T("贴图快捷键", "貼圖快速鍵", "Pin keys"), pressed(1, record)),
            (T("功能岛快捷键", "功能島快速鍵", "Island keys"), pressed(2, record)),
            (T("开机启动", "開機啟動", "Start with Windows"), none),
            (T("语言", "語言", "Language"), none),
            (T("恢复 Windows 原生", "恢復 Windows 原生", "Back to plain Windows"), none),
            (T("退出程序", "結束程式", "Quit"), none),
        ];
        for (k, (name, hint)) in EXTRA.iter().map(|r| (ROWS[*r].label, ROWS[*r].hint)).chain(others).enumerate() {
            let taken = k.checked_sub(KEYS).is_some_and(|n| n < own.len() && snap::taken(n));
            let (r, wrong) = (rest(k), k == AUTO && !error.is_empty());
            a.rule(r.left, r.right, r.top);
            let (hint, wrong) = (if wrong { &error } else { hint.say() }, wrong || taken || hint == REFUSED);
            if hint.is_empty() {
                a.write(name.say(), &a.body, false, r, &a.text);
            } else {
                a.write(name.say(), &a.body, false, D2D_RECT_F { top: r.top + 6., bottom: r.top + 29., ..r }, &a.text);
                a.write(hint, &a.small, false, D2D_RECT_F { top: r.top + 27., bottom: r.top + 48., ..r }, if wrong { &a.red } else { &a.dim });
            }
        }
        for (k, own) in own.into_iter().enumerate() {
            let now = record.filter(|r| r.0 == k).map(|_| input::mods());
            let (text, r) = keys(k, own, now);
            a.fill(r, 8., &a.line, if self.hot == Some(Spot::Keys(k)) || now.is_some() { 1. } else { 0.6 });
            if now.is_some() {
                a.frame(r, 8., 1.6, &a.accent, 1.);
            }
            a.write(&text, &a.name, true, r, if now.is_some() || own == Keys::NONE { &a.dim } else { &a.text });
        }
        for (n, k) in (0..KEYS).chain([AUTO]).enumerate() {
            let (r, at) = (switch(k), self.ways[LINES.len() + n].clamp(0., 1.));
            a.fill(r, 10.5, &a.shape, 1.);
            a.fill(r, 10.5, &a.accent, at);
            let (x, m) = (r.left + 10.5 + 19. * at, (r.top + r.bottom) / 2.);
            a.disc(x, m, 6.5, &a.white, 1.);
            a.disc(x, m, 6.5, &a.on, at);
        }
        // a groove, in which the language that is spoken stands out
        a.fill(more(rect(lang(0.).left, lang(0.).top, lang(2.).right, lang(0.).bottom), 3.), 10., &a.line, 0.6);
        self.slider(&LANGS, lang, self.ways[WAYS - 1], Spot::Lang);
        self.button(Spot::Native, rest_button(PLAIN), NATIVE);
        self.button(Spot::Quit, rest_button(LEAVE), QUIT);
    }

    fn button(&self, s: Spot, r: D2D_RECT_F, text: T) {
        let a = &*self.a;
        let (hot, main) = (self.hot == Some(s), s == Spot::Keep);
        if main {
            a.fill(r, 8., &a.accent, 1.);
        } else if hot || matches!(s, Spot::Native | Spot::Quit) {
            a.fill(r, 8., &a.line, if hot { 1. } else { 0.6 });
        }
        a.write(text.say(), &a.body, true, r, match s { Spot::Keep => &a.on, Spot::Quit => &a.red, Spot::Native => &a.text, _ => if hot { &a.text } else { &a.dim } });
    }

    fn foot(&self, open: bool) {
        self.a.rule(0., SIZE.0, FOOT_LINE);
        let (a, r, hot) = (&*self.a, place::more(open), self.hot == Some(Spot::More));
        if hot {
            a.fill(r, 8., &a.line, 1.);
        }
        a.write(MORE[open as usize].say(), &a.body, false, D2D_RECT_F { left: r.left + 14., ..r }, if hot { &a.text } else { &a.dim });
        // only when there is something to be kept or taken back
        if S.with_borrow(|s| apart(&config(), &s.kept)) {
            let [back, keep] = foot();
            self.button(Spot::Back, back, BACK);
            self.button(Spot::Keep, keep, KEEP);
        }
    }
}
