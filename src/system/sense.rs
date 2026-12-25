//! Finds out what is on the taskbar and fills in the table (`state`). It does not keep looking: Windows tells when
//! something changes, one of the two threads here looks then, follows until all is still, and goes back to sleep. A slow
//! look now and then is there for what nobody tells.
use crate::{bar::{self, here}, desktop::Behind, frame::{self, Colors}, badge, native::{self, Layout}, row, shown::{self, Known, Shown}, state::State};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Condvar, Mutex, mpsc::Sender};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::{SystemInformation::{GetLocalTime, GetTickCount64}, Threading::GetCurrentThreadId};
use windows::Win32::UI::{Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent}, Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO}, WindowsAndMessaging::*};
use windows::core::*;

pub enum Update {
    Behind(Behind),
    State(State),
    Colors(Colors, u64), // and when they were taken, ms
}

pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}

/// How long the mouse and the keyboard have not been used, ms.
pub fn idle() -> u64 {
    let mut i = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetLastInputInfo(&mut i) };
    (now() as u32).wrapping_sub(i.dwTime) as u64
}

// ---------------------------------------------------------------- the bell

/// What to look at again.
#[derive(Clone, Copy, PartialEq)]
pub enum Cue {
    Marks = 0,  // a badge, a mark, a highlight
    Row = 1,    // buttons come, go or move
    Colors = 2, // of the bar itself
}

#[derive(Default)]
pub struct Bell {
    rung: Mutex<[u64; 3]>, // when last, ms
    call: Condvar,
}

impl Bell {
    fn ring(&self, cues: &[Cue]) {
        let mut r = self.rung.lock().unwrap();
        cues.iter().for_each(|c| r[*c as usize] = now());
        drop(r);
        self.call.notify_all();
    }
}

pub fn ring(cues: &[Cue]) {
    here().bell.ring(cues);
}

/// How long ago one of these was rung, ms.
pub fn since(cues: &[Cue]) -> u64 {
    let r = here().bell.rung.lock().unwrap();
    now() - cues.iter().map(|c| r[*c as usize]).max().unwrap_or(0)
}

/// Sleeps until one of the cues is rung after `last`, at most `ms`.
fn sleep(cues: &[Cue], last: u64, ms: u64) {
    let new = |r: &[u64; 3]| cues.iter().any(|c| r[*c as usize] > last);
    let r = here().bell.rung.lock().unwrap();
    drop(here().bell.call.wait_timeout_while(r, Duration::from_millis(ms), |r| !new(r)));
}

/// How long it is until the clock shows another minute, ms.
fn minute() -> u64 {
    let t = unsafe { GetLocalTime() };
    60_150 - (t.wSecond as u64 * 1000 + t.wMilliseconds as u64)
}

/// Something was changed in the settings of Windows: light or dark, colours, or what is on the taskbar.
pub fn settings_changed() {
    here().theme.store(true, Relaxed);
    here().papers.store(now(), Relaxed);
    here().long.store(now(), Relaxed);
    ring(&[Cue::Row, Cue::Colors]);
}

/// Tells of every change where Windows keeps the settings of the taskbar and its accent colour.
pub fn watch_settings() {
    use windows::Win32::System::Registry::*;
    for (path, colors) in [(shown::TASK_VIEW, false), (shown::SEARCH, false), (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), true)] {
        let (path, search) = (path.0 as usize, path == shown::SEARCH);
        std::thread::spawn(move || unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path as _), None, KEY_NOTIFY, &mut key).is_err() {
                return log!("ERROR the settings of the taskbar cannot be watched");
            }
            let mut last = Shown::read();
            while RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_ok() {
                // much else is kept beside the search box
                if std::mem::replace(&mut last, Shown::read()) == last && search {
                    continue;
                }
                for b in bar::all() {
                    if colors {
                        b.theme.store(true, Relaxed);
                        let _ = PostThreadMessageW(b.thread.load(Relaxed), WM_NULL, Default::default(), Default::default());
                    } else {
                        b.long.store(now(), Relaxed);
                        b.bell.ring(&[Cue::Row]);
                    }
                }
            }
        });
    }
}

/// Something else is in place of the taskbar on the screen, or not any more.
pub fn cover(on: bool) {
    if here().cover.swap(on, Relaxed) && !on {
        here().uncovered.store(now(), Relaxed);
        ring(&[Cue::Marks, Cue::Colors]);
    }
}

pub fn covered() -> bool {
    here().cover.load(Relaxed) || now() - here().uncovered.load(Relaxed) < 200
}

/// To be called by the main loop: it is woken when there is news.
pub fn wakes_me() {
    here().thread.store(unsafe { GetCurrentThreadId() }, Relaxed);
}

