//! What the island has to say, and where on the bar there is room for it. Nothing here draws or asks for messages.
use super::net::Net;
use crate::snap::Told;
use crate::image::Image;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::{Power::*, SystemInformation::*, Threading::GetSystemTimes};

/// What is being played, by whatever program tells Windows of it.
#[derive(Clone, PartialEq, Default)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub art: Option<Image>,
    pub playing: bool,
    pub can: [bool; 3], // back, play or pause, next
    pub time: Option<(f32, f32, Instant)>, // where it was and how long it is, seconds, and when that was
}

impl Track {
    /// How much of it is over, 0 to 1. Not every program tells.
    pub fn share(&self, now: Instant) -> Option<f32> {
        let (at, all, when) = self.time?;
        let more = if self.playing { now.saturating_duration_since(when).as_secs_f32() } else { 0. };
        (all > 0.).then(|| ((at + more) / all).clamp(0., 1.))
    }
}

/// Counts down. It is shown as a night: one star is five minutes, and when the last one is gone it is day.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Timer {
    all: Duration,
    end: Instant,
}

/// How many stars there can be: three quarters of an hour.
pub const STARS: u8 = 9;
const STAR: Duration = Duration::from_secs(300);

impl Timer {
    pub fn new(stars: u8, now: Instant) -> Self {
        let all = STAR * stars as u32;
        Self { all, end: now + all }
    }

    pub fn left(&self, now: Instant) -> Duration {
        self.end.saturating_duration_since(now)
    }

    /// Those that are still there. The last one stays until it is over.
    pub fn stars(&self, now: Instant) -> u8 {
        self.left(now).as_millis().div_ceil(STAR.as_millis()) as u8
    }

    pub fn minutes(&self, now: Instant) -> u32 {
        self.left(now).as_millis().div_ceil(60_000) as u32
    }

    /// How far the night has gone, 0 to 1.
    pub fn gone(&self, now: Instant) -> f32 {
        1. - self.left(now).as_secs_f32() / self.all.as_secs_f32().max(1.)
    }
}

/// How many stars there are after the wheel was turned by `by`.
pub fn turned(stars: u8, by: i32) -> u8 {
    (stars as i32 + by).clamp(0, STARS as i32) as u8
}

/// What is behind the lighthouse instead of the sea that tells of the memory. No finer than it can be seen.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sky {
    Night { stars: u8, dawn: u8 }, // how far it has gone, 0 to DAWN
    Day,
}

pub const DAWN: u8 = 40;

/// Percent, and whether it is on the mains.
pub type Power = Option<(u8, bool)>;

pub fn power() -> Power {
    let mut s = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    (s.BatteryFlag & 128 == 0 && s.BatteryLifePercent <= 100).then_some((s.BatteryLifePercent, s.ACLineStatus == 1))
}

/// Something that is said for a few seconds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Note {
    Done, // the timer
    Mains(u8),
    Low(u8),
    Shot(Told), // about a picture of the screen
}

impl Note {
    /// How long, seconds.
    pub fn lasts(self) -> f32 {
        match self { Note::Done => 12., Note::Shot(Told::Read(_)) => 6., Note::Shot(_) => 2.6, _ => 5. }
    }
}

/// What about the battery is worth a word.
pub fn noted(was: Power, is: Power) -> Option<Note> {
    let ((old, mains), (new, now)) = (was?, is?);
    if now {
        return (!mains).then_some(Note::Mains(new));
    }
    [20, 10].iter().any(|l| old > *l && new <= *l).then_some(Note::Low(new))
}

/// What is on the island while it is small: always the one thing that counts most now.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Topic {
    Rest,
    Track,
    Timer,
    Note(Note),
}

impl Topic {
    /// The colour of the lamp. Whatever else the island will tell of has one here.
    pub fn lamp(self) -> [f32; 3] {
        match self {
            Topic::Rest | Topic::Timer => [255., 197., 61.],
            Topic::Track => [255., 95., 162.],
            Topic::Note(Note::Done | Note::Mains(_) | Note::Shot(Told::Copied | Told::Read(_) | Told::Saved)) => [88., 214., 141.],
            Topic::Note(Note::Low(_) | Note::Shot(_)) => [255., 77., 61.],
        }
    }

