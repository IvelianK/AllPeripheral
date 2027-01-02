#!/bin/bash
# Unzips AllPeripheral.app in a temporary folder, checks it, starts it, reads the interface and quits it. Runs on macOS.
#     packaging/macos/smoke.sh dist/AllPeripheral-0.1.0-macos-universal.zip
set -euo pipefail
dir=$(mktemp -d)
ditto -x -k "$1" "$dir"
codesign --verify --strict "$dir/AllPeripheral.app"
app="$dir/AllPeripheral.app/Contents/MacOS/allperipheral"
lipo "$app" -verify_arch x86_64 arm64
"$app" --background &
address=~/Library/Application\ Support/AllPeripheral/address
for _ in {1..30}; do [ -s "$address" ] && break; sleep 1; done
url=$(cat "$address")
curl -fsS "${url%#*}" | grep '<title>AllPeripheral'
curl -fsS -H "Authorization: Bearer ${url#*#}" "${url%#*}api/state" | grep -q '"devices":'
"$app" --quit
wait
echo "ok $(basename "$1")"
