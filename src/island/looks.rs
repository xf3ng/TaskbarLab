//! The other page of the card: how the taskbar looks. There is the same to choose from as in the settings, by the same table: what is new
//! there is new here. The taskbar itself is right below it, so this page has no little picture of it.
use super::face::{PAD, Spot, WIDE};
use crate::{config::Config, flyout::{CORNER, ROUND}, frame::Picture, hue, pen::{self, Area, Ink, Inks, Pen, Side}, settings::{panel::rows::{COLOR, LAYOUT, LINES, MAIN, ROWS, off}, words::{T, wide}}, theme::Suit};
use windows::core::Result;

const BACK: char = '\u{E76B}';
const LEAVES: char = '\u{E8A7}';

/// What stands above it, and on the row of the first page that leads here.
pub const TITLE: T = T("任务栏外观", "工作列外觀", "Taskbar look");
const MORE: T = T("更多设置", "更多設定", "More settings");
const REST: T = T("快捷键、开机启动、语言", "快速鍵、開機啟動、語言", "Keys, startup, language");
/// The same words as at the foot of the settings.
use crate::settings::panel::{BACK as UNDO, KEEP as SAVE};

const LINE: f32 = 39.;
const DOT: f32 = 24.;
const BOX: Area = [PAD, 214., PAD + WIDE, 214. + LINES.len() as f32 * LINE];
const MORE_AT: Area = [PAD, BOX[3] + 8., PAD + WIDE, BOX[3] + 46.];
pub const SIZE: (f32, f32) = (WIDE + 2. * PAD, MORE_AT[3] + PAD);
const HOME: Area = [PAD, PAD, PAD + 32., PAD + 32.];

/// What is on the page. As long as nothing of that changes it is not drawn again.
#[derive(Clone, PartialEq)]
pub struct Page {
    pub now: Config,
    pub unsaved: bool, // something of it goes with the end of the program
    pub off: [Option<T>; ROWS.len()], // why something cannot be seen
    pub lang: usize,
    pub light: bool,
    pub suit: Suit,
    pub at: Option<Spot>, // the one the keyboard is on
    pub scale: f32,
}

/// What there is now that something is chosen cannot be seen for.
pub fn offs(now: &Config) -> [Option<T>; ROWS.len()] {
    std::array::from_fn(|row| off(row, now))
}

/// The two that count most, for the row that leads here.
pub fn says(now: &Config) -> String {
    MAIN.map(|row| (ROWS[row].names)()[(ROWS[row].get)(now)].say()).join(" · ")
}

/// The name of a row with drawings.
fn head(n: usize) -> Area {
    let t = 52. + n as f32 * 81.;
    [PAD + 2., t, PAD + WIDE, t + 17.]
}

fn tile(n: usize, k: usize, all: usize) -> Area {
    let (w, t) = ((WIDE - 8. * (all as f32 - 1.)) / all as f32, head(n)[3] + 2.);
    let l = PAD + k as f32 * (w + 8.);
    [l, t, l + w, t + 54.]
}

fn line(n: usize) -> Area {
    [PAD + 12., BOX[1] + n as f32 * LINE, PAD + WIDE - 9., BOX[1] + (n + 1) as f32 * LINE]
}

/// One of the choices of a line.
fn name(n: usize, k: usize) -> Area {
    let [_, t, r, b] = line(n);
    let names = (ROWS[LINES[n]].names)();
    let w: Vec<f32> = names.iter().map(|t| if LINES[n] == COLOR { DOT } else { wide(t.say(), 12.5) + 20. }).collect();
    let l = r - w[k..].iter().sum::<f32>();
    [l, (t + b) / 2. - 13.5, l + w[k], (t + b) / 2. + 13.5]
}

/// To take it back, and to keep it.
fn buttons() -> [Area; 2] {
    let w = |t: T| (wide(t.say(), 13.) + 26.).max(50.);
    let keep = [PAD + WIDE - w(SAVE), PAD + 1., PAD + WIDE, PAD + 31.];
    [[keep[0] - 8. - w(UNDO), keep[1], keep[0] - 8., keep[3]], keep]
}

