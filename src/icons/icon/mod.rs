//! The icon itself.
//!
//!   picture  where it comes from, and what it is made into
//!   logo     the one of this program
//!   piece    how it looks: its thickness, its turn
//!   motion   how it moves under the pointer and to another place
mod logo;
pub mod motion;
pub mod picture;
pub mod piece;

use super::{Brushes, Icons, front, wears::crackers};
use crate::{canvas::Look, icon, image::Image, sense::{self, Cue}, state::State};
use std::time::{Duration, Instant};

impl Icons {
    /// The picture of an app with its side. For one without any its program file is looked for, as long as it runs.
    pub(super) fn picture(&mut self, id: &str, n: usize, look: &Look, small: Option<&Image>, f: &State) -> Option<Brushes> {
        let known = self.pictures.get(id).map(|p| p.is_some());
        let again = small.filter(|_| known == Some(false) && self.tried.get(id).is_none_or(|t| t.0 < 6 && t.1.elapsed() > Duration::from_secs(1)));
        if known.is_none() || again.is_some() {
            let found = match again {
                Some(small) => {
                    let t = self.tried.entry(id.into()).or_insert((0, Instant::now()));
                    *t = (t.0 + 1, Instant::now());
                    let apps: Vec<_> = f.buttons().cloned().collect();
                    crate::window::file(id, &apps).and_then(|p| icon::from_file(id, &p, small, n))
                }
                None => icon::load(id, n).or_else(|| {
                    sense::ring(&[Cue::Row]); // the one the taskbar shows is wanted now
                    None
                }),
            };
            if again.is_some() && found.is_none() {
                return None;
            }
            let (loaded, share) = found.unzip();
            self.shares.insert(id.into(), share.unwrap_or(1.));
            let made = loaded.and_then(|i| {
                let up = |i: &Image| self.cv.upload(i).map_err(|e| log!("ERROR picture of an icon: {e}")).ok();
                Some((up(&front(&i, look))?, up(&icon::side(&i))?, self.heap(&i, look), crackers::corner(&i)))
            });
            self.pictures.insert(id.into(), made);
        }
        self.pictures[id].clone()
    }
}