fn wake() {
    let _ = unsafe { PostThreadMessageW(here().thread.load(Relaxed), WM_NULL, Default::default(), Default::default()) };
}

// ---------------------------------------------------------------- what Windows tells

/// Something that tells of itself all the time says little: an icon in the tray that blinks changes its name every second.
fn chatter(key: (u32, isize, i32)) -> bool {
    thread_local! { static HEARD: RefCell<HashMap<(u32, isize, i32), (u64, u32)>> = RefCell::default(); }
    HEARD.with_borrow_mut(|h| {
        if h.len() > 500 {
            h.clear();
        }
        let t = now();
        let e = h.entry(key).or_insert((t, 0));
        if t - e.0 > 10_000 {
            *e = (t, 0);
        }
        e.1 += 1;
        e.1 > 4
    })
}

/// What the shell tells every taskbar about program windows.
pub fn on_shell(code: usize, h: isize) {
    match code & 0x7FFF {
        1 | 2 => {
            ring(&[Cue::Row]); // one comes or goes, a killed one included
        }
        4 => ring(&[Cue::Marks]),   // another one is in front
        6 if code > 0x7FFF || !chatter((6, h, 0)) => ring(&[Cue::Marks]), // it flashes, or has another title or no longer flashes
        _ => {}
    }
}

unsafe extern "system" fn on_window(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    match event {
        EVENT_SYSTEM_FOREGROUND => {
            here().front.store(true, Relaxed);
            ring(&[Cue::Marks, Cue::Colors]);
        }
        EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND if object == 0 => {
            here().minimized.lock().unwrap().push((h.0 as isize, event == EVENT_SYSTEM_MINIMIZEEND));
            ring(&[Cue::Marks]);
        }
        EVENT_SYSTEM_MOVESIZESTART => {
            here().dragged.store(true, Relaxed);
            ring(&[Cue::Colors]);
        }
        EVENT_SYSTEM_MOVESIZEEND => {
            here().dragged.store(false, Relaxed);
            ring(&[Cue::Colors]);
        }
        _ => {}
    }
}

/// From the thread of the taskbar: every element of it that comes, goes, moves or gets another name or value.
unsafe extern "system" fn on_bar(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    let Some(bar) = native::hwnd() else { return };
    if h == bar {
        thread_local! { static AT: RefCell<RECT> = RefCell::default(); }
        let r = native::bar_rect();
        if event == EVENT_OBJECT_LOCATIONCHANGE && object == 0 && AT.replace(r) != r {
            ring(&[Cue::Marks, Cue::Colors]); // it slides in or out
        }
        return;
    }
    if unsafe { GetAncestor(h, GA_ROOT) } != bar {
        return;
    }
    match event {
        EVENT_OBJECT_CREATE | EVENT_OBJECT_DESTROY | EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_REORDER | EVENT_OBJECT_LOCATIONCHANGE => {
            if !chatter((event, h.0 as isize, 0)) || since(&[Cue::Row]) > 300 {
                ring(&[Cue::Row]);
            }
        }
        EVENT_OBJECT_VALUECHANGE => ring(&[Cue::Marks]), // the progress of a copy
        EVENT_OBJECT_STATECHANGE | EVENT_OBJECT_NAMECHANGE | EVENT_OBJECT_HELPCHANGE if !chatter((event, h.0 as isize, object)) || here().glass.load(Relaxed) && since(&[Cue::Marks]) > 350 => ring(&[Cue::Marks]),
        _ => {}
    }
}

/// They need a thread with a message loop.
pub struct Hooks([HWINEVENTHOOK; 2]);
impl Hooks {
    pub fn new(bar: Option<HWND>) -> Self {
        unsafe {
            let mut pid = 0;
            let tid = bar.map_or(0, |h| GetWindowThreadProcessId(h, Some(&mut pid)));
            Self([
                SetWinEventHook(EVENT_OBJECT_CREATE, EVENT_OBJECT_HELPCHANGE, None, Some(on_bar), pid, tid, WINEVENT_OUTOFCONTEXT),
                SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, None, Some(on_window), 0, 0, WINEVENT_OUTOFCONTEXT),
            ])
        }
    }
}
impl Drop for Hooks {
    fn drop(&mut self) {
        for h in self.0 {
            let _ = unsafe { UnhookWinEvent(h) };
        }
    }
}

// ---------------------------------------------------------------- looking

