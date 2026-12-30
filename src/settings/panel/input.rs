//! What a click and the keyboard do.
use super::{place::spots, rename, rows::ROWS, state::{S, Spot, change, config, keep, redraw}};
use crate::{bar, config::{self as settings, Config}, settings::{keys::{self, Keys}, words}, snap};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

/// Alt, Ctrl and so on, as they are held now.
pub fn mods() -> u8 {
    [(VK_MENU, keys::ALT), (VK_CONTROL, keys::CTRL), (VK_SHIFT, keys::SHIFT), (VK_LWIN, keys::WIN), (VK_RWIN, keys::WIN)].iter().filter(|k| unsafe { GetKeyState(k.0.0 as i32) } < 0).fold(0, |a, k| a | k.1)
}

pub fn recording() -> bool {
    S.with_borrow(|s| s.record.is_some())
}

/// No others are chosen any more, and those that are work again. What was being chosen.
pub fn stop() -> Option<usize> {
    let was = S.with_borrow_mut(|s| s.record.take()).map(|r| r.0);
    if was.is_some() {
        snap::rekey(config().keys);
        redraw();
    }
    was
}

/// A key while others are being chosen.
pub fn record(code: u16, mods: u8) {
    let Some((k, _)) = S.with_borrow(|s| s.record) else { return };
    let new = match VIRTUAL_KEY(code) {
        VK_ESCAPE if mods == 0 => {
            stop();
            return;
        }
        VK_BACK | VK_DELETE if mods == 0 => Some(Keys::NONE),
        VK_MENU | VK_CONTROL | VK_SHIFT | VK_LWIN | VK_RWIN => return redraw(),
        _ => Keys::of(mods, code),
    };
    let Some(new) = new else {
        S.with_borrow_mut(|s| s.record = Some((k, true)));
        return redraw();
    };
    change(|c| {
        // the same cannot mean both: they change places
        if new != Keys::NONE && let Some(other) = (0..c.keys.len()).find(|o| *o != k && c.keys[*o] == new) {
            c.keys[other] = c.keys[k];
        }
        c.keys[k] = new;
    });
    // kept at once, as the language is
    S.with_borrow_mut(|s| {
        s.kept.keys = s.config.as_ref().map_or(s.kept.keys, |c| c.keys);
        #[cfg(not(test))]
        s.kept.save();
    });
    stop();
}

pub fn press(s: Spot) {
    let was = stop();
    match s {
        Spot::Keys(k) => if was != Some(k) {
            S.with_borrow_mut(|s| s.record = Some((k, false)));
            snap::rest();
        },
        Spot::Choice(row, k) => change(|c| (ROWS[row].set)(c, k)),
        Spot::Switch(row) => change(|c| (ROWS[row].set)(c, 1 - (ROWS[row].get)(c))),
        Spot::More => S.with_borrow_mut(|s| s.more = !s.more),
        Spot::Auto => {
            let on = !S.with_borrow(|s| s.auto);
            let r = settings::set_autostart(on);
            S.with_borrow_mut(|s| {
                s.auto = if r.is_ok() { on } else { !on };
                s.error = r.err().unwrap_or_default();
            });
        }
        Spot::Lang(k) => {
            // that of Windows is no choice of its own: it goes along when Windows gets another one
            let lang = if words::of_system() == k { 0 } else { k + 1 };
            change(|c| c.lang = lang);
            words::speak(lang);
            // kept at once: nobody wants to say it twice
            S.with_borrow_mut(|s| {
                s.kept.lang = lang;
                #[cfg(not(test))]
                s.kept.save();
            });
            rename();
        }
        // the language is no look, and the keys are none
        Spot::Native => change(|c| *c = Config { lang: c.lang, keys: c.keys, ..Config::default() }),
        Spot::Back => {
            let kept = S.with_borrow(|s| s.kept.clone());
            change(|c| *c = Config { lang: c.lang, keys: c.keys, ..kept });
        }
        Spot::Keep => keep(),
        Spot::Quit => bar::quit(),
    }
    // what is gone cannot be under the pointer
    let all = spots();
    S.with_borrow_mut(|s| s.hot = s.hot.filter(|h| all.iter().any(|a| a.0 == *h)));
    redraw();
}

/// Those between which the arrows go: the choices of a row, or the languages.
fn alike(a: Spot, b: Spot) -> bool {
    match (a, b) {
        (Spot::Choice(a, _), Spot::Choice(b, _)) => a == b,
        (Spot::Lang(_), Spot::Lang(_)) => true,
        _ => a == b,
    }
}