/// All that can be clicked, in the order of the keyboard.
pub fn spots(unsaved: bool) -> Vec<(Spot, Area)> {
    let mut all = vec![(Spot::Home, HOME)];
    if unsaved {
        let [undo, keep] = buttons();
        all.extend([(Spot::Undo, undo), (Spot::Keep, keep)]);
    }
    for (n, row) in MAIN.into_iter().enumerate() {
        let many = (ROWS[row].names)().len();
        all.extend((0..many).map(|k| (Spot::Choice(row, k), tile(n, k, many))));
    }
    for (n, row) in LINES.into_iter().enumerate() {
        all.extend((0..(ROWS[row].names)().len()).map(|k| (Spot::Choice(row, k), name(n, k))));
    }
    all.push((Spot::More, MORE_AT));
    all
}

/// Where the arrows up and down go: to the next row, and there to what is chosen.
pub fn row(all: &[(Spot, Area)], at: Option<Spot>, down: bool, now: &Config) -> Option<Spot> {
    let of = |s: Spot| match s { Spot::Choice(row, _) => 1 + row, Spot::More => usize::MAX, _ => 0 };
    let is = at.and_then(|f| all.iter().position(|s| s.0 == f))?;
    let other = |s: &&(Spot, Area)| of(s.0) != of(all[is].0);
    let to = if down { all[is..].iter().find(other).or(all.first()) } else { all[..is].iter().rev().find(other).or(all.last()) }?.0;
    Some(if let Spot::Choice(row, _) = to { Spot::Choice(row, (ROWS[row].get)(now)) } else if of(to) == 0 { Spot::Home } else { to })
}

