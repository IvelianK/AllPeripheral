#!/bin/bash
# Cross-compiles the Windows ARM64 executable on Linux and leaves a portable zip in dist/. Needs rustup, curl and zip.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(cargo pkgid)
version=${version##*[#@]}
target=$(realpath -m "${CARGO_TARGET_DIR:-target}")
work=$target/packaging
folder="AllPeripheral-$version-windows-arm64"
mkdir -p dist "$work/$folder"

toolchain=llvm-mingw-20261215-ucrt-ubuntu-22.04-x86_64
curl -fsSL -o "$work/$toolchain.tar.xz" "https://github.com/mstorsjo/llvm-mingw/releases/download/20261215/$toolchain.tar.xz"
echo "7f4e94c4c3a22644d55d161c15c3c0cb4aae2373a83af87e460bb8c0af7058be  $work/$toolchain.tar.xz" | sha256sum -c --quiet
tar -xJf "$work/$toolchain.tar.xz" -C "$work"

rustup target add aarch64-pc-windows-gnullvm
export PATH="$work/$toolchain/bin:$PATH"
export CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=aarch64-w64-mingw32-clang
# winresource would pick the x86_64 windres.
export WINDRES=aarch64-w64-mingw32-windres
cargo build --locked --release --target aarch64-pc-windows-gnullvm --bin allperipheral

cp "$target/aarch64-pc-windows-gnullvm/release/allperipheral.exe" THIRD_PARTY.md "$work/$folder/"
cp LICENSE "$work/$folder/LICENSE.txt"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$work/$folder/COPYRIGHT-rust.html"
out=$PWD/dist/$folder.zip
find "$work/$folder" -exec touch -d "@${SOURCE_DATE_EPOCH:-$(date +%s)}" {} +
cd "$work" && TZ=UTC zip -q -X -FS -r "$out" "$folder"
