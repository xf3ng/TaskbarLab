//! Pictures of the screen, and pictures that stay on it. Both have a thread of their own, which sleeps until somebody asks: with the keys,
//! on the card of the island or in the menu of the tray. The screen is only read at that moment, and what was read stays in memory unless
//! it is copied or saved.
//!
//!   choice  which part of the screen is meant, as numbers only
//!   select  the frozen screen on which it is chosen
//!   mark    what is drawn on it
//!   pin     a picture that stays above all windows
//!   clip    the clipboard and files
//!   read    the words in it, by the Snipping Tool of Windows
//!   check   those words beside the picture
//!   recent  the last ones, for the card of the island
//!   still   one of those on the screen, while its words are read
//!   parts   what lies on both, and tools to paint
mod check;
mod choice;
mod clip;
mod mark;
mod parts;
mod pin;
mod read;
mod recent;
mod select;
mod still;

pub use clip::text;
pub use parts::write;
pub use read::look;
pub use recent::{CELL, Kept, VIEW, all as kept, news as changes, wipe as discard};
#[cfg(test)]
pub use recent::sample;

use parts::Shot;
use crate::{config, sense, settings::{keys::Keys, words}};
use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Dwm::DwmFlush, Gdi::InvalidateRect};
use windows::Win32::System::{Com::*, LibraryLoader::GetModuleHandleW, SystemInformation::GetTickCount64};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*};
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Order {
    Shot,
    Paste, // what is on the clipboard stays on the screen
    Hide,  // all of them, or they come back
    Wipe,
    Read,  // the words in a part of it
    Check, // those that were read last
    Card,  // that of the island opens or closes
    // with one of the last pictures, see `ask_with`
    Again, // it is copied once more
    Stay,
    Words,
}
const ORDERS: [Order; 10] = [Order::Shot, Order::Paste, Order::Hide, Order::Wipe, Order::Read, Order::Check, Order::Card, Order::Again, Order::Stay, Order::Words];

/// What the island has to say about it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Told {
    Copied,
    Read(u32), // so many letters are copied, and can be looked at
    Saved,
    Empty, // there is no picture on the clipboard
    Blank, // there are no words in it
    Failed,
}

/// What the card shows of it.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Now {
    pub pins: u32,
    pub hidden: bool,
    pub image: bool, // there is one on the clipboard
    pub reads: bool, // Windows can read the words in one
    pub keys: Keys,  // for a picture of the screen
    pub taken: bool, // and those belong to another program
    pub chosen: Option<(u16, u16)>, // one of the last ones, and when it was taken: only the island knows that
}

/// What there are keys for, in the order of the settings.
const KEYED: [Order; config::KEYED] = [Order::Shot, Order::Paste, Order::Card];
const WM_ORDER: u32 = WM_APP + 1;
const WM_KEYS: u32 = WM_APP + 2; // others are wanted, or none for a moment
const AGAIN: usize = 1; // the timer that asks for keys another program has

static HOST: AtomicIsize = AtomicIsize::new(0);
static PINS: AtomicU32 = AtomicU32::new(0);
static HIDDEN: AtomicBool = AtomicBool::new(false);
static KEYS: Mutex<[Keys; config::KEYED]> = Mutex::new([Keys::NONE; config::KEYED]);
static TAKEN: [AtomicBool; config::KEYED] = [const { AtomicBool::new(false) }; config::KEYED];
static ISLAND: AtomicBool = AtomicBool::new(false); // without it nobody needs its keys
static HELD: AtomicBool = AtomicBool::new(true); // false: others are being chosen
static BUSY: AtomicU64 = AtomicU64::new(0); // until when, ms
static NEWS: Mutex<Option<Told>> = Mutex::new(None);
static KEPT: Mutex<Option<(Shot, String)>> = Mutex::new(None); // what was read last, as long as the island offers it

pub fn ask(o: Order) {
    ask_with(o, 0);
}

/// `id`: which one of those that are kept.
pub fn ask_with(o: Order, id: u64) {
    let host = host();
    if !host.is_invalid() {
        let _ = unsafe { PostMessageW(Some(host), WM_ORDER, WPARAM(o as usize), LPARAM(id as isize)) };
    }
}

