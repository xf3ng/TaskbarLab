//! How the island looks: small on the bar, and the card that comes out of it. Lengths are logical pixels.
use super::{lighthouse::{self, Part}, looks, net, life::{FULL, Load, Note, Power, Sea, Sky, Tide, Topic, Track}};
use crate::{flyout::ROUND, frame::Picture, snap::{self, Kept, Told}, pen::{self, Area, Ink, Inks, Pen, Side}, settings::words::{T, wide}, theme::Suit};
use std::{sync::Arc, time::Instant};
use windows::core::Result;

const NOTE: char = '\u{E8D6}';
const PLAY: char = '\u{F5B0}';
const PAUSE: char = '\u{F8AE}';
const CUT: char = '\u{E7A8}';
const PIN: char = '\u{E718}';
const HIDE: char = '\u{ED1A}';
const SHOW: char = '\u{E7B3}';
const CLOSE: char = '\u{E711}';
const NET: char = '\u{E968}';
const COPY: char = '\u{E8C8}';
const LETTERS: char = '\u{E8D2}';
const DONE: char = '\u{E73E}';
const BIN: char = '\u{E74D}';
const BRUSH: char = '\u{E790}';
const ON: char = '\u{E76C}';

// ---------------------------------------------------------------- on the bar

/// How wide it can become, and how wide it is when there is only a sign on it.
pub const WIDEST: f32 = 208.;
/// With this much room there is a part of a name.
pub const FAIR: f32 = 96.;
pub const LEAST: f32 = 40.;

/// All that is seen of it while it is small. As long as nothing of that changes nothing is drawn.
#[derive(Clone, PartialEq)]
pub struct Small {
    pub topic: Topic,
    pub words: String, // while there is only the lighthouse: how many minutes are left, or how it is used
    pub track: Option<(String, bool)>, // its name, and whether it plays
    pub size: (f32, f32),
    pub scale: f32,
    pub light: bool,
    pub accent: [f32; 3],
    pub count: u32, // of the pictures: another one is another look
    pub sea: Sea, // around the lighthouse
    pub sky: Option<Sky>, // behind it, then there is no such sea
    pub fresh: bool, // something has just come: the lighthouse tells it, also where a cover will be
}

impl Small {
    pub fn long(&self) -> bool {
        self.size.0 > self.size.1 + 20. // there is room for words
    }

    /// Where the lighthouse stands, if it does. `art`: there is a cover to be shown.
    pub fn tower(&self, art: bool) -> Option<Area> {
        let (w, h) = self.size;
        let cover = self.topic == Topic::Track && art && !self.fresh;
        let n = (h - 12.).min(28.);
        let x = if self.long() { 6. } else { (w - n) / 2. };
        (!cover).then_some([x, (h - n) / 2., x + n, (h + n) / 2.])
    }

    /// The middle of the sign along the bar, which stands: `side`.
    pub fn sign(&self, side: bool) -> f32 {
        if side { self.size.1 / 2. } else if self.long() { 6. + (self.size.1 - 12.).min(28.) / 2. } else { self.size.0 / 2. }
    }

    /// Whether its lamp throws a beam: not while there is nothing, or what there is waits, nor between the stars.
    pub fn lit(&self) -> bool {
        !matches!(self.topic, Topic::Rest | Topic::Timer) && !(self.topic == Topic::Track && self.track.as_ref().is_some_and(|t| !t.1))
    }
}

impl Topic {
    fn says(self) -> Option<String> {
        let Topic::Note(n) = self else { return None };
        Some(match n {
            Note::Done => T("时间到", "時間到", "Time is up").say().into(),
            Note::Mains(p) => format!("{} {p}%", T("正在充电", "正在充電", "Charging").say()),
            Note::Shot(Told::Read(n)) => T("已复制 {} 字", "已複製 {} 字", "{} copied").say().replace("{}", &n.to_string()),
            Note::Shot(t) => match t {
                Told::Read(_) => return None,
                Told::Copied => T("已复制", "已複製", "Copied"),
                Told::Saved => T("已保存", "已儲存", "Saved"),
                Told::Empty => T("没有图片", "沒有圖片", "No picture"),
                Told::Blank => T("没认出文字", "沒認出文字", "No words found"),
                Told::Failed => T("没有成功", "沒有成功", "Did not work"),
            }.say().into(),
            Note::Low(p) => format!("{} {p}%", T("电量低", "電量低", "Low battery").say()),
        })
    }

    /// How wide it is to be when there is this much room and it is this high. `title`: of the track, or the words beside the lighthouse. What does not fit is left out, never squeezed.
    pub fn wide(self, title: &str, room: f32, high: f32) -> f32 {
        let least = high.max(LEAST).min(room);
        let want = match self {
            Topic::Rest | Topic::Timer if title.is_empty() => least,
            Topic::Rest | Topic::Timer => wide(title, 12.) + 58.,
            Topic::Track => (wide(title, 12.) + high + 10.).clamp(FAIR, WIDEST),
            Topic::Note(Note::Shot(Told::Read(_))) => self.says().map_or(least, |s| aside(&s) + wide(CHECK.say(), 12.) + 14.),
            Topic::Note(_) => self.says().map_or(least, |s| wide(&s, 12.) + 56.),
        };
        // a name of which only a part fits is still a name, a clock is not
        if want <= room { want } else if self == Topic::Track && room >= FAIR { room } else { least }
    }
}

/// What can be clicked beside those words, and where it begins.
const CHECK: T = T("核对", "核對", "Check");
fn aside(words: &str) -> f32 {
    SAID + wide(words, 12.) + 19.
}
/// Where the words beside the lighthouse begin.
pub const SAID: f32 = 42.;