/// Follows the colours of the bar.
pub fn sample(tx: Sender<Update>, scale: f32, turn: u64) {
    let (mut last, mut sent) = (None::<Colors>, 0);
    let mut fading = None::<Instant>; // when the colour last took a step
    let (mut papers, mut behind, mut due) = (0u64, None::<Behind>, vec![]); // the desktop, and when it is to be looked at
    let (mut noted, mut taken) = (0u64, 0u64); // the colours that have led to a look, and when that was
    while here().turn.load(Relaxed) == turn {
        let began = now();
        let blocked = covered() || !native::at_rest() || native::full_screen() || here().veiled.load(Relaxed);
        let glass = here().glass.load(Relaxed) && behind.is_some(); // it covers the bar, whose colours only tell of another wallpaper then
        let wait = glass && sent > 0 && sent >= here().still.load(Relaxed) && since(&[Cue::Colors]) < 700;
        let look = Instant::now();
        // glass that is to come waits for the desktop: that is first
        let first = here().glass.load(Relaxed) && behind.is_none() && sent > 0;
        let c = (!blocked && !wait && !first).then(|| frame::colors(native::bar_rect(), scale)).flatten();
        // to read from the screen holds up whatever else is about to be drawn: Task View came 0.7 s later when that was done all the time
        let took = look.elapsed().as_millis() as u64;
        if let Some(c) = c {
            // what was taken while the pieces moved does not count, so the first one after that is wanted in any case
            let still = here().still.load(Relaxed);
            let new = last.as_ref().is_none_or(|l| !c.near(l)) || began >= still && sent < still;
            // it may have been covered while the picture was taken
            if new && !covered() && native::at_rest() && !native::full_screen() {
                fading = Some(Instant::now());
                (last, sent) = (Some(c.clone()), began);
                if tx.send(Update::Colors(c, began)).is_err() {
                    return;
                }
                wake();
            }
        }
        let changed = here().papers.load(Relaxed);
        if !here().glass.load(Relaxed) {
            (papers, behind) = (0, None);
            due.clear();
        } else {
            if behind.is_none() && due.is_empty() {
                // the first look: somebody waits for it
                papers = changed;
                due.push(now());
            } else if changed > papers {
                // another wallpaper is there only after a while
                papers = changed;
                due = vec![now() + 60, now() + 900, now() + 3000];
            } else if sent > noted && due.is_empty() {
                // the colours of the bar change with it too, but mostly for another reason: a look takes the whole desktop, so not often
                noted = sent;
                due.push((now() + 900).max(taken + 5000));
            }
            if due.is_empty() && taken > 0 && now() - taken > 600_000 {
                due.push(now()); // some change without a word
            }
            if due.iter().any(|t| *t <= now()) && !covered() {
                due.retain(|t| *t > now());
                taken = now();
                if let Some(b) = Behind::take(native::rest(native::bar_rect())) {
                    if behind.as_ref() != Some(&b) {
                        behind = Some(b.clone());
                        if tx.send(Update::Behind(b)).is_err() {
                            return;
                        }
                        wake();
                    }
                } else {
                    due.push(now() + 2000);
                }
            }
        }
        let quiet = since(&[Cue::Colors]);
        let ms = if wait {
            701 - quiet.min(700)
        } else if glass && quiet >= 700 {
            5000
        } else if fading.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) || quiet < 700 || now() - here().long.load(Relaxed) < 3000 {
            60
        } else if here().dragged.load(Relaxed) {
            40
        } else if blocked || idle() > 60_000 {
            5000
        } else {
            1000 // a window without a frame can be moved behind the taskbar and nobody tells
        };
        let ms = due.iter().min().map_or(ms, |t| ms.min(t.saturating_sub(now()).max(200)));
        let ms = ms.max((2 * took).min(120));
        if ms > 100 && !wait { sleep(&[Cue::Colors], began, ms) } else { std::thread::sleep(Duration::from_millis(ms)) }
    }
}

/// How long after a change of the row it is compared once more, ms.
const CHECK: u64 = 2000;