pub fn now() -> Now {
    Now { pins: PINS.load(Relaxed), hidden: HIDDEN.load(Relaxed), image: clip::has(), reads: read::can(), keys: KEYS.lock().unwrap()[0], taken: TAKEN[0].load(Relaxed), chosen: None }
}

/// Nobody wants to look at what was read any more.
pub fn forget() {
    KEPT.lock().unwrap().take();
}

/// A window that is there as long as the thread.
fn host() -> HWND {
    HWND(HOST.load(Relaxed) as _)
}

/// The keys for it, when they are ours.
pub fn keys(o: Order) -> String {
    KEYED.iter().position(|k| *k == o).filter(|i| !taken(*i)).map_or(String::new(), |i| KEYS.lock().unwrap()[i].text())
}

/// Whether another program has them.
pub fn taken(which: usize) -> bool {
    TAKEN[which].load(Relaxed)
}

/// Other keys from now on. It is done when this returns, so that the settings can say whether they are free.
pub fn rekey(keys: [Keys; config::KEYED]) {
    *KEYS.lock().unwrap() = keys;
    hold(true);
}

/// Lets go of them while others are being chosen: Windows would not hand them to the settings.
pub fn rest() {
    hold(false);
}

/// Whether there is one whose card can be opened.
pub fn island(there: bool) {
    if ISLAND.swap(there, Relaxed) != there && !host().is_invalid() {
        let _ = unsafe { PostMessageW(Some(host()), WM_KEYS, WPARAM(HELD.load(Relaxed) as usize), LPARAM(0)) };
    }
}

fn hold(on: bool) {
    HELD.store(on, Relaxed);
    if !host().is_invalid() {
        unsafe { SendMessageTimeoutW(host(), WM_KEYS, WPARAM(on as usize), LPARAM(0), SMTO_ABORTIFHUNG, 500, None) };
    }
}

/// Asks Windows for the keys that are wanted, and gives back the others. What another program has is asked for again until it is free.
fn grasp(host: HWND, on: bool) {
    thread_local! { static OURS: Cell<[Keys; config::KEYED]> = const { Cell::new([Keys::NONE; config::KEYED]) }; }
    let (mut wanted, mut ours) = (if on { *KEYS.lock().unwrap() } else { [Keys::NONE; config::KEYED] }, OURS.get());
    if !ISLAND.load(Relaxed) {
        wanted[2] = Keys::NONE;
    }
    unsafe {
        // all that go first: two may have changed places
        for (i, k) in ours.iter_mut().enumerate().filter(|(i, k)| **k != Keys::NONE && **k != wanted[*i]) {
            let _ = UnregisterHotKey(Some(host), i as i32);
            *k = Keys::NONE;
        }
        let mut other = false;
        for i in 0..KEYED.len() {
            if wanted[i] != Keys::NONE && ours[i] != wanted[i] && RegisterHotKey(Some(host), i as i32, HOT_KEY_MODIFIERS(wanted[i].mods as u32) | MOD_NOREPEAT, wanted[i].vk as u32).is_ok() {
                ours[i] = wanted[i];
            }
            let lost = ours[i] != wanted[i];
            if TAKEN[i].swap(lost, Relaxed) != lost {
                other = true;
                log!("the keys for pictures ({}): {}", wanted[i].write(), if lost { "another program has them" } else { "ours" });
            }
        }
        OURS.set(ours);
        if ours != wanted { SetTimer(Some(host), AGAIN, 5000, None); } else { let _ = KillTimer(Some(host), AGAIN); }
        // the settings say so
        if other && let Ok(h) = FindWindowW(w!("taskbar_lab_settings"), None) {
            let _ = InvalidateRect(Some(h), None, false);
        }
    }
}

fn tick() -> u64 {
    unsafe { GetTickCount64() }
}

/// The screen is frozen, or a picture is being moved: neither the colours on it nor the mouse mean the taskbar.
pub fn busy() -> bool {
    tick() < BUSY.load(Relaxed)
}

fn occupy(on: bool) {
    // Windows takes a moment to show again what was below
    BUSY.store(if on { u64::MAX } else { tick() + 200 }, Relaxed);
}

pub fn news() -> Option<Told> {
    NEWS.lock().unwrap().take()
}

fn tell(t: Told) {
    *NEWS.lock().unwrap() = Some(t);
    sense::wake_up(crate::bar::here().thread.load(Relaxed));
}

