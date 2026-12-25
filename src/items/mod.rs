//! What Windows itself puts on the taskbar, as its settings have it under "Taskbar items". None of it is an app: it has no windows, no running
//! mark, and does not jump as they do. Each has a motion of its own that says what it is for: the glass makes larger, the windows part.
//!
//!   shown      which of them Windows is set to show
//!   search     the search box with its magnifying glass, or its icon
//!   task_view  the button of Task View, and what Task View does to the taskbar while it is open
//!   widgets    the weather and the news
//!   button     how one moves that is only a figure
//!   spring     how things swing
//!
//! "Resume" is not dealt with yet. Start is no such item: it is always there, and one of the icons (`icons`).
mod button;
pub mod spring;
pub mod search;
pub mod shown;
pub mod task_view;
pub mod widgets;

use crate::canvas::{Canvas, Look};
use crate::{desktop::Behind, native, state::State};
use button::Button;
use windows::UI::Composition::ContainerVisual;
use windows::Win32::Foundation::POINT;
use windows::core::Result;

/// What Windows calls them.
pub const SEARCH: &str = "SearchButton";
pub const TASK_VIEW: &str = "TaskViewButton";
pub const WIDGETS: &str = "WidgetsButton";

/// Whether a button in the row is one of them, and none of the icons.
pub fn is_item(b: &native::Button) -> bool {
    b.id == SEARCH || b.id == TASK_VIEW
}

/// Those in the row of the apps.
pub struct Items {
    well: search::well::Search,
    buttons: [Button; 2],
}

impl Items {
    pub fn new(cv: &Canvas, plates: &ContainerVisual) -> Result<Self> {
        Ok(Self { well: search::well::Search::new(cv, plates)?, buttons: [Button::new(cv, plates, search::FIGURE)?, Button::new(cv, plates, task_view::FIGURE)?] })
    }

    /// Takes over a new state of the taskbar. `first`: they are simply there. `glow`: how strong Windows lights up what is open, and what the
    /// pointer is on.
    pub fn show(&mut self, f: &State, look: &Look, behind: Option<&Behind>, first: bool, glow: (f32, f32)) -> Result<()> {
        self.well.show(f.apps.iter().find(|b| search::is_box(b)).map(|b| b.rect), &f.search, look, behind)?;
        for b in &mut self.buttons {
            b.show(f.apps.iter().find(|a| a.id == b.figure.id && !search::is_box(a)), look, first, glow)?;
        }
        Ok(())
    }

    /// Where something falls off, now that the windows have parted.
    pub fn sheds(&mut self, look: &Look) -> Option<(f32, f32)> {
        self.buttons[1].parted().filter(|_| task_view::cards(look.config.theme()).sheds)
    }

    /// Back to how the system draws them.
    pub fn flatten(&mut self) {
        self.buttons.iter_mut().for_each(Button::flatten);
    }

    /// One step. True while something moves. `quick`: the time at the pace of all that does not answer to the pointer, `swift`: for what does.
    pub fn step(&mut self, p: Option<POINT>, quick: f32, swift: f32) -> Result<bool> {
        let mut busy = self.well.step(p, quick, swift)?;
        for b in &mut self.buttons {
            busy |= b.step(p, quick, swift)?;
        }
        Ok(busy)
    }
}
