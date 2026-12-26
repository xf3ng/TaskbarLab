//! The string of firecrackers on an icon: it swings from its knot, burns under the pointer, and goes off from below when its app comes to
//! the front.
use crate::canvas::{Canvas, color, step};
use crate::image::Image;
use crate::items::spring::Spring;
use crate::light;
use crate::theme::fire::{self, BOX};
use std::time::{Duration, Instant};
use windows::UI::Composition::*;
use windows::core::*;
use windows_numerics::{Vector2, Vector3};

const REST: Duration = Duration::from_millis(1200); // until there is a new one
const MOST: usize = 7;
const WHOLE: f32 = 0.8; // how long it takes to go off, seconds
const FUSE: f32 = 3.2; // how long that is
const BURNS: f32 = 1.5; // and how long it burns
const OUT: f32 = 6.; // the pointer has forgotten it: no spark goes on for ever
const STUMP: f32 = 0.15; // what is left of the fuse

/// How it hangs there, only numbers. Lengths are for a taskbar 48 high, angles in degrees, and turned to the right it points to the left.
pub struct Rope {
    n: usize,
    step: f32, // from one to the next
    lean: f32, // of each, to its side
    side: f32,
    rest: f32, // of all, outwards
    odd: usize, // which ones stand out
    left: f32, // how many hang there
    going: Option<f32>, // until the next one goes off
    fuse: f32, // 0..1
    lit: f32, // for how long, seconds
    since: Option<Instant>, // when there was last a reason to have none
    over: bool,
    root: Spring<1>,
    late: Spring<MOST>, // each follows the one above it
    gust: Option<(f32, f32)>, // in how many seconds, and how strong
}

/// What has happened in a step.
#[derive(Default)]
pub struct Now {
    pub moved: bool,
    pub burst: Option<usize>, // this one went off
    pub first: bool, // it was the first
    pub last: bool,
    pub spark: bool, // one flies off the fuse
}

/// What goes on around it.
pub struct Around {
    pub runs: bool,
    pub front: bool,
    pub over: Option<f32>, // the pointer is on the icon: at which side of its middle
    pub calm: bool, // and takes its time
}

impl Rope {
    /// The same app always has the same one.
    fn new(id: &str) -> Self {
        let mut seed = id.bytes().fold(0x811C9DC5u32, |h, b| (h ^ b as u32).wrapping_mul(0x01000193));
        let mut any = |n: u32| {
            seed = seed.wrapping_mul(1103515245).wrapping_add(12345);
            (seed >> 16) % n
        };
        Self {
            n: 4 + any(4) as usize, step: 1.42 + any(4) as f32 * 0.07, lean: 26. + any(20) as f32, side: if any(2) == 0 { 1. } else { -1. }, rest: 2. + any(10) as f32, odd: any(4) as usize,
            left: 0., going: None, fuse: 1., lit: 0., since: None, over: false, root: Spring::new([0.]), late: Spring::new([0.; MOST]), gust: None,
        }
    }

    /// All of them at once: there was no time for it to be hung up.
    pub fn fill(&mut self) {
        self.left = self.n as f32;
    }

    /// The wind, or a bang beside it, comes in `after` seconds.
    pub fn blow(&mut self, after: f32, far: f32) {
        if self.left > 0. && !light::still() {
            self.gust = Some((after, far));
        }
    }

    fn stands_out(&self, k: usize) -> bool {
        self.odd < 3 && k % 4 == self.odd + 1
    }

    /// How far below the knot one of them is tied on.
    fn down(&self, k: f32) -> f32 {
        1.6 + k * self.step
    }

    fn cord(&self) -> f32 {
        self.down((self.left - 1.).max(0.)) + 0.5
    }