    /// Whether something has come that was not there when it was `was`. What is seen again because a note is over is not new.
    pub fn new_since(self, was: Topic) -> bool {
        match (was, self) {
            _ if was == self => false,
            (_, Topic::Rest) => false,
            (_, Topic::Note(_)) => true,
            (Topic::Note(_) | Topic::Timer, _) => false,
            _ => true,
        }
    }
}

pub fn topic(note: Option<Note>, timer: bool, track: bool) -> Topic {
    match (note, timer, track) {
        (Some(n), ..) => Topic::Note(n),
        (_, true, _) => Topic::Timer,
        (_, _, true) => Topic::Track,
        _ => Topic::Rest,
    }
}

/// How busy the computer is: over the time since it was last asked.
#[derive(Default)]
pub struct Load {
    last: Option<((u64, u64), Instant)>, // idle and all, since the start of Windows, and when that was
    pub cpu: Option<f32>,
    pub memory: f32,
    pub used: u64, // of the memory, bytes
    pub net: Net,
}

impl Load {
    /// How busy it is can only be said of a stretch of time. A shorter one is mostly chance.
    const LEAST: Duration = Duration::from_millis(180);
    const MOST: Duration = Duration::from_secs(8);

    /// Somebody may look soon: the stretch begins now, so that there is something to say at once.
    pub fn prepare(&mut self) {
        self.forget();
        self.read();
    }

    /// Somebody looks: what has been counted so far is shown, unless there is nothing or it is old.
    pub fn begin(&mut self) {
        match self.last.map(|l| l.1.elapsed()) {
            Some(t) if t < Self::LEAST => {}
            Some(t) if t < Self::MOST => self.read(),
            _ => self.prepare(),
        }
    }

    /// Whether it is time for the next look: soon for the first number, then at an easy pace.
    pub fn due(&self) -> bool {
        self.last.is_none_or(|l| l.1.elapsed() >= if self.cpu.is_none() { Self::LEAST } else { Duration::from_secs(1) })
    }

    pub fn read(&mut self) {
        let (mut idle, mut kernel, mut user) = Default::default();
        let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
        if unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.is_ok() {
            self.count((n(idle), n(kernel) + n(user)), Instant::now()); // idle counts as a part of kernel
        }
        self.net.read();
        let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        if unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() {
            self.memory = m.dwMemoryLoad as f32 / 100.;
            self.used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys);
        }
    }

    fn count(&mut self, now: (u64, u64), at: Instant) {
        if let Some((last, _)) = self.last.replace((now, at)) {
            let (idle, all) = (now.0.saturating_sub(last.0), now.1.saturating_sub(last.1));
            if all > 0 {
                self.cpu = Some((1. - idle as f32 / all as f32).clamp(0., 1.));
            }
        }
    }

    /// The time in which nobody looked does not count.
    pub fn forget(&mut self) {
        (self.last, self.cpu) = (None, None);
        self.net.forget();
    }
}

/// From here on the memory is nearly full, and until it is below the other one again.
pub const FULL: (f32, f32) = (0.9, 0.87);

/// Bytes a second from which on something is being sent or fetched, and below which that is over again. What programs tell each other all
/// day is less.
pub const SAIL: (f64, f64) = (500. * 1024., 200. * 1024.);
/// The same for a lot of it.
pub const LARGE: (f64, f64) = (1024. * 1024., 700. * 1024.);

/// One way through the network, in or out.
#[derive(Default)]
struct Way {
    on: bool,
    large: bool,
    quiet: (u32, u32), // how many looks there was little, and how many there was not a lot
    past: [f64; 3], // the last looks
}

impl Way {
    /// It counts at once, and is over when there was less for three looks: a film is fetched in pieces with pauses between them.
    fn hear(&mut self, rate: f64) {
        let less = |n: u32, than: f64| if rate < than { n + 1 } else { 0 };
        self.quiet = (less(self.quiet.0, SAIL.1), less(self.quiet.1, LARGE.1));
        self.on = rate >= SAIL.0 || self.on && self.quiet.0 < 3;
        self.large = rate >= LARGE.0 || self.large && self.quiet.1 < 3;
        self.past = [self.past[1], self.past[2], rate];
    }

