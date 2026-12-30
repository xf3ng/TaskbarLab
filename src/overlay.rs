//! The click-through window over the taskbar. Everything in it is a Windows Composition visual, so DWM draws it on the GPU.
//! It puts the two halves together, the bar (`taskbar`) and what stands on it (`icons`), and what a theme adds to them.
//!
//! The rule: over the apps the taskbar is ours from edge to edge, always. The ground, the highlights, the running marks,
//! icons and badges are drawn here, and the system's own row below is never seen while ours is there. Nothing changes hands
//! when something moves, so nothing can flash or show a seam.
use crate::canvas::{Canvas, Look, PACE, Sheet, soft};
use crate::{bar::here, config::Config, desktop::Behind, frame::{self, Colors}, icons::{Icons, Landing}, items::widgets::{Sky, sky}, light, native, sense, shadow::Shades, state::State, taskbar::{Strip, layout::{INSET, hook}, plan}, theme::{decor::Decor, dress::{Air, Dress, dark}}};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::UI::Composition::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;
use windows_numerics::Vector3;

pub const CLASS: PCWSTR = w!("taskbar_lab_overlay");

pub struct Overlay {
    sheet: Sheet,
    cv: Canvas,
    root: ContainerVisual,
    skin: ContainerVisual, // all that stands in for the system's row
    body: ContainerVisual, // the icons on it
    strip: Strip,
    icons: Icons,
    decor: Option<(Decor, (usize, i32, i32, bool))>, // what falls, and what it was made for
    dress: Option<Dress>, // of the theme
    leaving: Vec<Dress>, // those of another theme or layout, on their way out
    sky: Sky, // as the widgets have told it last
    look: Look,
    cover: (f32, f32), // how much of `skin` and `body` is seen, and the goal
    leave: Option<f32>, // 0..1 on the way off the screen
    room: i32, // our window reaches this far above the taskbar, for icons that jump
    beside: Option<(f32, f32)>, // the stretch of the bar the tab of the island covers
    shown: bool,
    pressed: bool, // the button of the mouse is held on the bar
    click: bool,   // and has just gone down
}