/// `part` of the lighthouse: what is behind it comes with all the rest, and without a lighthouse the others are None.
pub fn small(s: &Small, art: Option<&crate::image::Image>, part: Option<Part>) -> Option<Picture> {
    let (w, h) = s.size;
    if part.is_some_and(|a| a != Part::Behind) {
        let at = s.tower(art.is_some())?;
        // as wide as the lighthouse needs it
        return pen::draw((at[2] + 4., h), s.scale, |p| lighthouse::draw(p, at, s.topic.lamp(), s.sea, s.sky, part));
    }
    pen::draw(s.size, s.scale, |p| {
        let i = p.inks(s.light, s.accent)?;
        let long = s.long();
        let text = p.letters(true, 12., Side::Start)?;
        let tower = s.tower(art.is_some());
        if let Some(at) = tower {
            lighthouse::draw(p, at, s.topic.lamp(), s.sea, s.sky, part)?;
        }
        // nothing below it: the glass and its line are those of the bar
        let cover = |x: f32| -> Result<()> {
            let n = (h - 12.).min(28.);
            art.filter(|_| tower.is_none()).map_or(Ok(()), |a| p.image(a, [x, (h - n) / 2., x + n, (h + n) / 2.], 6.))
        };
        match s.topic {
            Topic::Track if !long => cover((w - (h - 12.).min(28.)) / 2.)?,
            Topic::Track => {
                let (name, plays) = s.track.as_ref().map_or(("", false), |t| (t.0.as_str(), t.1));
                cover(6.)?;
                p.say(name, &text, [6. + (h - 12.).min(28.) + 9., 0., w - 10., h], if plays { &i.text } else { &i.dim });
            }
            _ => if let (Some(words), true) = (s.topic.says().or(Some(s.words.clone())), long) {
                if matches!(s.topic, Topic::Note(Note::Shot(Told::Read(_)))) {
                    let x = aside(&words);
                    p.say(&words, &text, [SAID, 0., x - 10., h], &i.text);
                    // not in the colour of the theme: that can be red, as if something were wrong
                    let at = [x - 8., h / 2. - 12., w - 6., h / 2. + 12.];
                    p.fill(at, 6., &i.plate);
                    p.frame(at, 6., 1., &p.ink(if s.light { [0.; 3] } else { [255.; 3] }, 0.2)?);
                    p.say(CHECK.say(), &p.letters(true, 12., Side::Middle)?, at, &i.text);
                } else {
                    p.say(&words, &text, [SAID, 0., w - 8., h], &i.text);
                }
            },
        }
        Ok(())
    })
}

/// How the timer is begun: said until somebody has done it.
pub const HINT: T = T("滚轮定专注时间", "滾輪定專注時間", "Scroll to focus");
pub const OFF: T = T("取消", "取消", "Cancel");

pub fn minutes(n: u32) -> String {
    T("{} 分", "{} 分", "{} min").say().replace("{}", &n.to_string())
}

// ---------------------------------------------------------------- the card

pub const PAD: f32 = 12.;
pub const WIDE: f32 = 336.;
/// The rows of a card without music. With it there is one more above them, and they are that much lower.
const SNAP: Area = [PAD, PAD, PAD + WIDE, 76.];
/// The last pictures. Without any there is no such row, and what is below it is higher up.
const FILM: Area = [PAD, 84., PAD + WIDE, 134.];
const LOAD: Area = [PAD, 84., PAD + WIDE, 140.];
const HOST: Area = [PAD, 148., PAD + WIDE, 192.];
/// It leads to the other page, see `looks`.
const LOOKS: Area = [PAD, 200., PAD + WIDE, 242.];
const TRACK: Area = [PAD, PAD, PAD + WIDE, 64.];
const LOWER: f32 = TRACK[3] - TRACK[1] + 8.;

/// Which of the rows there are that are not always there.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Rows {
    pub track: bool, // what is being played
    pub film: bool,
}

impl Rows {
    pub const ALL: [Self; 4] = [Self { track: false, film: false }, Self { track: true, film: false }, Self { track: false, film: true }, Self { track: true, film: true }];

    /// Those of a card that is this large.
    pub fn of(all: (f32, f32)) -> Self {
        Self::ALL.into_iter().find(|r| size(*r) == all).unwrap_or_default()
    }

    /// The two for pictures.
    fn high(self, [l, t, r, b]: Area) -> Area {
        let by = if self.track { LOWER } else { 0. };
        [l, t + by, r, b + by]
    }

    /// Those below them.
    fn low(self, at: Area) -> Area {
        let [l, t, r, b] = self.high(at);
        let by = if self.film { FILM[3] - FILM[1] + 8. } else { 0. };
        [l, t + by, r, b + by]
    }

    /// Where the small pictures are, and behind them what throws all of them away.
    fn cell(self, k: usize) -> Area {
        let ([l, t, ..], (w, h)) = (self.high(FILM), snap::CELL);
        let x = l + 8. + k as f32 * (w + 5.);
        [x, t + 7., x + w, t + 7. + h]
    }

    fn bin(self) -> Area {
        let [_, t, r, b] = self.high(FILM);
        [r - 32., t + 9., r - 4., b - 9.]
    }
}

pub fn size(rows: Rows) -> (f32, f32) {
    (WIDE + 2. * PAD, rows.low(LOOKS)[3] + PAD)
}

