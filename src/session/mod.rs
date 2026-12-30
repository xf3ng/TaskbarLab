//! One time with one size of the taskbar at one edge: from the long bar to the pieces, everything in between, and back. It takes
//! what `system` has seen to what is drawn, `overlay`, in a loop that sleeps nearly always.
//!
//!   mod      the loop, one step after the other
//!   order    what comes first when the taskbar changes its look
//!   pointer  what the mouse does on the taskbar: pressing, moving and pulling out a button
//!   guard    puts the taskbar back when the program is gone without having done so
//!   screens  the same for the taskbars of the other screens, a thread for each
pub mod guard;
mod order;
mod pointer;
pub mod screens;

use crate::{bar::{self, QUIT, again, here}, config::{self, Config}, follow::Follow, frame, hue, icon, items::task_view::view::TaskView, layout::Stage, light, log, native, overlay::Overlay, panel, row, shape};
use crate::canvas::PACE;
use crate::theme::{HANG, TAIL};
use crate::sense::{self, Cue, Update, covered, idle, ring};
use crate::state::State;
use crate::taskbar::plan;
use crate::tiles::Tiles;
use crate::island::{self, Floor, Island};
use pointer::Pointer;
use screens::Screens;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, RECT, WAIT_TIMEOUT};
use windows::Win32::Graphics::DirectComposition::DCompositionWaitForCompositorClock;
use windows::Win32::System::{Com::*, Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST}};
use windows::Win32::UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::*};
use windows::core::*;

/// Puts the taskbar back however the program ends, a panic included.
struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        shape::restore();
    }
}

fn pump() {
    unsafe {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Waits for the next picture of the screen. DwmFlush would do too, but can take a quarter of a second while a window opens.
fn next_picture() {
    unsafe { DCompositionWaitForCompositorClock(None, 16) };
    pump();
}

fn pause(ms: u64) {
    pump();
    std::thread::sleep(Duration::from_millis(ms));
}

/// Keeps the taskbar of this thread until the program ends or the taskbar goes. The one of the main screen looks after the
/// others too.
pub fn keep(mode: &str, seconds: u64) -> Result<()> {
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let mut screens = Screens::default();
    sense::wakes_me();
    // it sleeps nearly always, but has to be there with the next picture of the screen when something moves
    let _ = unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) };
    let (start, mut failed) = (Instant::now(), 0);
    loop {
        let b = here();
        let turn = b.turn.fetch_add(1, Relaxed) + 1;
        for f in [&b.again, &b.stop, &b.theme, &b.narrow, &b.away, &b.veiled] {
            f.store(false, Relaxed);
        }
        if QUIT.load(Relaxed) {
            b.stop.store(true, Relaxed); // it came in between
        }
        b.minimized.lock().unwrap().clear();
        native::forget();
        let began = Instant::now();
        let r = run(mode, seconds, start, turn, &mut screens);
        b.turn.fetch_add(1, Relaxed);
        if let Err(e) = &r {
            log!("ERROR in turn {turn}: {e}");
        }
        failed = if r.is_ok() || began.elapsed() > Duration::from_secs(60) { 0 } else { failed + 1 };
        // a display that comes or goes can take the graphics card away for a moment
        if QUIT.load(Relaxed) || failed > 8 || (r.is_ok() && !b.again.load(Relaxed)) {
            if b.screen.is_none() {
                bar::all().iter().for_each(|b| b.stop.store(true, Relaxed));
                screens.end();
            }
            return r;
        }
        if failed > 0 {
            (0..10).for_each(|_| pause(50));
        }
    }
}

