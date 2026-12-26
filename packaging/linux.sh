#!/bin/bash
# Builds the static binaries for x86_64 and aarch64, or only for the one given, and leaves every Linux package in dist/.
# Needs rustup, curl and tar; no C compiler or cross toolchain.
set -euo pipefail
cd "$(dirname "$0")/.."
version=$(cargo pkgid)
export VERSION=${version##*[#@]}
target=${CARGO_TARGET_DIR:-target}
work=$target/packaging
mkdir -p dist "$work"

export SOURCE_DATE_EPOCH=${SOURCE_DATE_EPOCH:-$(date +%s)}
archive=nfpm_2.49.2_Linux_x86_64.tar.gz
curl -fsSL -o "$work/$archive" "https://github.com/goreleaser/nfpm/releases/download/v2.49.2/$archive"
echo "494554fc9105c0bcea5c5e8e6cb9b4ac155ff5b22f27501c9e9e8d8803ca1c15  $work/$archive" | sha256sum -c --quiet
tar -xzf "$work/$archive" -C "$work" nfpm

rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl
# The musl targets bring their own libc and start files, so LLD is enough to link them from any host.
export CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
# musl and the standard library are linked statically: their notices have to travel with the binary.
export RUST_NOTICES="$work/COPYRIGHT-rust.html"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$RUST_NOTICES"

[ $# -gt 0 ] || set -- x86_64 aarch64
for cpu; do
  case $cpu in x86_64) ARCH=amd64 ;; aarch64) ARCH=arm64 ;; *) echo "unknown architecture: $cpu" >&2; exit 1 ;; esac
  export ARCH BIN="$target/$cpu-unknown-linux-musl/release/allperipheral"
  cargo build --locked --release --target "$cpu-unknown-linux-musl"
  for format in deb rpm apk archlinux; do
    "$work/nfpm" package -f packaging/nfpm.yaml -p "$format" -t dist/
  done
  # GitHub renames files with a tilde, and SHA256SUMS would no longer match.
  for file in dist/*~*; do [ ! -e "$file" ] || mv "$file" "${file//\~/-}"; done
  folder="AllPeripheral-$VERSION-linux-$cpu"
  mkdir -p "$work/$folder"
  cp "$BIN" linux/60-allperipheral.rules linux/io.github.IvelianK.AllPeripheral.desktop assets/icon.svg LICENSE THIRD_PARTY.md "$RUST_NOTICES" "$work/$folder/"
  tar -C "$work" --sort=name --owner=0 --group=0 --numeric-owner --mtime="@$SOURCE_DATE_EPOCH" -cf - "$folder" | gzip -n > "dist/$folder.tar.gz"
done
