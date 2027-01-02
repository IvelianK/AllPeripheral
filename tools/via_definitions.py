# SPDX-FileCopyrightText: 2026 IvelianK
# SPDX-License-Identifier: GPL-3.0-or-later
"""Packs the definitions of https://github.com/the-via/keyboards into src/via_known.bin, which src/via_known.rs reads.

    python3 tools/via_definitions.py <clone of the-via/keyboards>

The same clone always gives the same bytes. The commit to use is the one in tools/third_party.py.
What does not parse, or could be two keyboards, is left out with a warning.

The file, in little endian: how many ids (u16), the ids in order (vendor and product, u16 each), where each block ends (u32, from the
first block) and the blocks. Each block is LZMA of PER_BLOCK lines, one for each id, with a JSON list of its definitions: one, or one for
each generation of the firmware when they differ.
"""
import json
import lzma
import re
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
PER_BLOCK = 32
FILTER = [{"id": lzma.FILTER_LZMA1, "preset": 9 | lzma.PRESET_EXTREME, "dict_size": 1 << 20}]
# Voti's ids for any V-USB keyboard: they are told apart by name, and the definitions do not have the one of the USB.
ANYBODY = {(0x16C0, 0x27DB)}


def pair(s):
    m = re.fullmatch(r"\s*\+?([0-9]+)\s*[,\uff0c]\s*\+?([0-9]+)\s*", s)
    return (int(m[1]), int(m[2])) if m and int(m[1]) < 256 and int(m[2]) < 256 else None


def number(v):
    if isinstance(v, bool) or not isinstance(v, (int, float)) or not abs(v) <= 360:
        raise ValueError(f"invalid value {v!r}")
    return int(v) if v == int(v) else v


def keymap(d):
    """What `parse` in src/via_layout.rs looks at, after the same checks, and the keys and knobs it finds."""
    rows, cols = d["matrix"]["rows"], d["matrix"]["cols"]
    if not all(type(n) is int and 0 < n < 256 for n in (rows, cols)) or rows * cols > 255:
        raise ValueError(f"matrix of {rows} x {cols}")
    out, keys, knobs = [], {}, set()
    x = y = rx = ry = angle = 0
    w = h = 1
    decal = False
    for line in d["layouts"]["keymap"]:
        if not isinstance(line, list):
            continue
        row = []
        for item in line:
            if isinstance(item, dict):
                o = {k: number(item[k]) for k in ("r", "rx", "ry", "x", "y", "w", "h") if k in item}
                angle, rx, ry = o.get("r", angle), o.get("rx", rx), o.get("ry", ry)
                if "rx" in o or "ry" in o:
                    x, y = rx, ry
                x, y, w, h = x + o.get("x", 0), y + o.get("y", 0), o.get("w", w), o.get("h", h)
                if isinstance(item.get("d"), bool):
                    decal = o["d"] = item["d"]
                if o:
                    row.append(o)
            elif isinstance(item, str):
                legends = [s.strip() for s in item.split("\n")] + [""] * 9
                at, choice, knob = pair(legends[0]), pair(legends[3]), legends[9][1:] if legends[9][:1] in ("e", "E") else None
                # As Vial writes them, with the knob and the direction where the key goes.
                vial = knob == ""
                turned = at and at[0] if vial else int(knob) if knob and re.fullmatch("[0-9]{1,3}", knob) and int(knob) < 256 else None
                if turned is not None:
                    if turned > 126:
                        raise ValueError(f"knob {turned}")
                    knobs.add(turned)
                if at and not decal and not vial:
                    if at[0] >= rows or at[1] >= cols:
                        raise ValueError(f"key {at} outside the matrix")
                    if not (0 < w <= 30 and 0 < h <= 30):
                        raise ValueError(f"size of key {at}")
                    main = not choice or choice[1] == 0
                    if at not in keys or main and not keys[at][0]:
                        keys[at] = (main, x, y, w, h, angle, rx, ry)
                kept = [""] * 10
                kept[0], kept[3], kept[9] = at and "%d,%d" % at or "", choice and "%d,%d" % choice or "", knob is not None and "e" + knob or ""
                row.append("\n".join(kept).rstrip("\n"))
                x, w, h, decal = x + w, 1, 1, False
        out.append(row)
        x, y = rx, y + 1
    if not keys:
        raise ValueError("it has no keys")
    left, top = min(k[1] for k in keys.values()), min(k[2] for k in keys.values())
    if any(k[1] - left > 100 or k[2] - top > 100 for k in keys.values()):
        raise ValueError("the layout is too large")
    return out, (rows, cols, sorted((at, k[1:]) for at, k in keys.items()), sorted(knobs))


