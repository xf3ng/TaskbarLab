//! Moving a button to another place in the row.
use super::Icons;
use crate::{canvas::{Look, ends}, state::State};
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;

pub struct Drag {
    pub key: String,
    grab: f32,                // from the pointer to the middle of the button
    row: Vec<(String, RECT)>, // the buttons that can change places, as they were
    from: usize,
    pub held: bool, // false = let go, on its way to its place
    pub zoom: f32,
    lag: f32, // so far the button of the taskbar stays behind
}

/// The taskbar changes places a little later than half way, by so much (measured: at 38 pixels of 66, and 150 %).
const LAG: f32 = 3.4;
/// The first pixels of a button still belong to the one before it (measured: 2 of 66 always, the third never, at 150 %).
const EDGE: f32 = 2.;

impl Drag {
    /// The place of a button whose middle is at `c`: the others make room as soon as it is half way over them.
    fn place(&self, c: f32, wide: bool) -> usize {
        let own = long(&self.row[self.from].1, wide);
        let c = c - (c - middle(&self.row[self.from].1, wide)).clamp(-self.lag, self.lag);
        let half = |r: &RECT| long(r, wide).min(own) / 2.;
        let before = self.row[..self.from].iter().filter(|(_, r)| c < middle(r, wide) + half(r)).count();
        let after = self.row[self.from + 1..].iter().filter(|(_, r)| c > middle(r, wide) - half(r)).count();
        self.from + after - before
    }
}

/// Which one of the row Windows takes along from `p`.
fn taken(row: &[(String, RECT)], p: POINT, edge: i32, wide: bool) -> Option<usize> {
    let (x, y) = if wide { (p.x - edge, p.y) } else { (p.x, p.y - edge) };
    row.iter().position(|(_, r)| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
}

fn middle(r: &RECT, wide: bool) -> f32 {
    let (a, b) = ends(r, wide);
    (a + b) as f32 / 2.
}

fn long(r: &RECT, wide: bool) -> f32 {
    let (a, b) = ends(r, wide);
    (b - a) as f32
}

fn near(a: &RECT, b: &RECT) -> bool {
    [a.left - b.left, a.top - b.top].iter().all(|d| d.abs() <= 6)
}

impl Icons {
    /// Takes the button at `p` along with the pointer from now on. False where there is none that can be moved.
    pub fn grab(&mut self, p: POINT, look: &Look) -> Result<bool> {
        if look.bare() {
            return Ok(false); // the system's own icons are on show
        }
        let wide = look.wide();
        let mut row: Vec<_> = self.pieces.iter().filter(|i| i.key.starts_with("Appid: ") && !i.key.ends_with(" badge") && !i.motion.gone).map(|i| (i.key.clone(), i.area)).collect();
        row.sort_by_key(|(_, r)| ends(r, wide).0);
        let Some(from) = taken(&row, p, (EDGE * look.scale) as i32, wide) else { return Ok(false) };
        let (a, b) = ends(&row[from].1, wide);
        let key = row[from].0.clone();
        let kids = self.body.Children()?;
        for i in self.pieces.iter().filter(|i| i.of(&key)) {
            for v in i.visuals() {
                kids.Remove(v)?;
                kids.InsertAtTop(v)?;
            }
        }
        self.drag = Some(Drag { key, grab: (a + b) as f32 / 2. - if wide { p.x } else { p.y } as f32, row, from, held: true, zoom: 1., lag: LAG * look.scale });
        Ok(true)
    }

    /// The pointer is at `p`: its button follows along the row, the others make room.
    pub fn carry(&mut self, p: POINT, look: &Look) {
        let wide = look.wide();
        let Some(d) = &self.drag else { return };
        let c = (if wide { p.x } else { p.y } as f32 + d.grab).clamp(middle(&d.row[0].1, wide), middle(&d.row[d.row.len() - 1].1, wide));
        let mut order: Vec<_> = d.row.iter().collect();
        let one = order.remove(d.from);
        order.insert(d.place(c, wide), one);
        let mut at = ends(&d.row[0].1, wide).0;
        for (key, r) in order {
            let n = long(r, wide) as i32;
            for i in self.pieces.iter_mut().filter(|i| i.of(key)) {
                let (by, m) = (at - ends(&i.area, wide).0, &mut i.motion);
                if wide {
                    (i.area.left, i.area.right, m.to.0) = (at, at + n, m.to.0 + by as f32);
                } else {
                    (i.area.top, i.area.bottom, m.to.1) = (at, at + n, m.to.1 + by as f32);
                }
                if *key == d.key {
                    let off = c - (at as f32 + n as f32 / 2.);
                    m.at = if wide { (m.to.0 + off, m.to.1) } else { (m.to.0, m.to.1 + off) };
                }
            }
            at += n;
        }
    }

    /// The button was let go: it glides to its place.
    pub fn drop(&mut self) {
        if let Some(d) = &mut self.drag {
            d.held = false;
        }
    }

    /// Whether the taskbar has the buttons in the same order.
    pub fn alike(&self, f: &State) -> bool {
        let mut ours: Vec<_> = self.pieces.iter().filter(|i| i.leaf() && !i.motion.gone).collect();
        ours.sort_by_key(|i| (i.area.left, i.area.top));
        ours.iter().map(|i| i.key.as_str()).eq(f.buttons().map(|b| b.id.as_str()).filter(|b| b.starts_with("Appid: ")))
    }

    /// Whether the taskbar has the same buttons at the same places. While one is moved there it tells of places on the way, too.
    pub fn agrees(&self, f: &State) -> bool {
        let ours = self.pieces.iter().filter(|i| i.leaf() && !i.motion.gone);
        ours.clone().count() == f.buttons().filter(|b| b.id.starts_with("Appid: ")).count()
            && ours.into_iter().all(|i| f.buttons().any(|b| b.id == i.key && near(&b.rect, &i.area)))
    }

    /// It has arrived there.
    pub fn dropped(&mut self) {
        self.drag = None;
        self.pieces.iter_mut().for_each(|p| p.motion.fresh = true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_button_is_taken_and_put_where_windows_does_it() {
        let row: Vec<_> = (0..4).map(|k| (k.to_string(), RECT { left: k * 66, top: 0, right: k * 66 + 66, bottom: 72 })).collect();
        let at = |x| taken(&row, POINT { x, y: 36 }, 3, true);
        assert_eq!([at(65), at(68), at(69), at(131), at(1)], [Some(0), Some(0), Some(1), Some(1), None]);
        // its middle is at 165, half way to the next one is 33
        let d = Drag { key: "2".into(), grab: 0., row, from: 2, held: true, zoom: 1., lag: 5. };
        assert_eq!([-37., -39., 37., 39., -103., -105.].map(|by| d.place(165. + by, true)), [2, 1, 2, 3, 1, 0]);
    }
}