static SHELL: AtomicU32 = AtomicU32::new(u32::MAX);

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m == WM_CLOSE {
        crate::bar::quit(); // "taskbar-lab stop"
        return LRESULT(0);
    }
    if m == WM_SETTINGCHANGE || m == WM_DWMCOLORIZATIONCOLORCHANGED || m == WM_SYSCOLORCHANGE {
        sense::settings_changed();
    }
    // for Task View and Start Windows lifts the taskbar above everything else, and what belongs to it with it, but below it. Whatever we do
    // ourselves does not ask first
    if m == WM_WINDOWPOSCHANGING {
        here().climbed.store(sense::now(), Relaxed);
    }
    // Windows tells taskbars about every program window that comes, goes, flashes or is in front
    if m == SHELL.load(Relaxed) {
        sense::on_shell(w.0, l.0);
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Overlay {
    pub fn new() -> Result<Self> {
        let owner = native::hwnd(); // an owned window rises and sinks with the taskbar, above Start too
        unsafe {
            let sheet = Sheet::new(CLASS, Some(wndproc), owner)?;
            SHELL.store(RegisterWindowMessageW(w!("SHELLHOOK")), Relaxed);
            let _ = RegisterShellHookWindow(sheet.hwnd);
            let (cv, root) = (sheet.cv.clone(), sheet.root.clone());
            // from the bottom up: the bar, the icons, what stands above both
            let (skin, body) = (cv.group(&root)?, cv.group(&root)?);
            skin.SetOpacity(0.)?;
            body.SetOpacity(0.)?;
            let strip = Strip::new(&cv, &root, &skin, sheet.hwnd)?;
            let icons = Icons::new(&cv, &body)?;
            Ok(Self { sheet, cv, root, skin, body, strip, icons, decor: None, dress: None, leaving: vec![], sky: Sky::default(), look: Look::default(), cover: (0., 0.), leave: None, room: 0, beside: None, shown: false, pressed: false, click: false })
        }
    }

    // ---------------------------------------------------------------- what there is to show

    /// Takes over a new state of the taskbar, or other settings.
    pub fn show(&mut self, f: &State, scale: f32, light: bool, grip: i32, config: &Config) -> Result<()> {
        let (first, old, bar) = (self.icons.none(), self.look.clone(), f.bar);
        let look = &mut self.look;
        (look.config, look.scale, look.light, look.paper) = (config.clone(), scale, light, light::apps());
        look.at = RECT { right: look.at.left + bar.right - bar.left, bottom: look.at.top + bar.bottom - bar.top, ..look.at };
        let wide = look.wide();
        let mut widths: Vec<i32> = f.apps.iter().filter(|b| b.id.starts_with("Appid: ")).map(|b| if wide { b.rect.right - b.rect.left } else { b.rect.bottom - b.rect.top }).collect();
        widths.sort();
        look.holes = f.holes() > 0;
        look.labels = widths.get(widths.len() / 2).is_some_and(|w| *w as f32 > 66. * frame::app());
        // at the upper edge of the screen there is none
        let room = if native::edge() == (false, false) { (14. * scale) as i32 } else { 0 };
        if room != self.room {
            self.room = room;
            self.root.SetOffset(Vector3 { X: 0., Y: room as f32, Z: 0. })?;
        }

        self.strip.read(f, &self.look)?;
        self.see();
        self.icons.restyle(&old, &self.look)?;
        self.icons.show(f, &self.look, self.strip.wallpaper(&self.look))?;
        self.icons.relight(&self.look);
        self.strip.show(f, grip, first || light != old.light, &self.look)?;
        self.decorate(f)?;


        self.cover.1 = if self.look.bare() { 0. } else { 1. };
        if first {
            self.cover.0 = 0.; // both look nearly the same at this moment: one fades into the other
        }
        self.look.at = native::bar_rect(); // it may be on its way in or out
        let at = self.look.at;
        // among the windows it only moves when it has to: in front of everything it would take the taskbar along, over every menu that is open
        if let Some(b) = native::hwnd() {
            self.sheet.above(b);
        }
        unsafe { SetWindowPos(self.sheet.hwnd, None, at.left, at.top - self.room, bar.right - bar.left, bar.bottom - bar.top + self.room, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER) }
    }

    /// The material decides how bright the things on it have to be.
    fn see(&mut self) {
        self.strip.told(&mut self.look);
    }

    /// New colours of the bar.
    pub fn colors(&mut self, c: Colors) -> Result<()> {
        let covers = self.icons.covers().into_iter().chain(self.beside).collect();
        self.strip.colors(c, covers, &self.look)
    }

    /// Windows throw another shadow beside the pieces.
    pub fn shades(&mut self, s: Shades) {
        self.strip.shades(s);
    }

    /// What is behind the taskbar now. It is shown with the next state.
    pub fn behind(&mut self, b: Behind) {
        self.strip.behind(b);
        self.see();
        self.icons.relight(&self.look);
    }

    /// The pieces of the bar changed, or their corners.
    pub fn open(&mut self, slots: [RECT; 3], radius: f32, unrest: [f32; 3]) -> Result<()> {
        self.strip.open(slots, radius, unrest, &self.look)?;
        self.hang()
    }

    /// The accent colour of Windows, or whether programs are light, may be another one.
    pub fn accent(&mut self, c: [f32; 3]) {
        self.look.paper = light::apps();
        self.icons.accent(c, &self.look);
    }

    /// Which app has come to the front, None = no app.
    pub fn front(&mut self, id: Option<String>) {
        self.icons.front(id, &self.look);
    }

    /// How things look now, for what stands beside the icons.
    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn beside(&mut self, covers: Option<(f32, f32)>) {
        self.beside = covers;
    }

    /// A window of ours that is no app is in front: none of the icons is.
    pub fn alone(&mut self, yes: bool) {
        self.icons.alone(yes, &self.look);
    }

    /// Which app is in front now, as far as it is known.
    pub fn fore(&mut self, id: Option<String>) {
        self.icons.fore(id, &self.look);
    }

    pub fn answer(&mut self, id: &str, back: bool) {
        self.icons.answer(id, back);
    }

    pub fn press(&mut self, on: bool) {
        self.click |= on && !self.pressed;
        self.pressed = on;
        self.icons.press(on);
    }

    pub fn grab(&mut self, p: POINT) -> Result<bool> {
        self.icons.grab(p, &self.look)
    }

    pub fn carry(&mut self, p: POINT) {
        self.icons.carry(p, &self.look);
    }

    pub fn drop(&mut self) {
        self.icons.drop();
    }

    // ---------------------------------------------------------------- pulling an icon out

    /// The button of an app at a place.
    pub fn at(&self, p: POINT) -> Option<String> {
        self.icons.at(p, &self.look)
    }

    /// Its icon goes with the pointer from now on, over the whole screen.
    pub fn pull(&mut self, id: &str) -> Result<()> {
        self.icons.pull(id, &self.look)
    }

    pub fn pulled(&self) -> bool {
        self.icons.pulled()
    }

    /// The icon is let go. Which app was meant, the place for its window, and what to say when that is there. None = nowhere.
    pub fn let_go(&mut self, back: bool) -> Option<Landing> {
        self.icons.let_go(back)
    }

    pub fn dropped(&mut self) {
        self.icons.dropped();
    }

    /// Whether all is as Windows draws it.
    pub fn bare(&self) -> bool {
        self.look.bare()
    }

    /// Whether the taskbar has the buttons in the same order as ours.
    pub fn alike(&self, f: &State) -> bool {
        self.icons.alike(f)
    }

    /// Whether it has them at the same places, too.
    pub fn agrees(&self, f: &State) -> bool {
        self.icons.agrees(f)
    }

    // ---------------------------------------------------------------- the theme, and what falls

    fn hang(&mut self) -> Result<()> {
        if let Some((d, _)) = &mut self.decor {
            d.over(self.strip.slots(), 5. * self.look.scale)?;
        }
        Ok(())
    }

    /// Makes, keeps or removes what the theme dresses the bar with, and what falls over one that lies.
    fn decorate(&mut self, f: &State) -> Result<()> {
        let (w, h) = (f.bar.right - f.bar.left, f.bar.bottom - f.bar.top);
        let (config, scale, light) = (&self.look.config, self.look.scale, self.look.light);
        let (theme, fall) = (config.theme().filter(|_| !self.look.labels), config.fall().filter(|_| w > h));
        here().decor.store(theme.is_some() || fall.is_some(), Relaxed);

        let round = self.look.low;
        let made = (config.theme, (w, h), round, self.look.glass, light);
        here().under.store(!round && w > h && theme.is_some_and(|t| t.turns) && native::edge() == (false, true), Relaxed);
        // before the pieces become one their frames go: the bar of Windows would be there first, and they would run after it
        let joins = plan::now().parts && !plan::PLANS[config.layout].parts;
        if let Some(mut d) = self.dress.take_if(|d| theme.is_none() || joins || d.made != made) {
            d.leave(); // the new one comes while it goes
            self.leaving.push(d);
        }
        if let (Some(t), None) = (theme.filter(|_| !joins), &self.dress) {
            let d = Dress::new(&self.cv, t, made, &self.look)?;
            // below the icons and their tabs
            self.root.Children()?.InsertBelow(&d.over, &self.body)?;
            self.strip.tint.Children()?.InsertAtTop(&d.under)?;
            self.dress = Some(d);
        }
        self.weather(Some(f))?;
        if let Some(d) = &mut self.dress {
            // without a piece there it hangs from the edge of the bar itself
            let top = if round && !self.strip.free(&self.look) { (INSET * scale).round() } else { 0. };
            d.hang(hook(f, scale).map(|(_, a, n)| if w > h { (a - f.bar.left as f32 + n / 2., top) } else { (w as f32 / 2., a - f.bar.top as f32 + 2. * scale) }));
        }

        let want = (self.look.config.falling, w, h, self.look.lit);
        if let Some((d, _)) = self.decor.take_if(|d| fall.is_none() || d.1 != want) {
            self.root.Children()?.Remove(&d.root)?;
        }
        if let (Some(f), None) = (fall, &self.decor) {
            let d = Decor::new(&self.cv, f, (w as f32, h as f32), scale, self.look.lit)?;
            self.root.Children()?.InsertAtTop(&d.root)?;
            self.decor = Some((d, want));
        }
        self.hang()
    }

    pub fn fall(&mut self, dt: f32) -> Result<()> {
        match &mut self.decor {
            Some((d, _)) if self.shown => d.fall(dt),
            _ => Ok(()),
        }
    }

    /// How often what hangs there swings by itself, seconds.
    pub fn pause(&self) -> u64 {
        self.air().pause
    }

    fn air(&self) -> Air {
        let t = unsafe { GetLocalTime() };
        let (far, pause) = match self.sky {
            Sky::Calm | Sky::Snow => (8., 60),
            Sky::Windy => (12., 20),
            Sky::Storm => (19., 8),
        };
        Air { far, pause, snow: self.sky == Sky::Snow, night: dark(t.wHour as f32 + t.wMinute as f32 / 60., t.wMonth as u32) }
    }

    /// It does so now. `f`: what is on the taskbar, for the weather.
    pub fn stir(&mut self, f: Option<&State>) -> Result<()> {
        self.weather(f)?;
        if self.shown {
            self.icons.stir(self.air().far * 0.8);
        }
        self.dress.as_ref().filter(|_| self.shown).map_or(Ok(()), |d| d.stir())
    }

    fn weather(&mut self, f: Option<&State>) -> Result<()> {
        if let Some(s) = f.and_then(|f| f.widgets.iter().find_map(|w| sky(&w.name))) {
            self.sky = s;
        }
        let air = self.air();
        self.dress.as_mut().map_or(Ok(()), |d| d.air(air))
    }

    // ---------------------------------------------------------------- moving

    /// Goes along with a taskbar that slides in or out.
    pub fn follow(&mut self, bar: RECT) {
        let at = &mut self.look.at;
        if (bar.left, bar.top) != (at.left, at.top) {
            *at = bar;
            let _ = unsafe { SetWindowPos(self.sheet.hwnd, None, bar.left, bar.top - self.room, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER) };
        }
    }

    /// Everything goes back to how the system draws it, in a wave.
    pub fn flatten(&mut self) {
        self.cover.1 = 0.;
        self.icons.flatten();
        self.strip.leave();
        if let Some(d) = &mut self.dress {
            d.leave();
        }
    }

    /// The taskbar has jumped to another edge: what is still here sinks into the edge it was at. True until it has.
    pub fn sink(&mut self, dt: f32) -> Result<bool> {
        self.strip.visible(false);
        let t = (self.leave.unwrap_or(0.) + light::pace(dt) / 0.24).min(1.);
        self.leave = Some(t);
        let (m, at) = (native::screen(), self.look.at);
        let (w, h) = ((at.right - at.left) as f32, (at.bottom - at.top) as f32);
        let k = t * t * (2.2 - 1.2 * t);
        let d = if w > h { (0., if at.top <= m.top { -h } else { h }) } else { (if at.left <= m.left { -w } else { w }, 0.) };
        self.root.SetOffset(Vector3 { X: d.0 * k, Y: d.1 * k + self.room as f32, Z: 0. })?;
        self.root.SetOpacity(1. - k * k)?;
        Ok(t < 1.)
    }

    /// One step of everything that moves. True while something does.
    pub fn tick(&mut self, p: Option<POINT>, dt: f32) -> Result<bool> {
        let quick = dt * PACE;
        let mut busy = self.strip.step(p, &self.look, dt)?;
        // all of ours goes no sooner than its glass
        if self.cover.0 != self.cover.1 && !(self.cover.1 == 0. && self.strip.waits()) {
            // ours fades while the icons sink, so there is no moment at which one takes the place of the other: a pixel more or
            // less would be seen as a jerk
            let d = self.cover.1 - self.cover.0;
            self.cover.0 = if d > 0. { if d < 0.02 { 1. } else { self.cover.0 + d * (1. - (-20. * quick).exp()) } } else { (self.cover.0 - 4.5 * quick).max(0.) };
            self.skin.SetOpacity(soft(self.cover.0))?;
            self.body.SetOpacity(soft(self.cover.0))?;
            busy = true;
        }
        busy |= self.icons.step(p, &self.look, self.room > 0, dt)?;
        for d in &mut self.leaving {
            busy |= d.step(self.strip.pieces(&self.look), dt)?;
        }
        while let Some(k) = self.leaving.iter().position(Dress::gone) {
            let d = self.leaving.remove(k);
            self.root.Children()?.Remove(&d.over)?;
            self.strip.tint.Children()?.Remove(&d.under)?;
        }
        let click = std::mem::take(&mut self.click);
        if let Some(d) = &mut self.dress {
            d.point(p.map(|p| ((p.x - self.look.at.left) as f32, (p.y - self.look.at.top) as f32)), click)?;
            let pieces = self.strip.pieces(&self.look);
            self.icons.fence(&pieces, &self.look)?;
            busy |= d.step(pieces, dt)?;
            // what hangs beside it feels the bang
            if self.icons.banged() {
                d.stir()?;
            }
        }
        Ok(busy)
    }

    // ---------------------------------------------------------------- the window

    /// Whether it shows all that is on the taskbar, so that the system's own is not needed below it.
    pub fn covers(&self) -> bool {
        self.shown && self.cover == (1., 1.) && self.strip.covers()
    }

    /// Whether every piece has its frame, so that they can become one.
    pub fn framed(&self) -> bool {
        self.strip.framed()
    }

    /// Whether the taskbar looks as Windows makes it.
    pub fn native(&self) -> bool {
        self.cover.0 == self.cover.1 && self.clean() && self.leaving.is_empty()
    }

    /// Whether nothing is left of glass.
    pub fn clean(&self) -> bool {
        self.strip.clean()
    }

    /// The wallpaper as the glass of the bar has it, see `Material`.
    pub fn shared(&self) -> Option<(&Behind, u32)> {
        self.strip.shared()
    }

    /// The colour the bar of Windows has at this place on the screen, see `Strip`.
    pub fn plain(&self, at: (i32, i32)) -> [u8; 3] {
        let bar = self.look.at;
        self.strip.plain(if self.look.wide() { at.0 - bar.left } else { at.1 - bar.top } as f32, &self.look)
    }

    pub fn canvas(&self) -> &Canvas {
        &self.cv
    }

    pub fn hwnd(&self) -> HWND {
        self.sheet.hwnd
    }

    /// Where the dots at the end of the apps are on the screen, as long as they are seen.
    pub fn dots(&self) -> Option<RECT> {
        let r = self.strip.dots(&self.look).filter(|_| self.shown && self.cover.1 > 0.)?;
        let at = self.look.at;
        Some(RECT { left: r.left + at.left, top: r.top + at.top, right: r.right + at.left, bottom: r.bottom + at.top })
    }

    /// Shows or hides everything, for full-screen programs.
    pub fn visible(&mut self, on: bool) {
        if on != self.shown {
            self.shown = on;
            self.strip.visible(on);
            unsafe {
                let _ = ShowWindow(self.sheet.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }

    /// The taskbar is topmost too and climbs over us when it is used.
    pub fn raise(&self) {
        if let Some(bar) = native::hwnd() {
            self.sheet.above(bar);
            self.strip.raise(bar);
        }
    }
}
