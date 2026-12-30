//! The entries of the Start menu: which file an app takes its icon from.
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::{Com::*, Environment::ExpandEnvironmentStringsW};
use windows::Win32::UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, SLGP_RAWPATH, ShellLink};
use windows::core::*;

#[derive(Clone, Default, PartialEq, Debug)]
struct Link {
    id: String, // empty: Windows makes one up
    file: String,
    icon: (String, i32), // empty: that of the file
}

static ALL: Mutex<Option<(Instant, Vec<Link>)>> = Mutex::new(None);
/// They are read again for an app that is not among them, but not all the time.
const AGAIN: Duration = Duration::from_secs(30);

/// The file and which icon in it. `file`: the program behind the entry, as far as Windows tells.
pub fn icon(app: &str, file: impl Fn() -> Option<String>) -> Option<(String, i32)> {
    let mut all = ALL.lock().unwrap();
    let named = |a: &[Link]| a.iter().any(|l| l.id.eq_ignore_ascii_case(app));
    if all.as_ref().is_none_or(|(t, a)| !named(a) && t.elapsed() > AGAIN) {
        *all = Some((Instant::now(), read()));
    }
    choose(&all.as_ref()?.1, app, file)
}

/// By its id, else by its program. More than one entry can start the same program, each with an icon of its own: then nobody knows.
fn choose(all: &[Link], app: &str, file: impl Fn() -> Option<String>) -> Option<(String, i32)> {
    let of = |l: &Link| if l.icon.0.is_empty() { (l.file.clone(), 0) } else { l.icon.clone() };
    let good = |i: &(String, i32)| !i.0.is_empty();
    if let Some(l) = all.iter().find(|l| l.id.eq_ignore_ascii_case(app)) {
        return Some(of(l)).filter(good);
    }
    let file = file()?;
    let mut icons: Vec<_> = all.iter().filter(|l| l.id.is_empty() && l.file.eq_ignore_ascii_case(&file)).map(of).collect();
    icons.dedup();
    match icons.len() {
        0 => Some((file, 0)),
        1 => icons.pop(),
        _ => None,
    }
}

fn read() -> Vec<Link> {
    let mut out = vec![];
    for root in ["APPDATA", "ProgramData"].iter().filter_map(|v| std::env::var(v).ok()) {
        walk(&Path::new(&root).join(r"Microsoft\Windows\Start Menu\Programs"), 0, &mut out);
    }
    out
}

fn walk(dir: &Path, deep: usize, out: &mut Vec<Link>) {
    for p in std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()) {
        if p.is_dir() {
            if deep < 4 {
                walk(&p, deep + 1, out);
            }
        } else if p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            out.extend(one(&p));
        }
    }
}

fn one(p: &Path) -> Option<Link> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p), STGM_READ).ok()?;
        let (mut file, mut icon, mut index) = ([0u16; 1024], [0u16; 1024], 0);
        let _ = l.GetPath(&mut file, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32);
        let _ = l.GetIconLocation(&mut icon, &mut index);
        let id = l.cast::<IPropertyStore>().and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string()).unwrap_or_default();
        Some(Link { id, file: full(&file), icon: (full(&icon), index) })
    }
}

/// With what stands between two % signs.
fn full(s: &[u16]) -> String {
    let mut out = [0u16; 1024];
    let n = unsafe { ExpandEnvironmentStringsW(PCWSTR(s.as_ptr()), Some(&mut out)) } as usize;
    String::from_utf16_lossy(&out[..n.clamp(1, out.len()) - 1])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_has_the_icon_its_entry_names() {
        let l = |id: &str, file: &str, icon: &str, k| Link { id: id.into(), file: file.into(), icon: (icon.into(), k) };
        let all = [l("Chrome", "c.exe", "", 0), l("", "Word.exe", "w.dll", 3), l("", "note.exe", "n.dll", 0), l("", "note.exe", "n.dll", 5), l("Folders", "", "", 0)];
        let of = |app, file: Option<&str>| choose(&all, app, || file.map(String::from));
        assert_eq!(of("chrome", None), Some(("c.exe".into(), 0)));
        assert_eq!(of("made up", Some("word.exe")), Some(("w.dll".into(), 3)));
        assert_eq!(of("made up", Some("other.exe")), Some(("other.exe".into(), 0)), "no entry, but Windows knows the program");
        assert_eq!(of("made up", Some("note.exe")), None, "two entries with other icons");
        assert!(of("made up", None).is_none() && of("Folders", None).is_none());
    }
}
