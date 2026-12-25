#!/usr/bin/env bash
# Builds taskbar-lab with the plain Rust windows-gnu toolchain, no Visual Studio needed.
cd "$(dirname "$0")" || exit 1
export PATH="$USERPROFILE/.cargo/bin:$PATH"
[ -f tools/dlltool.exe ] || rustc --edition 2024 -O tools/dlltool.rs -o tools/dlltool.exe || exit 1
export LAB_LLD_LINK="$(rustc --print sysroot)\\lib\\rustlib\\x86_64-pc-windows-gnu\\bin\\gcc-ld\\lld-link.exe"
export RUSTFLAGS="-Cdlltool=$(pwd -W)/tools/dlltool.exe -Clinker=rust-lld -Clinker-flavor=ld.lld --remap-path-prefix=$(cygpath -w "$USERPROFILE\\.cargo")=cargo --remap-path-prefix=$(cygpath -w "$PWD")=." # no local paths in the program; GNU ld loses parts of lld-made import libraries
export CARGO_TARGET_DIR="$(cd "$TEMP" && pwd -W)/tblabg" # the project path is too long for the linker tools
cargo build --release "$@" && cp "$CARGO_TARGET_DIR/release/taskbar-lab.exe" .