/// What can be clicked on it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spot {
    Back,
    Play,
    Next,
    Shot,
    Read, // the words in a part of the screen
    Paste,
    Hide, // the pictures that stay on the screen, or they come back
    Wipe,
    Past(usize), // one of the last pictures: it is copied, and the buttons are for it
    Bin,         // all of those
    Address, // of this computer: it is copied
    Looks,   // to the other page, and all that is there:
    Home,
    Undo,
    Keep,
    Choice(usize, usize), // a row of the settings, and one of its choices
    More, // the settings
}

pub struct Card<'a> {
    pub rows: Rows,
    pub film: &'a [Arc<Kept>],
    pub chosen: Option<usize>, // of them
    pub near: Option<usize>, // the pointer is on it
    pub track: Option<&'a Track>,
    pub load: &'a Load,
    pub past: &'a [f32], // of the processor
    pub power: Power,
    pub snap: snap::Now,
    pub looks: &'a str, // how the taskbar looks
    pub address: Option<&'a str>, // None = there is no network
    pub copied: Option<bool>, // just now, and whether that has worked
    pub now: Instant,
    pub light: bool,
    pub suit: Suit,
    pub at: Option<Spot>, // the one the keyboard is on
}

/// Those there are now, in the order of the keyboard.
pub fn spots(rows: Rows, track: Option<&Track>, snap: snap::Now, film: usize, address: bool) -> Vec<(Spot, Area)> {
    let from_right = |a: Area, k: usize, w: f32, h: f32| { let (r, m) = (a[2] - 10. - k as f32 * (w + 4.), (a[1] + a[3]) / 2.); [r - w, m - h / 2., r, m + h / 2.] };
    let mut all = vec![];
    let [read, paste, shot] = pictures(&snap, rows);
    if let Some(t) = track.filter(|_| rows.track) {
        all.extend([Spot::Back, Spot::Play, Spot::Next].into_iter().enumerate().filter(|(k, _)| t.can[*k]).map(|(k, s)| (s, from_right(TRACK, 2 - k, 32., 32.))));
    }
    if snap.pins > 0 {
        // only signs, or there would be no room for the others
        let first = if snap.reads { read } else { paste };
        let n = sign(&snap);
        let at = |k: f32| [first[0] - (n + 4.) * k, first[1], first[0] - (n + 4.) * k + n, first[3]];
        all.extend([(Spot::Hide, at(2.)), (Spot::Wipe, at(1.))]);
    }
    if snap.reads {
        all.push((Spot::Read, read));
    }
    if snap.image {
        all.push((Spot::Paste, paste));
    }
    all.push((Spot::Shot, shot));
    if rows.film && film > 0 {
        all.extend((0..film).map(|k| (Spot::Past(k), rows.cell(k))).chain([(Spot::Bin, rows.bin())]));
    }
    // all of the row up to the line
    let [l, t, _, b] = rows.low(HOST);
    all.extend(address.then_some((Spot::Address, [l, t, l + SPLIT, b])));
    all.push((Spot::Looks, rows.low(LOOKS)));
    all
}

const CAPTURE: T = T("截图", "截圖", "Capture");
const STAY: T = T("贴图", "貼圖", "Pin");
const READ: T = T("取字", "取字", "Text");
const CHOSEN: T = T("已选中", "已選中", "Chosen");

fn hour((h, m): (u16, u16)) -> String {
    format!("{h}:{m:02}")
}

/// How wide a button is that has only a sign: there can be four of them.
fn sign(snap: &snap::Now) -> f32 {
    if snap.reads && snap.pins > 0 { 32. } else { 36. }
}

/// Where words are read, where a picture is put on the screen, and where one is taken of it. Those that have no room for their word, beside
/// the others and what is said in that row, have only their sign: the first two together, and the last one only when that is not enough.
fn pictures(snap: &snap::Now, rows: Rows) -> [Area; 3] {
    let at = rows.high(SNAP);
    let (r, m, n) = (at[2] - 10., (at[1] + at[3]) / 2., sign(snap));
    // the keys want to be read as well
    let keys = wide(&snap.keys.text(), 11.5);
    let said = if snap.pins > 0 { TEXT } else if let Some(t) = snap.chosen { 56. + wide(&hour(t), 11.5).max(wide(CHOSEN.say(), 14.)) } else if snap.taken || keys == 0. || keys > 100. { 128. } else { 56. + keys.max(wide(CAPTURE.say(), 14.)) };
    let room = r - at[0] - said - if snap.pins > 0 { 2. * (n + 4.) } else { 0. };
    let full = |t: T| wide(t.say(), 13.) + 40.;
    let (read, paste, shot) = (full(READ), full(STAY), full(CAPTURE));
    let all = |a: f32, b: f32, c: f32| if snap.reads { a + 4. } else { 0. } + b + 4. + c;
    let (a, b, c) = if all(read, paste, shot) <= room { (read, paste, shot) } else if all(n, n, shot) <= room { (n, n, shot) } else { (n, n, n) };
    let to = |r: f32, w: f32| [r - w, m - 18., r, m + 18.];
    let shot = to(r, c);
    let paste = to(shot[0] - 4., b);
    [to(paste[0] - 4., a), paste, shot]
}

/// How far the words of that row may go.
const TEXT: f32 = 106.;

/// Such a button, or how it looks while it can do nothing: only a sign where there is no room for more.
fn word(p: &Pen, c: char, says: T, at: Area, ink: &Ink) -> Result<()> {
    if at[2] - at[0] > 40. { crate::snap::write(p, c, says.say(), at, ink) } else { p.sign(c, &p.signs(15., Side::Middle)?, at, ink); Ok(()) }
}