fn counted(pins: usize, hidden: bool) {
    PINS.store(pins as u32, Relaxed);
    HIDDEN.store(hidden, Relaxed);
}

/// Starts the thread. It is there as long as the program.
pub fn start() {
    std::thread::spawn(|| {
        if let Err(e) = run() {
            log!("ERROR no pictures of the screen: {e}");
        }
    });
}

fn run() -> Result<()> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let inst = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(on_host), hInstance: inst.into(), lpszClassName: w!("taskbar_lab_snap"), ..Default::default() });
        let host = CreateWindowExW(WINDOW_EX_STYLE(0), w!("taskbar_lab_snap"), None, WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(inst.into()), None)?;
        *KEYS.lock().unwrap() = config::newer(&mut 0).unwrap_or_default().keys;
        grasp(host, true);
        read::look();
        HOST.store(host.0 as isize, Relaxed);
        grasp(host, true); // the island may have come meanwhile
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            if check::key(&m) {
                continue;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    Ok(())
}

extern "system" fn on_host(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let order = match m {
        WM_HOTKEY => KEYED.get(w.0).copied(),
        WM_ORDER => ORDERS.get(w.0).copied(),
        WM_KEYS => { grasp(h, w.0 != 0); None }
        WM_TIMER if w.0 == AGAIN => { grasp(h, true); None }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    };
    if let Some(o) = order {
        obey(o, l.0 as u64);
    }
    LRESULT(0)
}

fn obey(o: Order, id: u64) {
    thread_local! { static SEEN: Cell<u64> = const { Cell::new(0) }; }
    let mut seen = SEEN.get();
    if let Some(c) = config::newer(&mut seen) {
        words::speak(c.lang);
    }
    SEEN.set(seen);
    match o {
        Order::Shot | Order::Read if select::is_open() => {}
        Order::Shot | Order::Read => {
            clear();
            if let Err(e) = select::open(o == Order::Read) {
                log!("ERROR no picture of the screen: {e}");
                select::close();
                tell(Told::Failed);
            }
        }
        Order::Paste if select::is_open() => select::stay(),
        Order::Paste => match clip::paste() {
            Some(p) => pin::add(p, None),
            None => tell(Told::Empty),
        },
        Order::Card if select::is_open() => {}
        Order::Card => if let Ok(h) = unsafe { FindWindowW(w!("taskbar_lab_card"), None) } {
            let _ = unsafe { PostMessageW(Some(h), WM_HOTKEY, WPARAM(0), LPARAM(0)) };
        },
        Order::Again | Order::Stay | Order::Words if select::is_open() => {}
        Order::Again | Order::Stay | Order::Words => {
            // it may have been thrown away meanwhile
            let Some(shot) = recent::open(id) else { return tell(Told::Failed) };
            let done = match o {
                Order::Again => clip::copy(&shot, host()).map(|_| tell(Told::Copied)),
                Order::Stay => { pin::add(shot, None); Ok(()) }
                _ => { clear(); still::read(shot) }
            };
            if let Err(e) = done {
                log!("ERROR nothing done with a kept picture: {e}");
                still::close();
                tell(Told::Failed);
            }
        }
        Order::Hide => pin::hide(!HIDDEN.load(Relaxed)),
        Order::Wipe => pin::wipe(),
        Order::Check => {
            let kept = KEPT.lock().unwrap().take();
            if let Some((shot, text)) = kept && let Err(e) = check::open(shot, &text) {
                log!("ERROR the words cannot be shown: {e}");
                tell(Told::Failed);
            }
        }
    }
}

/// The card of the island and an open menu are not to be on the picture.
fn clear() {
    unsafe {
        let seen = || [w!("taskbar_lab_card"), w!("taskbar_lab_view"), w!("#32768")].into_iter().filter_map(|c| FindWindowW(c, None).ok()).find(|h| IsWindowVisible(*h).as_bool());
        let began = Instant::now();
        if let Ok(h) = FindWindowW(w!("taskbar_lab_card"), None) && IsWindowVisible(h).as_bool() {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        while seen().is_some() && began.elapsed() < Duration::from_millis(600) {
            std::thread::sleep(Duration::from_millis(8));
        }
        (0..2).for_each(|_| _ = DwmFlush());
    }
}
