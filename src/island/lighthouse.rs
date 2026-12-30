//! The sign of the island: a lighthouse. Each thing the island can tell of has its own colour of the lamp, see `Topic::lamp`, so another module
//! needs nothing here. The more memory is in use, the farther away it is, with more of the sea before it, and all of it is seen all the same. A ship at
//! the right says that much is sent, one at anchor at the left that much is fetched. It sways when the processor has much to do, so the tower is a picture of its own
//! between what is behind it and what is before it; and so is its beam, which is turned once when something new has come.
use super::life::{DAWN, PLACES, STARS, Sea, Ship, Sky};
use crate::{frame::Picture, pen::{self, Area, Pen}};
use windows::core::Result;

/// All of it is drawn on a square of this size.
const FIELD: f32 = 32.;
/// Around where the beam turns when it is near: the middle of the lamp.
const AXIS: f32 = 14.5;
const RED: [f32; 3] = [239., 77., 77.];
const BLUE: [f32; 3] = [47., 143., 240.];
/// The sea when the memory is nearly full, and whatever else tells of that.
pub const WARM: [f32; 3] = [255., 138., 61.];
/// The top of the tower, wherever it is.
const TOP: f32 = 1.8;

/// Where the lighthouse is with so much of the memory in use: its middle, and its size, 1 = near.
fn away(level: u8) -> (f32, f32) {
    let m = (level as f32 / 100.).min(1.);
    (AXIS + 1.5 * m, 1. - 0.5 * m)
}

/// The horizon, and the first wave before us, behind which the water is as if cut open.
fn waters(level: u8) -> (f32, f32) {
    let k = away(level).1;
    let foot = TOP + 25.2 * k;
    (foot - 1.1 * k, (foot + 2.6).clamp(17., 23.4))
}

/// Where the stars are, in the order in which they come: the last one goes out first.
const SKY: [(f32, f32); STARS as usize] = [(4.6, 5.2), (24.4, 4.2), (27.4, 11.4), (5.4, 13.2), (22.8, 14.6), (7.2, 9.2), (28.2, 6.4), (3.7, 17.8), (26.6, 18.2)];