/// What can be done with pictures. How many there are, or the keys for one.
fn pinned(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    let [l, t, _, b] = c.rows.high(SNAP);
    let (m, n) = ((t + b) / 2., c.snap.pins);
    let [read, paste, _] = pictures(&c.snap, c.rows);
    let room = if n > 0 { TEXT } else { (if c.snap.reads { read } else { paste })[0] - l - 6. };
    p.sign(if n > 0 { PIN } else { CUT }, &p.signs(20., Side::Middle)?, [l + 12., m - 14., l + 40., m + 14.], &p.ink(c.suit.sign, 1.)?);
    let below = if let Some(t) = c.snap.chosen {
        let long = T("{} 那张", "{} 那張", "from {}").say().replace("{}", &hour(t));
        if 52. + wide(&long, 11.5) <= room { long } else { hour(t) }
    } else if n > 0 {
        T("已贴 {} 张", "已貼 {} 張", "{} pinned").say().replace("{}", &n.to_string())
    } else if c.snap.taken {
        T("快捷键被占用", "快速鍵被占用", "Keys are taken").say().into()
    } else {
        // long ones, or none, say nothing here
        Some(c.snap.keys.text()).filter(|k| !k.is_empty() && wide(k, 11.5) <= 100. && 50. + wide(k, 11.5) <= room).unwrap_or_else(|| T("选窗口或一块", "選視窗或一塊", "Window or part").say().into())
    };
    p.say(if c.snap.chosen.is_some() { CHOSEN } else { CAPTURE }.say(), &p.letters(true, 14., Side::Start)?, [l + 50., t + 12., l + room, t + 33.], &i.text);
    p.say(&below, &p.letters(false, 11.5, Side::Start)?, [l + 50., t + 33., l + room, t + 51.], &i.dim);
    if !c.snap.image {
        // there is nothing to put there: it is seen, but cannot be clicked
        let at = pictures(&c.snap, c.rows)[1];
        p.frame(at, ROUND, 1., &i.rim);
        word(p, PIN, STAY, at, &i.dim)?;
    }
    Ok(())
}

/// The last pictures. The frame of the one the pointer is on is thin and grey, that of the chosen one thick and in the colour of what counts.
fn film(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    for (k, one) in c.film.iter().enumerate() {
        let at = c.rows.cell(k);
        let around = |by: f32| [at[0] - by, at[1] - by, at[2] + by, at[3] + by];
        p.photo(&one.cell, at, 5.)?;
        if c.chosen == Some(k) {
            p.frame(around(2.), 7., 2., &i.accent);
        } else if c.near == Some(k) {
            p.frame(around(1.5), 6.5, 1.5, &i.dim);
        } else {
            p.frame(at, 5., 1., &p.ink([0.; 3], 0.16)?);
        }
    }
    if !c.film.is_empty() {
        p.sign(BIN, &p.signs(13., Side::Middle)?, c.rows.bin(), &i.dim);
    }
    Ok(())
}

/// The address of this computer in its network with the sign that a click copies it, and behind a line how fast the network is.
fn host(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    let [l, t, r, b] = c.rows.low(HOST);
    let m = (t + b) / 2.;
    let own = p.ink(c.suit.sign, 1.)?;
    p.sign(NET, &p.signs(18., Side::Middle)?, [l + 10., m - 14., l + 38., m + 14.], if c.address.is_some() { &own } else { &i.dim });
    p.say("IP", &p.letters(false, 12., Side::Start)?, [l + WORD, t, l + PLACE.0, b], &i.dim);
    let Some(a) = c.address else {
        p.say(T("没有连网", "沒有連線", "Not connected").say(), &p.letters(false, 12., Side::Start)?, [l + PLACE.0, t, r - 10., b], &i.dim);
        return Ok(());
    };
    p.say(a, &p.numbers(14., Side::Middle)?, [l + PLACE.0, t, l + PLACE.1, b], &i.text);
    // that it was copied is said beside the lighthouse, as with a picture: here is only the sign
    let sign = match c.copied { None => COPY, Some(true) => DONE, Some(false) => CLOSE };
    p.sign(sign, &p.signs(14., Side::Middle)?, [l + PLACE.1, t, l + PLACE.1 + 18., b], if c.copied.is_some() { &own } else { &i.dim });
    p.fill([l + SPLIT, t + 12., l + SPLIT + 1., b - 12.], 0., &p.ink(if c.light { [0.; 3] } else { [255.; 3] }, 0.18)?);
    for (k, arrow) in ["↓", "↑"].into_iter().enumerate() {
        let x = l + SPLIT + 9. + k as f32 * SPEED;
        p.say(arrow, &p.numbers(12., Side::Start)?, [x, t, x + 12., b], &i.accent);
        p.say(&c.load.net.rate.map_or("–".into(), |n| net::says(n[k])), &p.numbers(12., Side::Start)?, [x + 11., t, x + SPEED, b], &i.text);
    }
    Ok(())
}

/// The row that leads to the other page, with how it looks now.
fn leads(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    let [l, t, r, b] = c.rows.low(LOOKS);
    let (m, title) = ((t + b) / 2., looks::TITLE.say());
    p.sign(BRUSH, &p.signs(18., Side::Middle)?, [l + 10., m - 14., l + 38., m + 14.], &p.ink(c.suit.sign, 1.)?);
    p.say(title, &p.letters(false, 13.5, Side::Start)?, [l + WORD, t, r - 30., b], &i.text);
    p.say(c.looks, &p.letters(false, 12., Side::End)?, [l + WORD + wide(title, 13.5) + 8., t, r - 30., b], &i.dim);
    p.sign(ON, &p.signs(11., Side::Middle)?, [r - 28., t, r - 8., b], &i.dim);
    Ok(())
}

