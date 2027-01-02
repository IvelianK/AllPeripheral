#!/bin/sh
# Installs a package (or a bare binary) in a clean container, starts it, reads the interface, quits it and removes it.
# ENGINE=podman packaging/smoke.sh debian:stable dist/allperipheral_0.1.0-alpha.10_amd64.deb
set -eu
image=$1 file=$(basename "$2") dir=$(cd "$(dirname "$2")" && pwd)
engine=${ENGINE:-docker}
flag= files='/usr/lib/udev/rules.d/60-allperipheral.rules /usr/share/applications/io.github.IvelianK.AllPeripheral.desktop /usr/share/icons/hicolor/scalable/apps/allperipheral.svg /usr/share/doc/allperipheral/LICENSE /usr/share/doc/allperipheral/THIRD_PARTY.md'
case $file in
  # Ubuntu and Arch images leave out /usr/share/doc; real systems do not.
  *.deb) add="rm -f /etc/dpkg/dpkg.cfg.d/excludes; apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq --no-install-recommends /pkg/$file" del='apt-get purge -y -qq allperipheral' ;;
  *.rpm) add="if command -v zypper; then zypper -n --no-gpg-checks install --allow-unsigned-rpm /pkg/$file; else dnf -y -q --setopt=install_weak_deps=False install /pkg/$file; fi" del='rpm -e allperipheral' ;;
  *.apk) add="apk add -q --allow-untrusted /pkg/$file" del='apk del -q allperipheral' ;;
  *.pkg.tar.zst) add="sed -i /^NoExtract/d /etc/pacman.conf; pacman -Sy --noconfirm >/dev/null && pacman -U --noconfirm /pkg/$file" del='pacman -R --noconfirm allperipheral' ;;
  *) flag=--background files= add="install -m755 /pkg/$file /usr/bin/allperipheral" del='rm /usr/bin/allperipheral' ;;
esac

# The host reads the interface, so the image needs no HTTP client. The program runs as root and only answers its own user.
[ "$(id -u)" = 0 ] && sudo= || sudo=sudo
box=$("$engine" run -d --network host -v "$dir:/pkg:ro" "$image" sleep 900)
trap '"$engine" kill "$box" >/dev/null; "$engine" rm -f "$box" >/dev/null' EXIT
run() { "$engine" exec "$box" sh -euc "$1"; }

run '. /etc/os-release; echo "$PRETTY_NAME"'
run "$add" >"/tmp/smoke.$$" 2>&1 || { cat "/tmp/smoke.$$"; exit 1; }
rm "/tmp/smoke.$$"
run "for f in /usr/bin/allperipheral $files; do test -s \$f; done"
"$engine" exec "$box" allperipheral $flag & app=$!
url=
for _ in 1 2 3 4 5 6 7 8 9 10; do
  url=$(run 'cat ~/.config/AllPeripheral/address 2>/dev/null || :')
  [ -n "$url" ] && break
  sleep 1
done
$sudo curl -fsS "${url%#*}" | grep -q '<title>AllPeripheral'
$sudo curl -fsS -H "Authorization: Bearer ${url#*#}" "${url%#*}api/state" | grep -q '"devices":'
run 'allperipheral --quit'
wait "$app"
run "$del" >/dev/null
run "for f in /usr/bin/allperipheral $files; do test ! -e \$f; done"
echo "ok $file"