    fn most(&self) -> f64 {
        self.past.into_iter().fold(0., f64::max)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ship {
    Out, // much is sent: it lies at the right, and sets sail when that is done
    In,  // much is fetched: it lies at the left with its anchor down
}

/// The sea between us and the lighthouse: the more memory is in use, the farther away that is. There is one ship at most. No finer than it can be seen, or it would be drawn all the time.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub struct Sea {
    pub level: u8, // percent
    pub full: bool,
    pub ship: Option<Ship>,
    pub near: u8, // how much of its way it has come, 0 to PLACES
    pub leaves: bool, // to the horizon
    pub anchor: u8, // how far it is let down, 0 to PLACES
    pub large: u8, // 0 to 10
}

/// So many places there are on the way.
pub const PLACES: u8 = 40;

/// Watches both, seldom, also while nobody looks. What it was before is the curve on the card.
#[derive(Default)]
pub struct Tide {
    load: Load,
    past: Vec<f32>, // of the processor, one for each look, the last one is the newest
    goal: f32, // the level
    at: f32,
    work: u8, // of the processor, 0 to 4: about 10, 30, 50, 70 and 90 percent
    other: u8, // how many looks it was another one
    full: bool,
    ways: (Way, Way), // out and in
    want: Option<Ship>,
    ship: Option<Ship>, // the one that is there. Another one comes when it has gone
    leaves: bool,
    near: f32, // 0 to 1
    anchor: f32,
    large: f32,
}

impl Tide {
    const EACH: Duration = Duration::from_secs(5);
    /// After a pause like that the computer has slept, and the curve would tell of another time.
    const GONE: Duration = Duration::from_secs(60);
    /// Two minutes and a half.
    pub const PAST: usize = 30;

    /// One step of `dt` seconds. True while the sea moves, which it only does when something has changed. `still`: it is not to be seen moving.
    pub fn live(&mut self, dt: f32, still: bool) -> bool {
        let ago = self.load.last.map(|l| l.1.elapsed());
        if ago.is_none_or(|t| t >= Self::EACH) {
            if ago.is_some_and(|t| t > Self::GONE) {
                self.load.forget();
                self.past.clear();
            }
            self.load.read();
            self.hear(self.load.memory, self.load.cpu);
            let [down, up] = self.load.net.rate.unwrap_or_default();
            self.carry(down, up);
            if ago.is_none() {
                self.at = self.goal; // it has always been there
            }
        }
        self.step(dt, still)
    }

    fn hear(&mut self, memory: f32, cpu: Option<f32>) {
        if (memory - self.goal).abs() >= 0.019 {
            self.goal = memory;
        }
        self.full = memory >= if self.full { FULL.1 } else { FULL.0 };
        let Some(cpu) = cpu else { return };
        if self.past.len() >= Self::PAST {
            self.past.remove(0);
        }
        self.past.push(cpu);
        // what lasts only for a moment does not count, nor what is hardly over the limit
        let (low, high) = (self.work as f32 / 5. - 0.04, (self.work + 1) as f32 / 5. + 0.04);
        self.other = if (low..high).contains(&cpu) { 0 } else { self.other + 1 };
        if self.other >= 2 {
            (self.work, self.other) = (((cpu * 5.) as u8).min(4), 0);
        }
    }

    /// When both ways have much to carry the faster one counts. Another one has to be clearly faster than the one that is there.
    fn carry(&mut self, down: f64, up: f64) {
        self.ways.0.hear(up);
        self.ways.1.hear(down);
        let (out, into) = (&self.ways.0, &self.ways.1);
        self.want = match (out.on, into.on) {
            (false, false) => None,
            (true, false) => Some(Ship::Out),
            (false, true) => Some(Ship::In),
            _ => {
                let more = match self.want { Some(Ship::Out) => 1.5, Some(Ship::In) => 1. / 1.5, None => 1. };
                Some(if into.most() > out.most() * more { Ship::In } else { Ship::Out })
            }
        };
    }

