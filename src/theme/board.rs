//! What the pictures of the themes are drawn on: shapes given as in an SVG, with smooth edges at any size.
use crate::image::Image;

pub type Point = (f32, f32);
/// Red, green, blue, and how much of it, 0..1.
pub type Ink = ([f32; 3], f32);

/// Lines and curves, made of short straight pieces.
pub struct Path(Vec<Vec<Point>>);

impl Path {
    /// From the letters of an SVG: M, L, Q, C and z, all with places and not with steps.
    pub fn new(text: &str) -> Self {
        let (mut all, mut op, mut n): (Vec<Vec<Point>>, char, Vec<f32>) = (vec![], 'M', vec![]);
        let spaced: String = text.chars().flat_map(|c| if c.is_ascii_alphabetic() { vec![' ', c, ' '] } else if c == ',' { vec![' '] } else { vec![c] }).collect();
        for word in spaced.split_whitespace() {
            let Ok(v) = word.parse::<f32>() else {
                op = word.chars().next().unwrap_or('M');
                if let ('z', Some(p)) = (op, all.last_mut()) {
                    p.extend(p.first().copied());
                }
                continue;
            };
            n.push(v);
            if n.len() < match op { 'C' => 6, 'Q' => 4, _ => 2 } {
                continue;
            }
            let p: Vec<Point> = n.chunks(2).map(|c| (c[0], c[1])).collect();
            n.clear();
            if op == 'M' {
                all.push(p);
                op = 'L';
                continue;
            }
            let Some(line) = all.last_mut() else { continue };
            let a = line[line.len() - 1];
            let mix = |a: Point, b: Point, t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            for t in (1..=12).map(|k| k as f32 / 12.) {
                match p[..] {
                    [b, c, d] => { let (e, f, g) = (mix(a, b, t), mix(b, c, t), mix(c, d, t)); line.push(mix(mix(e, f, t), mix(f, g, t), t)) }
                    [b, c] => line.push(mix(mix(a, b, t), mix(b, c, t), t)),
                    _ => { line.push(p[0]); break }
                }
            }
        }
        Self(all)
    }

    pub fn map(mut self, f: impl Fn(Point) -> Point) -> Self {
        self.0.iter_mut().flatten().for_each(|p| *p = f(*p));
        self
    }

    fn sides(&self) -> impl Iterator<Item = (Point, Point)> + '_ {
        self.0.iter().flat_map(|l| l.windows(2).map(|w| (w[0], w[1])))
    }

    /// What there is of it for one row of a picture: only sides that come nearer than `reach` are looked at for every place of it.
    fn row(&self, y: f32, reach: f32) -> Row {
        let near = self.sides().filter(|((_, b), (_, d))| b.min(*d) - reach <= y && y <= b.max(*d) + reach).map(|((a, b), (c, d))| {
            let (u, v) = (c - a, d - b);
            (a, y - b, u, v, (u * u + v * v).max(1e-9))
        }).collect();
        let cross = self.sides().filter(|((_, b), (_, d))| (*b > y) != (*d > y)).map(|((a, b), (c, d))| (c - a) * (y - b) / (d - b) + a).collect();
        Row { y, near, cross }
    }

    fn bounds(&self) -> (Point, Point) {
        self.0.iter().flatten().fold(((f32::MAX, f32::MAX), (f32::MIN, f32::MIN)), |(a, b), p| ((a.0.min(p.0), a.1.min(p.1)), (b.0.max(p.0), b.1.max(p.1))))
    }
}

struct Row {
    y: f32,
    near: Vec<(f32, f32, f32, f32, f32)>, // where a side begins, and how far below that the row is; how it goes on, and its length squared
    cross: Vec<f32>, // where the path crosses the row
}

impl Row {
    /// How far a place is from the path. More than `reach` may be anything that is more.
    fn far(&self, x: f32) -> f32 {
        self.near.iter().map(|(a, y, u, v, long)| {
            let t = (((x - a) * u + y * v) / long).clamp(0., 1.);
            let (p, q) = (x - a - u * t, y - v * t);
            p * p + q * q
        }).fold(f32::MAX, f32::min).sqrt()
    }

