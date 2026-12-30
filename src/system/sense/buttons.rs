//! The buttons and all that is seen on them: one thread that follows them.
use super::{Cue, Update, covered, idle, minute, now, ring, since, sleep, trust::{Icons, Row, Verdict}, wake};
use crate::{badge, bar::here, frame::{self, Picture}, native, row, shown::{Known, Shown}, state::State};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::RECT;
use windows::core::*;

const CUES: [Cue; 2] = [Cue::Marks, Cue::Row];
/// How long after a change of the row it is compared once more, ms.
const CHECK: u64 = 2000;

/// Follows the buttons. Asking for them takes Explorer up to 0.1 s, so that is only done when the row may have changed;
/// for the rest the picture of the taskbar is enough.
pub fn watch(tx: Sender<Update>, scale: f32, turn: u64, known: fn(&str) -> bool) -> Result<()> {
    let mut w = Watch::new(scale)?;
    let mut first = true;
    while here().turn.load(Relaxed) == turn {
        if !std::mem::take(&mut first) {
            w.wait();
        }
        w.began = Instant::now();
        w.signs();
        if !native::at_rest() {
            continue;
        }
        w.compare();
        if let Some(s) = w.look(known) {
            if tx.send(Update::State(s)).is_err() {
                return Ok(());
            }
            wake();
        }
    }
    Ok(())
}

struct Watch {
    reader: native::Reader,
    scale: f32,
    row: Row,
    icons: Icons,
    last: State, // what was told
    seen: u64,   // the picture that was made of, 0 = it is to be looked at again
    weather: u64, // what the widgets have shown when their place was last asked for
    // which buttons Windows is set to show, and how they look
    set: Shown,
    looks: Known,
    // when that last happened
    began: Instant, // the last look
    read: Instant,  // the buttons were asked for
    busy: Option<Instant>,   // something moved
    uneasy: Option<Instant>, // since when it has not come to rest
    signs: Option<Instant>,  // the badges of the main taskbar were looked at
    checked: u64,            // the row was compared once more after a change
    given: bool,             // it was said that it does not come to rest
}

impl Watch {
    fn new(scale: f32) -> Result<Self> {
        let now = Instant::now();
        Ok(Self { reader: native::Reader::new()?, scale, row: Row::default(), icons: Icons::default(), last: State::default(), seen: 0, weather: 0, set: Shown::read(), looks: Known::default(), began: now, read: now, busy: None, uneasy: None, signs: None, checked: 0, given: false })
    }