/// Where the word is, the place in whose middle the address is, with the sign for copying behind it, where the line is, and how much is for one speed.
const WORD: f32 = 42.;
const PLACE: (f32, f32) = (57., 167.);
const SPLIT: f32 = 192.;
const SPEED: f32 = 66.;

/// How long an address is: points are narrow.
#[cfg(test)]
fn long(address: &str) -> f32 {
    address.chars().map(|c| if c == '.' { 3.6 } else { 7.9 }).sum()
}

pub fn hit(all: &[(Spot, Area)], x: f32, y: f32) -> Option<(Spot, Area)> {
    all.iter().copied().find(|(_, [l, t, r, b])| x >= *l && x < *r && y >= *t && y < *b)
}

pub fn card(c: &Card, scale: f32) -> Option<Picture> {
    let all = size(c.rows);
    pen::draw(all, scale, |p| {
        let i = p.inks(c.light, c.suit.data)?;
        let main = p.inks(c.light, c.suit.button)?; // what is written on it depends on its colour
        for r in c.rows.track.then_some(TRACK).into_iter().chain(c.rows.film.then(|| c.rows.high(FILM))).chain([c.rows.high(SNAP), c.rows.low(HOST), c.rows.low(LOOKS)]) {
            p.fill(r, ROUND, &i.plate);
            p.frame(r, ROUND, 1., &i.rim);
        }
        let all = spots(c.rows, c.track, c.snap, c.film.len(), c.address.is_some());
        if c.rows.track {
            track(p, c, &i)?;
        }
        if c.rows.film {
            film(p, c, &i)?;
        }
        pinned(p, c, &i)?;
        load(p, c, &i)?;
        host(p, c, &i)?;
        leads(p, c, &i)?;
        // ---- what can be clicked
        let sign = p.signs(16., Side::Middle)?;
        for (s, at) in &all {
            let button = |counts: bool| { p.fill(*at, ROUND, if counts { &main.accent } else { &i.plate }); if !counts { p.frame(*at, ROUND, 1., &i.rim) } };
            // what is done with the chosen one looks like it
            let own = |at: Area| c.snap.chosen.map_or(&i.text, |_| { p.frame(at, ROUND, 1., &i.accent); &i.accent });
            match s {
                Spot::Back => p.sign('\u{F8AC}', &sign, *at, &i.text),
                Spot::Next => p.sign('\u{F8AD}', &sign, *at, &i.text),
                Spot::Play => { button(true); p.sign(if c.track.is_some_and(|t| t.playing) { PAUSE } else { PLAY }, &sign, *at, &main.on) }
                Spot::Shot => { button(true); word(p, CUT, CAPTURE, *at, &main.on)? }
                Spot::Read => { button(false); word(p, LETTERS, READ, *at, own(*at))? }
                Spot::Paste => { button(false); word(p, PIN, STAY, *at, own(*at))? }
                Spot::Hide => { button(false); p.sign(if c.snap.hidden { SHOW } else { HIDE }, &p.signs(15., Side::Middle)?, *at, &i.text) }
                Spot::Wipe => { button(false); p.sign(CLOSE, &p.signs(13., Side::Middle)?, *at, &i.text) }
                _ => {} // they are no buttons
            }
            if c.at == Some(*s) {
                p.frame([at[0] - 2., at[1] - 2., at[2] + 2., at[3] + 2.], ROUND + 2., 2., &i.text);
            }
        }
        Ok(())
    })
}

fn track(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    let [l, t, r, b] = TRACK;
    let (large, dim) = (p.letters(true, 14., Side::Start)?, p.letters(false, 12., Side::Start)?);
    let cover = [l + 6., t + 6., l + 46., t + 46.];
    let sign = |ink: &Ink| -> Result<()> { p.fill(cover, 6., &i.plate); p.sign(NOTE, &p.signs(18., Side::Middle)?, cover, ink); Ok(()) };
    let Some(what) = c.track else {
        sign(&i.dim)?;
        p.say(T("没有正在播放的内容", "沒有正在播放的內容", "Nothing is playing").say(), &dim, [l + 58., t, r - 10., b], &i.dim);
        return Ok(());
    };
    match &what.art {
        Some(a) => p.image(a, cover, 6.)?,
        None => sign(&p.ink(c.suit.sign, 1.)?)?,
    }
    let end = r - 124.; // where the buttons begin
    p.say(&what.title, &large, [l + 58., t + 7., end, t + 27.], &i.text);
    p.say(&what.artist, &dim, [l + 58., t + 26., end, t + 43.], &i.dim);
    if let Some(share) = what.share(c.now) {
        p.groove([l + 58., b - 6., end, b - 3.5], share, &i.rim, &i.accent);
    }
    Ok(())
}