    fn step(&mut self, dt: f32, still: bool) -> bool {
        let to = |a: f32, b: f32, by: f32| if still { b } else { a + (b - a).clamp(-by, by) };
        self.at = to(self.at, self.goal, 0.25 * dt);
        let size = match self.want { Some(Ship::Out) => self.ways.0.large, Some(Ship::In) => self.ways.1.large, None => false } as u8 as f32;
        if self.ship.is_none() {
            // it comes in its size
            (self.ship, self.leaves, self.near, self.anchor, self.large) = (self.want, false, 0., 0., size);
        }
        // who has set sail does not turn round
        self.leaves |= self.ship != self.want;
        if self.leaves {
            self.anchor = to(self.anchor, 0., 1.4 * dt);
            if self.anchor == 0. {
                self.near = to(self.near, 0., 0.35 * dt);
            }
            if self.near == 0. {
                self.ship = None;
            }
            return self.ship.is_some() || self.want.is_some() || self.at != self.goal;
        }
        let Some(ship) = self.ship else { return self.at != self.goal };
        self.near = to(self.near, 1., 0.9 * dt);
        self.large = to(self.large, size, 1.5 * dt);
        let anchor = (ship == Ship::In) as u8 as f32;
        if self.near == 1. {
            self.anchor = to(self.anchor, anchor, 1.4 * dt);
        }
        self.at != self.goal || self.near != 1. || self.anchor != anchor || self.large != size
    }

    pub fn sea(&self) -> Sea {
        let part = |x: f32, of: u8| (x * of as f32).round() as u8;
        let sea = Sea { level: part(self.at, 100), full: self.full, ..Default::default() };
        if self.ship.is_none() { sea } else { Sea { ship: self.ship, near: part(self.near, PLACES), leaves: self.leaves, anchor: part(self.anchor, PLACES), large: part(self.large, 10), ..sea } }
    }

    /// How much the processor has to do, 0 to 4.
    pub fn work(&self) -> u8 {
        self.work
    }