    /// Until there is a reason to look.
    fn wait(&self) {
        let took = (self.began.elapsed().as_millis() as u64).min(200);
        let still = self.busy.is_none_or(|t| t.elapsed() > Duration::from_millis(300));
        let row = since(&[Cue::Row]);
        let check = if now() - row > self.checked && native::at_rest() { CHECK.saturating_sub(row).max(200) } else { u64::MAX };
        if still && since(&CUES) > 500 && now() - here().long.load(Relaxed) > 4000 {
            // an icon in the tray may change without a word, and there is the clock
            let most = if idle() > 60_000 { 15_000 } else if !here().glass.load(Relaxed) { 5000 } else if here().screen.is_none() { minute().min(3000) } else { minute().min(5000) };
            return sleep(&CUES, now() - 400, most.min(check));
        }
        // Explorer has to draw and to answer for every look. While something is dragged it needs its time for that
        // for that long, but no longer than it lasts: a click is no drag, and what it brings is waited for
        let until = Instant::now() + Duration::from_millis(350);
        while native::gripped() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(15));
        }
        // just after a word of a change it is not left alone for long: the icons would stand still meanwhile
        let (ms, rest) = if row < 900 { (40, took) } else { (120, 2 * took) };
        std::thread::sleep(Duration::from_millis(ms.max(rest)));
    }

    /// Next to small icons the system only shows a dot: the tray of the main screen knows more.
    fn signs(&mut self) {
        let dots = here().screen.is_some() && frame::app() < frame::dpi() * 0.8 && self.last.apps.iter().any(|a| a.badge.is_some());
        if !dots || self.signs.is_some_and(|t| t.elapsed() <= Duration::from_secs(5)) || covered() {
            return;
        }
        self.signs = Some(Instant::now());
        if let Some((p, icons, r)) = self.reader.main_tray().ok().and_then(|(h, r, icons)| Some((frame::picture(h, r)?, icons, r))) {
            let new = p.signs(&icons, r);
            let mut old = badge::SIGNS.lock().unwrap();
            if *old != new {
                *old = new;
                self.seen = 0;
            }
        }
    }

    /// A click goes to what is really there: some time after every change the row is asked for once more.
    fn compare(&mut self) {
        let rung = since(&[Cue::Row]);
        if rung <= CHECK || now() - rung <= self.checked || native::held() || self.row.layout().apps.is_empty() {
            return;
        }
        self.checked = now(); // also when it cannot be read: it rings again when it comes back
        if let Some((what, there)) = self.reader.read().ok().and_then(|l| self.row.compared(l)) {
            log!("the buttons are not where they were thought to be: {what}");
            if there {
                self.seen = 0;
            }
            ring(&[Cue::Row]);
        }
    }

    /// What there is to be told, if anything.
    fn look(&mut self, known: fn(&str) -> bool) -> Option<State> {
        let bar = native::bar_rect();
        let p = frame::native(bar).filter(|_| native::at_rest())?;
        let h = p.hash_in(&parts(self.row.layout(), bar, self.scale));
        // Windows makes the widgets narrow when it gets crowded, and wide again: then they show something else, and their place is asked for
        let news = p.hash_in(&native::union(&self.row.layout().widgets).map(|r| local(r, bar)).into_iter().collect::<Vec<_>>());
        let news = Some(news).filter(|n| *n != self.weather);
        let row = since(&[Cue::Row]) < 1200 || now() - here().long.load(Relaxed) < 4000;
        let ask = self.asks(row, news.is_some());
        // one of its own buttons was switched on or off: ours go to their new places at once
        let told = if row { Shown::read() } else { self.set };
        let was = std::mem::replace(&mut self.set, told);
        let next = self.looks.switched(self.row.layout(), was, self.set, here().screen.is_none(), self.scale);
        if h == self.seen && !ask && next.is_none() {
            return None;
        }
        if h != self.seen {
            self.busy = Some(Instant::now());
        }
        let early = if let Some(l) = next {
            self.row.switched(l, Instant::now());
            true
        } else if ask || row || p.moving(self.row.layout()) {
            match self.places(&p, news) {
                Verdict::Behind | Verdict::Passing | Verdict::Moving => {
                    self.busy = Some(Instant::now());
                    return None;
                }
                v => v == Verdict::Early,
            }
        } else {
            false
        };
        self.seen = if early { 0 } else { h };
        self.table(&p, early, known)
    }

    /// Whether the buttons are to be asked for. The picture tells of nearly every change, and costs little. What is trimmed off is not in it:
    /// after the row may have changed (`row`), and now and then, it is asked for anyway.
    fn asks(&self, row: bool, news: bool) -> bool {
        let (read, pause) = (self.read.elapsed(), Duration::from_millis(if here().inset.load(Relaxed) > 0 { 150 } else { 400 }));
        self.row.layout().apps.is_empty()
            || news && read > Duration::from_millis(700)
            || row && read > pause && (pause.as_millis() < 400 || since(&[Cue::Row]) > 200)
            || read > Duration::from_secs(60) && idle() < 60_000
    }

    /// Asks where they are.
    fn places(&mut self, p: &Picture, news: Option<u64>) -> Verdict {
        self.read = Instant::now();
        let Ok(l) = self.reader.read() else {
            std::thread::sleep(Duration::from_millis(200)); // its own menu is open, or it is on the move
            self.seen = 0;
            return Verdict::Moving;
        };
        let (narrow, had) = ((row::narrow(&l, self.scale) * self.scale - frame::app()).abs() > 0.1 * self.scale, !self.row.layout().apps.is_empty());
        let v = self.row.read(l, native::held(), |l| p.moving(l), self.scale, Instant::now());
        if v != Verdict::Behind {
            self.weather = news.unwrap_or(self.weather);
        }
        // they have another width than ours were made for
        if narrow && had && matches!(v, Verdict::Moving | Verdict::There) {
            here().narrow.store(true, Relaxed);
            wake();
        }
        v
    }

    /// Fills in the table. None when it says nothing new.
    fn table(&mut self, p: &Picture, early: bool, known: fn(&str) -> bool) -> Option<State> {
        let (mut s, settled) = p.table(self.row.layout(), self.scale, here().light.load(Relaxed), here().glass.load(Relaxed), known);
        // nothing slides for that long: what looks like it is only another look of the taskbar, and must not hold up all the rest
        let long = !settled && self.uneasy.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2);
        if settled {
            self.uneasy = None;
            self.looks.learn(self.row.layout(), self.set);
        }
        if early || !settled && !long {
            s.keep(&self.last);
            self.busy = Some(Instant::now());
            self.seen = 0; // what was kept is looked up once more, also when nothing changes from here on
        } else if long && !std::mem::replace(&mut self.given, true) {
            log!("the taskbar does not come to rest: shown as it is");
        }
        if settled && !early && self.icons.stand(&mut s.apps, &self.last.apps) {
            self.busy = Some(Instant::now());
            self.seen = 0;
        }
        let names = |s: &State| s.buttons().chain(&s.widgets).map(|a| a.name.clone()).collect::<Vec<_>>();
        if s.same(&self.last) && names(&s) == names(&self.last) {
            return None;
        }
        self.last = s.clone();
        Some(s)
    }
}

fn local(r: RECT, bar: RECT) -> RECT {
    RECT { left: r.left - bar.left, top: r.top - bar.top, right: r.right - bar.left, bottom: r.bottom - bar.top }
}

/// The parts of the picture that say something: the apps, and below glass all the rest. An icon that blinks in the tray
/// is none of our business.
fn parts(l: &native::Layout, bar: RECT, scale: f32) -> Vec<RECT> {
    let local = |r| local(r, bar);
    let Some(apps) = native::union(&l.apps).map(local) else { return vec![RECT { left: 0, top: 0, right: bar.right - bar.left, bottom: bar.bottom - bar.top }] };
    // a little more, or a button that comes at its end would not be seen
    let m = (50. * scale) as i32;
    let mut out = vec![if bar.right - bar.left > bar.bottom - bar.top { RECT { left: apps.left - m, right: apps.right + m, ..apps } } else { RECT { top: apps.top - m, bottom: apps.bottom + m, ..apps } }];
    if here().glass.load(Relaxed) {
        out.extend(native::union(&l.tray).map(local));
        out.extend(native::union(&l.widgets).map(local));
    }
    out
}