    pub fn step(&mut self, a: &Around, dt: f32) -> Now {
        let mut now = Now::default();
        let whole = self.n as f32;
        // the one that comes in from the left pushes it to the right
        if let (Some(x), false) = (a.over, self.over) {
            self.root.push([if x < 0. { -85. } else { 85. }]);
        }
        self.over = a.over.is_some();
        if !a.runs || a.front || self.over {
            self.since = Some(Instant::now());
        }
        if a.front && self.going.is_none() && self.left >= 1. {
            (self.going, now.first) = (Some(0.), true);
        }
        let was = self.left;
        if let Some(t) = &mut self.going {
            *t -= dt;
            now.moved = true;
            if *t <= 0. {
                self.left = self.left.ceil() - 1.;
                now.burst = Some(self.left as usize);
                self.root.push([if self.left as usize % 2 == 0 { 70. } else { -60. }]);
                self.going = Some(*t + WHOLE / whole).filter(|_| self.left > 0.);
                now.last = self.going.is_none();
            }
        } else if !a.runs || a.front {
            self.left = step(self.left, 0., 9. * dt);
        } else if self.left < whole && self.since.is_none_or(|t| t.elapsed() > REST) {
            self.left = step(self.left, whole, 7. * dt); // from the knot down
        }
        now.moved |= self.left != was;
        // the fuse
        if self.over && self.left == whole && self.going.is_none() && (a.calm || self.lit > 0.) {
            let before = self.lit;
            self.lit = (self.lit + dt).min(OUT);
            if before < OUT {
                self.fuse = step(self.fuse, STUMP, (1. - STUMP) / BURNS * dt);
                now.spark = (before * 8.) as u32 != (self.lit * 8.) as u32;
                now.moved = true;
            }
        } else if self.going.is_none() && (self.lit > 0. || self.fuse < 1.) {
            (self.lit, self.fuse, now.moved) = (0., step(self.fuse, 1., 3. * dt), true);
        }
        if let Some((t, far)) = &mut self.gust {
            *t -= dt;
            now.moved = true;
            if *t <= 0. {
                self.root.push([*far * 10.]);
                self.gust = None;
            }
        }
        if self.left > 0. && !light::still() {
            now.moved |= self.root.step(&[0.], 9., 0.17, dt);
            let mut to = [self.root.at[0]; MOST];
            to[1..].copy_from_slice(&self.late.at[..MOST - 1]);
            now.moved |= self.late.step(&to, 22., 0.7, dt);
        } else {
            (self.root, self.late, self.gust) = (Spring::new([0.]), Spring::new([0.; MOST]), None);
            if self.left <= 0. {
                (self.fuse, self.lit) = (1., 0.);
            }
        }
        now
    }

    fn glow(&self) -> f32 {
        if self.lit > 0. && self.lit < OUT { (self.lit * 5.).min(1.) * (0.78 + 0.22 * (self.lit * 37.).sin() * (self.lit * 23.).cos()) } else { 0. }
    }
}

/// Where the corner of an icon is that it hangs on, from its middle, as a share of its size: icons can be round.
pub fn corner(i: &Image) -> (f32, f32) {
    let n = i.size;
    let solid = |p: &usize| i.px[p * 4 + 3] > 120;
    let (_, x, y) = (0..n * n).filter(solid).map(|p| (p % n + p / n, p % n, p / n)).min().unwrap_or((0, 0, 0));
    let share = |v: usize| (v as f32 / n as f32 - 0.5).min(-0.2);
    (share(x), share(y))
}

/// What all of them are made of.
#[derive(Clone)]
pub struct Parts {
    kinds: [CompositionSurfaceBrush; 2],
    knot: CompositionSurfaceBrush,
    ember: CompositionSurfaceBrush,
    cord: CompositionColorBrush,
    fuse: CompositionColorBrush,
}

impl Parts {
    pub fn new(cv: &Canvas, c: &fire::Crackers, u: f32) -> Result<Self> {
        let n = (BOX * u * 3.).ceil() as usize;
        let plain = |c: [f32; 3]| cv.c.CreateColorBrushWithColor(color(255, c[0] as u8, c[1] as u8, c[2] as u8));
        Ok(Self { kinds: [cv.upload(&(c.kinds[0])(n))?, cv.upload(&(c.kinds[1])(n))?], knot: cv.upload(&(c.knot)(n))?, ember: cv.upload(&fire::ember(n))?, cord: plain(c.cord)?, fuse: plain(c.fuse)? })
    }
}

pub struct Crackers {
    pub root: ContainerVisual, // turns around the knot
    pub rope: Rope,
    corner: (f32, f32),
    cord: SpriteVisual,
    fuse: SpriteVisual,
    all: Vec<SpriteVisual>,
    ember: SpriteVisual,
    at: ((f32, f32), f32), // the knot on the bar, and pixels to a unit
}