/// As a curve or a ring one sees it at a glance, and the number tells it exactly.
fn load(p: &Pen, c: &Card, i: &Inks) -> Result<()> {
    let n = 2 + c.power.is_some() as usize;
    let w = (WIDE - 8. * (n as f32 - 1.)) / n as f32;
    let all = c.rows.low(LOAD);
    let place = |k: usize| { let l = all[0] + k as f32 * (w + 8.); [l, all[1], l + w, all[3]] };
    let (large, name) = (p.numbers(15., Side::Start)?, p.letters(false, 11.5, Side::Start)?);
    let plate = |at: Area, from: f32, share: Option<f32>, what: &str, ink: &Ink| {
        p.fill(at, ROUND, &i.plate);
        p.frame(at, ROUND, 1., &i.rim);
        p.say(&share.map_or("…".into(), |s| format!("{:.0}%", s * 100.)), &large, [at[0] + from, at[1] + 8., at[2] - 4., at[1] + 30.], ink);
        p.say(what, &name, [at[0] + from, at[1] + 30., at[2] - 4., at[1] + 48.], &i.dim);
    };
    let at = place(0);
    plate(at, 12., c.load.cpu, T("处理器", "處理器", "CPU").say(), &i.text);
    if let Some(points) = curve(c.past, c.load.cpu, [at[2] - if n > 2 { 52. } else { 92. }, at[1] + 13., at[2] - 10., at[3] - 13.]) {
        let (first, last) = (points[0], points[points.len() - 1]);
        let mut below = points.clone();
        below.extend([(last.0, at[3] - 11.), (first.0, at[3] - 11.)]);
        p.area(&below, &p.ink(c.suit.data, 0.16)?)?;
        p.line(&points, 1.6, &i.accent)?;
    }
    let ring = |k: usize, share: f32, what: &str, ink: &Ink, number: &Ink| -> Result<()> {
        let at = place(k);
        let (from, middle) = if n > 2 { (44., (at[0] + 25., (at[1] + at[3]) / 2.)) } else { (56., (at[0] + 30., (at[1] + at[3]) / 2.)) };
        plate(at, from, Some(share), what, number);
        let r = if n > 2 { 12. } else { 14. };
        p.ring(middle, r, 4., 1., &i.rim)?;
        p.ring(middle, r, 4., share, ink)
    };
    let memory = T("内存", "記憶體", "Memory").say();
    // there is only room for how much it is where there is no battery
    let what = if n > 2 { memory.into() } else { format!("{memory} {:.1} GB", c.load.used as f64 / (1u64 << 30) as f64) };
    // the number too: beside the colours of a theme the ring alone may be missed. On something light it is darker, to be read
    let (warm, deep) = (p.ink(lighthouse::WARM, 1.)?, p.ink(if c.light { [176., 74., 0.] } else { lighthouse::WARM }, 1.)?);
    let (arc, number) = if c.load.memory >= FULL.0 { (&warm, &deep) } else { (&i.accent, &i.text) };
    ring(1, c.load.memory, &what, arc, number)?;
    if let Some((left, mains)) = c.power {
        ring(2, left as f32 / 100., if mains { T("充电中", "充電中", "Charging") } else { T("电池", "電池", "Battery") }.say(), &i.accent, &i.text)?;
    }
    Ok(())
}

