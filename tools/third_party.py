# SPDX-FileCopyrightText: 2026 IvelianK
# SPDX-License-Identifier: GPL-3.0-or-later
"""Generates THIRD_PARTY.md with the licenses of what is linked into the program. Usage: python3 tools/third_party.py"""
import json, pathlib, subprocess, sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
TARGETS = ["x86_64-pc-windows-gnu", "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]

crates = {}
for target in TARGETS:
    raw = subprocess.run(["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target], cwd=ROOT, check=True, capture_output=True).stdout
    meta = json.loads(raw)
    packages = {p["id"]: p for p in meta["packages"]}
    nodes = {n["id"]: n for n in meta["resolve"]["nodes"]}
    todo, seen = [meta["resolve"]["root"]], set()
    while todo:
        node = todo.pop()
        if node in seen:
            continue
        seen.add(node)
        # Build-only dependencies are not distributed.
        todo += [d["pkg"] for d in nodes[node]["deps"] if any(k["kind"] is None for k in d["dep_kinds"])]
    for i in seen - {meta["resolve"]["root"]}:
        crates[(packages[i]["name"], packages[i]["version"])] = packages[i]

# Projects whose code or data was adapted. They are not dependencies, so this is maintained by hand.
ADAPTED = [
    ("OpenRazer", "openrazer/openrazer", "d2ef6275b0a4b8accc30df10993dd0c2ed7f26dd", "GPL-2.0-or-later", "2015 Terri Cain, 2015 Tim Theede and contributors", "Razer protocol, table of mice, keyboards, mats and docks, and Kraken headsets"),
    ("OpenRGB", "CalcProgrammer1/OpenRGB", "a162efbd79b7cf56871ff06a8508844921ed0bf5", "GPL-2.0-or-later", "2021 Adam Honse and contributors", "HID interfaces and key positions of Razer keyboards, Kraken lighting and lighting of other brands' keyboards, mice, mats, stands, headsets and gamepads"),
    ("EasyRazer", "janeblower/easyrazer", "695830eb6d4f6a343d3e804c9d66ab4607fc1e09", "GPL-3.0-or-later", "2026 Jyn", "Protocol and layout of the analog Huntsman keyboards"),
    ("Solaar", "pwr-Solaar/Solaar", "e7304c4c451cc9bb4f206a914844525e67856a28", "GPL-2.0-or-later", "2012-2013 Daniel Pavel, 2014-2024 Solaar contributors", "HID++ protocol"),
    ("libratbag", "libratbag/libratbag", "f77322f9c8fa3d6ef27685628a5bed8080954ac9", "MIT", "2015 Red Hat, Inc., 2015 Benjamin Tissoires, 2015 David Herrmann and contributors", "Mouse protocols of several brands and Logitech onboard memory"),
    ("hidpp", "cvuchener/hidpp", "474ac10db5673da8f2f1c8911414d394c0eb6d12", "GPL-3.0-or-later", "2017 Clément Vuchener", "Macro format in Logitech mouse memory"),
    ("HeadsetControl", "Sapd/HeadsetControl", "580e62d43a1f6bb9be0c2f90a589fc68a2ae6c25", "GPL-3.0-only", "2016-2025 Denis Arnst and contributors", "Headset protocols"),
    ("QMK", "qmk/qmk_firmware", "6edd6171afbf32db7149817868f47aadf6259ebe", "GPL-2.0-or-later", "2019 Jason Williams and contributors", "VIA protocol, keycodes and macro format (quantum/via.h, quantum/keycodes.h and quantum/dynamic_keymap.c)"),
    ("VIA", "the-via/app", "f97a673828a4b0fbd24b716b9b8724bbd4cb38bc", "GPL-3.0-only", "2026 the-via contributors", "Macro and knob commands and settings menus of VIA definitions"),
    ("VIA reader", "the-via/reader", "7797d5cf52cd08c897645847c8492fba262b1cc7", "GPL-3.0-only", "2026 the-via contributors", "Format of VIA definitions and names of the lighting effects"),
    ("VIA keyboards", "the-via/keyboards", "16053a65e1bf9ab209bf7cc936f805b61eeaeca2", "GPL-3.0-only", "2019-2026 the-via contributors", "Definitions of keyboards with VIA, packed in src/via_known.bin"),
    ("Vial QMK", "vial-kb/vial-qmk", "dd43959ae5c08d8a28d38a1acf7b04e86b14a344", "GPL-2.0-or-later", "2020 Ilya Zhuravlev and contributors", "Vial protocol (quantum/vial.c and quantum/vialrgb.c)"),
    ("Vial GUI", "vial-kb/vial-gui", "aef8222a2d0429a183b2ed692d5f9efcfd383f08", "GPL-2.0-or-later", "2020 Ilya Zhuravlev and contributors", "Vial macros, firmware settings and light effects"),
    ("Keychron QMK", "Keychron/qmk_firmware", "57e682caa0a821e6de1b589e6f983f266151ab02", "GPL-2.0-or-later", "2024-2025 Keychron", "Keychron commands: debounce, polling rate, sleep, key pairs, key colors and analog profiles"),
    ("Madlions Control", "NasirA1991/madlions-control", "6249bb9d576fac3b9a8f8a55bda8defd9f4aeaf0", "MIT", "2026 Nasir A.", "Madlions hall-effect keyboards"),
    ("steelmc", "milescoviello/steelmc", "7f97b20bdce95308930b836028ea13f3077b7f46", "MIT", "2026 milescoviello", "SteelSeries Apex Pro: actuation, Rapid Trigger, Rapid Tap and key functions; Aerox 9 Wireless: sleep"),
    ("Apex Control", "Rikearon/apex-control", "f7db8c52da12b6cca251305b8878ce98786be2b6", "MIT", "2026 Henrique Aron", "SteelSeries Apex Pro TKL Gen 3: key functions"),
    ("DrunkDeerSDK", "deerios/DrunkDeerSDK", "80745d00e15acc7ddfcd47609db9b731154a89c7", "MIT", "2026 deerios", "DrunkDeer: identification, switches and fine travel"),
    ("DrunkDeer Control", "svumo/DrunkDeer-Control", "9bf1e6efaa761bee6d2d67c5c47e76d68ec5896c", "MIT", "2026 svumo", "DrunkDeer: memory of the newest models"),
    ("AULA Keyboard Software", "marcoslor/aula-keyboard-software", "27cfc054485faaaa3b0c1277d1979dadc48dfb9a", "MIT", "2026 Marcos Rios", "AULA F75, F87, F87 Pro and F99 keyboards"),
    ("AULA F87 Pro for Linux", "meursault03/aula-f87pro-linux", "825a91a46d9b4573c7bfebdeb90a607b7638b709", "MIT", "2026 AULA F87 Pro for Linux contributors", "AULA F87 keyboards over the cable"),
    ("Nudelta", "donn/nudelta", "846874860c14a844e8316ba108511c0a07d985b4", "GPL-3.0-or-later", "2022 Mohamed Gaber", "First NuPhy Air60, Air75 and Halo75 keyboards"),
    ("nuphy-mcp", "andreev-danila/nuphy-mcp", "3b5b7d8e0eff10e740607fcf7db0955f35cffcca", "MIT", "2026 andreev-danila", "NuPhy Air75 V3 keyboard"),
    ("nuphyctl", "fldc/nuphyctl", "a6d2c72b99e1e23849afd15fd33a9b3a391cd336", "MIT", "2026 Fredrik Storm", "NuPhy Air75 V3 keyboard"),
    ("ak820-rs", "deddroid/ak820-rs", "649b8bcfe990a66b0f568cb969bd088cd92e7702", "MIT", "2026 deddroid", "Ajazz AK820 keyboard"),
    ("NGENUITY for Linux", "DanielFreitasDev/ngenuity-for-linux", "671d7b8b551b62fe3a03e63924b02cfe6c6d9f84", "GPL-3.0-or-later", "2026 NGENUITY for Linux contributors", "HyperX Alloy Origins keyboard"),
    ("Lenovo Legion Toolkit", "BartoszCichecki/LenovoLegionToolkit", "63c173024495bae37283e247f11953a09f79ba11", "GPL-3.0-only", "2022 Bartosz Cichecki and contributors", "Lenovo Legion 7 laptops with a light per key"),
    ("L5P-Keyboard-RGB", "4JX/L5P-Keyboard-RGB", "6e54bd6bc3b91c6ad5ab0ad95887adec5e723bc7", "GPL-3.0-only", "2022 4JX and contributors", "identifiers of the 2023 and 2024 Lenovo LOQ and Legion 5 laptops"),
    ("Macropad Rebind", "jvspier/macropad-rebind", "a13af1b444161b1859f46673a4bd536817de4106", "MIT", "2026 jvspier", "macro pads with a CH57x chip"),
    ("Keymotion", "cebersaban44-rgb/keymotion", "ff49ba634f34c132070dd3a4c55e9c454e80e9d6", "MIT OR Apache-2.0", "2026 The Keymotion contributors", "Ajazz and AULA keyboards with a SONiX chip"),
    ("aula-s75-pro-web-driver", "tahmidxp96/aula-s75-pro-web-driver", "9b82f963bc097e0ef90126bbc9770bcb50026075", "MIT", "2026 aula-s75-pro-web-driver contributors", "Ajazz and AULA keyboards with a SONiX chip"),
    ("Aula F75 Max Driver", "VitalyArt/Aula-F75-Max-Driver", "2f954d72064579c280d5c6a78b90daefb23f3aa7", "MIT", "2026 Vitaly", "Ajazz and AULA keyboards with a SONiX chip"),
    ("ajazz-ak820-max-he", "chudoyoodo/ajazz-ak820-max-he", "bb22a2fd5092c92a202d34ef42643bb68cb75d25", "MIT", "2026 chudoyoodo", "Ajazz AK820 Max HE"),
    ("IO Type 68 for Linux", "m23spectrum/io-type68-linux", "0a63a1200c9684ba630bda8f9693082643e096f1", "GPL-3.0-or-later", "2026 IO Type 68 for Linux contributors", "Actuation of the IO Type 68 Magnetic and other keyboards with a SONiX chip"),
    ("Omarchy support for ROG Falchion Ace 75 HE", "BlazeJewell/omarchy-support-for-rog-falchion-ace-75-he", "5ba17e5330c4a9383d3798a624873ac6a485f4c0", "MIT", "2026 jake", "ASUS ROG Falchion Ace 75 HE: actuation and lights"),
    ("OpenAzoth", "albzO/OpenAzoth", "d3e8482fdd2f9916790f75e98b564e75672517c2", "MIT", "2026 the OpenAzoth contributors", "ASUS ROG Azoth: keys, lever, profiles and power"),
    ("ROG Azoth Control", "slimdizzy/rog-azoth-control", "e658832a07a9dccf709b7114e3a1effcc837f714", "MIT", "2026 slimdizzy", "ASUS ROG Azoth: names of what the lever does"),
    ("Slice75 HE Control", "mMobiusStrip/slice75he-native", "6c79686238e7cb9796f0f815ad4646eeecf58769", "MIT", "2026 Tamer Barış Ekin", "Chilkey Slice75 HE"),
    ("Cool 68 Open Driver", "fernandoorteganu-glitch/Cool-68-open-driver--EN", "8f5ab198f3848b97526214c508d5a8731ff419e4", "MIT", "2026 COOL 68 Open Driver App contributors", "Dareu COOL 68"),
    ("Rangoli", "rnayabed/rangoli", "503cdc3b5c630d56b14d7f18533f57e39583a7db", "GPL-3.0-or-later", "2023 Debayan Sutradhar (rnayabed)", "Royal Kludge keyboards"),
    ("Kludge Knight", "vinc3m1/kludgeknight", "443243ef73280a853962b88b88fee779ec579c8d", "GPL-3.0-or-later", "2025 Vince Mi (vinc3m1)", "Royal Kludge keyboards"),
    ("K609 Keyboard Control", "HypestHyper/k609-keyboard-control", "c1eafbef7287cdfab8385087f9660ca7e133dabb", "MIT", "2026 HypestHyper", "Redragon Horus K609"),
    ("redragon-k617", "yourpwnguy/redragon-k617", "12a71c7a8f8b6a71894d1c7acc4238708d883735", "MIT", "2026 redragon-k617 contributors", "Redragon K617 Fizz"),
    ("f108-pro", "parsiya/f108-pro", "f7782b02e254490d9c4ae063a8c27cae38be226f", "MIT", "2026 Parsia Hakimian", "AULA F108 Pro"),
    ("GX87 Studio", "zerom-code/gx87-studio", "8af87bf0b24d3505a2c0745b772ca858f23a0a59", "MIT", "2026 Roman (GX87 Studio)", "MCHOSE GX87"),
    ("mchose-hub-rs", "sinkclose/mchose-hub-rs", "8c7746a245df8c19e55887f2d36d8631a553577b", "MIT", "2026 sinkclose", "MCHOSE G75 Pro"),
    ("mchose-linux", "aipno/mchose-linux", "6711102e7ef0ffa5784e4d563a247228f98af591", "MIT", "2026 aipno", "MCHOSE K99 V2"),
    ("sharkfin", "dniminenn/sharkfin", "c87c4a07356591c0cfeb6cba992e0aa9d3aeeace", "GPL-3.0-or-later", "2026 JR Lanteigne", "ROYUAN keyboards: protocol, identifiers, features and key order"),
    ("ATK-Pulse", "liaman-li/ATK-Pulse", "e1e28675356ad1f86c6e2f2b7a508b9b7070ccff", "GPL-3.0-or-later", "2026 liaman-li", "ATK and VXE mice: identifiers and names"),
    ("PulsarBattery", "darthsoup/PulsarBattery", "febbbe91aa30eac09b3186895ac993348f8aa5df", "MIT", "2025 darthsoup", "Pulsar mice with a Compx receiver: models and sensors"),
    ("dareu-hub", "shum-elli/dareu-hub", "97323ba155cd5b37fab1f0deaae61930e73d9bce", "MIT", "2026 shum-elli", "DAREU mice: models, receivers and settings"),
    ("dareu-control", "JGSphaela/dareu-control", "3bbccf8b33c230ab8812eadb474b7aa89d3242c5", "MIT", "2026 Sphaela", "DAREU mice: memory of the models with a PAW3395 sensor"),
    ("Hubless", "Ynnad242/hubless", "b716f073312592d45dd7512eaeb1b9fa78bfac45", "MIT", "2026 The Hubless contributors", "Wooting keyboard protocol and WLmouse Ying"),
    ("ArduinoHidForWindows", "microsoft/ArduinoHidForWindows", "deb7e5e20d96bab5571ee2629d634375002f5513", "MIT", "Microsoft Corporation", "Lights of the devices that follow the HID LampArray standard"),
    ("pulsar-mouse-linux", "packerlschupfer/pulsar-mouse-linux", "7c7198d4b419eddbb7fef17ce00a9910d9a4998a", "MIT", "2026 Packerlschupfer", "Pulsar mice"),
    ("python-pulsar-mouse-tool", "andrewrabert/python-pulsar-mouse-tool", "587f3a996a32aaea0f40e671756808f2f37e7fe2", "MIT", "2026 Andrew Rabert", "Pulsar mice"),
    ("lamzu-cfg", "LeadSun/lamzu-cfg", "51c087919f731d55ef593b8006030b8aecc97676", "MIT OR Apache-2.0", "2024 Contributors of Project lamzu-cfg", "Lamzu mice"),
    ("madr", "dkbednarczyk/madr", "aafa864956e4f7df5cef621d18d6b38262d62608", "Apache-2.0", "2026 Damian Bednarczyk", "VXE MAD R mice"),
    ("atkctl", "cobanov/atkctl", "1755d85106630cacc2f6c77a843b5819c4e07c37", "MIT", "2026 Mert Cobanov", "ATK and VXE mice"),
    ("shark-deck", "alexandrewillame/shark-deck", "4a71c51d43438312b8b6de97b40891db346e0b09", "GPL-3.0-or-later", "2026 Alexandre Willame", "Attack Shark mice"),
    ("cheddar", "Wachitugo/cheddar", "82391fc45ea50d9e470e22cbfd037376c61e25b6", "MIT", "2026 Wachitugo", "Mouse battery for several brands"),
    ("hidtune", "evoziosk/hidtune", "5576a8bd8c014682a3660e71e1d5a6bb44327e54", "GPL-3.0-or-later", "2026 evoziosk", "ATK mice"),
    ("OpenLinkHub", "jurkovic-nikola/OpenLinkHub", "4bf0a064de6a4540d3480e85c2b7d1e39951d601", "GPL-3.0-only", "2023-2026 Nikola Jurkovic", "Corsair mice, also the ones before Bragi, Bragi keyboards and headsets"),
    ("whisker", "Emlynix/whisker", "2792aa9106586eccd7d84df5f4dc5949f4e571d8", "GPL-3.0-or-later", "2026 Emlynix s.r.o.", "Corsair, ATK and VGN mice"),
    ("lamzu-hub-linux", "ak4duy/lamzu-hub-linux", "f0755ac69d9da238db5cce4b654fd9477c2a1eb4", "MIT", "2026 Aka Duy", "Lamzu mice"),
    ("BeastHub", "man1akmn/BeastHub", "b366ffbe3a28e2715b9f77c41999863f18ad131d", "MIT", "2026 Beast Hub contributors", "WLmouse mice"),
    ("softwares", "joaquimoiio/softwares", "08bfffda46d7d10263c6e0d7393fd46a797072a2", "MIT", "2026 joaquimoiio", "WLmouse mice"),
    ("mchose-linux", "alexfrih/mchose-linux", "9d6ee2034274c0233801974e2395352674749746", "MIT", "2026 Alexandre Frih", "MCHOSE mice"),
    ("openl7", "STRIKERnz/OpenL7", "9093984df80a48a82cc6a45cbc03628ceb15d7dc", "MIT", "2026 Strikernz", "MCHOSE L7 Pro"),
    ("G-Helper", "seerge/g-helper", "ddece35f5cb3b19b46ad88db1e06d3db036f511f", "GPL-3.0-only", "2023-2026 seerge and contributors", "ASUS ROG and TUF mice: battery, power, sensor settings, stage colors and the Omni receiver; ASUS ROG headsets"),
    ("openmhub", "brayanspagnol/OpenMHub", "537db3da4e83f07447b684e4cf657f83d4d18a17", "MIT", "2026 Brayan Spagnol", "MCHOSE A5 V3, G3 V2 and A7e, headsets and charging dock"),
    ("m-rusthub", "hadoooooouken/M-RustHub", "af046a5e94bd7a8bc1897c24fc2b1609f703a496", "MIT", "2026 hadoooooouken", "MCHOSE G3 V2 buttons"),
    ("h-mouse-config", "RicardoHipp/h-mouse-config", "f8adda7712154c43f2b394e66c0e97b5351d7b76", "MIT", "2026 Ricardo Hipp", "Lofree Hypace"),
    ("zowie-battery", "yleshchuk/zowie-battery", "611828d66bb082c973d089ee514a48094b69992e", "GPL-3.0-or-later", "2026 yleshchuk", "Zowie EC-CW battery"),
    ("shark-config-mac", "flaviotoribio/shark-config-mac", "f2463046cd37c3645b375a63af71e924f1dee001", "MIT", "2026 Flavio Toribio", "Attack Shark mice with a Beken chip"),
    ("attack-shark-r1-linux", "redyabigboss/attack-shark-r1-linux", "15182fa5f621e599f637cf8f1578556ac219f925", "MIT", "2026 Attack Shark R1 Linux client contributors", "Attack Shark R1: order of the buttons it stores"),
    ("attack-shark-x11-driver", "HarukaYamamoto0/attack-shark-x11-driver", "247eda6153bd517e953f7505a133d43f923fe32f", "MIT", "2026 HarukaYamamoto0", "Attack Shark mice: interface and light effects"),
    ("xm2we-linux", "okms/xm2we-linux", "69f10308258c0a0ef0efad988b81d7d75f4b6c9c", "MIT", "2026 Ole Kristian Mørch-Storstein", "Endgame Gear mice"),
    ("Tailless", "Gemmoxx/Tailless", "6556b898330149d2aa8d90db00aad9eac6167b2c", "MIT", "2026 Tailless contributors", "Endgame Gear mice"),
    ("libyolk", "sekkamoyou/libyolk", "c8f7e215fea8298ce162aa450da6c4934e8bebdd", "Apache-2.0", "2026 Inho Kim", "Endgame Gear mice"),
    ("Endgame Gear Web Configurator", "Janlhin/Endgame_Gear_Web_Configurator", "fa703f95637496441153157cd3445da4281df979", "GPL-3.0-or-later", "2026 Janlhin", "Endgame Gear mice"),
    ("Rapoo Linux", "pedro3z0/rapoo-software-linux", "e7fce5c76392592c0bd6437ecfcc782b83d40f2b", "MIT", "2026 pedro3z0", "Rapoo VT mice"),
    ("Rapoo Mouse Driver", "anyin233/rapoo-mouse-driver", "c9cc1fc10468716811007e706d739c59b810a152", "MIT", "2026 anyin233", "Rapoo VT mice"),
    ("open-ahub", "hschraep/open-ahub", "ea7900f51cd72e5e22b5d8bbe43e1bea5a6cf615", "GPL-3.0-only", "2026 zizyfuzz", "Rapoo VT3 Gen 2 mice"),
    ("mouse-hub", "ShuiJu/All-in-One-Mouse-Driver", "684c6d02a1b67d95a5032fad71bc8023d843bcfe", "GPL-3.0-only", "2026 ShuiJu", "Rapoo VT3s and VT2 RT mice"),
    ("Aulaar", "shDavlatbek/aulaar", "564ad4e8ac18fd79427c65a040eae4e947f39c29", "GPL-2.0-or-later", "2026 Davlatbek", "AULA V9 and X9 mice"),
    ("AULA Toolkit", "livvaa/AulaToolkit", "46229af6c8aa645fd89e1553a2c5eff4538c3090", "GPL-3.0-or-later", "2026 Livvaa", "AULA SC900 Pro and SC390 mice"),
    ("MX8.2ctl", "justfaked/MX8.2ctl", "f2eb005ce6f86fd1c853dc376c8308fa4509ebe5", "GPL-3.0-or-later", "2026 justfaked", "CHERRY keyboards that can be read"),
    ("cherryctl", "0n113/cherry-utility-linux", "4c6cd683bee172bd08336022acade8e17c9ce48b", "MIT", "2026 0n113", "CHERRY keyboards and mice"),
    ("VGN Tools", "D4n13l3k00/vgn-tools", "24463b6638bc21b1adaaf9e7f2b93736bb00d4ef", "MIT", "2026 Daniel", "VGN Dragonfly mice"),
    ("open-inphic-driver", "BruceZhang1993/open-inphic-driver", "dc623ef94fb6682528c235d6588d9499bfa49669", "MIT", "2026 Open INPHIC contributors", "INPHIC mice"),
    ("linux-havit-mouse-software", "GabrielG71/linux-havit-mouse-software", "21484eb5dc9f492852a6fa311612cefe7f55a850", "GPL-3.0-or-later", "2026 Gabriel Gonçalves", "Havit Houyi mice"),
    ("Dragon Driver", "vibudh007/dragon-driver", "3872e383b342a06984220e78f2d4a4715de2f945", "GPL-3.0-only", "2026 vibudh007", "Redragon K617M Fizz and other keyboards with Witmod's program"),
    ("redragon-mouse-linux", "sekhnat/redragon-mouse-linux", "82f36d73da84cf7e61268dda4c68aa5c35186b64", "MIT", "2026 redragon-gui contributors", "Redragon M721 Pro"),
    ("RoccatMouse", "MooseGooseBot/RoccatMouse", "b5fa27851566ef0e077442fce2a2d87642a6dba3", "MIT", "2026 Randolf Hellmann", "ROCCAT Tyon"),
    ("quackctl", "scottweston/quackctl", "47aafd7bbfdad734c3b664cc99c4f767f0ecb209", "MIT", "2026 Scott Weston", "Ducky OK-HE-75 keyboard"),
    ("GloryMouseUnlock", "TheAntVenom/GloryMouseUnlock", "72f1ebe9cfdf7f420e1f0d3b6ac548956d4688e9", "GPL-3.0-only", "2026 AntVenom", "Glorious Model O2 Mini mice"),
    ("incott-mouse-driver", "magnum-qin/incott-mouse-driver", "327772d12b8216e5ac3f2db5361b78797207a7aa", "MIT", "2026 HeHaoren and contributors, 2026 magnum-qin", "Incott mice"),
    ("incott-mouse-tui", "mastergap/incott-mouse-tui", "ac6a9be7d197cd0659039e08eb7e46081a8a36d9", "MIT", "2026 Mastergap", "Incott mice"),
    ("open-rk-mg5-web", "blzkz/open-rk-mg5-web", "8b765f9a0e873814596828b8e21dccb716a35f9c", "GPL-3.0-or-later", "2026 open-rk-mg5-web contributors", "Royal Kludge mice"),
    ("8bitdo-kbd-mapper", "goncalor/8bitdo-kbd-mapper", "3f25b5b3d683e1949a2459dc75543cdb7364ec23", "GPL-3.0-only", "2024-2026 Gonçalo Ribeiro", "Keys of the 8BitDo Retro keyboards"),
    ("8bitdo-ultimate2-linux", "MiguelSanzBr/8bitdo-ultimate2-linux", "8d3944e7138a2d58eaf9205946fb149b1ccd172f", "MIT", "2026 Miguel Sanz", "8BitDo Ultimate 2 Wireless"),
    ("Wolverine Tool", "Dorennor/VR.WolverineTool", "0ff35a768e8f8db4f99dbd35b0cd3a75c57f9d73", "Apache-2.0", "2026 Dorennor", "Razer Wolverine V3 Pro"),
    ("wolverine-ctl", "ShawnMcCool/wolverine-ctl", "97fc186605625a81246b618964bc594ba43598ae", "MIT", "2026 Shawn McCool", "Razer Wolverine V3 Pro 8K PC"),
    ("hyprdeck-razer", "mikkeyboi/hyprdeck-razer", "01eadd6729d1cd9eb6eac81684f90e81f9ac18db", "MIT", "2026 mikkeyboi", "Razer Wolverine V4 Pro"),
    ("Deadband", "broroeror/deadband", "0b374c21a7b0dfcc4b33a97141fbac4e97716157", "MIT", "2026 broroeror", "GameSir G7 Pro 8K PC, Tarantula Pro 8K, Nova 2 Lite and Super Nova"),
    ("gamesir-cyclone2-linux", "MiguelSanzBr/gamesir-cyclone2-linux", "24da19371d931d4b74ee6144524e7b442b63c12a", "MIT", "2026 Miguel Sanz", "GameSir Cyclone 2"),
    ("supernova-ctl", "Gbur79/supernova-ctl", "4d1bf8ecccb89e2ecc44a61e62539655b91c8fe2", "MIT", "2026 supernova-ctl contributors", "GameSir Super Nova"),
    ("FlyPad", "herigson/flypad", "f7cd9814d5ec113817699d6d9a6533e228f8cebb", "GPL-3.0-or-later", "2026 herigson", "Flydigi Apex 5"),
    ("vader-linux", "SwatejPatil/vader-linux", "8ad9cc4fc5614a671b7abfad05924e3153dcec83", "MIT", "2026 Swatej Patil", "Flydigi Vader 5 Pro"),
    ("FlyHub", "PHONE1X/flyhub", "95138f6e78646d7418a8107f3b55bdf1f023b4ca", "MIT", "2026 FlyHub contributors", "Flydigi Vader 5 Pro"),
    ("PadTune", "deddroid/padtune", "ddd3c5b24f9b07b95efbac24a5f685bf86de44b2", "MIT", "2026 deddroid", "BIGBIG WON Rainbow 2 Pro"),
    ("EasySMX D10 Studio", "davidvergara09/easysmx-d10-studio", "d73b995ed5df6f20b7386c2e126820df93d99a4d", "MIT", "2026 EasySMX D10 Studio Contributors", "EasySMX D10"),
    ("dualsense-tester", "daidr/dualsense-tester", "5bc7ecee9f9bd09c7a562b5f0f2cbc0c35c710f9", "MIT", "2023 Xuezhou Dai (daidr)", "Sony DualSense Edge"),
    ("DualSense Edge Profile Web Application", "steffalon/dualsense-edge-profile-web-application", "3b9244d5ca0e7caf333a1f1da573ddb9e591b3b0", "MIT", "2023 steffalon", "Sony DualSense Edge"),
    ("mousectl", "D3m0nZOnFire/mousectl", "8a8ddd7721d46405ed17e84849b92054a2eb4191", "MIT", "2026 D3m0nZOnFire", "Rapoo and Pulsar mice"),
    ("ninjutso-rs", "Turducken1984/ninjutso-rs", "ac5240859ddd70fb9012b0ab6e70cb1eb5a4e0ae", "GPL-3.0-or-later", "2026 Turducken1984", "Ninjutso mice"),
    ("proto-finalmouse", "opendevicedriver/proto-finalmouse", "f2d901d58429c8e422cd830371083ae3bc623ab7", "MIT", "2026 The odd authors", "Finalmouse mice"),
    ("FinalmousePollingRateSwitcher", "xBambooz/FinalmousePollingRateSwitcher", "2d9851dca01c85ddfa401193a48d7fe9f0a277fa", "MIT", "2026 xBambooz", "Finalmouse mice"),
    ("vaxee-autoswitch", "ShuiJu/vaxee-autoswitch", "20f9b80450b1649e85f5ec78d5a601016adc0359", "GPL-3.0-only", "2026 ShuiJu", "VAXEE mice"),
    ("mousebatt", "ryanlewis/mousebatt", "8e93fa0c34e58cc673d6c8f2f4d0c0651fa0d6a1", "MIT", "2026 Ryan Lewis", "Mouse battery"),
    ("glorious-gui", "Ard3ny/glorious-gui", "69af052f1ba73d8f1552743024952d91281d5701", "MIT", "2026 Filip Zverec, 2023 Ola Næss Kaldestad", "Glorious wireless mice"),
    ("tailglow", "CyberJody/tailglow", "d534a9a0c636b1c935c5f2af20927b27305e63b6", "GPL-3.0-or-later", "2026 CyberJody", "Keychron M1 mice"),
    ("squeak", "Stoica-Mihai/squeak", "ce5369eadb9b51a7c81bad91184817b61142e62a", "MIT", "2026 MeNotSanta", "Keychron 8K mice"),
    ("omarchy-keychron-mouse", "danielmrdev/omarchy-keychron-mouse", "2b10760b4b066163a7e2bdecb8b5e3059b2ecf5e", "MIT", "2026 Daniel", "Keychron 8K mice"),
    ("hyperlight-tray", "fayewave/hyperlight-tray", "8be5b2a50c1120d3fea1c723804353fb9b5806f0", "MIT", "2026 Hyperlight Tray contributors", "Hitscan Hyperlight mice"),
    ("ardor-mouse", "VitaminDB/ardor-mouse", "b653236a65794243944e2398729e3b34662dbdc9", "MIT", "2026 Alexeyev Vitaly", "Ardor Gaming mice"),
    ("aj199-control", "K-X-L-U/aj199-control", "6ebfcac5b261a62948f878402ceda6665d481ab4", "MIT", "2026 AJ199 Driver Contributors", "AJAZZ AJ199 mice"),
    ("opendragon", "pyeom/opendragon", "09284396a9820255d1ead8b19ae176cb44441f6c", "MIT", "2026 Felipe Rojas Saavedra", "Redragon M916 Pro and M901P-KS mice"),
    ("open-m711pro", "mateusands/open-m711pro", "5bd80380a97b735c54fb216fe70dabb33cd8cf69", "GPL-3.0-only", "2026 Mateus Andrade", "Redragon M711 Pro mice"),
    ("omarchy-atk-a9", "Acid-hastam/omarchy-atk-a9", "a04af6d460ead003fa35a0dbafe658678f3063c3", "MIT", "2026 Acid-hastam", "ATK mice and shared Compx receivers"),
    ("ajazz-linux", "a32fred/ajazz-linux", "12f9fc94524aacc976b9fedfb505d55c4529e531", "MIT", "2026 Vela contributors", "AJAZZ AJ199 mice and macros in Compx memory"),
    ("FantechXD3v3Linux", "Reinazhard/FantechXD3v3Linux", "c0e5e8574e1f9429056314cf7569940c16d7843a", "GPL-3.0-or-later", "2026 Reinazhard", "Fantech Helios II mice"),
    ("libatk-rs", "cyberphantom52/libatk-rs", "4177f2dc913a5625ca9683a2928f759ddc40c686", "GPL-3.0-only", "2025-2026 cyberphantom52", "Memory layout of VXE and ATK mice"),
    ("MyATxMouseControl", "666mille/MyATxMouseControl", "5685db6a37e94837dd55a95329b94b953a2634a0", "MIT", "2026 Holger Milz", "ATK X1 Ultimate mice"),
    ("haste-control", "okms/haste-control", "c5dc048b019a4e83fb9ea2186ed8a980210a10c6", "MIT", "2026 Ole Kristian Mørch-Storstein", "HyperX Pulsefire Haste Wireless mouse"),
    ("ngenuity-linux-cli", "PMarinov1994/ngenuity-linux-cli", "bc35dc4edfebc2ddf877d0acb4d967b68345f272", "MIT", "2026 Plamen Marinov", "HyperX Pulsefire Haste 2 Wireless mouse"),
    ("konectl", "Bl4ckspell7/konectl", "4d68e19ef48db77e2f1945e15267c9bd38023079", "GPL-3.0-or-later", "2026 Bl4ckspell7", "ROCCAT Kone Pro Air mouse"),
    ("roccat-mouse", "sgrsm/roccat-mouse", "cc9446bd0ee80649379249251c16c57db8c39183", "MIT", "2026 Sergey Gerasimov", "ROCCAT Kone AIMO mouse"),
    ("Kone-AIMO-Config", "Valencia33/Kone-AIMO-Config", "f98e579757498e7fd1068c4ac90c956e45a6de32", "MIT", "2026 Miguel Valencia", "ROCCAT Kone AIMO Remastered mouse"),
    ("kone-xp-configurator-macos", "Nimmxv/kone-xp-configurator-macos", "6d6e79818a182fd51c963d35e594e9ba2bd1384e", "MIT", "2026 Kone XP Configurator contributors", "Buttons of the ROCCAT Kone XP"),
    ("Piper", "libratbag/piper", "dfc32be18ffa392b269ab42d472562c7e3606f2f", "GPL-2.0-or-later", "2017-2026 the Piper contributors", "Place of the buttons of Glorious, ROCCAT, Logitech, SteelSeries, Mars Gaming and T-Dagger mice"),
    ("dartctl", "meitetu/dartctl", "7f4d0d7966e30e2f2288c381c9eef2a28e713359", "MIT", "2026 meitetu", "HyperX Pulsefire Dart mouse"),
    ("PlasmaNGenuity", "radoslavchobanov/PlasmaNGenuity", "706bb1a09b240b3b882171f8c20a15e2426dbd25", "MIT", "2025 Radoslav Chobanov", "Button functions of the HyperX Pulsefire Dart"),
    ("pulsefire-saga-pro-control", "Alexandru-Botez/pulsefire-saga-pro-control", "0bc22c24d61effee9bc7a405806c8e9fc15e5fab", "MIT", "2026 alex", "HyperX Pulsefire Saga Pro mouse"),
    ("hyperx-saga-control", "notwaterbtl/hyperx-saga-control", "52092549a86ec253190da85066d7725bc1245933", "MIT", "2026 HyperX Saga Control contributors", "Rates of the HyperX Pulsefire Saga Pro"),
    ("haste2-control", "setLore/haste2-control", "211d2903f0d1fcf7ad6a6609e34ce786255d9fbb", "MIT", "2026 haste2-control contributors", "Saved profile of the HyperX Pulsefire Haste 2 Wireless"),
    ("Razer-BSK-V3-X-HS-on-Mac", "AaronKhoolb/Razer-BSK-V3-X-HS-on-Mac", "60dbdfef2cf3f6f8fb19bc9bc51e5186daedffef", "MIT", "2026 Aaron Khoo", "Button functions of Razer mice"),
    ("rz3", "cemozkeser/rz3", "0d5ef35c30b68511a19b38b5d1b988039e28e13c", "MIT", "2026 Rz3 contributors", "Button functions of Razer mice, read in pages; onboard profiles, wheel levels and brightness on battery"),
    ("freenapse", "TRAAACER/Freenapse-DeathAdder-V4-Pro", "995904a9cbc46f6d8f01a9723c5466b95cd47b50", "MIT", "2026 MatthewSaintbull", "Lift-off distance and sensor rotation of Razer mice, receiver of the DeathAdder V4 Pro"),
    ("basilisk-v4-pro-macos", "DhanwanthParameswar/basilisk-v4-pro-macos", "13df8af36acb4bec20387f0f74f2d2b9a9c17ed9", "MIT", "2026 DhanwanthParameswar", "Razer Basilisk V4 Pro"),
    ("OpenRazer pull request 2904", "edualb/openrazer", "9c82905504187bf0a475157e44fabe14dc26fce9", "GPL-2.0-or-later", "2026 edualb", "Razer Naga V3 Pro"),
    ("OpenRazer pull request 2959", "DIRT8IKE/openrazer", "d9bdbf495a64e6194446ebfe1a6c77342a86b447", "GPL-2.0-or-later", "2026 DIRT8IKE", "Razer Basilisk V4 HyperSpeed"),
    ("libratbag pull request 1900", "fawaz7/libratbag", "d35a888b539817b806886b9f526a40a9a39d62a3", "MIT", "2026 Fawaz Alghzawi", "Mionix Castor"),
    ("castty", "fawaz7/castty", "ac124364ab8deb0293a630cf1c4befc93aa20bad", "GPL-3.0-only", "2026 Fawaz Alghzawi", "What each byte of the Mionix Castor does"),
    ("libratbag pull request 1901", "shitamo/libratbag", "9d6781264966354754a054a9769cdfcadccd0a5e", "MIT", "2026 The libratbag contributors", "Microsoft Pro IntelliMouse"),
    ("libratbag pull request 1902", "Dkroka94/libratbag", "69aff2b311709ff14fc29e8b677488bbd9caffd9", "MIT", "2026 Dkroka94", "Cougar Dualblader"),
    ("libratbag pull request 1904", "LuckSide/libratbag", "d171cc196c7365dd0050b46ee15f6ce25ab35eb7", "MIT", "2026 LuckSide", "Delux M800"),
    ("Pro IntelliMouse Control Panel", "madsl/Pro-IntelliMouse-Control-Panel", "b54424bb2042f7eb9493e2b3a2fa306236f2b40b", "MIT", "2022 Kim Visscher", "Microsoft Classic and Pro IntelliMouse"),
    ("intellimouse", "xlanor/intellimouse", "38640dd4c4b53de2b2a7039a9115473eb28a85d4", "MIT", "2023 Jing Kai Tan", "Buttons of the Microsoft Pro IntelliMouse"),
    ("OpenRazer pull request 2962", "opdude/openrazer", "0f267ea86b7cc2652a82d49c96c1044729dd55f9", "GPL-2.0-or-later", "2026 opdude", "Macros in the memory of Razer mice"),
    ("OpenRazer pull request 2956", "opdude/openrazer", "095b3d883e11f1fa1a478e7e430874a6474b7a07", "GPL-2.0-or-later", "2026 opdude", "Wheel feels of the Razer Naga V2 Pro"),
    ("OpenRazer pull request 2791", "zacharygriffee/openrazer", "9fab7de5e2fc8b82baea9aa10fbc92e4a1f5b02d", "GPL-2.0-or-later", "2026 zacharygriffee", "Razer Naga Classic Edition"),
    ("OpenRazer pull request 2839", "MonetenBube/openrazer", "ef50376f5bb2d673082953b36201ce93f06ffc73", "GPL-2.0-or-later", "2026 MonetenBube", "Sleep and low battery warning of the Razer Orochi V2"),
    ("OpenRazer pull request 2700", "heisenman/openrazer", "863fad42164a15b768d3ee32cd3a7aee0a97f4d3", "GPL-2.0-or-later", "2026 heisenman", "Razer BlackWidow V4 Low-profile HyperSpeed"),
    ("OpenRazer pull request 2941", "rdm4p5znd2-ai/openrazer", "c140a7e89b0f19ab68a2c7872e83ff8a1c3042a3", "GPL-2.0-or-later", "2026 rdm4p5znd2-ai", "Razer BlackWidow V4 Pro 75%"),
    ("OpenRazer pull request 2888", "iacoviola/openrazer", "0091debab37f9a25474585dc70931f0c1263aec5", "GPL-2.0-or-later", "2026 iacoviola", "Razer Pro Type Ultra"),
    ("OpenRazer pull request 2949", "TheGreatOilPainter/openrazer", "617e8efdbd6826e1ef2dc1dccf8efd7062b66e5b", "GPL-2.0-or-later", "2026 TheGreatOilPainter", "Razer Pro Type Ergo"),
    ("OpenRazer pull request 2980", "Entharia/openrazer", "b2c16037f00afdf42ccf08d7803522d60e934e5b", "GPL-2.0-or-later", "2026 Entharia", "Razer Tartarus V2 Pro"),
    ("OpenRazer pull request 2511", "openrazer/openrazer", "e092c639d396827404a1237ef84a61111563c851", "GPL-2.0-or-later", "2025 Luca Weiss", "Razer Ouroboros without the cable"),
    ("roccat-tools", "neo091977/roccat-tools", "2b1a7d2649506668cbd1e09411142b3a11035778", "GPL-2.0-or-later", "2010-2019 Stefan Achatz", "ROCCAT mice and keyboards from 2010 to 2017"),
    ("G-Lite", "csmarvz/g-lite", "a31c1b6452201f90e3f821d240a83fd43f72eb77", "MIT", "2026 Henry Seng", "Key assignments kept in Logitech keyboards and times of their lights, and registers of the older mice"),
    ("OpenSnek", "gh123man/OpenSnek", "9fc182bc7f5953020f9377523cdb5b2385e5149e", "Apache-2.0", "2026 Brian Floersch and contributors", "Buttons and factory functions of the Razer Naga mice, Naga V3 Pro and Basilisk V4 HyperSpeed"),
    ("razerqdhid", "geezmolycos/razerqdhid", "4363a8836ab970c712fa8f2a9dd530a7e7bc5011", "MIT", "2024 geezmolycos", "Macros in the memory of Razer mice and lift-off distance of the Basilisk V3"),
    ("razerqdhid for the Basilisk V3 35K", "addy419/razerqdhid", "3247bc16c71a9ae947550191a4018191680b843c", "MIT", "2024 geezmolycos", "Speed that switches the wheel mode of the Razer Basilisk V3 35K"),
    ("RazerMac", "karan-128/RazerMac", "2d1da1b13e1625c6df3861c34e5f98529cd79fc1", "MIT", "2026 RazerMac contributors", "Lift-off distance of the Razer Basilisk V3"),
    ("NagaLite", "LanccBy2016/NagaLite", "9e131534ef79a96bb8d2618a52038d778383d745", "MIT", "2026 Lancc", "Macros in the memory of the Razer Naga Pro"),
    ("PeriHub", "hex-dump/perihub", "acb593350ca2572d4705c353ff3e689153af1e95", "MIT", "2026 lamasniper7654", "Logitech keyboards: key colors through 0x8080; Corsair mice before Bragi and Sabre v2 Pro"),
    ("rivalcfg pull request 294", "alexandru-g/rivalcfg", "27fce3cb2dfb8accf513b03d5566081766c350f0", "WTFPL", "2026 alexandru-g", "SteelSeries Rival Pro"),
    ("rivalcfg", "flozz/rivalcfg", "189ff05f4022d58b9bac5cf388ad4a4b4892fc7f", "WTFPL", "Fabien LOISON and contributors", "SteelSeries mice: DPI, rate, lights, sleep, buttons and where they are"),
    ("ssmouse", "ViktorPetrov0605/ssmouse", "c515a307ac26e309672bd1be02a3a7ad397653f8", "MIT", "2026 Viktor Petrov", "SteelSeries Rival 3 Wireless"),
    ("fieldmouse", "dsk1ra/fieldmouse", "afeff0b236c118af4303bacc65b2d63776efaf0e", "MIT", "2026 dsk1ra", "SteelSeries Rival 3 Wireless: buttons, wheel and power options"),
    ("ratcommander-linux", "galdorork/ratcommander-linux", "2879347435dcfd16ffa63a37002afc7d0a9fc9b3", "GPL-3.0-or-later", "2026 galdorork", "Buttons, DPI and rate of the SteelSeries Aerox 9 Wireless"),
    ("Synapse for Linux", "bbesli/Synapse-for-Linux", "89fac49edb0a9086f941e5d5107453e1b7e3f127", "MIT", "2026 Burak Beşli and Synapse for Linux contributors", "Razer BlackShark V2 HyperSpeed"),
    ("peridot", "LousySniper/peridot", "67fe8a5729fade7e95a1100ef51ef9bca1bcd248", "GPL-3.0-or-later", "2026 LousySniper", "Razer BlackShark V3 and V3 Pro"),
    ("jbl-quantum-engine-linux", "umarabdullah23/jbl-quantum-engine-linux", "7230a6c8170efa51143ae1c2969137b03058d6c2", "MIT", "2026 umarabdullah23", "JBL Quantum 810"),
    ("headset-extension-linux", "eternalthiago/headset-extension-linux", "9f1a8ce44243c15afd57ae7ada286a83d78cbe76", "MIT", "2026 eternalthiago-netizen", "JBL Quantum 810: confirmation of changes"),
    ("Turtle-Audio-Hub", "Mysterion0713/Turtle-Audio-Hub", "a6c5d1223f7e1089d65359e54089669b71c64fec", "MIT", "2026 Mysterion0713", "Turtle Beach Stealth 600 Gen 2 USB"),
    ("tb-heal", "richard523/tb-heal", "b2493a2e7e486ab770f0dc6333e7a9b98f2c7741", "MIT", "2026 richard523", "Turtle Beach Stealth 700 Gen 3"),
    ("stealthbar", "Ronll/stealthbar", "03f99ef0d9e8fa848b3757a86a661849d3a052a2", "MIT", "2026 Ronll", "Turtle Beach Stealth Pro II"),
    ("swarm2linux", "tbt9czsdd4-droid/swarm2linux", "326abd964d7028bd345ae0c5dc4daa16153670fd", "MIT", "2026 The swarm2linux contributors", "Turtle Beach Stealth Pro II"),
    ("MC7 Studio", "dev-zetta/mc7_studio", "e6ec878df22173e702a811436f25a3961e0d2d25", "GPL-3.0-or-later", "2026 dev-zetta", "Turtle Beach Command Series MC7"),
    ("g3mpro-macos", "BoBppy/g3mpro-macos", "6271ac2bfc482168d88e95480a8bcc5c05a16ff5", "MIT", "2026 BoBppy", "HECATE G3M Pro"),
    ("darmoshark-m3-configurator", "Barba2k2/darmoshark-m3-configurator", "9f098163a9ef8c6bc68b99bc902c305330fee17e", "MIT", "2026 Lorenzo", "Darmoshark M3"),
    ("rat8-leds", "epheo/rat8-leds", "cd1b22f926f1f468aed9f29773d762765631b5fe", "Apache-2.0", "2026 epheo", "Mad Catz R.A.T. 8+"),
    ("RiasDelta", "mstfemre/riasdelta", "5f9111dfe1d3e7d8b856be34ecaadf8720d5c64a", "MIT", "2026 mstfemre", "ASUS ROG Delta S Wireless"),
    ("QuadCast2-brightness", "SunstriderEx/QuadCast2-brightness", "fcde180366e7fd5db09a273d6667aea386e2d24a", "MIT", "2025 SunstriderEx", "HyperX QuadCast 2"),
    ("yeti-gx-linux", "hicham-bouchikhi/yeti-gx-linux", "1e2e8d6e8a8a6bfeaadebeaad390cbb4fad2294b", "MIT", "2026 Hicham Bouchikhi", "Logitech Yeti microphones"),
    ("MyJBxHeadsetControl", "666mille/MyJBxHeadsetControl", "312b57b7bf13c15725b21e3e344553499f97cea8", "MIT", "2026 Holger Milz", "JBL Quantum 950"),
    ("astro-mixamp", "Some1sm/astro-mixamp", "730a3920f80cb1ba9b74914d3fd4b18c76a834f5", "GPL-3.0-or-later", "2026 Some1sm", "ASTRO MixAmp Pro TR"),
    ("periferi", "csfh/periferi", "d3a77afe0e2901c96a9b0050a12a734330b03676", "MIT", "2026 Christoffer Hallas", "Razer Seiren V3 Chroma"),
    ("seiren-control", "TheSiriuss/seiren-control", "6380332e2fd096d945dc9b091764c6d483a9853c", "MIT", "2026 Nikita Miroshnichenko", "Razer Seiren V3 Chroma: reading and color while muted"),
    ("HS80_Control", "ST1CKEL/HS80_Control", "7164ead8fee4175f911589d83920daec78eb1254", "GPL-3.0-or-later", "2026 ST1CKEL", "Corsair HS80 RGB Wireless identifiers"),
    ("g604-configurator", "frenchieb/g604-configurator", "1b8462ff87380b684785f5ee89ed99ebc50c448a", "MIT", "2026 The G604 configurator authors", "Repeating macros in Logitech mouse memory"),
    ("aj179-linux", "Rockeyxx/aj179-linux", "084b23349ed69993824bba30c26598d704fa5b8b", "MIT", "2026 Omar", "AJAZZ AJ179"),
    ("Ajazz-AJ159P-Linux", "Khabarovsk6000/Ajazz-AJ159P-Linux", "4f4a728502d7907154aebd85e670ebdf461471fd", "MIT", "2026 Khabarovsk6000", "AJAZZ AJ159"),
    ("OpenAjazz", "Leandro-74/OpenAjazz", "3a7a9a51a9041526647cf8410facc328896dcaa6", "MIT", "2026 Leandro A. Rodrigues", "AJAZZ AJ179 V2 Max"),
    ("MousePilot", "SoNdA11/MousePilot", "9eabb25f99aab4f7588179f01bd535ffefdabede", "MIT", "2026 paulo sergio", "Mice with a YJX chip"),
    ("Ajazz-AJ139V2MC-Linux-Driver", "Ripariav/Ajazz-AJ139V2MC-Linux-Driver", "ad1ad509941306c4c0b46093fff5556f95a4b053", "MIT", "2026 Ripariav", "AJAZZ AJ139 V2 MC"),
    ("fantech-mouse-control", "fhrrrzy/fantech-mouse-control", "927f153d4b413d4ecb286cd9f4b0342f8482901a", "MIT", "2026 Fhrrrzy", "Fantech Yari E WG14E"),
    ("mouse_m908", "dokutan/mouse_m908", "fd603a8408b09b51d1f9a3395a8115caa6a317a8", "GPL-3.0-or-later", "2026 dokutan", "Redragon M711, M719 and M908"),
    ("impactse-control", "DankFrappa/impactse-control", "205f8517c2756e7a180c217d99fef0b5a0b06797", "MIT", "2026 DankFrappa", "Redragon Impact SE"),
    ("hxflight", "lozymon/hxflight", "caeec2687b7040600b70cb8da2f7c4ad0c6a5cd3", "MIT", "2026 Kim Andre Furevikstrand", "HyperX Cloud Flight ids"),
    ("Linux Arctis Manager", "elegos/Linux-Arctis-Manager", "1ccd4e47c2f4daf714c0dde88287c2b8b352070b", "GPL-3.0-only", "2022 Giacomo Furlan and contributors", "SteelSeries Arctis headsets: settings, how to read them and new models"),
    ("Arctis Sound Manager", "loteran/Arctis-Sound-Manager", "b77fe7e6400691efa0e9fc9bfa3cb2fe8f1d839d", "GPL-3.0-or-later", "2026 loteran", "SteelSeries Arctis GameBuds, Nova 4, Arctis 5, Arctis 9, GameDAC, and the equalizer of the Nova 7 Gen 2 and Nova Elite"),
    ("BaseDeck", "OverbuiltWorks/BaseDeck", "3bb409556dc916cbf18a9c6b629bc603f7daff47", "MIT", "2026 Overbuilt Works", "SteelSeries Arctis Nova Pro, Nova Elite and Nova 5: range of each command"),
    ("JBL Quantum 610 Linux", "thiagovespa/jblquantumonlinux", "740ea346c6db11d746501bb65d9b4e660b3b0ad6", "MIT", "2026 Thiago Vespa", "JBL Quantum 610"),
    ("omarchy-jbl-quantum", "Cluxnei/omarchy-jbl-quantum", "2dad8b135af744d97260f645a14b2cf52afa6ac9", "MIT", "2026 Cluxnei", "JBL Quantum 360"),
    ("jbl-quantum-battery", "Visner-org/jbl-quantum-battery", "55c3cfd58cb602fb6ebe569dbdf8087323ffa2ce", "GPL-3.0-or-later", "2026 Visner-org", "JBL Quantum 910"),
    ("blackshark-linux", "evyrx/blackshark-linux", "a5bb5649eb3d527a73248308d16769f7730015e7", "MIT", "2026 everyoneexe", "Razer BlackShark V3 X HyperSpeed (Xbox)"),
    ("BatTray", "MertBak/battray", "11dcb28360b7c079207ff226a045fcc45f3884a1", "MIT", "2026 MertBak", "Alienware AW920H, JBL Quantum 350 and 800, ASTRO A50 X, and where the JBL Quantum 360 and 910 answer"),
    ("HyperHeadset", "LennardKittner/HyperHeadset", "45757661fdd7bfcd53601f4ca347c5cf7b505a9d", "MIT", "2023 Lennard Kittner", "HyperX Cloud II Core Wireless, Cloud Stinger 2 Wireless and Cloud Flight S"),
    ("Battery Hub", "battery-hub/battery-hub", "b4062f7d57128b92d819fd7f989e29a7dbc31002", "MIT", "2026 Battery Hub contributors", "HyperX Cloud Flight 2 Wireless, the collections and report lengths of other HyperX headsets, and the battery of the Razer BlackShark V3 X HyperSpeed"),
    ("Barracuda Linux", "leag/razer-barracuda", "ba3c5371f784b861c185a615f5296f45dc0cac3a", "MIT", "2026 Barracuda Status contributors", "Razer Barracuda X (2022)"),
    ("razer-barracuda-x-linux", "AEmirhannn/razer-barracuda-x-linux", "d3914ee9718a00cf8fadb27567e866d0740a4f2f", "GPL-3.0-only", "2026 AEmirhannn", "Razer Barracuda X (2022): battery through its first receiver"),
    ("Scape Local", "S0LT4U/scape-local", "956ec07594e19642638bf7d14a03c88c887070ab", "MIT", "2026 S0LT4U", "Fractal Design Scape"),
    ("OpenMeet Web", "tannerharkin/openmeet-web", "b2833dece2fb43c775705657e285e03fe02a5ee8", "MIT", "2026 Tanner Harkin", "Shokz OpenMeet"),
    ("jblq-650-linux", "mniceas/jblq-650-linux", "db41fcb45bd57a4239a093763947bb27713900a9", "MIT", "2026 Matheus Nicéas", "JBL Quantum 650"),
    ("Cueless", "tothestars1/cueless", "50c4f40ba02ff32fdf7e54da7aaa0a0ef4a33f14", "MIT", "2026 tothestars1", "What the Corsair Virtuoso XT answers"),
    ("Ungenuity", "omarafifi-1/Ungenuity", "52264f3cc16f2b79f30d470a47a98b2ef444ed07", "GPL-3.0-only", "2026 omarafifi-1", "HyperX Cloud III, III Wireless, III S, II and Alpha"),
    ("Sidetone", "Just-Haze/sidetone", "a21b2627fefdedae3808efafc9b805384c600372", "MIT", "2026 Just-Haze", "HyperX Cloud III S and QuadCast 2"),
    ("Canal", "edisonthedev/canal", "1ef95763b57cf27905a25c8c5f50c7f014c76e76", "MIT", "2026 edisonthedev", "Razer BlackShark V2 Pro (2020)"),
    ("razer-headset-linux", "Godera3/razer-headset-linux", "a8f070d7967ecadfc2cbe285d08c16bc4f2dfb11", "MIT", "2026 Gabriel", "Razer Barracuda X Chroma"),
    ("OpenInzone", "stepan-anton/openinzone", "3839033584bb88acd4d92cd9c423828db64640b7", "GPL-3.0-only", "2026 stepan-anton and OpenInzone contributors", "Sony INZONE Buds"),
    ("INZONE settings", "slauzinho/inzone-settings", "3806a2a30fa3f6221e43a5978a8c1c28de7c1285", "MIT", "2026 teerryn", "Sony INZONE H9 II"),
    ("MV7+ dashboard", "jacoblbagent/mv7plus-dashboard", "764c29efa58f618e6a417594cca1da2f152897fe", "MIT", "2026 MV7+ Control contributors", "Shure MV7+"),
    ("astro-cc", "SyberHexen/astro-cc", "8e4f450cc5dbd90671bc9ab75bef385cbb8b1f3f", "GPL-3.0-or-later", "2026 Andrew Hexen", "Settings of the ASTRO A50 Gen 4"),
    ("FIFINE Lite", "Holorigg/fifine-lite", "e8ed1ed19d8e0a5b6e1d30465cf6efbc5634df76", "GPL-3.0-only", "2026 Holorigg", "FIFINE microphones"),
    ("HeadsetLink", "JOCKER3201/headsetlink", "360fbb80e5fd84eb9da0ae6acc36dfcd96ee7cc8", "MIT", "2026 HeadsetLink contributors", "Voice, equalizer and light times of the Logitech G522"),
    ("Contour", "Chronosauros/contour", "914359f22ed37434043f1d1e845be328d3f2594c", "Apache-2.0", "2026 Chronosaur", "USB adapters with an equalizer: commands, order, pauses and limits of each model"),
    ("devicePEQ", "jeromeof/devicePEQ", "f4630d2ef8a7218e850fb5a404b8c7fb91fbd289", "0BSD", "2024 Jerome O'Flaherty", "USB adapters with an equalizer: Walkplay and FiiO commands and filter coefficients"),
    ("glacier-eq", "Bukutsu/glacier-eq", "2554a3ec4bd4aa2ebcab967b4b7ce78bc23700e1", "GPL-3.0-only", "2026 Bukutsu", "USB adapters with an equalizer: Walkplay and FiiO commands"),
    ("Equalizer APO", "mirror/equalizerapo", "53d885f7f1a097b457e17a5206b7d60f647877a8", "GPL-2.0-or-later", "2012 Jonas Thedering", "Where it is installed, which devices use it and the response of its filters"),
    ("SDL", "libsdl-org/SDL", "f87f902c31bde67668a5d72f49e84dbe6d4d537e", "Zlib", "1997-2026 Sam Lantinga", "Names of game controllers, and the reports of those of Sony and Nintendo"),
    ("Linux", "torvalds/linux", "adc218676eef25575469234709c2d87185ca223a", "GPL-2.0-or-later", "Sony Interactive Entertainment, Daniel J. Ogorchock, David Herrmann and contributors", "Reports of the DualShock 4, the DualSense, the Switch controllers and the Wii Remote"),
    ("ViGEmClient", "nefarius/ViGEmClient", "b66d02d57e32cc8595369c53418b843e958649b4", "MIT", "2018 Benjamin Höglinger-Stelzer", "Orders of the ViGEmBus driver"),
    ("HidHide", "nefarius/HidHide", "5aba4b1bfda159f87f5e37bd48f72201616bf87a", "MIT", "2020 Eric Korff de Gidts, 2021-2024 Benjamin Höglinger-Stelzer", "Orders of the HidHide driver"),
    ("cameractrls", "soyersoyer/cameractrls", "6f388257ac21a0e91b143ad11cb2457036fa2c27", "LGPL-3.0-or-later", "2021-2026 Gergo Koteles and contributors", "Functions of the Razer Kiyo Pro, Logitech, Dell UltraSharp and AnkerWork C310 cameras"),
    ("insta360-link-control", "satishlokkoju/insta360_link_control", "c3d0d1218c25d5997b08e6bf4001180512e4730d", "MIT", "2026 Satish Lokkoju", "Insta360 Link: HDR, mirror, noise reduction and what must never be written"),
    ("link2ctl", "janszafranski/link2ctl", "715b8ed94dad39c6ba8ad7006bcea1dab3519e4f", "MIT", "2026 Jan Szafranski", "Framing modes of the Insta360 Link"),
    ("obsbot-control", "Domatix/obsbot-control", "ee8266990e626c9de6da8c92079ca9792d8f4798", "GPL-3.0-or-later", "2026 The obsbot-control contributors, Constantine Evans, Bono Fox", "OBSBOT Tiny 2"),
    ("obsbot-meetse", "aadegtyarev/obsbot-meetse", "d391c80dd2454fab4f4d602e2a9d01d48f91e327", "MIT", "2026 Alexander Degtyarev", "OBSBOT Meet SE"),
    ("obsbot-tiny3-protocol", "brendanwelsh/obsbot-tiny3-protocol", "50076d3a6933b8ffd12d6971ebf5ed5e0fd39697", "MIT", "2026 Brendan Welsh", "How to reach the extension units of a camera on Windows"),
    ("Facecam Control", "animatek/Facecam-Control", "abcdde413be24918daff7c06349c04e477843739", "GPL-3.0-only", "2026 animatek", "Shutter time of the Elgato Facecam"),
    ("OpenCamKit C200", "philippschein/opencamkit-c200", "217bf8887c64b1fc826382d04801cbd98ef67853", "Apache-2.0", "2026 Philipp Schein", "Anker PowerConf C200"),
    ("logitech-c922-led-windows", "solareonk/logitech-c922-led-windows", "537bb67a6fddef9519b89f51b0ca820251bd2a87", "MIT", "2026 solareonk", "Activity light of the Logitech C922"),
    ("node-elgato-stream-deck", "Julusian/node-elgato-stream-deck", "628f9b495d27c801df2d67118f04472af9d5c2ab", "MIT", "2021 Julian Waller", "Elgato Stream Deck"),
    ("companion-surface-mirabox-stream-dock", "bitfocus/companion-surface-mirabox-stream-dock", "5013fd1fd0af60a6a8c6f16ffa7e544c35d8f765", "MIT", "2022 Bitfocus AS", "Commands of the stream controllers made by Mirabox"),
    ("opendeck-akp153", "4ndv/opendeck-akp153", "8755c6352086fbd01648c8990e68ff10bfc49d06", "GPL-3.0-only", "2026 Andrey Viktorov", "Models, keys and images of the Ajazz AKP153 and its relatives"),
    ("opendeck-akp03", "4ndv/opendeck-akp03", "e2858c2e5b71fbf5152678f0dce7fe9a93e45e7d", "GPL-3.0-only", "2026 Andrey Viktorov", "Models, keys and images of the Ajazz AKP03 and its relatives"),
]

# The MIT license of adapted code requires including its text.
MIT = """MIT License

%s

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE."""
ORIGINAL = {"libratbag"}  # Its text has different copyright lines and wording.
short = [a for a in ADAPTED if "MIT" in a[3] and a[0] not in ORIGINAL]
texts = {
    (ROOT / "LICENSES/MIT.txt").read_text("utf-8").strip(): ["libratbag"],
    MIT % "\n".join("Copyright (c) " + who for a in short for who in a[4].split(", ")): [a[0] for a in short],
    (ROOT / "LICENSES/Apache-2.0.txt").read_text("utf-8").strip(): [a[0] for a in ADAPTED if a[3] == "Apache-2.0"],
    "Copyright (C) 1997-2026 Sam Lantinga <slouken@libsdl.org>\n\n" + (ROOT / "LICENSES/Zlib.txt").read_text("utf-8").strip(): ["SDL"],
}
missing = []
out = ["# Third-party components", "", "Generated with `tools/third_party.py`. AllPeripheral is distributed under GPL-3.0; these components keep their own license.", "", "## Adapted code and data", "", "Adapted to Rust and modified in 2026.", "", "| Project | Copyright | License | What is used |", "|---|---|---|---|"]
out += [f"| [{n}](https://github.com/{repo}/tree/{rev}) | {who} | {lic} | {what} |" for n, repo, rev, lic, who, what in ADAPTED]
out += ["", "NOTICE of libyolk: libyolk. Copyright (c) 2026 Inho Kim"]
out += ["", "NOTICE of Wolverine Tool: Wolverine Tool. Profiles, calibration and settings for the Razer Wolverine V3 Pro, without Razer's software. Copyright 2026 Dorennor. Licensed under the Apache License, Version 2.0. This is an unofficial project. It is not made, supported or endorsed by Razer Inc. or Microsoft."]
out += ["", "NOTICE of Contour: Contour. Copyright 2026 Chronosaur. This product includes the WalkPlay HID PEQ protocol and the biquad coefficient maths ported from devicePEQ (https://github.com/jeromeof/devicePEQ), commit 0617f382e76629792a5933e6933e4b396a756a93, Copyright 2024 Jerome O'Flaherty, licensed under the 0BSD licence. Contour is unofficial and not affiliated with or endorsed by the owners of the product names it mentions."]
out += ["", "## Libraries", "", "| Component | Version | License |", "|---|---|---|"]
for (name, version), p in sorted(crates.items()):
    out.append(f"| [{name}]({p['repository'] or 'https://crates.io/crates/' + name}) | {version} | {p['license']} |")
    folder = pathlib.Path(p["manifest_path"]).parent
    files = sorted(f for f in folder.iterdir() if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT")))
    if not files:
        missing.append(f"{name} {version}")
    for f in files:
        texts.setdefault(f.read_text("utf-8", "replace").strip().replace("\r\n", "\n"), []).append(f"{name} {version}")
out += ["", "The [Rust](https://github.com/rust-lang/rust) standard library is distributed under MIT OR Apache-2.0."]
if missing:
    out += ["", "No license text in their package: " + ", ".join(missing) + "."]
for text, users in texts.items():
    out += ["", "## " + ", ".join(dict.fromkeys(users)), "", "~~~text", text, "~~~"]
(ROOT / "THIRD_PARTY.md").write_text("\n".join(out) + "\n", "utf-8", newline="\n")
print(len(crates), "components;", "without text:", missing or "none", file=sys.stderr)