impl Crackers {
    pub fn new(cv: &Canvas, to: &ContainerVisual, p: &Parts, id: &str, corner: (f32, f32), u: f32) -> Result<Self> {
        let (root, rope) = (cv.group(to)?, Rope::new(id));
        root.SetBorderMode(CompositionBorderMode::Soft)?;
        root.SetOpacity(0.)?;
        let fuse = cv.sprite(&root, &p.fuse.cast()?, 0.6 * u, 0.)?;
        let cord = cv.sprite(&root, &p.cord.cast()?, 0.7 * u, 0.)?;
        // the upper ones over the lower
        let mut all = (0..rope.n).rev().map(|k| {
            let v = cv.picture(&root, &p.kinds[rope.stands_out(k) as usize], BOX * u)?;
            v.SetCenterPoint(Vector3 { X: BOX / 2. * u, Y: u, Z: 0. })?;
            Ok(v)
        }).collect::<Result<Vec<_>>>()?;
        all.reverse();
        let knot = cv.picture(&root, &p.knot, BOX * u)?;
        knot.SetOffset(Vector3 { X: -BOX / 2. * u, Y: -BOX / 2. * u, Z: 0. })?;
        let ember = cv.picture(&root, &p.ember, BOX * u)?;
        Ok(Self { root, rope, corner, cord, fuse, all, ember, at: ((0., 0.), u) })
    }

    /// `middle` and `size` of the icon as it is now, `k`: how much larger than usual, `u`: pixels to a unit.
    pub fn place(&mut self, middle: (f32, f32), size: f32, k: f32, seen: f32, u: f32) -> Result<()> {
        let r = &self.rope;
        let at = (middle.0 + self.corner.0 * size - 0.8 * u, middle.1 + self.corner.1 * size + 0.8 * u);
        self.at = (at, u * k);
        self.root.SetOffset(Vector3 { X: at.0, Y: at.1, Z: 0. })?;
        self.root.SetScale(Vector3 { X: k, Y: k, Z: 1. })?;
        self.root.SetRotationAngleInDegrees(r.rest + r.root.at[0])?;
        self.root.SetOpacity(seen * r.left.min(1.))?;
        let cord = r.cord();
        self.cord.SetSize(Vector2 { X: 0.7 * u, Y: cord * u })?;
        self.cord.SetOffset(Vector3 { X: -0.35 * u, Y: 0., Z: 0. })?;
        let hung = if r.going.is_some() { 0. } else { (r.left - r.n as f32 + 1.).clamp(0., 1.) }; // the last thing to come, the first to go
        self.fuse.SetSize(Vector2 { X: 0.6 * u, Y: FUSE * r.fuse * hung * u })?;
        self.fuse.SetOffset(Vector3 { X: -0.3 * u, Y: cord * u, Z: 0. })?;
        for (k, v) in self.all.iter().enumerate() {
            let side = if k % 2 == 0 { r.side } else { -r.side };
            v.SetOffset(Vector3 { X: -BOX / 2. * u, Y: (r.down(k as f32) - 1.) * u, Z: 0. })?;
            v.SetRotationAngleInDegrees(side * r.lean + 1.8 * (r.late.at[k] - r.root.at[0]))?;
            v.SetOpacity((r.left - k as f32).clamp(0., 1.))?;
        }
        self.ember.SetOffset(Vector3 { X: -BOX / 2. * u, Y: (cord + FUSE * r.fuse - BOX / 2.) * u, Z: 0. })?;
        self.ember.SetOpacity(r.glow())
    }

    /// Where something is on the bar that is so far below the knot.
    fn spot(&self, down: f32) -> (f32, f32) {
        let ((x, y), k) = self.at;
        let (sin, cos) = (self.rope.rest + self.rope.root.at[0]).to_radians().sin_cos();
        (x - down * k * sin, y + down * k * cos)
    }

    pub fn cracker(&self, k: usize) -> (f32, f32) {
        self.spot(self.rope.down(k as f32) + 1.8)
    }

    pub fn spark(&self) -> (f32, f32) {
        self.spot(self.rope.cord() + FUSE * self.rope.fuse)
    }