/// What the processor did, the newest at the right and `now` as its end. A stretch of time is always as wide, so it grows from the right.
/// The top is half of what it can, or the most there was: what is little looks little.
fn curve(past: &[f32], now: Option<f32>, [l, t, r, b]: Area) -> Option<Vec<(f32, f32)>> {
    let all: Vec<f32> = past.iter().copied().chain(now).collect();
    let top = all.iter().copied().fold(0.5, f32::max);
    let first = Tide::PAST + 1 - all.len().min(Tide::PAST + 1);
    (all.len() > 1).then(|| all.iter().enumerate().map(|(k, v)| (l + (r - l) * (first + k) as f32 / Tide::PAST as f32, b - (b - t) * v / top)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::keys::Keys;
    use super::super::life::Ship;
    use crate::{config::Config, image::Image, settings::words, theme::THEMES};
    use std::time::Duration;

    fn song() -> Track {
        let px = (0..64 * 64).flat_map(|i: i32| [(i % 64 * 4) as u8, 90, (i / 64 * 4) as u8, 255]).collect();
        Track { title: "一首名字相当长的歌 A song with a long name".into(), artist: "某位歌手".into(), art: Some(Image { size: 64, px }), playing: true, can: [true; 3], time: Some((70., 200., Instant::now())) }
    }

    /// With BARALLAX_FACES set to a folder the pictures are kept there, to be looked at.
    fn keep(name: &str, p: &Picture, light: bool) {
        let Some(dir) = std::env::var_os("BARALLAX_FACES") else { return };
        let ground = if light { 214. } else { 52. };
        let mut out = vec![b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0];
        out.extend(p.w.to_le_bytes());
        out.extend((-p.h).to_le_bytes());
        out.extend([1, 0, 32, 0]);
        out.resize(54, 0);
        out.extend(p.px.chunks_exact(4).flat_map(|q| { let k = 1. - q[3] as f32 / 255.; [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (q[c] as f32 + ground * k) as u8 }) }));
        std::fs::write(std::path::Path::new(&dir).join(format!("{name}.bmp")), out).unwrap();
    }

    #[test]
    fn whatever_there_is_to_say_fits_or_is_left_out() {
        for lang in 1..4 {
            words::speak(lang);
            for topic in [Topic::Rest, Topic::Track, Topic::Timer, Topic::Note(Note::Done), Topic::Note(Note::Mains(100)), Topic::Note(Note::Low(20))] {
                assert!(topic.wide("a", WIDEST, 40.) <= WIDEST, "{topic:?} {lang}");
                for room in [40., 60., 95., 130., WIDEST] {
                    for title in ["a", "一首名字相当长的歌曲一首名字相当长的歌曲"] {
                        let w = topic.wide(title, room, 40.);
                        assert!(w >= 40. && w <= room, "{topic:?} {room} {w}");
                    }
                }
            }
        }
        words::speak(1);
    }

    #[test]
    fn the_lighthouse_tells_of_what_is_new_before_a_cover_does() {
        let of = |topic, fresh, plays| Small { topic, words: String::new(), track: Some((String::new(), plays)), size: (120., 40.), scale: 1., light: true, accent: [0.; 3], count: 0, sea: Sea::default(), sky: None, fresh };
        assert!(of(Topic::Track, false, true).tower(true).is_none() && of(Topic::Track, true, true).tower(true).is_some() && of(Topic::Track, false, true).tower(false).is_some());
        assert!(!of(Topic::Rest, false, true).lit() && of(Topic::Track, false, true).lit() && !of(Topic::Track, false, false).lit() && !of(Topic::Timer, false, true).lit());
        assert!(Topic::Track.new_since(Topic::Rest) && Topic::Timer.new_since(Topic::Track) && Topic::Note(Note::Done).new_since(Topic::Timer));
        assert!(!Topic::Track.new_since(Topic::Timer) && !Topic::Track.new_since(Topic::Note(Note::Done)) && !Topic::Rest.new_since(Topic::Track) && !Topic::Track.new_since(Topic::Track));
    }

    #[test]
    fn the_longest_address_and_its_sign_end_before_the_line_and_the_speeds_before_the_edge() {
        assert!(WORD + wide("IP", 12.) < PLACE.0 && PLACE.1 + 18. < SPLIT);
        assert!(long("255.255.255.255") + 4. <= PLACE.1 - PLACE.0, "{}", long("255.255.255.255"));
        assert!(SPLIT + 9. + 2. * SPEED <= WIDE);
        // a click on the speeds does nothing
        let all = spots(Rows::default(), None, snap::Now::default(), 0, true);
        let (l, y) = (HOST[0], (HOST[1] + HOST[3]) / 2.);
        assert!(matches!(hit(&all, l + SPLIT - 2., y), Some((Spot::Address, _))) && hit(&all, l + SPLIT + 30., y).is_none());
    }

    #[test]
    fn the_curve_grows_from_the_right_and_stays_in_its_place() {
        let at = [10., 20., 90., 50.];
        assert!(curve(&[], Some(0.3), at).is_none() && curve(&[0.2], None, at).is_none());
        let few = curve(&[0.1, 0.2], Some(0.5), at).unwrap();
        assert!(few.len() == 3 && few[2] == (90., 20.) && few[0].0 > 80. && few[0].1 == 44.);
        let all = curve(&[0., 1.].repeat(Tide::PAST / 2), Some(0.7), at).unwrap();
        assert!(all[0].0 == 10. && all.iter().all(|(x, y)| (10. ..=90.).contains(x) && (20. ..=50.).contains(y)) && all.is_sorted_by(|a, b| a.0 < b.0));
    }

    fn rows() {
        let song = song();
        let snaps = [(0, false), (0, true), (3, true), (3, false)].into_iter().flat_map(|(pins, image)| [false, true].into_iter().flat_map(move |reads| [None, Some((23, 58))].map(|chosen| snap::Now { pins, image: image || chosen.is_some(), reads, chosen, ..Default::default() }))).collect::<Vec<_>>();
        for ((track, tall, film), snap) in [(None, false, 0), (Some(&song), false, 1), (Some(&song), true, 6), (None, true, 0), (None, false, 6)].into_iter().flat_map(|a| snaps.iter().map(move |s| (a, *s))) {
            let has = Rows { track: tall, film: film > 0 };
            assert_eq!(Rows::of(size(has)), has);
            let all = spots(has, track, snap, film, true);
            assert_eq!(all.len(), 2 + if tall && track.is_some() { 3 } else { 0 } + 1 + snap.image as usize + snap.reads as usize + if snap.pins > 0 { 2 } else { 0 } + if film > 0 { film + 1 } else { 0 });
            let rows = [TRACK, has.high(SNAP), has.low(HOST), has.high(FILM), has.low(LOOKS)];
            assert!(film == 0 || rows[3][1] >= rows[1][3] + 8. && has.low(LOAD)[1] >= rows[3][3] + 8.);
            assert!(rows[4][3] + PAD == size(has).1 && rows[4][1] >= rows[2][3] + 8. && size(has).1 < looks::SIZE.1 && (!tall || rows[1][1] >= TRACK[3] + 8.));
            for (k, (s, a)) in all.iter().enumerate() {
                assert_eq!(hit(&all, (a[0] + a[2]) / 2., (a[1] + a[3]) / 2.).unwrap().0, *s);
                assert!(rows.iter().any(|r| a[0] >= r[0] && a[1] >= r[1] && a[2] <= r[2] && a[3] <= r[3]), "{s:?}");
                assert!(snap.pins == 0 || a[1] < rows[1][1] || a[1] >= rows[1][3] || a[0] >= SNAP[0] + TEXT, "{s:?} lies on the words");
                assert!(all[..k].iter().all(|(_, b)| a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1]), "{s:?}");
            }
        }
    }

    #[test]
    fn the_buttons_lie_in_their_rows_and_apart() {
        for lang in 1..4 {
            words::speak(lang);
            rows();
        }
        words::speak(1);
        assert!(Rows::ALL.iter().enumerate().all(|(k, a)| Rows::ALL[..k].iter().all(|b| size(*a) != size(*b))), "the size tells which rows there are");
        let f1 = snap::Now { reads: true, keys: Keys { mods: 0, vk: 0x70 }, ..Default::default() };
        assert!(pictures(&f1, Rows::default()).iter().all(|a| a[2] - a[0] > 40.), "with short keys all have their words");
        assert!(pictures(&snap::Now { chosen: Some((23, 58)), ..f1 }, Rows::default()).iter().all(|a| a[2] - a[0] > 40.), "for a chosen one too");
        let song = song();
        let still = Track { can: [false, true, false], ..song };
        assert_eq!(spots(Rows { track: true, film: false }, Some(&still), snap::Now::default(), 0, false).iter().map(|s| s.0).collect::<Vec<_>>(), [Spot::Play, Spot::Shot, Spot::Looks]);
    }

    #[test]
    fn it_is_drawn_in_every_language_and_light() {
        let (song, now) = (song(), Instant::now());
        let film: Vec<_> = [(860, 420), (600, 880), (2560, 1440), (300, 300), (900, 500), (64, 20)].into_iter().enumerate().map(|(i, (w, h))| snap::sample(i as u64 + 1, w, h, 1.5)).collect();
        for (lang, light) in (1..4).flat_map(|l| [(l, true), (l, false)]) {
            words::speak(lang);
            let accent = if light { [0., 95., 184.] } else { [76., 194., 255.] };
            let good = |p: &Picture| p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])) && p.px.chunks_exact(4).filter(|q| q[3] > 200).count() > 60;
            for (n, topic) in [Topic::Rest, Topic::Track, Topic::Timer, Topic::Note(Note::Done), Topic::Note(Note::Mains(83)), Topic::Note(Note::Low(20)), Topic::Note(Note::Shot(Told::Read(65)))].into_iter().enumerate() {
                for room in [40., WIDEST] {
                    let words = match topic { Topic::Rest => HINT.say().into(), Topic::Timer => minutes(25), _ => String::new() };
                    let sky = match topic { Topic::Timer => Some(Sky::Night { stars: 5, dawn: 0 }), Topic::Note(Note::Done) => Some(Sky::Day), _ => None };
                    let s = Small { topic, track: Some((song.title.clone(), true)), size: (topic.wide(if words.is_empty() { &song.title } else { &words }, room, 40.), 40.), words, sky, scale: 1.5, light, accent, count: 0, sea: Sea { level: [30, 55, 84, 95][n % 4], full: n % 4 == 3, ship: [None, Some(Ship::Out), None, Some(Ship::In)][n % 4], near: 40, anchor: if n % 4 == 3 { 40 } else { 0 }, ..Default::default() }, fresh: false };
                    assert!(s.tower(true).is_none_or(|a| a[0] >= 0. && a[1] >= 0. && a[2] <= s.size.0 && a[3] <= 40.));
                    let p = small(&s, song.art.as_ref(), None).unwrap();
                    assert!(good(&p), "{topic:?}");
                    keep(&format!("small-{lang}-{light}-{n}-{room}"), &p, light);
                }
            }
            let busy = [(0.12, 0.43), (0.41, 0.84), (1., 0.95)].map(|(cpu, memory)| { let mut l = Load::default(); (l.cpu, l.memory, l.used) = (Some(cpu), memory, (memory as f64 * 32. * (1u64 << 30) as f64) as u64); l.net.rate = (cpu < 0.9).then_some([memory as f64 * 1023. * 1024., 58_720_256.]); l });
            let past: Vec<f32> = (0..30).map(|i| 0.2 + 0.15 * (i as f32 * 0.9).sin() + if i % 11 == 7 { 0.4 } else { 0. }).collect();
            for (n, (tall, track, power)) in [(false, None, None), (true, Some(&song), Some((64, false))), (true, None, Some((64, true)))].into_iter().enumerate() {
                let p = card(&Card { rows: Rows { track: tall, film: n != 1 }, film: if n == 1 { &[] } else { &film[n..] }, chosen: (n == 2).then_some(1), near: (n == 0).then_some(1), track, load: &busy[n], past: &past[..[30, 6, 30][n]], power, snap: snap::Now { pins: n as u32 / 2 * 3, image: n > 0, reads: true, keys: if n == 0 { Keys { mods: 0, vk: 0x70 } } else { Keys::NONE }, chosen: (n == 2).then_some((14, 32)), ..Default::default() }, looks: "分段 · 奶玻璃", address: [Some("192.0.2.46"), Some("255.255.255.255"), None][n], copied: (n == 1 && lang == 2).then_some(true), now: now + Duration::from_secs(300), light, suit: if lang == 3 { Suit::plain(accent) } else { THEMES[0].suit.unwrap()[light as usize] }, at: (n == 1).then_some(Spot::Play) }, 1.5).unwrap();
                assert!(good(&p));
                keep(&format!("card-{lang}-{light}-{n}"), &p, light);
                let set = Config { layout: 1, glass: n % 2, color: [2, 0, 1][n], depth: true, mark: n % 2, theme: n, falling: n, ..Config::default() };
                let why = Some(crate::settings::words::T("Windows 已关闭透明效果", "Windows 已關閉透明效果", "Transparency is off in Windows"));
                let page = looks::Page { off: std::array::from_fn(|r| [None, looks::offs(&set)[r], why.filter(|_| r == 1 || r == 9 || r == 5)][n]), now: set.clone(), unsaved: n != 1, lang: words::now(), light, suit: if n == 0 { Suit::plain(accent) } else { THEMES[n - 1].suit.map_or(Suit::plain(accent), |s| s[light as usize]) }, at: (n == 1).then_some(Spot::Choice(4, 1)), scale: 1.5 };
                let l = looks::draw(&page).unwrap();
                assert!(good(&l));
                keep(&format!("looks-{lang}-{light}-{n}"), &l, light);
                let v = super::super::view::face(&film[n], 255., 1.5, light, Suit::plain(accent)).unwrap();
                assert!(good(&v));
                keep(&format!("view-{lang}-{light}-{n}"), &v, light);
            }
        }
        words::speak(1);
    }
}
