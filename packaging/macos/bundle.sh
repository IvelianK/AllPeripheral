#!/bin/bash
# Builds a universal AllPeripheral.app and leaves it zipped in dist/. Runs on macOS with rustup and the Xcode tools.
# The signature is ad hoc: without a Developer ID and notarization, Gatekeeper blocks the first start.
set -euo pipefail
cd "$(dirname "$0")/../.."
version=$(cargo pkgid)
version=${version##*[#@]}
target=${CARGO_TARGET_DIR:-target}
export MACOSX_DEPLOYMENT_TARGET=11.0
rustup target add x86_64-apple-darwin aarch64-apple-darwin
for cpu in x86_64 aarch64; do
  cargo build --locked --release --target "$cpu-apple-darwin"
done

app="$target/packaging/AllPeripheral.app"
mkdir -p dist "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create -output "$app/Contents/MacOS/allperipheral" "$target"/{x86_64,aarch64}-apple-darwin/release/allperipheral
sed "s/@VERSION@/$version/" packaging/macos/Info.plist > "$app/Contents/Info.plist"
sips -s format icns assets/icon.ico --out "$app/Contents/Resources/AllPeripheral.icns" >/dev/null
cp LICENSE THIRD_PARTY.md "$app/Contents/Resources/"
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$app/Contents/Resources/COPYRIGHT-rust.html"
plutil -lint "$app/Contents/Info.plist"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
ditto -c -k --keepParent "$app" "dist/AllPeripheral-$version-macos-universal.zip"