/// Follows the buttons. Asking for them takes Explorer up to 0.1 s, so that is only done when the row may have changed;
/// for the rest the picture of the taskbar is enough.
pub fn watch(tx: Sender<Update>, scale: f32, turn: u64, known: fn(&str) -> bool) -> Result<()> {
    const CUES: [Cue; 2] = [Cue::Marks, Cue::Row];
    let reader = native::Reader::new()?;
    let (mut seen, mut layout, mut last) = (0u64, Layout::default(), State::default());
    let (mut before, mut same) = (vec![], 0); // where the buttons were read the last time, and how often in a row
    let mut signs = None::<Instant>;
    let (mut read, mut busy) = (Instant::now(), None::<Instant>); // when the buttons were last asked for, and when something last moved
    let mut uneasy = None::<Instant>; // since when it has not come to rest
    let mut refused = None::<Instant>; // never wait for long: a wrong picture must not stay
    let (mut first, mut given) = (true, false);
    let mut began = Instant::now(); // the last look
    // which buttons Windows is set to show, how they look, and since when ours are ahead of it: those it had until then
    let (mut set, mut looks, mut ahead) = (Shown::read(), Known::default(), None::<(Instant, Layout)>);
    let mut weather = 0u64; // what the widgets have shown when their place was last asked for
    let mut slid = None::<Instant>; // when buttons last came or went: the others slide then
    let (mut checked, mut wrong) = (0u64, 0); // when the row was compared once more after a change, and how often in a row it was another one
    while here().turn.load(Relaxed) == turn {
        if !std::mem::take(&mut first) {
            let took = (began.elapsed().as_millis() as u64).min(200);
            let still = busy.is_none_or(|t| t.elapsed() > Duration::from_millis(300));
            let row = since(&[Cue::Row]);
            let check = if now() - row > checked && native::at_rest() { CHECK.saturating_sub(row).max(200) } else { u64::MAX };
            if still && since(&CUES) > 500 && now() - here().long.load(Relaxed) > 4000 {
                sleep(&CUES, now() - 400, if idle() > 60_000 { 15_000 } else if here().glass.load(Relaxed) { if here().screen.is_none() { 1000 } else { minute().min(5000) } } else { 5000 }.min(check)); // an icon in the tray may change without a word, and there is the clock
            } else {
                // Explorer has to draw and to answer for every look. While something is dragged it needs its time for that
                // for that long, but no longer than it lasts: a click is no drag, and what it brings is waited for
                let until = Instant::now() + Duration::from_millis(350);
                while native::gripped() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(15));
                }
                // just after a word of a change it is not left alone for long: the icons would stand still meanwhile
                let (ms, rest) = if row < 900 { (25, took) } else { (80, 2 * took) };
                std::thread::sleep(Duration::from_millis(ms.max(rest)));
            }
        }
        began = Instant::now();
        // next to small icons the system only shows a dot: the tray of the main screen knows more
        let dots = here().screen.is_some() && frame::app() < frame::dpi() * 0.8 && last.apps.iter().any(|a| a.badge.is_some());
        if dots && signs.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) && !covered() {
            signs = Some(Instant::now());
            if let Some((p, icons, r)) = reader.main_tray().ok().and_then(|(h, r, icons)| Some((frame::picture(h, r)?, icons, r))) {
                let new = p.signs(&icons, r);
                let mut old = badge::SIGNS.lock().unwrap();
                if *old != new {
                    *old = new;
                    seen = 0;
                }
            }
        }
        if !native::at_rest() {
            continue;
        }
        // a click goes to what is really there: some time after every change the row is asked for once more
        let rung = since(&[Cue::Row]);
        if rung > CHECK && now() - rung > checked && !native::held() && !layout.apps.is_empty() {
            checked = now(); // also when it cannot be read: it rings again when it comes back
            if let Ok(l) = reader.read() {
                let same = row::ids(&l) == row::ids(&layout) && row::near(&l, &layout) && row::sides(&l, &layout);
                wrong = if same { 0 } else { wrong + 1 };
                if !same && wrong <= 3 {
                    log!("the buttons are not where they were thought to be: {}", if row::ids(&l) != row::ids(&layout) { "another order" } else if !row::near(&l, &layout) { "other places" } else { "beside them" });
                    if row::in_line(&l.apps) {
                        (layout, seen) = (l, 0); // at once: a click goes to what is really there
                    }
                    ring(&[Cue::Row]);
                }
            }
        }
        let bar = native::bar_rect();
        let Some(p) = frame::native(bar).filter(|_| native::at_rest()) else { continue };
        let h = p.hash_in(&parts(&layout, bar, scale));
        // Windows makes the widgets narrow when it gets crowded, and wide again: then they show something else, and their place is asked for
        let news = p.hash_in(&native::union(&layout.widgets).map(|r| RECT { left: r.left - bar.left, top: r.top - bar.top, right: r.right - bar.left, bottom: r.bottom - bar.top }).into_iter().collect::<Vec<_>>());
        let news = Some(news).filter(|n| *n != weather);
        // the picture tells of nearly every change, and costs little. What is trimmed off is not in it: after the row may have changed, and
        // now and then, it is asked for anyway
        let pause = Duration::from_millis(if here().inset.load(Relaxed) > 0 { 150 } else { 400 });
        let row = since(&[Cue::Row]) < 1200 || now() - here().long.load(Relaxed) < 4000;
        let ask = layout.apps.is_empty() || news.is_some() && read.elapsed() > Duration::from_millis(700) || row && read.elapsed() > pause && (pause.as_millis() < 400 || since(&[Cue::Row]) > 200) || read.elapsed() > Duration::from_secs(60) && idle() < 60_000;
        // one of its own buttons was switched on or off: ours go to their new places at once
        let told = if row { Shown::read() } else { set };
        let was = std::mem::replace(&mut set, told);
        let next = looks.switched(&layout, was, set, here().screen.is_none(), scale);
        if h == seen && !ask && next.is_none() {
            continue;
        }
        if h != seen {
            busy = Some(Instant::now());
        }
        let mut early = false;
        if let Some(l) = next {
            ahead = Some((Instant::now(), std::mem::replace(&mut layout, l)));
            (slid, refused, early) = (Some(Instant::now()), None, true);
            (before, same) = (vec![], 0);
        } else if ask || row || p.moving(&layout) {
            read = Instant::now();
            let Ok(mut l) = reader.read() else {
                std::thread::sleep(Duration::from_millis(200)); // its own menu is open, or it is on the move
                seen = 0;
                busy = Some(Instant::now());
                continue;
            };
            // Windows has not got there yet, and in a second it will not
            if ahead.as_ref().is_some_and(|(t, old)| t.elapsed() < Duration::from_millis(1000) && row::alike(&l, old) && !row::alike(&l, &layout)) {
                busy = Some(Instant::now());
                continue;
            }
            (ahead, weather) = (None, news.unwrap_or(weather));
            let places: Vec<_> = l.apps.iter().map(|b| b.rect).collect();
            let other = row::ids(&l) != row::ids(&layout);
            if !row::alike(&l, &layout) {
                slid = Some(Instant::now());
            } else if other && slid.is_some_and(|t| t.elapsed() < Duration::from_millis(1500)) && !row::in_line(&l.apps) {
                // they only overtake each other on their way
                busy = Some(Instant::now());
                continue;
            }
            if !layout.apps.is_empty() && other && row::in_line(&layout.apps) {
                // buttons came or went: go to the final places at once, the system is still sliding there
                l = row::arranged(l, &layout, scale);
                (before, same) = (vec![], 0);
                early = true;
            } else if !layout.apps.is_empty() {
                same = if places == before { same + 1 } else { 0 };
                // what is trimmed off is black in the picture, and so a button there seems to be on its way for ever: what is read again
                // and again the same is true, whatever the picture says
                let sure = same >= 3 && !native::held();
                if (row::narrow(&l, scale) * scale - frame::app()).abs() > 0.1 * scale {
                    here().narrow.store(true, Relaxed);
                    wake();
                }
                if row::near(&l, &layout) {
                    l.apps.iter_mut().zip(&layout.apps).for_each(|(a, b)| a.rect = b.rect);
                } else if (places != before || (row::in_line(&layout.apps) && !row::in_line(&l.apps)) || p.moving(&l)) && !sure && refused.get_or_insert_with(Instant::now).elapsed() < Duration::from_secs(2) {
                    // still on the way: other places count once they are read twice the same
                    before = places;
                    busy = Some(Instant::now());
                    continue;
                }
            }
            refused = None;
            layout = l;
        }
        seen = if early { 0 } else { h };
        let (mut s, settled) = p.table(&layout, scale, here().light.load(Relaxed), here().glass.load(Relaxed), known);
        // nothing slides for that long: what looks like it is only another look of the taskbar, and must not hold up all the rest
        let long = !settled && uneasy.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(2);
        if settled {
            uneasy = None;
            looks.learn(&layout, set);
        }
        if early || !settled && !long {
            s.keep(&last);
            busy = Some(Instant::now());
            seen = 0; // what was kept is looked up once more, also when nothing changes from here on
        } else if long && !std::mem::replace(&mut given, true) {
            log!("the taskbar does not come to rest: shown as it is");
        }
        let names = |s: &State| s.buttons().chain(&s.widgets).map(|a| a.name.clone()).collect::<Vec<_>>();
        if !s.same(&last) || names(&s) != names(&last) {
            last = s.clone();
            if tx.send(Update::State(s)).is_err() {
                return Ok(());
            }
            wake();
        }
    }
    Ok(())
}

/// The parts of the picture that say something: the apps, and below glass all the rest. An icon that blinks in the tray
/// is none of our business.
fn parts(l: &Layout, bar: RECT, scale: f32) -> Vec<RECT> {
    let local = |r: RECT| RECT { left: r.left - bar.left, top: r.top - bar.top, right: r.right - bar.left, bottom: r.bottom - bar.top };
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