    /// Which flash the one is that goes off now: they grow.
    pub fn flash(&self, k: usize) -> usize {
        ((self.rope.n - 1 - k) * 3 / self.rope.n).min(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.007;
    const IDLE: Around = Around { runs: true, front: false, over: None, calm: true };

    fn hung(id: &str) -> Rope {
        let mut r = Rope::new(id);
        (0..2000).for_each(|_| _ = r.step(&IDLE, DT));
        assert!(r.left == r.n as f32 && !r.step(&IDLE, DT).moved, "it hangs there, and nothing has to be drawn");
        r
    }

    #[test]
    fn every_app_has_its_own_and_keeps_it() {
        let of = |id: &str| { let r = Rope::new(id); (r.n, r.step.to_bits(), r.lean.to_bits(), r.side.to_bits(), r.rest.to_bits(), r.odd) };
        let ids: Vec<String> = (0..40).map(|k| format!("Appid: app {k}")).collect();
        let mut all: Vec<_> = ids.iter().map(|i| { assert_eq!(of(i), of(i)); of(i) }).collect();
        assert!((4..=MOST).all(|n| all.iter().any(|a| a.0 == n)) && all.iter().all(|a| a.0 <= MOST));
        all.sort();
        all.dedup();
        assert!(all.len() > 36);
    }

    #[test]
    fn it_goes_off_from_below_one_by_one_and_is_gone() {
        let mut r = hung("Appid: a");
        let (n, mut went, mut long, mut t) = (r.n, vec![], r.cord(), 0.);
        for _ in 0..400 {
            let now = r.step(&Around { front: true, ..IDLE }, DT);
            assert!(r.cord() <= long, "it only gets shorter");
            (long, t) = (r.cord(), if r.left > 0. { t + DT } else { t });
            assert_eq!((now.first, now.last), (now.burst == Some(n - 1), now.burst == Some(0)));
            went.extend(now.burst);
        }
        assert_eq!(went, (0..n).rev().collect::<Vec<_>>());
        assert!((0.5..0.85).contains(&t) && r.left == 0. && !r.step(&Around { front: true, ..IDLE }, DT).moved, "{t}");
    }

    #[test]
    fn only_what_runs_has_one_and_closing_makes_no_noise() {
        let none = Around { runs: false, ..IDLE };
        let mut r = Rope::new("Appid: a");
        assert!((0..500).all(|_| !r.step(&none, DT).moved) && r.left == 0.);
        let mut r = hung("Appid: a");
        assert!((0..500).all(|_| r.step(&none, DT).burst.is_none()) && r.left == 0.);
    }

    #[test]
    fn the_fuse_burns_under_the_pointer_and_goes_out() {
        let mut r = hung("Appid: a");
        let over = Around { over: Some(-5.), ..IDLE };
        (0..(1.6 / DT) as usize).for_each(|_| _ = r.step(&over, DT));
        assert!(r.fuse == STUMP && r.glow() > 0.);
        (0..(9. / DT) as usize).for_each(|_| _ = r.step(&over, DT));
        assert!(r.glow() == 0. && !r.step(&over, DT).moved, "not for ever");
        (0..2000).for_each(|_| _ = r.step(&IDLE, DT));
        assert!(r.fuse == 1. && !r.step(&IDLE, DT).moved);
        // one that rushes past only pushes it
        (0..9).for_each(|_| _ = r.step(&Around { calm: false, over: Some(-5.), ..IDLE }, DT));
        assert!(r.fuse == 1. && r.lit == 0. && r.root.at[0] < -2., "and away from where it came: {}", r.root.at[0]);
    }

    #[test]
    fn the_wind_goes_down_the_string_and_dies() {
        let mut r = hung("Appid: a");
        r.blow(0.2, 8.);
        let mut most = [(0f32, 0); 3];
        for t in 0..1200 {
            r.step(&IDLE, DT);
            for (m, v) in most.iter_mut().zip([r.root.at[0], r.late.at[0], r.late.at[3]]) {
                if v > m.0 { *m = (v, t); }
            }
        }
        assert!((4. ..10.).contains(&most[0].0) && most[0].1 < most[1].1 && most[1].1 < most[2].1, "{most:?}");
        assert!(!r.step(&IDLE, DT).moved);
    }
}
