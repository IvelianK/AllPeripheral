# SPDX-FileCopyrightText: 2026 IvelianK
# SPDX-License-Identifier: GPL-3.0-or-later
"""Changes the version everywhere it is written.

    python3 tools/bump.py 0.1.0-alpha.8
"""
import pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
FILES = "Cargo.toml Cargo.lock demo/state.json docs/verify.md installer/allperipheral.nsi packaging/aur/PKGBUILD packaging/homebrew/allperipheral.rb packaging/smoke.ps1 packaging/smoke.sh".split()

new = sys.argv[1] if len(sys.argv) == 2 else ""
if not re.fullmatch(r"\d+\.\d+\.\d+(-[a-z]+\.\d+)?", new):
    sys.exit(__doc__)
old = re.search(r'^version = "(.+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
# Arch does not accept the hyphen. The edges leave 1.2.30 alone when changing 1.2.3.
pairs = [(re.compile(rb"(?<![\d.])" + re.escape(a).encode() + rb"(?!\d|\.\d)"), b.encode()) for a, b in {old: new, old.replace("-", ""): new.replace("-", "")}.items()]
done = {}
for name in FILES:
    text = (ROOT / name).read_bytes()
    found = 0
    for a, b in pairs:
        text, n = a.subn(b, text)
        found += n
    if not found:
        sys.exit(f"{name} does not have {old}: nothing was changed")
    done[name] = text
for name, text in done.items():
    (ROOT / name).write_bytes(text)
print(f"{old} -> {new} in {len(done)} files")