    pub fn past(&self) -> Vec<f32> {
        self.past.clone()
    }
}

/// A free place along the bar: where it begins, and how much room there is. Behind the apps, beside the tray, if there is
/// a fair one, else wherever there is more.
/// None = it is too narrow everywhere. `pieces`: the widgets, the apps and the tray; `apart`: the distance to them.
pub fn berth(pieces: [Option<(f32, f32)>; 3], long: f32, (least, fair, want): (f32, f32, f32), apart: f32) -> Option<(f32, f32)> {
    let apps = pieces[1]?;
    let others = || [pieces[0], pieces[2]].into_iter().flatten();
    let next = others().filter(|p| p.0 > apps.0).map(|p| p.0).fold(long, f32::min);
    let last = others().filter(|p| p.0 <= apps.0).map(|p| p.1).fold(0., f32::max);
    let [behind, before] = [(apps.1, next), (last, apps.0)].map(|(a, b)| (a + apart, b - a - 2. * apart));
    let best = if behind.1 >= fair || behind.1 >= before.1 { behind } else { before };
    (best.1 >= least).then_some((best.0, best.1.min(want)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_comes_with_the_pointer_sees_a_number_at_once_and_with_the_keys_soon() {
        let ago = |ms| Instant::now() - Duration::from_millis(ms);
        let mut l = Load { last: Some(((0, 1), ago(400))), ..Default::default() };
        l.begin();
        assert!(l.cpu.is_some() && !l.due(), "counted since the pointer came");
        for last in [None, Some(((0, 1), ago(60_000)))] {
            let mut l = Load { last, cpu: Some(0.5), ..Default::default() };
            l.begin();
            assert!(l.cpu.is_none() && !l.due(), "what is old says nothing about now");
            l.last = l.last.map(|a| (a.0, ago(200)));
            assert!(l.due(), "and it does not take a second");
        }
    }

    #[test]
    fn a_star_goes_out_every_five_minutes_and_the_last_one_at_the_end() {
        let (start, s) = (Instant::now(), Duration::from_secs);
        let t = Timer::new(5, start);
        assert_eq!((t.stars(start), t.minutes(start), t.gone(start)), (5, 25, 0.));
        assert_eq!([299, 300, 301, 1499, 1500, 9999].map(|n| t.stars(start + s(n))), [5, 4, 4, 1, 0, 0]);
        assert_eq!([1, 60, 61, 1441, 1500].map(|n| t.minutes(start + s(n))), [25, 24, 24, 1, 0]);
        assert!((t.gone(start + s(750)) - 0.5).abs() < 0.001 && t.gone(start + s(9999)) == 1. && t.left(start + s(9999)).is_zero());
        assert_eq!([turned(0, 1), turned(0, -3), turned(5, -1), turned(8, 5), turned(STARS, 1)], [1, 0, 4, STARS, STARS]);
    }

    #[test]
    fn the_battery_is_worth_a_word_only_when_something_happens() {
        let on = |was, is| noted(Some(was), Some(is));
        assert_eq!(on((50, false), (50, true)), Some(Note::Mains(50)));
        assert_eq!(on((21, false), (20, false)), Some(Note::Low(20)));
        assert_eq!(on((20, false), (19, false)), None, "it was said already");
        assert_eq!(on((12, false), (9, false)), Some(Note::Low(9)));
        assert_eq!([on((50, true), (50, false)), on((21, true), (20, true)), noted(None, Some((5, false)))], [None; 3]);
    }

    #[test]
    fn what_counts_most_is_said() {
        assert_eq!(topic(Some(Note::Done), true, true), Topic::Note(Note::Done));
        assert_eq!([topic(None, true, true), topic(None, true, false), topic(None, false, true), topic(None, false, false)], [Topic::Timer, Topic::Timer, Topic::Track, Topic::Rest]);
    }

    #[test]
    fn it_lies_behind_the_apps_or_where_there_is_more_room_and_touches_nothing() {
        let of = |w, a, t| berth([w, Some(a), t], 2000., (40., 90., 200.), 8.);
        assert_eq!(of(Some((0., 150.)), (600., 1300.), Some((1700., 2000.))), Some((1308., 200.)));
        assert_eq!(of(Some((0., 150.)), (400., 1600.), Some((1700., 2000.))), Some((158., 200.)), "before the apps");
        assert_eq!(of(Some((0., 150.)), (400., 1590.), Some((1700., 2000.))), Some((1598., 94.)), "beside the tray, though there is more before the apps");
        assert_eq!(of(None, (0., 1600.), Some((1700., 2000.))), Some((1608., 84.)), "less than it wants");
        assert_eq!(of(None, (0., 1660.), Some((1700., 2000.))), None);
        assert_eq!(of(Some((0., 156.)), (154., 1710.), Some((1694., 2000.))), None, "a full bar, on which they touch");
        // the widgets beside the tray
        assert_eq!(of(Some((1500., 1690.)), (0., 900.), Some((1700., 2000.))), Some((908., 200.)));
        assert_eq!(berth([None, None, Some((1., 2.))], 2000., (40., 90., 200.), 8.), None);
        for right in (900..1700).step_by(7) {
            if let Some((a, n)) = of(Some((0., 150.)), (300., right as f32), Some((1700., 2000.))) {
                assert!(n >= 40. && (a >= 158. && a + n <= 292. || a >= right as f32 + 8. && a + n <= 1692.));
            }
        }
    }

    #[test]
    fn only_the_time_between_two_looks_counts() {
        let mut l = Load::default();
        l.count((100, 1000), Instant::now());
        assert_eq!(l.cpu, None);
        l.count((175, 1100), Instant::now());
        assert_eq!(l.cpu, Some(0.25));
        l.forget();
        l.read();
        assert!(l.cpu.is_none() && l.memory > 0. && l.memory <= 1.);
    }

    #[test]
    fn a_ship_is_there_while_there_is_much_to_carry_and_only_one() {
        let mut t = Tide::default();
        let mut after = |down: f64, up: f64| {
            t.carry(down * 1024., up * 1024.);
            assert!((0..9).take_while(|_| t.step(0.02, true)).count() < 5);
            let s = t.sea();
            assert!(s.ship.is_none() || s.near == PLACES && !s.leaves);
            (s.ship, s.anchor / PLACES, s.large / 10)
        };
        let (out, into) = (Some(Ship::Out), Some(Ship::In));
        assert_eq!(after(300., 300.), (None, 0, 0), "that is nothing");
        assert_eq!(after(20., 600.), (out, 0, 0));
        assert_eq!(after(20., 1100.), (out, 0, 1), "a lot of it");
        assert_eq!(after(1300., 800.), (out, 0, 1), "not clearly faster, and it does not go to and fro at the limit");
        assert_eq!(after(5000., 800.), (into, 1, 1), "the faster one");
        assert_eq!([after(0., 600.), after(0., 600.)], [(into, 1, 1); 2], "a pause is not the end");
        assert_eq!(after(0., 600.), (out, 0, 0));
        assert_eq!([(); 3].map(|_| after(0., 0.).0), [out, out, None]);
    }

    #[test]
    fn it_comes_soon_and_sails_away_slowly_and_the_next_one_waits_for_that() {
        let mut t = Tide::default();
        let steps = |t: &mut Tide| (0..1000).take_while(|_| t.step(0.02, false)).count();
        t.carry(2e6, 0.);
        assert!(t.step(0.02, false) && t.sea().near < 3 && t.sea().large == 10, "large from the beginning");
        while t.sea().near < PLACES {
            assert!(t.step(0.02, false) && t.sea().anchor < 3, "the anchor comes last");
        }
        let came = steps(&mut t);
        assert!(t.sea().anchor == PLACES && came < 60, "{came}");
        (0..3).for_each(|_| t.carry(0., 0.));
        while t.sea().anchor > 0 {
            assert!(t.step(0.02, false) && t.sea().near >= PLACES - 1, "first the anchor");
        }
        assert!(t.sea().leaves && t.sea().large == 10, "it does not shrink before it goes");
        t.carry(0., 6e5);
        let seen: Vec<_> = (0..1000).map_while(|_| t.step(0.02, false).then(|| t.sea().ship)).collect();
        let went = seen.iter().filter(|s| **s == Some(Ship::In)).count();
        assert!(went > 100 && seen.iter().skip(went + 1).all(|s| *s == Some(Ship::Out)) && t.sea().ship == Some(Ship::Out), "{went}");
        assert!(!t.step(0.02, false));
    }

    #[test]
    fn the_sea_moves_when_something_has_changed_and_is_calm_otherwise() {
        let mut t = Tide::default();
        t.live(0.02, false);
        assert!(t.sea().level > 0 && t.at == t.goal && t.past.is_empty(), "at its place from the beginning");
        t = Tide { goal: 0.5, at: 0.5, ..Default::default() };
        t.hear(0.51, Some(0.12));
        assert!(!t.step(0.02, false) && t.sea() == Sea { level: 50, ..Default::default() }, "a little is not worth a movement");
        t.hear(0.91, Some(0.9));
        assert!(t.step(0.02, false) && t.sea().level < 52 && t.full, "it goes there, and does not jump");
        let n = (0..500).take_while(|_| t.step(0.02, false)).count();
        assert!(n < 120 && t.sea() == Sea { level: 91, full: true, ..Default::default() }, "{n}");
        t.hear(0.88, Some(0.9));
        assert!(t.full, "it does not go to and fro at the limit");
        t.hear(0.6, Some(0.05));
        assert!(!t.step(0.02, true) && t.sea() == Sea { level: 60, ..Default::default() }, "without movements it is there at once");
        (0..100).for_each(|_| t.hear(0.6, Some(0.3)));
        assert_eq!(t.past().len(), Tide::PAST);
        // it slept
        t.load.last = Some(((0, 1), Instant::now() - Duration::from_secs(3600)));
        t.live(0.02, false);
        assert!(t.past.is_empty());
    }

    #[test]
    fn the_processor_has_five_marks_and_a_moment_is_not_enough_for_another_one() {
        let mut t = Tide::default();
        let mut after = |cpu: f32, n: usize| { (0..n).for_each(|_| t.hear(0.5, Some(cpu))); t.work() };
        assert_eq!([0.1, 0.3, 0.5, 0.7, 0.9, 1., 0.].map(|c| after(c, 2)), [0, 1, 2, 3, 4, 4, 0]);
        assert_eq!((after(0.9, 1), after(0.05, 1), after(0.9, 1)), (0, 0, 0), "peaks");
        after(0.05, 1);
        assert_eq!((after(0.23, 9), after(0.25, 2), after(0.17, 9), after(0.15, 2)), (0, 1, 1, 0), "it does not go to and fro at the limit");
    }

    #[test]
    fn a_track_goes_on_while_it_plays() {
        let (now, s) = (Instant::now(), Duration::from_secs);
        let mut t = Track { playing: true, time: Some((30., 120., now)), ..Default::default() };
        assert_eq!((t.share(now + s(30)), t.share(now + s(900))), (Some(0.5), Some(1.)));
        t.playing = false;
        assert_eq!(t.share(now + s(30)), Some(0.25));
        t.time = Some((3., 0., now));
        assert_eq!(t.share(now), None);
    }
}
