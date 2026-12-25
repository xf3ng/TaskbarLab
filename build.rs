//! Gives the program file its icon, its version and a manifest. The resource file is written here, so no resource compiler is needed;
//! both linkers take it as it is.
use std::path::PathBuf;

#[path = "src/icons/icon/logo.rs"]
mod logo;

fn main() {
    println!("cargo:rerun-if-changed=src/icons/icon/logo.rs");
    println!("cargo:rerun-if-changed=build.rs");
    let mut out = vec![];
    entry(&mut out, 0, 0, 0, &[]); // how such a file begins
    let sizes = [16usize, 20, 24, 32, 40, 48, 64, 128];
    let mut group = [0u16, 1, sizes.len() as u16].map(u16::to_le_bytes).concat();
    for (i, n) in sizes.into_iter().enumerate() {
        let (px, id) = (icon(n), i as u16 + 1);
        entry(&mut out, 3, id, 0x1010, &px);
        group.extend([n as u8, n as u8, 0, 0, 1, 0, 32, 0]);
        group.extend((px.len() as u32).to_le_bytes());
        group.extend(id.to_le_bytes());
    }
    entry(&mut out, 14, 1, 0x1030, &group);
    entry(&mut out, 16, 1, 0x0030, &version());
    entry(&mut out, 24, 1, 0x0030, MANIFEST.as_bytes());
    let file = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("taskbar-lab.res");
    std::fs::write(&file, out).unwrap();
    println!("cargo:rustc-link-arg-bins={}", file.display());
}

fn entry(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes());
    for v in [0xFFFF, kind, 0xFFFF, id, 0, 0, flags, 0x0409, 0, 0, 0, 0] {
        out.extend(v.to_le_bytes());
    }
    out.extend(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

/// A picture as an icon has it: upside down, colours that are not multiplied by their alpha, and an empty mask below.
fn icon(n: usize) -> Vec<u8> {
    let px = logo::pixels(n);
    let mut out = [40u32, n as u32, 2 * n as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0].map(u32::to_le_bytes).concat();
    for y in (0..n).rev() {
        for p in px[y * n * 4..][..n * 4].chunks(4) {
            let a = p[3].max(1) as u32;
            out.extend([0, 1, 2].map(|c| (p[c] as u32 * 255 / a).min(255) as u8));
            out.push(p[3]);
        }
    }
    out.resize(out.len() + n.div_ceil(32) * 4 * n, 0);
    out
}

/// What Explorer shows under Details.
fn version() -> Vec<u8> {
    let v = std::env::var("CARGO_PKG_VERSION").unwrap();
    let n: Vec<u32> = v.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let (high, low) = (n[0] << 16 | n[1], n[2] << 16);
    let fixed = [0xFEEF04BD, 0x10000, high, low, high, low, 0x3F, 0, 0x40004, 1, 0, 0, 0].map(u32::to_le_bytes).concat();
    let texts = [("CompanyName", "TaskbarLab contributors"), ("FileDescription", "TaskbarLab"), ("FileVersion", v.as_str()), ("InternalName", "taskbar-lab"), ("LegalCopyright", "MIT License"), ("OriginalFilename", "taskbar-lab.exe"), ("ProductName", "TaskbarLab"), ("ProductVersion", v.as_str())];
    let texts: Vec<Vec<u8>> = texts.iter().map(|(k, v)| { let v: Vec<u8> = v.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect(); block(k, true, v.len() / 2, &v, &[]) }).collect();
    let strings = block("StringFileInfo", true, 0, &[], &[block("040904B0", true, 0, &[], &texts)]);
    let language = block("VarFileInfo", true, 0, &[], &[block("Translation", false, 4, &[0x09, 0x04, 0xB0, 0x04], &[])]);
    block("VS_VERSION_INFO", false, fixed.len(), &fixed, &[strings, language])
}

fn block(key: &str, text: bool, count: usize, value: &[u8], inside: &[Vec<u8>]) -> Vec<u8> {
    let mut out = [0, count as u16, text as u16].map(u16::to_le_bytes).concat();
    out.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    for part in [value].into_iter().chain(inside.iter().map(|i| i.as_slice())) {
        out.resize(out.len().next_multiple_of(4), 0);
        out.extend(part);
    }
    let n = out.len() as u16;
    out[..2].copy_from_slice(&n.to_le_bytes());
    out
}

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility>
</assembly>
"#;