fn cubic(a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)) -> impl Iterator<Item = (f32, f32)> {
    (0..=12).map(move |i| {
        let t = i as f32 / 12.;
        let u = 1. - t;
        let of = |a: f32, b: f32, c: f32, d: f32| u * u * u * a + 3. * u * u * t * b + 3. * u * t * t * c + t * t * t * d;
        (of(a.0, b.0, c.0, d.0), of(a.1, b.1, c.1, d.1))
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Behind,
    Tower,
    Before,
}

/// How far it leans to each side, degrees, for each mark of `Tide::work`.
pub const LEANS: [f32; 5] = [0., 2.5, 4., 5.5, 7.5];

/// What it stands on and leans around, in a square of this size.
pub fn foot(size: f32, level: u8) -> (f32, f32) {
    let (x, far) = away(level);
    (x * size / FIELD, (TOP + 25.2 * far) * size / FIELD)
}

/// `part`: only that, None = all of it. While there is a sky the sea tells of nothing.
pub fn draw(p: &Pen, at: Area, lamp: [f32; 3], sea: Sea, sky: Option<Sky>, part: Option<Part>) -> Result<()> {
    let has = |a: Part| part.is_none_or(|b| a == b);
    // how far the light of the day has come: things have less colour in the night
    let day = match sky { Some(Sky::Night { dawn, .. }) => dawn as f32 / DAWN as f32, _ => 1. };
    let of = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t.clamp(0., 1.));
    let k = (at[2] - at[0]) / FIELD;
    let through = |points: &[(f32, f32)], c: [f32; 3], a: f32| -> Result<()> { p.area(&points.iter().map(|(x, y)| (at[0] + x * k, at[1] + y * k)).collect::<Vec<_>>(), &p.ink(c, a)?) };
    let area = |points: &[(f32, f32)], c: [f32; 3]| through(points, c, 1.);
    let level = if sky.is_some() { 0 } else { sea.level };
    let (x, far) = away(level);
    let there = |points: &[(f32, f32)], c: [f32; 3]| area(&points.iter().map(|(u, v)| (x + (u - AXIS) * far, TOP + (v - TOP) * far)).collect::<Vec<_>>(), c);
    let glass = |c: [f32; 3]| there(&[(10.7, 6.2), (18.3, 6.2), (18.3, 11.2), (10.7, 11.2)], c);
    let corner = |x: f32, from: f32| (0..=6).map(move |i| (from + i as f32 * 15f32).to_radians()).map(move |a| (x + 3. * a.cos(), 27.5 + 3. * a.sin()));
    let water = |top: f32, wave: f32| (0..=48).map(|i| i as f32 / 48.).map(|t| (1.5 + 29. * t, top - wave * (t * 6. * std::f32::consts::PI).sin())).chain(corner(27.5, 0.)).chain(corner(4.5, 90.)).collect::<Vec<_>>();
    let (c, pale) = if sea.full { (WARM, [255., 182., 125.]) } else { (BLUE, [134., 193., 249.]) };
    let (horizon, front) = waters(level);
    let slab = |l: f32, t: f32, r: f32, b: f32, round: f32, c: [f32; 3]| -> Result<()> { p.fill([at[0] + l * k, at[1] + t * k, at[0] + r * k, at[1] + b * k], round * k, &p.ink(c, 1.)?); Ok(()) };
    match sky.filter(|_| has(Part::Behind)) {
        Some(Sky::Night { stars, .. }) => {
            // the red of the morning comes last
            p.dusk([at[0] + 1.5 * k, at[1] + k, at[0] + 30.5 * k, at[1] + 30.5 * k], 5. * k, of([15., 27., 61.], [91., 127., 196.], (day - 0.35) / 0.65), of([42., 63., 120.], [255., 157., 92.], day.powf(1.6)))?;
            for (x, y) in &SKY[..stars.min(STARS) as usize] {
                area(&[(0., -1.8), (0.5, -0.5), (1.8, 0.), (0.5, 0.5), (0., 1.8), (-0.5, 0.5), (-1.8, 0.), (-0.5, -0.5)].map(|(u, v)| (x + u, y + v)), [255., 243., 196.])?;
            }
        }
        Some(Sky::Day) => {
            p.dusk([at[0] + 1.5 * k, at[1] + k, at[0] + 30.5 * k, at[1] + 30.5 * k], 5. * k, [142., 197., 245.], [255., 217., 160.])?;
            slab(20.6, 16.1, 29.4, 24.9, 4.4, [255., 224., 138.])?;
        }
        None => {}
    }
    if has(Part::Behind) {
        if sky.is_none() {
            area(&water(horizon, 0.), pale)?;
        }
        // a beach, which is apart from the water in every light, and a rock on it; the right sides are in the shade
        let sand: Vec<_> = cubic((1.6, 28.6), (3.6, 24.4), (7., 21.9), (13.5, 21.9)).chain(cubic((13.5, 21.9), (20.5, 21.9), (25.5, 24.), (28.6, 28.6))).collect();
        there(&sand, of([104., 100., 118.], [244., 213., 147.], day))?;
        there(&cubic((18., 22.2), (22.5, 22.9), (26.2, 25.), (28.6, 28.6)).chain([(17., 28.6)]).collect::<Vec<_>>(), of([82., 78., 100.], [220., 179., 106.], day))?;
        there(&[(20.9, 26.4), (20.9, 25.6), (21.8, 22.), (23.6, 20.9), (25.6, 22.4), (26.8, 25.6), (26.8, 26.4)], of([84., 92., 122.], [154., 158., 171.], day))?;
        there(&[(23.6, 20.9), (25.6, 22.4), (26.8, 25.6), (26.8, 26.4), (23.6, 26.4)], of([60., 67., 96.], [109., 114., 130.], day))?;
    }
    if has(Part::Tower) {
        // the tower, with its shadow side
        there(&[(10.2, 12.2), (18.8, 12.2), (20.8, 27.), (8.2, 27.)], of([213., 220., 240.], [255.; 3], day))?;
        there(&[(15.2, 12.2), (18.8, 12.2), (20.8, 27.), (16., 27.)], [211., 220., 231.])?;
        there(&[(9.6, 15.7), (19.4, 15.7), (20.02, 19.4), (8.98, 19.4)], RED)?;
        there(&[(15.45, 15.7), (19.4, 15.7), (20.02, 19.4), (15.67, 19.4)], [210., 58., 58.])?;
        there(&[(9.3, 6.7), (14.5, 1.8), (19.7, 6.7)], RED)?;
        there(&[(8.9, 10.9), (20.1, 10.9), (20.1, 12.8), (8.9, 12.8)], if matches!(sky, Some(Sky::Night { .. })) { [128., 144., 184.] } else { [51., 65., 92.] })?;
        glass(lamp)?;
    }
    if !has(Part::Before) {
        return Ok(());
    }
    if sky.is_some() {
        let c = of([31., 95., 184.], BLUE, day);
        let round = |x: f32, from: f32| (0..=8).map(move |i| (from + i as f32 * 11.25).to_radians()).map(move |a| (x + 5. * a.cos(), 25.5 + 5. * a.sin()));
        let water = |top: f32, wave: f32| {
            let side = 5. - (25. - (top - 25.5).max(0.).powi(2)).sqrt();
            let (l, r) = (1.5 + side, 30.5 - side);
            (0..=48).map(|i| i as f32 / 48.).map(|t| (l + (r - l) * t, top - wave * (t * 6. * std::f32::consts::PI).sin())).chain(round(25.5, 0.).filter(|q| q.1 > top)).chain(round(6.5, 90.).filter(|q| q.1 > top)).collect::<Vec<_>>()
        };
        through(&water(25.4, 0.5), c, 0.8)?;
        return area(&water(27.8, 0.), c);
    }
    // before it, seen through a little
    through(&water(front, 0.55), c, 0.88)?;
    if let Some(ship) = sea.ship {
        self::ship(&through, sea, ship)?;
    }
    Ok(())
}

/// How large a ship before us is, usually and with a lot to carry. It has twice the area then; any more, and it would hide the tower.
const SIZE: (f32, f32) = (0.92, 1.3);
const NAVY: [f32; 3] = [51., 65., 92.];
/// The right edge of the sea.
const EDGE: f32 = 30.5;

/// Where the middle of the ship is on the water, its size, and how much of it is seen. The one that is sent comes over the right edge, the other one from
/// the horizon, and both go to the horizon in the end.
fn at_sea(sea: Sea, ship: Ship) -> (f32, f32, f32, f32) {
    let (horizon, front) = waters(sea.level);
    let k = SIZE.0 + (SIZE.1 - SIZE.0) * sea.large as f32 / 10.;
    let x = if ship == Ship::Out { 30.2 - 5. * k } else { 1.8 + 5. * k };
    let t = 1. - sea.near as f32 / PLACES as f32;
    let y = front + 0.3;
    if ship == Ship::Out && !sea.leaves {
        return (x + t * t * (3. - 2. * t) * 10.2 * k, y, k, 1.);
    }
    (x, y + ((horizon + 1.).min(y) - y) * t, k * (1. - 0.75 * t), ((1. - t) * 6.).min(1.))
}

/// What of it is left of the edge. It has no notches.
fn within(points: &[(f32, f32)]) -> Vec<(f32, f32)> {
    points.iter().zip(points.iter().cycle().skip(1)).flat_map(|(a, b)| {
        let cross = ((a.0 <= EDGE) != (b.0 <= EDGE)).then(|| (EDGE, a.1 + (b.1 - a.1) * (EDGE - a.0) / (b.0 - a.0)));
        [Some(*a).filter(|a| a.0 <= EDGE), cross].into_iter().flatten()
    }).collect()
}

fn ship(through: &dyn Fn(&[(f32, f32)], [f32; 3], f32) -> Result<()>, sea: Sea, ship: Ship) -> Result<()> {
    let (x, y, k, a) = at_sea(sea, ship);
    if sea.anchor > 0 {
        anchor(through, (x - 0.2, y + 2. * k), sea.large as f32 / 10., sea.anchor as f32 / PLACES as f32)?;
    }
    let part = |points: &[(f32, f32)], c| {
        let seen = within(&points.iter().map(|(u, v)| (x + u * k, y + v * k)).collect::<Vec<_>>());
        if seen.len() > 2 { through(&seen, c, a) } else { Ok(()) }
    };
    // the dark one is the mast and the edge of the sails, which keeps them apart from a light sky
    part(&[(0.7, -10.), (0.7, -0.2), (-4.7, -0.2)], NAVY)?;
    part(&[(0.7, -8.6), (4.6, -0.2), (0.7, -0.2)], NAVY)?;
    part(&[(-0.2, -7.6), (-0.2, -0.9), (-3.5, -0.9)], [255.; 3])?;
    part(&[(1.2, -6.3), (3.6, -0.9), (1.2, -0.9)], [255., 214., 150.])?;
    part(&[(-4.9, -0.2), (5., -0.2), (3.4, 2.7), (-3.4, 2.7)], [146., 74., 40.])
}

/// On its rope below the ship, down to the ground. `down`: how far it is let out. Where the water before us is low its upper end is behind the ship.
fn anchor(through: &dyn Fn(&[(f32, f32)], [f32; 3], f32) -> Result<()>, (x, from): (f32, f32), large: f32, down: f32) -> Result<()> {
    /// The deepest place it comes to.
    const GROUND: f32 = 30.;
    let k = 0.88 + 0.17 * large;
    let end = GROUND - 6.6 * k;
    let (top, a) = (from.min(end) + (end - from.min(end)) * down, (down * 3.).min(1.));
    let part = |points: &[(f32, f32)]| through(&points.iter().map(|(u, v)| (x + u * k, top + v * k)).collect::<Vec<_>>(), [255.; 3], a);
    if top > from {
        through(&[(x - 0.35, from), (x + 0.35, from), (x + 0.35, top + 0.2), (x - 0.35, top + 0.2)], [255.; 3], 0.75 * a)?;
    }
    part(&[(-0.65, 0.), (0.65, 0.), (0.65, 6.), (-0.65, 6.)])?;
    part(&[(-2., 1.2), (2., 1.2), (2., 2.3), (-2., 2.3)])?;
    // the arms: a bow whose ends are wider
    let bow = |r: f32, by: f32, from: f32, to: f32| (0..=12).map(move |i| (from + (to - from) * i as f32 / 12.).to_radians()).map(move |q| (r * q.cos(), by + r * q.sin()));
    part(&bow(3.4, 3.2, 0., 180.).chain(bow(2.9, 2.2, 165., 15.)).collect::<Vec<_>>())
}

/// The beam for a lighthouse of this size and so far away, see `Sea::level`, as a picture just as large, and where along it is its axis.
pub fn beam(size: f32, scale: f32, lamp: [f32; 3], level: u8) -> Option<(Picture, f32)> {
    let k = size / FIELD;
    let (axis, far) = away(level);
    let y = |v: f32| (TOP + (v - TOP) * far) * k;
    let p = pen::draw((size, size), scale, |p| p.fade(&[(axis * k, y(8.6)), ((axis + 3.5 * far) * k, y(8.6)), (31.5 * k, y(3.)), (31.5 * k, y(15.)), ((axis + 3.5 * far) * k, y(8.9))], (axis * k, 31.5 * k), lamp))?;
    Some((p, axis * k * scale))
}

/// How wide it is seen from in front while it goes round once, 1 = to the right, -1 = to the left. `at`: 0 to 1.
pub fn turn(at: f32) -> f32 {
    let t = at.clamp(0., 1.);
    (t * t * (3. - 2. * t) * std::f32::consts::TAU).cos()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_farther_away_with_more_memory_in_use_and_all_of_it_is_seen() {
        let of = |level, full| pen::draw((28., 28.), 1.5, |p| draw(p, [0., 0., 28., 28.], [255., 197., 61.], Sea { level, full, ..Default::default() }, None, None)).unwrap();
        // beside the tower and the beach
        let wet = |p: &Picture| (0..p.h).filter(|y| p.px[((y * p.w + p.w * 9 / 10) * 4 + 3) as usize] > 90).count();
        let all: Vec<_> = [0, 30, 55, 84, 100].map(|l| wet(&of(l, false))).into();
        assert!(all.is_sorted_by(|a, b| a < b), "{all:?}");
        let at = |p: &Picture, x: f32, y: f32| { let k = (((y / 32. * p.h as f32) as i32 * p.w + (x / 32. * p.w as f32) as i32) * 4) as usize; p.px[k..k + 3].to_vec() };
        let (low, warm) = (at(&of(95, false), 28., 25.), at(&of(95, true), 28., 25.));
        assert!(low[0] > low[2] && warm[0] < warm[2]);
        for level in [0, 30, 55, 84, 100] {
            let (p, (x, k)) = (of(level, false), away(level));
            assert_eq!(at(&p, x, TOP + 6.9 * k), [61, 197, 255], "the lamp at {level}");
            let red = at(&p, x - 1.5 * k, TOP + 15.7 * k);
            assert!(red[2] > 220 && red[0] < 90, "its stripe at {level}: {red:?}");
        }
    }

    /// With BARALLAX_FACES set to a folder pictures of some levels are kept there.
    #[test]
    fn it_is_drawn_at_every_level() {
        let (out, into) = (Some(Ship::Out), Some(Ship::In));
        // which one, how near, whether it leaves, its anchor, how large
        let all = [(None, 0, false, 0, 0), (out, PLACES, false, 0, 0), (out, PLACES, false, 0, 10), (into, PLACES, false, PLACES, 0), (into, PLACES, false, PLACES, 10), (into, PLACES, false, 14, 0), (into, 14, false, 0, 0), (out, 24, false, 0, 0), (out, 24, true, 0, 10), (out, 7, true, 0, 10)];
        for (level, (n, (ship, near, leaves, anchor, large))) in [0, 15, 33, 50, 70, 83, 95, 100].into_iter().flat_map(|l| all.into_iter().enumerate().map(move |a| (l, a))) {
            let sea = Sea { level, full: level >= 90, ship, near, leaves, anchor, large };
            if let Some(ship) = ship.filter(|_| near == PLACES) {
                let (x, y, k, _) = at_sea(sea, ship);
                assert!(y - 10. * k >= 0. && x - 4.9 * k >= 1.5 && x + 5. * k <= EDGE && y + 2.7 * k <= 30.5, "all of the ship is seen");
            }
            let p = pen::draw((28., 28.), 1.5, |p| draw(p, [0., 0., 28., 28.], [255., 197., 61.], sea, None, None)).unwrap();
            assert!(p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])));
            let Some(dir) = std::env::var_os("BARALLAX_FACES") else { continue };
            for (name, g) in [("light", 214u32), ("dark", 52)] {
                let mut out = vec![b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0];
                out.extend(p.w.to_le_bytes());
                out.extend((-p.h).to_le_bytes());
                out.extend([1, 0, 32, 0]);
                out.resize(54, 0);
                out.extend(p.px.chunks_exact(4).flat_map(|q| { let r = 255 - q[3] as u32; [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (q[c] as u32 + g * r / 255) as u8 }) }));
                std::fs::write(std::path::Path::new(&dir).join(format!("sea-{level:03}-{n}-{name}.bmp")), out).unwrap();
            }
        }
    }

    #[test]
    fn its_parts_above_each_other_are_all_of_it() {
        for (sea, sky) in [(Sea { level: 30, ship: Some(Ship::In), near: PLACES, anchor: PLACES, ..Default::default() }, None), (Sea { level: 95, full: true, ..Default::default() }, None), (Sea::default(), Some(Sky::Night { stars: 5, dawn: 9 })), (Sea::default(), Some(Sky::Day))] {
            let of = |part| pen::draw((28., 28.), 1.5, |p| draw(p, [0., 0., 28., 28.], [255., 197., 61.], sea, sky, part)).unwrap().px;
            let mut px = of(Some(Part::Behind));
            for above in [Part::Tower, Part::Before].map(|a| of(Some(a))) {
                for (q, a) in px.chunks_exact_mut(4).zip(above.chunks_exact(4)) {
                    (0..4).for_each(|c| q[c] = (a[c] as u32 + (q[c] as u32 * (255 - a[3] as u32) + 127) / 255).min(255) as u8);
                }
            }
            assert!(px.iter().zip(of(None)).all(|(a, b)| a.abs_diff(b) <= 4), "{sky:?}");
        }
        for level in [0, 50, 100] {
            // with the farthest lean its top is still seen
            let (x, y) = foot(32., level);
            let turn = LEANS[4].to_radians();
            assert!(x + (y - TOP) * turn.sin() < EDGE && x - (y - TOP) * turn.sin() > 1.5);
        }
    }

    #[test]
    fn the_night_has_as_many_stars_as_are_left_and_gets_lighter() {
        let night = |stars, dawn| Some(Sky::Night { stars, dawn });
        let of = |sky| pen::draw((28., 28.), 1.5, |p| draw(p, [0., 0., 28., 28.], [255., 197., 61.], Sea::default(), sky, None)).unwrap();
        let at = |p: &Picture, x: f32, y: f32| { let k = (((y / 32. * p.h as f32) as i32 * p.w + (x / 32. * p.w as f32) as i32) * 4) as usize; p.px[k..k + 4].iter().map(|c| *c as u32).collect::<Vec<_>>() };
        for n in 0..=STARS {
            let p = of(night(n, 0));
            assert!(p.px.chunks_exact(4).all(|q| q[..3].iter().all(|c| *c <= q[3])));
            for (k, (x, y)) in SKY.iter().enumerate() {
                assert_eq!(at(&p, *x, *y)[2] > 170, k < n as usize, "star {k} of {n}");
            }
        }
        assert!(SKY.iter().all(|(x, y)| x - 1.8 > 1.5 && x + 1.8 < 30.5 && y - 1.8 > 1. && !(9.3..19.7).contains(&(x + if *x < 14. { 1.8 } else { -1.8 }))), "none is behind the tower");
        let red: Vec<_> = [0, 10, 20, 30, DAWN].map(|d| at(&of(night(0, d)), 4., 20.)[2]).into();
        assert!(red.is_sorted_by(|a, b| a < b), "{red:?}");
        // for a look at them, with BARALLAX_FACES set to a folder
        let Some(dir) = std::env::var_os("BARALLAX_FACES") else { return };
        for (k, sky) in [night(5, 0), night(3, 16), night(1, 32), night(1, 39), Some(Sky::Day), night(9, 0), night(0, 0)].into_iter().enumerate() {
            let p = pen::draw((28., 28.), 1.5, |p| draw(p, [0., 0., 28., 28.], if sky == Some(Sky::Day) { [88., 214., 141.] } else { [255., 197., 61.] }, Sea::default(), sky, None)).unwrap();
            let mut out = vec![b'B', b'M', 0, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0];
            out.extend(p.w.to_le_bytes());
            out.extend((-p.h).to_le_bytes());
            out.extend([1, 0, 32, 0]);
            out.resize(54, 0);
            out.extend(p.px.chunks_exact(4).flat_map(|q| { let r = 255 - q[3] as u32; [0, 1, 2, 3].map(|c| if c == 3 { 255 } else { (q[c] as u32 + 214 * r / 255) as u8 }) }));
            std::fs::write(std::path::Path::new(&dir).join(format!("sky-{k}.bmp")), out).unwrap();
        }
    }

    #[test]
    fn what_is_over_the_edge_is_cut_off() {
        assert_eq!(within(&[(29.5, 0.), (31.5, 0.), (31.5, 2.), (29.5, 2.)]), [(29.5, 0.), (30.5, 0.), (30.5, 2.), (29.5, 2.)]);
        assert!(within(&[(31., 0.), (33., 0.), (33., 2.)]).is_empty() && within(&[(1., 0.), (3., 0.), (3., 2.)]).len() == 3);
    }

    #[test]
    fn the_beam_goes_round_once_and_is_back() {
        assert!(turn(0.) == 1. && (turn(0.5) + 1.).abs() < 0.001 && (turn(1.) - 1.).abs() < 0.001);
        let (p, axis) = beam(28., 1.5, [255., 95., 162.], 0).unwrap();
        assert!(beam(28., 1.5, [255.; 3], 90).unwrap().1 > axis, "it goes with the lamp");
        assert!(axis > 0. && axis < p.w as f32 / 2.);
        // brightest at the lamp
        let at = |x: f32| p.px[((9. * 28. / 32. * 1.5) as usize * p.w as usize + (x * 28. / 32. * 1.5) as usize) * 4 + 3];
        assert!(at(19.) > at(25.) && at(25.) > at(31.));
    }
}
