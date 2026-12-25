//! Moving a button to another place in the row.
use super::Icons;
use crate::canvas::{Look, ends};
use windows::Win32::Foundation::{POINT, RECT};
use windows::core::*;

pub struct Drag {
    pub key: String,
    grab: f32,                // from the pointer to the middle of the button
    row: Vec<(String, RECT)>, // the buttons that can change places, as they were
    from: usize,
    pub held: bool, // false = let go, on its way to its place
    pub zoom: f32,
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
        let Some(from) = row.iter().position(|(_, r)| p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom) else { return Ok(false) };
        let (a, b) = ends(&row[from].1, wide);
        let key = row[from].0.clone();
        let kids = self.body.Children()?;
        for i in self.pieces.iter().filter(|i| i.of(&key)) {
            for v in i.visuals() {
                kids.Remove(v)?;
                kids.InsertAtTop(v)?;
            }
        }
        self.drag = Some(Drag { key, grab: (a + b) as f32 / 2. - if wide { p.x } else { p.y } as f32, row, from, held: true, zoom: 1. });
        Ok(true)
    }

    /// The pointer is at `p`: its button follows along the row, the others make room as soon as it is half way over them.
    pub fn carry(&mut self, p: POINT, look: &Look) {
        let wide = look.wide();
        let Some(d) = &self.drag else { return };
        let middle = |r: &RECT| { let (a, b) = ends(r, wide); (a + b) as f32 / 2. };
        let long = |r: &RECT| { let (a, b) = ends(r, wide); (b - a) as f32 };
        let own = d.row[d.from].1;
        let c = (if wide { p.x } else { p.y } as f32 + d.grab).clamp(middle(&d.row[0].1), middle(&d.row[d.row.len() - 1].1));
        let half = |r: &RECT| long(r).min(long(&own)) / 2.;
        let before = d.row[..d.from].iter().filter(|(_, r)| c < middle(r) + half(r)).count();
        let after = d.row[d.from + 1..].iter().filter(|(_, r)| c > middle(r) - half(r)).count();
        let mut order: Vec<_> = d.row.iter().collect();
        let one = order.remove(d.from);
        order.insert(d.from + after - before, one);
        let mut at = ends(&d.row[0].1, wide).0;
        for (key, r) in order {
            let n = long(r) as i32;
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

    /// It has arrived there.
    pub fn dropped(&mut self) {
        self.drag = None;
        self.pieces.iter_mut().for_each(|p| p.motion.fresh = true);
    }
}