/// Waits for a taskbar that can be read. Right after sign-in or a restart of Explorer it takes a while, and a hidden one
/// cannot be read at all. None when the program is to end.
fn find(mode: &str, screens: &mut Screens) -> Result<Option<native::Layout>> {
    let reader = native::Reader::new()?;
    let (mut last, mut same) = (None, 0);
    loop {
        let l = reader.read().ok();
        same = if l.is_some() && l == last { same + 1 } else { 0 };
        match l {
            // a side bar has lines between its buttons: standing still is enough there
            Some(l) if row::in_line(&l.apps) || same >= 1 => return Ok(Some(l)),
            l => last = l,
        }
        if here().stop.load(Relaxed) || gone() {
            return Ok(None);
        }
        screens.look(mode);
        (0..if same > 0 { 1 } else { 3 }).for_each(|_| pause(40));
    }
}

/// Whether the taskbar of another screen has been missing for a while: Windows does not show one there any more.
fn gone() -> bool {
    let mut m = here().missing.lock().unwrap();
    *m = if native::hwnd().is_some() { None } else { m.or_else(|| Some(Instant::now())) };
    here().screen.is_some() && m.is_some_and(|t| t.elapsed() > Duration::from_secs(2))
}

fn run(mode: &str, seconds: u64, start: Instant, turn: u64, screens: &mut Screens) -> Result<()> {
    let Some(first) = find(mode, screens)? else { return Ok(()) };
    let _restore = Restore;
    let mut s = Session::new(mode, turn, &first, screens)?;
    let _hooks = sense::Hooks::new(s.tray);
    while !here().stop.load(Relaxed) && (seconds == 0 || start.elapsed().as_secs() < seconds) {
        if start.elapsed() > Duration::from_secs(300) {
            log::CRASHES.store(0, Relaxed); // whatever it was is over
        }
        if !s.step()? {
            log!("Windows shows no taskbar here any more");
            return Ok(());
        }
    }
    s.leave()?;
    log!("turn {turn} ends, Windows took the shape back {} times", s.resets);
    Ok(())
}

struct Session<'a> {
    mode: &'a str,
    screens: &'a mut Screens,
    // what is measured for one size of the taskbar
    tray: Option<HWND>,
    home: RECT,
    scale: f32,
    dpi: f32,
    grip: i32, // how wide the strip for the taskbar's own menu is
    // what is wanted
    chosen: Config,
    set: Config, // what of that Windows allows
    seen: u64, // which settings these are
    light: bool,
    // what there is to show
    news: Receiver<Update>,
    shown: Option<State>,
    later: Option<State>, // came while a button was on its way to another place
    colors: Option<frame::Colors>,
    tinted: bool, // they are still to be shown
    over: Overlay,
    follow: Follow,
    stage: Stage,
    pointer: Pointer,
    // where it stands
    ready: bool,  // the first colours are there: ours takes over
    rested: bool, // the stage
    shaped: bool, // the stage has to be shown again
    open: bool,   // its last shape is shown
    covering: bool, // something fills the screen, as it looked the last time
    full: bool,     // and twice in a row
    away: bool,     // the taskbar has hidden itself
    sliding: bool,  // or is on its way
    resized: Option<(RECT, Instant)>,
    resets: u32,
    // when that was last done
    began: Instant,
    tick: Instant,
    looked: Instant,
    checked: Instant,
    task_view: TaskView,
    tiles: Option<Tiles>,
    island: Option<Island>,
    told: Instant, // when the island had its last step
    lamps: Instant,
    fell: Instant,
}

