//! Stands in for GNU dlltool, whose bundled copy needs an assembler that Rust does not ship.
//! Makes the import library with the toolchain's own lld-link. Build: rustc -O tools/dlltool.rs -o tools/dlltool.exe
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let after = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).unwrap_or_else(|| panic!("no {k} in {args:?}"));
    let (def, dll, lib) = (after("-d"), after("-D"), after("-l"));
    let full = format!("{lib}.def");
    fs::write(&full, format!("LIBRARY \"{dll}\"\n{}", fs::read_to_string(def).unwrap())).unwrap();
    let lld = PathBuf::from(env::var("LAB_LLD_LINK").expect("LAB_LLD_LINK"));
    let out = Command::new(lld).args(["/lib".into(), "/machine:x64".into(), format!("/def:{full}"), format!("/out:{lib}")]).output().unwrap();
    if !out.status.success() {
        eprintln!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        std::process::exit(1);
    }
}