/// False for a key that means nothing here.
pub fn key(code: u16, back: bool) -> bool {
    let all: Vec<Spot> = spots().into_iter().map(|s| s.0).collect();
    let at = S.with_borrow(|s| s.focus).and_then(|f| all.iter().position(|a| *a == f));
    let go = |to: usize| S.with_borrow_mut(|s| (s.focus, s.hot) = (Some(all[to]), None));
    let n = all.len();
    match (VIRTUAL_KEY(code), at) {
        (VK_TAB, _) if back => go(at.map_or(n - 1, |a| (a + n - 1) % n)),
        (VK_TAB, _) => go(at.map_or(0, |a| (a + 1) % n)),
        // a choice is taken at once, as the taskbar shows it
        (VK_LEFT | VK_RIGHT, Some(a)) => {
            let to = if code == VK_LEFT.0 { a.checked_sub(1) } else { Some(a + 1) };
            if let Some(to) = to.filter(|t| *t < n && alike(all[*t], all[a])) {
                go(to);
                press(all[to]);
            }
        }
        // to the next row, or back: there to what is chosen
        (VK_UP | VK_DOWN, _) => {
            let to = match at {
                None => 0,
                Some(a) if code == VK_DOWN.0 => (a..n).find(|k| !alike(all[*k], all[a])).unwrap_or(0),
                Some(a) => (0..a).rev().find(|k| !alike(all[*k], all[a])).unwrap_or(n - 1),
            };
            let now = config();
            go(if let Spot::Choice(row, _) = all[to] { all.iter().position(|s| *s == Spot::Choice(row, (ROWS[row].get)(&now))).unwrap_or(to) } else { to });
        }
        (VK_SPACE | VK_RETURN, Some(a)) => press(all[a]),
        (VK_SPACE | VK_RETURN | VK_LEFT | VK_RIGHT, _) => {}
        _ => return false,
    }
    redraw();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::panel::{place::hit, rows::{GLASSES, LAYOUT, PULL, THEME}};

    fn click(s: Spot) {
        let r = spots().into_iter().find(|a| a.0 == s).unwrap_or_else(|| panic!("{s:?} is not there")).1;
        press(hit((r.left + 3., r.bottom - 3.)).unwrap());
    }

    #[test]
    fn every_choice_can_be_clicked() {
        for (s, _) in spots() {
            if let Spot::Choice(row, k) = s {
                click(s);
                assert_eq!((ROWS[row].get)(&config()), k);
            }
        }
        click(Spot::More);
        let was = config().pull;
        click(Spot::Switch(PULL));
        assert!(config().pull != was);
        click(Spot::More);
        assert!(!S.with_borrow(|s| s.more));
    }

    #[test]
    fn what_is_kept_can_be_gone_back_to_and_native_leaves_the_language() {
        change(|c| *c = Config::default());
        S.with_borrow_mut(|s| s.kept = Config { glass: 1, ..Config::default() });
        change(|c| (c.glass, c.lang) = (2, 3));
        press(Spot::Back);
        assert_eq!(config(), Config { glass: 1, lang: 3, ..Config::default() });
        assert!(!spots().iter().any(|s| s.0 == Spot::Keep), "nothing is different now");
        press(Spot::Native);
        assert_eq!(config(), Config { lang: 3, ..Config::default() });
    }

    #[test]
    fn other_keys_can_be_chosen_and_are_kept_at_once() {
        change(|c| *c = Config::default());
        S.with_borrow_mut(|s| (s.kept, s.more) = (Config::default(), true));
        let now = || config().keys.map(Keys::text);
        assert_eq!(now(), ["F1", "F3", "F8"]);
        click(Spot::Keys(0));
        record(VK_S.0, 0);
        assert!(S.with_borrow(|s| s.record == Some((0, true))), "a letter alone is refused, and it goes on");
        record(VK_CONTROL.0, keys::CTRL);
        record(VK_S.0, keys::CTRL | keys::ALT);
        assert!(now() == ["Ctrl+Alt+S", "F3", "F8"] && !recording() && S.with_borrow(|s| s.kept.keys == config().keys));
        click(Spot::Keys(1));
        record(VK_S.0, keys::CTRL | keys::ALT);
        assert_eq!(now(), ["F3", "Ctrl+Alt+S", "F8"], "they change places");
        click(Spot::Keys(0));
        record(VK_ESCAPE.0, 0);
        assert!(!recording() && now()[0] == "F3");
        click(Spot::Keys(0));
        click(Spot::Keys(0));
        assert!(!recording(), "a second click takes it back");
        click(Spot::Keys(0));
        record(VK_BACK.0, 0);
        assert_eq!(now(), ["", "Ctrl+Alt+S", "F8"]);
        click(Spot::Keys(2));
        record(VK_F2.0, 0);
        assert_eq!(now()[2], "F2");
        press(Spot::Native);
        assert_eq!(now()[1], "Ctrl+Alt+S");
    }

    #[test]
    fn the_language_of_windows_is_followed() {
        let own = words::of_system();
        press(Spot::Lang((own + 1) % 3));
        assert!(config().lang == (own + 1) % 3 + 1 && words::now() == (own + 1) % 3);
        press(Spot::Lang(own));
        assert!(config().lang == 0 && words::now() == own);
    }

    #[test]
    fn the_keyboard_comes_to_everything() {
        for more in [false, true] {
            S.with_borrow_mut(|s| (s.more, s.focus) = (more, None));
            let focus = || S.with_borrow(|s| s.focus).unwrap();
            let all: Vec<_> = (0..spots().len()).map(|_| { assert!(key(VK_TAB.0, false)); focus() }).collect();
            assert_eq!(all, spots().into_iter().map(|s| s.0).collect::<Vec<_>>());
        }
        change(|c| (c.layout, c.glass, c.theme) = (1, 0, 0));
        S.with_borrow_mut(|s| (s.more, s.focus) = (false, Some(Spot::Choice(GLASSES, 0))));
        let press = |k: VIRTUAL_KEY, n| (0..n).for_each(|_| _ = key(k.0, false));
        press(VK_RIGHT, 4);
        assert_eq!(config().glass, 1, "it stays in its row");
        press(VK_UP, 1);
        assert_eq!(S.with_borrow(|s| s.focus), Some(Spot::Choice(LAYOUT, 1)), "what is chosen there");
        press(VK_DOWN, 5);
        press(VK_RIGHT, 1);
        assert_eq!((S.with_borrow(|s| s.focus), config().theme), (Some(Spot::Choice(THEME, 1)), 1));
        assert!(!key(VK_A.0, false), "what means nothing is left to Windows");
    }
}