    fn holds(&self, x: f32) -> bool {
        self.cross.iter().filter(|c| x < **c).count() % 2 == 1
    }
}

/// `k` pixels to a unit. `at` is where the middle of all begins, in units.
pub struct Board {
    pub w: i32,
    pub h: i32,
    pub k: f32,
    at: Point,
    px: Vec<[f32; 4]>, // red, green, blue, alpha, premultiplied
}

impl Board {
    pub fn new(w: i32, h: i32, k: f32, at: Point) -> Self {
        Self { w, h, k, at, px: vec![[0.; 4]; (w * h).max(0) as usize] }
    }

    /// Lays something over all that lies between two corners.
    pub fn lay(&mut self, (a, b): (Point, Point), mut ink: impl FnMut(f32, f32) -> Ink) {
        let on = |v: f32, o: f32, n: i32| ((v + o) * self.k).clamp(0., n as f32) as i32;
        let ((x0, y0), (x1, y1)) = ((on(a.0, self.at.0, self.w), on(a.1, self.at.1, self.h)), (on(b.0, self.at.0, self.w) + 1, on(b.1, self.at.1, self.h) + 1));
        for y in y0..y1.min(self.h) {
            for x in x0..x1.min(self.w) {
                let (c, a) = ink((x as f32 + 0.5) / self.k - self.at.0, (y as f32 + 0.5) / self.k - self.at.1);
                let a = a.clamp(0., 1.);
                let p = &mut self.px[(y * self.w + x) as usize];
                (0..3).for_each(|i| p[i] = c[i].clamp(0., 255.) * a + p[i] * (1. - a));
                p[3] = 255. * a + p[3] * (1. - a);
            }
        }
    }

    pub fn everywhere(&self) -> (Point, Point) {
        ((-self.at.0, -self.at.1), (self.w as f32 / self.k - self.at.0, self.h as f32 / self.k - self.at.1))
    }

    /// The inside of a path.
    pub fn fill(&mut self, p: &Path, ink: impl Fn(f32, f32) -> Ink) {
        let (k, (a, b)) = (self.k, p.bounds());
        let mut row = p.row(f32::NAN, 0.);
        self.lay(((a.0 - 1. / k, a.1 - 1. / k), (b.0 + 1. / k, b.1 + 1. / k)), |x, y| {
            if row.y != y {
                row = p.row(y, 1. / k);
            }
            let cover = (row.far(x) * if row.holds(x) { k } else { -k } + 0.5).clamp(0., 1.);
            if cover == 0. {
                return ([0.; 3], 0.);
            }
            let (c, a) = ink(x, y);
            (c, a * cover)
        });
    }

    /// Along a path, with round ends.
    pub fn line(&mut self, p: &Path, wide: f32, ink: impl Fn(f32, f32) -> Ink) {
        let (k, (a, b), m) = (self.k, p.bounds(), wide / 2. + 1. / self.k);
        let mut row = p.row(f32::NAN, 0.);
        self.lay(((a.0 - m, a.1 - m), (b.0 + m, b.1 + m)), |x, y| {
            if row.y != y {
                row = p.row(y, m);
            }
            let cover = ((wide / 2. - row.far(x)) * k + 0.5).clamp(0., wide * k).min(1.);
            if cover == 0. {
                return ([0.; 3], 0.);
            }
            let (c, a) = ink(x, y);
            (c, a * cover)
        });
    }

    pub fn oval(&mut self, (cx, cy): Point, (rx, ry): Point, ink: impl Fn(f32, f32) -> Ink) {
        let k = self.k;
        self.lay(((cx - rx - 1., cy - ry - 1.), (cx + rx + 1., cy + ry + 1.)), |x, y| {
            let (c, a) = ink(x, y);
            (c, a * ((1. - ((x - cx) / rx).hypot((y - cy) / ry)) * rx.min(ry) * k + 0.5).clamp(0., 1.))
        });
    }

    /// Blue, green, red, alpha. `turned`: with left and right exchanged.
    pub fn bytes(&self, turned: bool) -> Vec<u8> {
        let w = self.w.max(1) as usize;
        self.px.chunks(w).flat_map(|row| (0..w).map(move |x| row[if turned { w - 1 - x } else { x }])).flat_map(|p| [p[2] as u8, p[1] as u8, p[0] as u8, p[..3].iter().fold(p[3], |a, c| a.max(*c)).min(255.) as u8]).collect()
    }

