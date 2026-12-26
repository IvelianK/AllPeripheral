# SPDX-FileCopyrightText: 2026 IvelianK
# SPDX-License-Identifier: GPL-3.0-or-later
"""Builds in target/demo the interface with example devices, as a static site that needs no service."""
import pathlib, shutil

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "target/demo"
shutil.copytree(root / "ui", out, dirs_exist_ok=True)
for file in ("assets/icon.svg", "demo/demo.js", "demo/state.json", "docs/images/social.png"):
    shutil.copy(root / file, out)
page = (out / "index.html").read_text(encoding="utf-8")
app = '<script src="app.js" defer></script>'
assert app in page
head = """<meta name="description" content="Try the interface of AllPeripheral with example devices. Nothing is sent anywhere.">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self' data:; connect-src 'self'; base-uri 'none'; form-action 'none'">
<script src="demo.js" defer></script>
"""
page = page.replace(app, head + app).replace("<title>AllPeripheral</title>", "<title>AllPeripheral, demo</title>")
(out / "index.html").write_text(page, encoding="utf-8", newline="\n")
with (out / "style.css").open("a", encoding="utf-8", newline="\n") as css:
    css.write(".demo { padding-inline: .75rem; color: var(--soft); font-size: .85rem; }\n")
print(out)
