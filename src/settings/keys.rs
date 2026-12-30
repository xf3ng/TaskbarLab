//! Keys that work wherever the user is, as a value: how they are written in the file and shown, and which may be chosen at all.
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// `mods` counts as Windows does: Alt 1, Ctrl 2, Shift 4, Win 8. Without a key there are none.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Keys {
    pub mods: u8,
    pub vk: u16,
}

pub const ALT: u8 = 1;
pub const CTRL: u8 = 2;
pub const SHIFT: u8 = 4;
pub const WIN: u8 = 8;
const MODS: [(u8, &str); 4] = [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")];

const NAMES: [(VIRTUAL_KEY, &str); 27] = [
    (VK_SNAPSHOT, "PrintScreen"), (VK_PAUSE, "Pause"), (VK_SCROLL, "ScrollLock"), (VK_INSERT, "Insert"), (VK_HOME, "Home"), (VK_END, "End"), (VK_PRIOR, "PageUp"), (VK_NEXT, "PageDown"),
    (VK_LEFT, "Left"), (VK_RIGHT, "Right"), (VK_UP, "Up"), (VK_DOWN, "Down"), (VK_SPACE, "Space"), (VK_ADD, "Num+"), (VK_SUBTRACT, "Num-"), (VK_MULTIPLY, "Num*"),
    (VK_OEM_1, ";"), (VK_OEM_PLUS, "="), (VK_OEM_COMMA, ","), (VK_OEM_MINUS, "-"), (VK_OEM_PERIOD, "."), (VK_OEM_2, "/"), (VK_OEM_3, "`"), (VK_OEM_4, "["), (VK_OEM_5, "\\"), (VK_OEM_6, "]"), (VK_OEM_7, "'"),
];

fn name(vk: u16) -> Option<String> {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => Some((vk as u8 as char).into()),
        0x60..=0x69 => Some(format!("Num{}", vk - 0x60)),
        0x70..=0x87 => Some(format!("F{}", vk - 0x6F)),
        _ => NAMES.iter().find(|n| n.0.0 == vk).map(|n| n.1.into()),
    }
}

/// "Ctrl+Alt+" for those that are held.
pub fn held(mods: u8) -> String {
    MODS.iter().filter(|m| mods & m.0 != 0).map(|m| format!("{}+", m.1)).collect()
}

impl Keys {
    pub const NONE: Self = Self { mods: 0, vk: 0 };

    /// None = nobody could type any more if these were taken: what writes something needs Ctrl, Alt or Win.
    pub fn of(mods: u8, vk: u16) -> Option<Self> {
        let alone = (0x70..=0x87).contains(&vk) || [VK_SNAPSHOT, VK_PAUSE, VK_SCROLL].iter().any(|k| k.0 == vk);
        let closes = mods == ALT && vk == VK_F4.0; // that belongs to every window
        (name(vk).is_some() && (alone || mods & !SHIFT != 0) && !closes).then_some(Self { mods, vk })
    }

    /// Empty when there are none.
    pub fn text(self) -> String {
        name(self.vk).map_or(String::new(), |n| held(self.mods) + &n)
    }

    /// Out of the file. None = not understood.
    pub fn read(s: &str) -> Option<Self> {
        let (mut rest, mut mods) = (s.trim(), 0);
        if rest == "none" {
            return Some(Self::NONE);
        }
        while let Some((m, r)) = MODS.iter().find_map(|m| Some((m.0, rest.strip_prefix(m.1)?.strip_prefix('+')?))) {
            (mods, rest) = (mods | m, r);
        }
        (1..256).find(|vk| name(*vk).as_deref() == Some(rest)).and_then(|vk| Self::of(mods, vk))
    }

    pub fn write(self) -> String {
        if self == Self::NONE { "none".into() } else { self.text() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whatever_can_be_chosen_is_read_as_it_was_written() {
        let all: Vec<_> = (0..16).flat_map(|m| (0..256).filter_map(move |k| Keys::of(m, k))).collect();
        assert!(all.len() > 800);
        all.iter().chain([&Keys::NONE]).for_each(|k| assert_eq!(Keys::read(&k.write()), Some(*k)));
        assert_eq!((Keys::of(0, VK_F1.0).unwrap().text(), Keys::of(CTRL | ALT, VK_S.0).unwrap().text()), ("F1".into(), "Ctrl+Alt+S".into()));
        assert_eq!(Keys::NONE.text(), "");
    }

    #[test]
    fn typing_and_closing_windows_stay_possible() {
        assert!([(0, VK_S), (SHIFT, VK_S), (0, VK_SPACE), (SHIFT, VK_LEFT), (ALT, VK_F4), (CTRL, VK_CONTROL), (CTRL, VK_DELETE), (CTRL, VK_ESCAPE)].iter().all(|(m, k)| Keys::of(*m, k.0).is_none()));
        assert!([(0, VK_F4), (SHIFT, VK_F1), (0, VK_SNAPSHOT), (CTRL, VK_1), (WIN, VK_S)].iter().all(|(m, k)| Keys::of(*m, k.0).is_some()));
        assert!(["", "S", "Ctrl+", "F25", "f1", "what"].iter().all(|t| Keys::read(t).is_none()));
    }
}