/// That takes about as long as a picture of the screen lasts, so nothing slides on it: the taskbar moves at that very moment, and would wait.
pub fn draw(c: &Page) -> Option<Picture> {
    pen::draw(SIZE, c.scale, |p| {
        let i = p.inks(c.light, c.suit.button)?;
        let shape = p.ink(if c.light { [150., 158., 168.] } else { [125., 132., 142.] }, 1.)?; // of what is not chosen
        let (body, small) = (p.letters(false, 13.5, Side::Start)?, p.letters(false, 11.5, Side::Start)?);
        let signs = p.signs(12., Side::Middle)?;
        let plate = |at: Area| { p.fill(at, ROUND, &i.plate); p.frame(at, ROUND, 1., &i.rim) };
        plate(HOME);
        p.sign(BACK, &signs, HOME, &i.text);
        let end = if c.unsaved { buttons()[0][0] - 6. } else { PAD + WIDE };
        p.say(TITLE.say(), &p.letters(true, 14.5, Side::Start)?, [HOME[2] + 9., HOME[1], end, HOME[3]], &i.text);
        if c.unsaved {
            let ([undo, keep], bold) = (buttons(), p.letters(true, 13., Side::Middle)?);
            plate(undo);
            p.say(UNDO.say(), &bold, undo, &i.text);
            p.fill(keep, ROUND, &i.accent);
            p.say(SAVE.say(), &bold, keep, &i.on);
        }
        for (n, row) in MAIN.into_iter().enumerate() {
            let (label, names) = (ROWS[row].label.say(), (ROWS[row].names)());
            p.say(label, &small, head(n), &i.dim);
            if let Some(why) = c.off[row] {
                p.say(why.say(), &p.letters(false, 11.5, Side::End)?, [head(n)[0] + wide(label, 11.5) + 8., head(n)[1], head(n)[2] - 2., head(n)[3]], &i.dim);
            }
            for (k, what) in names.iter().enumerate() {
                let (r, on) = (tile(n, k, names.len()), (ROWS[row].get)(&c.now) == k);
                p.fill(r, ROUND, &i.plate);
                if on { p.frame(r, ROUND, 2., &i.accent) } else { p.frame(r, ROUND, 1., &i.rim) }
                picture(p, row, k, [r[0] + 22., r[1] + 10., r[2] - 22., r[1] + 24.], if on { &i.accent } else { &shape })?;
                p.say(what.say(), &p.letters(on, 12., Side::Middle)?, [r[0], r[1] + 28., r[2], r[3] - 6.], if on { &i.text } else { &i.dim });
            }
        }
        plate(BOX);
        let between = p.ink(if c.light { [0.; 3] } else { [255.; 3] }, 0.08)?;
        for (n, row) in LINES.into_iter().enumerate() {
            let [l, t, r, b] = line(n);
            if n > 0 {
                p.fill([l, t - 0.5, r, t + 0.5], 0., &between);
            }
            let label = ROWS[row].label.say();
            let (end, chosen) = (name(n, 0)[0] - 4., (ROWS[row].get)(&c.now));
            let high = if let Some(why) = c.off[row] {
                p.say(why.say(), &small, [l, t + 19., end, b - 3.], &i.dim);
                [t + 3., t + 21.]
            } else {
                [t, b]
            };
            p.say(label, &body, [l, high[0], end, high[1]], &i.text);
            if row == COLOR {
                p.say(hue::NAMES[c.now.color].say(), &small, [l + wide(label, 13.5) + if c.lang == 2 { 0. } else { 8. }, high[0], end, high[1]], &i.dim);
                dots(p, n, chosen, &i, &shape)?;
            } else {
                choices(p, n, chosen, &i)?;
            }
        }
        plate(MORE_AT);
        let [l, t, r, b] = MORE_AT;
        p.say(MORE.say(), &body, [l + 12., t, r, b], &i.text);
        p.say(REST.say(), &p.letters(false, 12., Side::End)?, [l + 20. + wide(MORE.say(), 13.5), t, r - 34., b], &i.dim);
        p.sign(LEAVES, &signs, [r - 30., t, r - 8., b], &i.dim);
        for (s, [l, t, r, b]) in spots(c.unsaved) {
            if c.at == Some(s) {
                p.frame([l - 2., t - 2., r + 2., b + 2.], ROUND + 2., 2., &i.text);
            }
        }
        Ok(())
    })
}

/// The line around the whole card: it stays where it is while the pages go by. A small one, whose middle is drawn out.
pub fn edge(light: bool, scale: f32) -> Option<Picture> {
    let n = 2. * EDGE + 4.;
    pen::draw((n, n), scale, |p| { p.frame([0., 0., n, n], CORNER, 1., &p.inks(light, [0.; 3])?.edge); Ok(()) })
}
/// So much of it at each side is not drawn out.
pub const EDGE: f32 = CORNER + 2.;

/// What a layout or a material looks like, in a few strokes.
fn picture(p: &Pen, row: usize, k: usize, [l, t, r, b]: Area, ink: &Ink) -> Result<()> {
    let (w, m) = (r - l, (t + b) / 2.);
    if row == LAYOUT {
        let bar = |a: f32, z: f32, round: f32| p.fill([l + w * a, m - 5., l + w * z, m + 5.], round, ink);
        if k == 0 { bar(0., 1., 0.) } else { [(0., 0.2), (0.27, 0.73), (0.8, 1.)].into_iter().for_each(|(a, z)| bar(a, z, 3.5)) }
    } else {
        let at = [l, m - 6., r, m + 6.];
        p.fill(at, 6., &if k == 0 { ink.clone() } else { p.faint(ink, 0.5)? });
    }
    Ok(())
}

/// The names of a line, and the piece on the chosen one.
fn choices(p: &Pen, n: usize, chosen: usize, i: &Inks) -> Result<()> {
    let names = (ROWS[LINES[n]].names)();
    p.fill(name(n, chosen), 6., &i.accent);
    let t = p.letters(false, 12.5, Side::Middle)?;
    names.iter().enumerate().for_each(|(k, what)| p.say(what.say(), &t, name(n, k), if k == chosen { &i.on } else { &i.dim }));
    Ok(())
}