def menus(items):
    """What src/via_menus.rs looks at."""
    out = []
    for m in items if isinstance(items, list) else []:
        if isinstance(m, str) and m.startswith("qmk_"):
            out.append(m)
        elif isinstance(m, dict) and isinstance(m.get("content"), list) and m.get("type") in (None, "range", "toggle", "dropdown", "color"):
            kept = {k: m[k] for k in ("label", "type", "options") if k in m}
            # The first is the name the VIA program gives it.
            kept["content"] = ["", *m["content"][1:]] if "type" in m else menus(m["content"])
            if kept["content"]:
                out.append(kept)
    return out


def definition(d):
    name = d["name"]
    # The keyboard says which of them it is, in a way of its own.
    if isinstance(name, dict):
        name = " / ".join(name["options"])
    name = " ".join(name.replace("|", "/").replace("\u2013", "-").replace("\u2014", "-").split())
    if not name or len(name) > 60:
        raise ValueError("name")
    rows, found = keymap(d)
    out = {"name": name, "matrix": {k: d["matrix"][k] for k in ("rows", "cols")}, "layouts": {"keymap": rows}}
    if m := menus(d.get("menus")):
        out["menus"] = m
    return out, found


def main():
    source = Path(sys.argv[1])
    # By id, one list for the firmware before protocol 11 and another one for the rest.
    ids, bad = {}, []
    files = [(f, i) for i, folder in enumerate(("src", "v3")) for f in sorted((source / folder).rglob("*.json"), key=lambda f: f.as_posix())]
    for f, generation in files:
        where = f.relative_to(source).as_posix()
        try:
            d = json.loads(f.read_text("utf-8-sig"))
            vid, pid = (int(d[k], 16) for k in ("vendorId", "productId"))
            if not (0 <= vid < 65536 and 0 <= pid < 65536):
                raise ValueError("id")
            if (vid, pid) in ANYBODY:
                raise ValueError(f"any keyboard can have {vid:04x}:{pid:04x}")
            ids.setdefault((vid, pid), ([], []))[generation].append((where, *definition(d)))
        except (ValueError, KeyError, TypeError, AttributeError) as e:
            bad.append(f"{where}: {type(e).__name__}: {e}")
    known, apart, single = {}, 0, [0, 0]
    for key, both in sorted(ids.items()):
        for all in both:
            # Two that say the same are one.
            if len({json.dumps(d[1], sort_keys=True) for d in all}) > 1:
                bad.append(f"{key[0]:04x}:{key[1]:04x} is of several: {', '.join(d[0] for d in all)}")
                all.clear()
        old, new = (all[0] if all else None for all in both)
        if old and new and old[2] == new[2]:
            known[key] = [new[1]]
        elif old or new:
            known[key] = [{**d[1], "firmware": g} for d, g in ((old, "old"), (new, "new")) if d]
            if old and new:
                apart += 1
            else:
                single[bool(new)] += 1
    for line in bad:
        print("left out,", line, file=sys.stderr)

    out = struct.pack("<H", len(known)) + b"".join(struct.pack("<HH", *k) for k in known)
    all, blocks, ends, total = list(known.values()), [], [], 0
    for i in range(0, len(all), PER_BLOCK):
        text = "\n".join(json.dumps(d, ensure_ascii=False, sort_keys=True, separators=(",", ":")) for d in all[i:i + PER_BLOCK]).encode()
        blocks.append(lzma.compress(text, lzma.FORMAT_ALONE, filters=FILTER))
        ends.append(sum(map(len, blocks)))
        total += len(text)
    out += struct.pack(f"<{len(ends)}I", *ends) + b"".join(blocks)
    (ROOT / "src/via_known.bin").write_bytes(out)
    commit = subprocess.run(["git", "-C", source, "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    print(f"{commit}: {len(files)} files, {len(known)} ids ({apart} with one definition for each firmware, {single[0]} only for the old one, {single[1]} only for the new one), {len(bad)} left out")
    print(f"{total} bytes of JSON in {len(blocks)} blocks, {len(out)} bytes packed")


main()
