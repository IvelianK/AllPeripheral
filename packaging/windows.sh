#!/bin/bash
# Cross-compiles the Windows x64 installer on Linux and leaves it in dist/. Needs rustup, gcc-mingw-w64-x86-64 and nsis.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(cargo pkgid)
version=${version##*[#@]}
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
mkdir -p dist

# With binutils 2.41, the one in Ubuntu 24.04, the program compiles but crashes when it starts.
linker=$(x86_64-w64-mingw32-ld --version | grep -oEm1 '[0-9]+\.[0-9]+' | head -1)
[ "$(printf '%s\n' 2.45 "$linker" | sort -V | head -1)" = 2.45 ] || { echo "binutils $linker: 2.45 or later is needed" >&2; exit 1; }

rustup target add x86_64-pc-windows-gnu
cargo build --locked --release --target x86_64-pc-windows-gnu
makensis -V2 -WX "-DVERSION=$version" "-DRUST_NOTICES=$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "-DEXE=$target/x86_64-pc-windows-gnu/release/allperipheral.exe" "-DOUT=$PWD/dist/AllPeripheral-$version-setup.exe" installer/allperipheral.nsi