impl<'a> Session<'a> {
    fn new(mode: &'a str, turn: u64, first: &native::Layout, screens: &'a mut Screens) -> Result<Self> {
        let mut seen = 0;
        light::look();
        let chosen = config::newer(&mut seen).unwrap_or_default();
        let set = chosen.shown();
        hue::choose(&set);
        let tray = native::hwnd();
        let dpi = unsafe { tray.map_or(1.0, |h| GetDpiForWindow(h) as f32 / 96.0) };
        let scale = native::unit(first.bar, dpi);
        frame::set_units(scale * row::narrow(first, scale), dpi);
        log!("turn {turn}: bar {:?}, scale {scale:.2}, display {dpi:.2}, {} buttons", first.bar, first.apps.len());
        let light = light::bar();
        here().light.store(light, Relaxed);
        desk(&set);
        here().tail.store(tail(&set, first.bar), Relaxed);
        plan::set(set.layout);
        ring(&[Cue::Row, Cue::Colors]); // the first looks follow each other closely
        let (tx, news) = mpsc::channel();
        let out = tx.clone();
        bar::spawn(move || sense::sample(out, scale, turn));
        bar::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            if let Err(e) = sense::watch(tx, scale, turn, icon::known) {
                log!("ERROR cannot read the taskbar: {e}");
                if here().turn.load(Relaxed) == turn {
                    again();
                }
            }
        });
        let mut over = Overlay::new()?;
        over.accent(light::accent(light));
        let stage = Stage::new(first.bar, scale);
        here().round.store(stage.round() as i32, Relaxed);
        here().inset.store(0, Relaxed);
        let now = Instant::now();
        Ok(Self {
            mode, screens, tray, home: first.bar, scale, dpi, grip: (20.0 * scale) as i32, chosen, set, seen, light, news, shown: None, later: None, colors: None, tinted: false, over, follow: Follow::new(), stage, pointer: Pointer::new(),
            ready: false, rested: false, shaped: false, open: true, covering: false, full: false, away: false, sliding: false, resized: None, resets: 0,
            began: now, tick: now, looked: now, checked: now, task_view: TaskView::new(), tiles: None, island: None, told: now, lamps: now, fell: now,
        })
    }

    /// Once around. False when there is no taskbar here any more.
    fn step(&mut self) -> Result<bool> {
        let dt = self.tick.elapsed().as_secs_f32().min(0.05);
        self.tick = Instant::now();
        if native::hwnd() != self.tray {
            return Ok(self.lost());
        }
        let bar = native::bar_rect();
        if self.changes(bar, dt)? {
            return Ok(true);
        }
        self.relight()?;
        self.slide(bar);
        self.screens.look(self.mode);
        self.settings()?;
        self.arrange()?;
        self.hear()?;
        self.shape(dt)?;
        self.look();
        self.point()?;
        self.over.visible(self.ready && self.mode != "clip" && !self.full && !self.away);
        let covers = self.over.covers();
        if covers {
            guard::start();
        }
        self.shaped |= self.stage.reach(covers);
        if let Some(on) = order::veil(covers, !self.shaped && self.stage.trimmed()) {
            shape::veil(on);
        }
        self.decorate()?;
        if self.draw(dt)? {
            next_picture();
        } else {
            pump(); // our own drawing leaves messages too: they must not end the wait
            self.rest();
            pump(); // what came is seen to in the next round at once
        }
        Ok(true)
    }

    // ---------------------------------------------------------------- the taskbar itself

    /// Explorer has ended: nothing of ours stays on the screen, and it goes on with the next taskbar.
    fn lost(&mut self) -> bool {
        let new = native::hwnd().is_some();
        log!("the taskbar has gone, there is a new one: {new}");
        self.over.visible(false);
        if new {
            again();
        } else if gone() {
            return false;
        }
        self.screens.look(self.mode);
        pause(100);
        true
    }

    /// Another size or edge of the taskbar: ours leaves, and comes again when it is settled. True while that goes on.
    fn changes(&mut self, bar: RECT, dt: f32) -> Result<bool> {
        let (home, narrow) = (self.home, here().narrow.load(Relaxed));
        let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
        let out = native::rest(bar); // hiding itself does not count
        let moved = (out.left - home.left).abs().max((out.top - home.top).abs()) > w.min(h) / 2;
        let sized = (w, h) != (home.right - home.left, home.bottom - home.top);
        if w <= 0 || self.resized.is_none() && !sized && !moved && !narrow {
            return Ok(false);
        }
        if self.resized.is_none() {
            log!("the taskbar changes: {home:?} to {bar:?}, other buttons {narrow}");
            shape::restore();
            if moved && self.ready && !self.full {
                while self.over.sink(dt.max(0.007))? {
                    next_picture();
                }
            }
            self.over.visible(false);
        }
        if self.resized.is_none_or(|r| r.0 != bar) {
            self.resized = Some((bar, Instant::now()));
        }
        if self.resized.is_some_and(|r| r.1.elapsed() > Duration::from_millis(250)) {
            again();
        }
        pause(15);
        Ok(true)
    }

    /// A taskbar that hides itself. Its shape is not touched before it stands still: Explorer answers only after the slide.
    fn slide(&mut self, bar: RECT) {
        let out = native::rest(bar);
        self.away = native::away(bar);
        let line = self.away || (here().away.load(Relaxed) && bar != out);
        self.shaped |= here().away.swap(line, Relaxed) != line;
        self.sliding = !self.away && bar != out;
        if self.sliding {
            (self.full, self.covering) = (false, false); // it comes up over a maximized window
        }
        self.over.follow(bar);
    }

    // ---------------------------------------------------------------- what is wanted

    /// Shows what is on the taskbar once more: something else about it has changed.
    fn show(&mut self) -> Result<()> {
        match &self.shown {
            Some(f) => self.over.show(f, self.scale, self.light, self.grip, &self.set),
            None => Ok(()),
        }
    }

    /// Light or dark, the accent colour of Windows, and what effects it is to have.
    fn relight(&mut self) -> Result<()> {
        if !here().theme.swap(false, Relaxed) {
            return Ok(());
        }
        if light::bar() != self.light {
            self.light = !self.light;
            log!("colours are {} now", if self.light { "light" } else { "dark" });
            here().light.store(self.light, Relaxed);
            self.show()?;
        }
        self.over.accent(light::accent(self.light));
        light::look();
        hue::choose(&self.set);
        let set = self.chosen.shown();
        if set != self.set {
            log!("effects in Windows: seen through {}, moving {}", !light::solid(), !light::still());
            self.set = set;
            self.dress()?;
        }
        if here().screen.is_none() {
            panel::redraw(); // it says so
        }
        Ok(())
    }

    fn settings(&mut self) -> Result<()> {
        if let Some(new) = panel::take() {
            new.note();
            log!("{new:?}");
            config::publish(new);
        }
        let Some(new) = config::newer(&mut self.seen) else { return Ok(()) };
        (self.set, self.chosen) = (new.shown(), new);
        hue::choose(&self.set);
        let began = Instant::now();
        self.dress()?;
        log!("the new look took {} ms", began.elapsed().as_millis());
        Ok(())
    }

    /// Goes over to what is wanted now.
    fn dress(&mut self) -> Result<()> {
        if let Some(next) = if self.ready { self.next() } else { Some(self.set.layout) } {
            plan::set(next);
        }
        self.make_room();
        if desk(&self.set) {
            ring(&[Cue::Row, Cue::Colors]);
        }
        if let Some(f) = &self.shown {
            self.stage.aim(f, !plan::now().parts || !self.ready);
            if !self.ready {
                self.stage.arrive(); // the long bar until ours is there
            }
        }
        self.show()
    }

    /// For what a theme hangs beside the apps. Pieces that are about to become one do not move for that before.
    fn make_room(&self) {
        if plan::PLANS[self.set.layout].parts || !plan::now().parts {
            here().tail.store(tail(&self.set, native::bar_rect()), Relaxed);
        }
    }

    /// The layout it can go on to now.
    fn next(&self) -> Option<usize> {
        order::next(plan::number(), self.set.layout, self.set.glass > 0, self.over.framed(), self.over.clean(), self.stage.near())
    }

    /// The rest of the way to another layout.
    fn arrange(&mut self) -> Result<()> {
        let Some(next) = self.next() else { return Ok(()) };
        plan::set(next);
        self.make_room();
        if let Some(f) = &self.shown {
            self.stage.aim(f, !plan::now().parts || !self.ready);
        }
        self.show()
    }

    // ---------------------------------------------------------------- what has been seen

    fn hear(&mut self) -> Result<()> {
        for m in std::mem::take(&mut *here().minimized.lock().unwrap()) {
            if let Some(id) = self.follow.button(m.0, self.shown.as_ref()) {
                self.over.answer(&id, m.1);
            }
        }
        while let Ok(u) = self.news.try_recv() {
            match u {
                Update::State(f) if self.pointer.moving() => {
                    self.pointer.told();
                    self.later = Some(f);
                }
                // most changes on the taskbar are none for us
                Update::State(f) if self.shown.as_ref().is_some_and(|s| s.same(&f)) => self.shown = Some(f), // another title
                Update::State(f) => self.take(f)?,
                // the desktop between the pieces is in those that were taken before they stood still
                Update::Colors(_, at) if self.ready && (!self.rested || at < here().still.load(Relaxed)) => {}
                Update::Colors(c, _) => (self.colors, self.tinted) = (Some(c), true),
                Update::Shades(s) => self.over.shades(s),
                Update::Behind(b) => {
                    self.over.behind(b);
                    self.show()?; // text on it may need another colour
                }
            }
        }
        Ok(())
    }

    /// Something else is on the taskbar.
    fn take(&mut self, f: State) -> Result<()> {
        let old = self.shown.as_ref();
        if old.is_none_or(|l| l.count() != f.count()) {
            log!("{:?} buttons, widgets and tray icons", f.count());
        }
        if old.map_or(0, |l| l.holes()) != f.holes() {
            log!("Windows shows {} buttons without their icon: {}", f.holes(), shape::lately());
        }
        self.stage.aim(&f, !plan::now().parts || !self.ready);
        if !self.ready {
            self.stage.arrive(); // the long bar of Windows, from which ours folds up
        }
        self.shown = Some(f);
        self.show()
    }

    /// What fills the screen, and which app is in front.
    fn look(&mut self) {
        if !self.ready && self.shown.is_some() && self.began.elapsed() > Duration::from_secs(6) && !covered() && native::at_rest() && !native::full_screen() {
            log!("ERROR ours has not come after six seconds: once more");
            again();
        }
        let front = here().front.swap(false, Relaxed);
        self.task_view.settle(&mut self.over);
        // without a word from Windows only somebody at the keyboard changes that
        let ms = if idle() > 2000 && self.covering == self.full { 600 } else { 120 };
        if !front && self.looked.elapsed() <= Duration::from_millis(ms) {
            return;
        }
        self.looked = Instant::now();
        if front {
            here().climbed.store(sense::now(), Relaxed);
        }
        // twice in a row: while windows change places something may cover the screen for a moment
        let covered = native::full_screen();
        let full = covered && self.covering;
        if self.full != full {
            log!("{}", if full { format!("ours hides: the screen is filled by a window of the kind {}", native::front_class()) } else { "ours is seen again".into() });
        }
        self.full = full;
        self.covering = covered;
        sense::cover(covered || native::locked());
        let id = self.follow.look(self.shown.as_ref());
        self.over.alone(self.follow.ours());
        self.over.fore(id.clone());
        if let (true, Some(id)) = (front, id) {
            self.over.front(Some(id));
        }
        if front {
            self.task_view.front();
        }
    }

    fn point(&mut self) -> Result<()> {
        self.pointer.step(&mut self.over, self.shown.as_ref(), self.ready, self.set.pull, self.dpi)?;
        // a button has been moved, and the system has finished too: what it shows now counts
        let (over, now) = (&self.over, self.later.as_ref().or(self.shown.as_ref()));
        if self.pointer.arrived(|| now.is_none_or(|f| over.agrees(f)), || now.is_none_or(|f| over.alike(f))) {
            self.over.dropped();
            self.shown = self.later.take().or(self.shown.take());
            self.show()?;
        }
        Ok(())
    }

    // ---------------------------------------------------------------- drawing

    /// The shape of the taskbar goes with what is on it.
    fn shape(&mut self, dt: f32) -> Result<()> {
        let clip = self.mode != "icons";
        // the rims of the bar say little about the ground while its pieces change
        if self.stage.resting() != self.rested {
            self.rested = !self.rested;
            if self.rested {
                // other places of the bar can be seen now, once the taskbar has its shape
                self.tinted = self.colors.is_some() && !self.ready;
                here().still.store(sense::now() + 40, Relaxed);
                ring(&[Cue::Colors]);
            }
        }
        if let (true, true, Some(c), Some(f)) = (self.rested, self.tinted, &self.colors, &self.shown) {
            self.tinted = false;
            self.over.open(self.stage.slots(), self.stage.radius() as f32, self.stage.unrest())?;
            self.over.colors(c.clone())?;
            if !self.ready {
                self.ready = true;
                log!("ours is there");
                self.stage.aim(f, !plan::now().parts);
            }
        }
        if !self.ready {
            return Ok(());
        }
        if !self.stage.resting() || std::mem::take(&mut self.shaped) {
            self.stage.step(light::pace(dt * PACE));
            here().inset.store(self.stage.inset(), Relaxed);
            self.unfold()?;
            self.open = false;
        } else if !self.open && self.stage.trimmed() {
            self.open = true;
            self.over.open(self.stage.slots(), self.stage.radius() as f32, self.stage.unrest())?;
        } else if clip && !self.sliding && self.checked.elapsed() > Duration::from_millis(16) {
            self.checked = Instant::now();
            if !shape::clipped(&self.stage.parts(), self.stage.radius()) {
                self.resets += 1;
                shape::clip_soon(self.stage.parts(), self.stage.radius());
            }
        }
        Ok(())
    }

    /// Gives the taskbar the shape of this moment, and ours with it.
    fn unfold(&mut self) -> Result<()> {
        let (slots, radius) = if self.mode != "icons" { self.stage.trim() } else { (self.stage.slots(), self.stage.radius() as f32) };
        self.over.open(slots, radius, self.stage.unrest())
    }

    /// What falls, and what swings. Each time the whole desktop is drawn anew (and sent, with remote control): not often,
    /// and not at all when nobody is there.
    fn decorate(&mut self) -> Result<()> {
        if self.set.theme == 0 && self.set.fall().is_none() || self.fell.elapsed() <= Duration::from_millis(95) || covered() || self.away || idle() >= 60_000 {
            return Ok(());
        }
        if self.set.fall().is_some() {
            self.over.fall(self.fell.elapsed().as_secs_f32().min(0.2))?;
        }
        self.fell = Instant::now();
        if self.lamps.elapsed() > Duration::from_secs(self.over.pause()) {
            self.lamps = Instant::now();
            self.over.stir(self.shown.as_ref())?;
        }
        Ok(())
    }

    /// The tiles, on the main screen and a taskbar that lies.
    fn tiles(&mut self, dt: f32) -> Result<bool> {
        let bar = native::bar_rect();
        let want = self.set.tiles && self.ready && here().screen.is_none() && bar.right - bar.left > bar.bottom - bar.top;
        if want != self.tiles.is_some() {
            self.tiles = if want { Some(Tiles::new(self.over.canvas())?) } else { None };
        }
        let Some(t) = &mut self.tiles else { return Ok(false) };
        t.follow(self.over.dots(), !self.full && !self.away, self.dpi, self.light);
        t.step(dt)
    }

    /// The island, on the main screen, whichever edge the taskbar is at.
    fn island(&mut self, dt: f32) -> Result<bool> {
        let since = std::mem::replace(&mut self.told, Instant::now()).elapsed().as_secs_f32();
        let want = self.set.island && self.mode != "clip" && self.ready && here().screen.is_none();
        if want != self.island.is_some() {
            crate::snap::island(want);
            self.island = if want { Some(Island::new(self.over.canvas(), self.over.hwnd())?) } else { None };
            self.over.beside(None);
            if !self.chosen.island {
                island::forget();
            }
        }
        let Some(i) = &mut self.island else { return Ok(false) };
        let made = Floor::of(self.set.glass, plan::now().parts, self.over.plain(i.place()));
        i.follow(self.shown.as_ref(), !self.full && !self.away, self.scale, self.dpi, (self.light, made), self.set.theme());
        let busy = i.step(self.over.hwnd(), self.over.look(), self.over.shared(), since, dt)?;
        self.over.beside(i.covers());
        Ok(busy)
    }

    /// One step of everything that moves. True while something does.
    fn draw(&mut self, dt: f32) -> Result<bool> {
        let mut busy = self.ready && self.over.tick(self.pointer.free(), dt)?;
        busy |= !self.stage.resting() || !self.open || self.sliding || self.pointer.carrying;
        self.task_view.above(&self.over);
        busy |= self.tiles(dt)?;
        busy |= self.island(dt)?;
        if here().screen.is_none() {
            busy |= panel::step(dt);
        }
        Ok(busy)
    }

    /// Nothing is to be done: a look at the pointer now and then, more often while it moves. Any message ends the wait early.
    fn rest(&self) {
        let since = self.pointer.since.elapsed();
        let mut left = if self.tiles.as_ref().is_some_and(Tiles::is_open) || self.island.as_ref().is_some_and(Island::is_open) || here().screen.is_none() && panel::runs() {
            33
        } else if self.task_view.climbs() || self.pointer.near && since < Duration::from_millis(400) || self.pointer.moving() {
            8
        } else if self.pointer.on_bar || since < Duration::from_millis(1000) || self.covering != self.full {
            33
        } else if self.set.fall().is_some() && idle() < 60_000 {
            95
        } else if idle() > 2000 && !plan::now().parts {
            400
        } else {
            200
        };
        // whether the pointer moves is seen in between: that costs next to nothing
        while left > 0 {
            let part = left.min(if self.pointer.on_bar { 10 } else { 40 });
            left -= part;
            if unsafe { MsgWaitForMultipleObjectsEx(None, part, QS_ALLINPUT, MWMO_INPUTAVAILABLE) } != WAIT_TIMEOUT || self.pointer.moved() {
                break;
            }
        }
    }

    /// Back to the long bar with the system's own look, so that nothing jumps when it takes over again. It goes the same way as with the
    /// settings: one thing after the other. Those are kept as they are.
    fn leave(&mut self) -> Result<()> {
        if !self.ready || self.full || self.away || here().again.load(Relaxed) {
            return Ok(());
        }
        let began = Instant::now();
        self.set = Config { lang: self.set.lang, ..Config::default() };
        self.dress()?;
        while !(plan::number() == self.set.layout && self.stage.resting() && self.over.native()) && began.elapsed() < Duration::from_millis(1500) {
            if !self.step()? {
                return Ok(());
            }
        }
        log!("the look of Windows is back after {} ms", began.elapsed().as_millis());
        let Some(f) = &self.shown else { return Ok(()) };
        shape::veil(false);
        self.stage.reach(false);
        self.over.flatten();
        self.stage.aim(f, true);
        let mut last = Instant::now();
        loop {
            let dt = last.elapsed().as_secs_f32().min(0.05);
            last = Instant::now();
            self.stage.step(light::pace(dt * PACE));
            self.unfold()?;
            let busy = self.over.tick(None, dt)?;
            if !busy && self.stage.resting() || began.elapsed() > Duration::from_millis(2000) {
                return Ok(());
            }
            next_picture();
        }
    }
}

/// Whether the desktop behind the taskbar is wanted, and for what. True when that is something new.
fn desk(c: &Config) -> bool {
    let bare = c.glass == 0 && plan::PLANS[c.layout].sides == plan::Sides::Pointer;
    here().bare.store(bare, Relaxed);
    let glass = c.glass > 0 || bare;
    here().glass.swap(glass, Relaxed) != glass
}

/// The room a theme needs for what hangs there.
fn tail(c: &Config, bar: RECT) -> i32 {
    let lies = bar.right - bar.left > bar.bottom - bar.top;
    c.theme().filter(|t| t.hangs.is_some()).map_or(0, |_| if lies { TAIL } else { HANG } as i32)
}