fn dots(p: &Pen, n: usize, chosen: usize, i: &Inks, shape: &Ink) -> Result<()> {
    let around = |[l, t, r, b]: Area, by: f32| { let (x, y) = ((l + r) / 2., (t + b) / 2.); [x - by, y - by, x + by, y + by] };
    for k in 0..hue::NAMES.len() {
        let at = name(n, k);
        match hue::swatch(k) {
            Some(own) => p.fill(around(at, 7.), 7., &p.ink(own, 1.)?),
            // glass without a colour
            None => p.frame(around(at, 7.), 7., 1.5, shape),
        }
        if k == hue::WINDOWS {
            let ([x, y, ..], white) = (around(at, 0.), p.ink([255.; 3], 1.)?);
            [(-3.2, -3.2), (0.4, -3.2), (-3.2, 0.4), (0.4, 0.4)].into_iter().for_each(|(a, b)| p.fill([x + a, y + b, x + a + 2.8, y + b + 2.8], 0.4, &white));
        }
    }

    p.frame(around(name(n, chosen), 11.), 11., 2., &i.accent);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{panel::rows::{FALL, GLASSES, THEME}, words};

    #[test]
    fn everything_has_its_place_and_its_words_fit_in_every_language() {
        for lang in 1..4 {
            words::speak(lang);
            let all = spots(true);
            assert_eq!(all.len(), 4 + MAIN.iter().chain(&LINES).map(|r| (ROWS[*r].names)().len()).sum::<usize>());
            for (k, (s, a)) in all.iter().enumerate() {
                assert!(a[0] >= PAD && a[1] >= PAD && a[2] <= PAD + WIDE + 0.01 && a[3] <= SIZE.1 - PAD && a[2] - a[0] >= 23.9 && a[3] - a[1] >= 26.9, "{s:?} {a:?}");
                assert!(all[..k].iter().all(|(_, b)| a[2] <= b[0] + 0.01 || b[2] <= a[0] + 0.01 || a[3] <= b[1] || b[3] <= a[1]), "{s:?}");
            }
            assert!(HOME[2] + 9. + wide(TITLE.say(), 14.5) < buttons()[0][0] - 6.);
            assert!(wide(MORE.say(), 13.5) + wide(REST.say(), 12.) + 56. < WIDE);
            for (n, row) in LINES.into_iter().enumerate() {
                let own = if row == COLOR { hue::NAMES.iter().fold(0f32, |a, t| a.max(wide(t.say(), 11.5))) + 8. } else { 0. };
                // letters are narrower than `wide` thinks
                let k = if lang == 3 { 0.9 } else { 1. };
                assert!(line(n)[0] + (wide(ROWS[row].label.say(), 13.5) + own) * k < name(n, 0)[0], "{}", ROWS[row].label.say());
            }
        }
        words::speak(1);
        assert_eq!(spots(false).len() + 2, spots(true).len());
    }

    #[test]
    fn up_and_down_go_from_row_to_row_and_to_what_is_chosen_there() {
        let (all, now) = (spots(true), Config { theme: 2, glass: 1, ..Config::default() });
        let go = |s, down| row(&all, Some(s), down, &now);
        assert_eq!(go(Spot::Keep, true), Some(Spot::Choice(LAYOUT, 0)));
        assert_eq!(go(Spot::Choice(LAYOUT, 0), true), Some(Spot::Choice(GLASSES, 1)));
        assert_eq!(go(Spot::Choice(FALL, 1), false), Some(Spot::Choice(THEME, 2)));
        assert_eq!((go(Spot::Choice(FALL, 0), true), go(Spot::More, true), go(Spot::Home, false)), (Some(Spot::More), Some(Spot::Home), Some(Spot::More)));
        assert_eq!(row(&all, None, true, &now), None);
    }
}