    pub fn image(&self) -> Image {
        Image { size: self.w as usize, px: self.bytes(false) }
    }
}

/// From one colour to the next, at `t` between 0 and 1.
pub fn shade(stops: &[(f32, [f32; 3])], t: f32) -> [f32; 3] {
    let i = stops.iter().position(|s| s.0 >= t).unwrap_or(stops.len() - 1).max(1);
    let ((a, c), (b, d)) = (stops[i - 1], stops[i]);
    let k = ((t - a) / (b - a).max(1e-6)).clamp(0., 1.);
    std::array::from_fn(|i| c[i] + (d[i] - c[i]) * k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_filled_and_drawn_where_it_is() {
        let square = Path::new("M2 2L8 2L8 8L2 8z");
        let mut b = Board::new(20, 20, 2., (0., 0.));
        b.fill(&square, |_, _| ([255., 0., 0.], 1.));
        let at = |b: &Board, x: usize, y: usize| b.bytes(false)[(y * 20 + x) * 4..][..4].to_vec();
        assert_eq!((at(&b, 10, 10), at(&b, 1, 10)), (vec![0, 0, 255, 255], vec![0; 4]));
        let mut b = Board::new(20, 20, 2., (0., 0.));
        b.line(&Path::new("M2 5C4 5 6 5 8 5"), 1.5, |_, _| ([255.; 3], 1.));
        assert!(at(&b, 10, 10)[3] > 250 && at(&b, 10, 4)[3] == 0 && at(&b, 1, 10)[3] == 0);
        assert!(b.bytes(false).chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "premultiplied");
    }

    /// As it says itself what they are, one place after the other and with every side.
    impl Path {
    /// How far a place is from it.
    fn near(&self, (x, y): Point) -> f32 {
        self.sides().map(|((a, b), (c, d))| {
            let (u, v) = (c - a, d - b);
            let t = (((x - a) * u + (y - b) * v) / (u * u + v * v).max(1e-9)).clamp(0., 1.);
            (x - a - u * t).hypot(y - b - v * t)
        }).fold(f32::MAX, f32::min)
    }

    fn holds(&self, (x, y): Point) -> bool {
        self.sides().filter(|((a, b), (c, d))| (*b > y) != (*d > y) && x < (c - a) * (y - b) / (d - b) + a).count() % 2 == 1
    }
    }

    #[test]
    fn row_by_row_it_is_the_same_as_place_by_place() {
        let shapes = ["M20 0L148 0Q168 0 168 20L168 112Q168 132 148 132L20 132Q0 132 0 112L0 20Q0 0 20 0z", "M-8 -88 Q6 -20 72 6 Q6 26 -8 96 Q-20 26 -88 6 Q-20 -20 -8 -88z", "M4 5L84 68L164 5", "M0 0L60 0L60 60L0 60zM20 20L40 20L40 40L20 40z"];
        for (text, k) in shapes.iter().flat_map(|t| [0.37, 1.].map(|k| (t, k))) {
            let (p, ink) = (Path::new(text), |x: f32, y: f32| ([x + 90., y + 90., 120.], 0.8));
            let (mut quick, mut slow) = (Board::new(280, 260, k, (100., 100.)), Board::new(280, 260, k, (100., 100.)));
            quick.fill(&p, ink);
            quick.line(&p, 7., ink);
            let all = slow.everywhere();
            slow.lay(all, |x, y| { let (c, a) = ink(x, y); (c, a * (p.near((x, y)) * if p.holds((x, y)) { k } else { -k } + 0.5).clamp(0., 1.)) });
            slow.lay(all, |x, y| { let (c, a) = ink(x, y); (c, a * ((3.5 - p.near((x, y))) * k + 0.5).clamp(0., 7. * k).min(1.)) });
            let most = quick.px.iter().flatten().zip(slow.px.iter().flatten()).map(|(a, b)| (a - b).abs()).fold(0., f32::max);
            assert!(most < 0.01, "{text} {k}: {most}");
        }
    }
}
