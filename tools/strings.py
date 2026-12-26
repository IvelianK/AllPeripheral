# SPDX-FileCopyrightText: 2026 IvelianK
# SPDX-License-Identifier: GPL-3.0-or-later
"""Lists the texts of the service that a person can read and that a translation lacks.

    python3 tools/strings.py [language]

It reads the string literals of src/ outside the tests. Model names are not translated.
"""
import json, pathlib, re, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
BRANDS = re.compile(r"(?:Ajazz|Royal Kludge|Tanchjim|Truthear|TRN|TTGK|FiiO|SnowSky|Kinera|LETSHUOER|NiceHCK|CrinEar|EPZ|Audiocular|JCally|BYGG|Ronin|KeebMonkey|Endorfy|Razer|SteelSeries|Corsair|ASUS|ATK|VXE|ROCCAT|VGN|Cooler Master|Redragon|CHERRY|Pulsar|HyperX|Glorious|Jabra|Logitech|Endgame Gear|Lenovo|HATOR|Attack Shark|Audeze|ZET|Ninjutso|Lamzu|Cougar|Anne|Sony|EVGA|Bloody|AJAZZ|Zaopin|Red Square|GravaStar|Das Keyboard|Dark Project|Ardor|Akko|AOC|Turtle Beach|Teevolution|Rapoo|MSI|MCHOSE|Lofree|Kysona|IO|Hitscan|Fnatic|Finalmouse|Epomaker|EPOS|ENDORFY|Anko|Alienware|XPG|Witmod|Trust|Thermaltake|Tecknet|Skyloong|Scyrox|Pwnage|Poly|Plantronics|Patriot|PRO|Nubwo|NZXT|MpandaMouse|Mountain|Moondrop|Marvo|Mars Gaming|Mad|Machenike|Lexip|Kreo|Holtek|Gigabyte|Genesis|FIFINE|Etekcity|Edifier|Ducky|DreamMachines|Creative|Ant Esports|Acer|ASTRO|Wooting|WLmouse|Keychron|Fantech|JBL|MonsGeek|Madlions|DrunkDeer|Keydous|NyfterUG|Strayfe|Syntech|Cherry|AULA|NuPhy|Dareu|Chilkey|Zowie)\b")
LITERAL = re.compile(r'"((?:[^"\\]|\\.)*)"', re.S)
# Texts that never reach the interface: assertions, attributes, paths and protocol fields. catalog.rs is only for tests, and that list of controllers, names.
SKIP = re.compile(r'expect\(|#!?\[|include_str!|env!\(|println!|panic!|assert|starts_with|strip_prefix|header\(|"(?!Play/)[A-Za-z-]+/')
# KeyA, ControlLeft, Content-Type, Digit1.
CODE = re.compile(r"^(?:Cross-Origin-.*|[A-Z][a-z]+(?:[A-Z][a-z]*|\d|-[A-Z]|\{\})+|POST .*|Software\\.*)$", re.S)
READABLE = re.compile(r"^(?:[A-Z][a-z]|[A-Z]{2,} [a-z]|.*[a-z{}] [a-z{}(]|\{\} [A-Za-z])", re.S)

def texts():
    found = set()
    for path in sorted(p for p in (ROOT / "src").rglob("*.rs") if p.name != "catalog.rs" and p.parts[-2:] != ("controllers", "models.rs")):
        code = path.read_text(encoding="utf-8").split("#[cfg(test)]\nmod")[0]
        for line in code.split("\n"):
            if line.strip().startswith("//") or SKIP.search(line):
                continue
            for text in LITERAL.findall(line.split(" // ")[0]):
                # Rust names its values; the dictionaries only mark the gaps.
                text = re.sub(r"\{[^{}]*\}", "{}", text.replace('\\"', '"'))
                text = re.sub(r" \d+$", " {}", text)
                if CODE.match(text):
                    continue
                if READABLE.match(text) and not BRANDS.match(text) and not re.fullmatch(r"[\W\d{}]*", text):
                    found.add(text)
    return found

if __name__ == "__main__":
    done = json.loads((ROOT / f"ui/lang/{sys.argv[1]}.json").read_text(encoding="utf-8")) if len(sys.argv) > 1 else {}
    print("\n".join(sorted(texts() - done.keys())))
