<p align="center"><img src="docs/images/banner.png" alt="AllPeripheral: one local app for keyboards, mice, headsets and controllers from different brands" width="100%"></p>

<p align="center"><a href="https://www.bestpractices.dev/projects/18738"><img src="https://www.bestpractices.dev/projects/18738/badge" alt="OpenSSF Best Practices"></a></p>

<p align="center">
  <a href="https://github.com/IvelianK/AllPeripheral/releases">Download</a> ·
  <a href="https://iveliank.github.io/AllPeripheral/">Live demo</a> ·
  <a href="docs/devices.md">Supported devices</a> ·
  <a href="CONTRIBUTING.md#report-a-device">Report your device</a> ·
  <a href="docs/verify.md">Check it yourself</a>
</p>

<p align="center">
  <b>English</b> · <a href="docs/readme/es.md">Español</a> · <a href="docs/readme/zh.md">简体中文</a> · <a href="docs/readme/ja.md">日本語</a> · <a href="docs/readme/ko.md">한국어</a> · <a href="docs/readme/de.md">Deutsch</a> · <a href="docs/readme/fr.md">Français</a> · <a href="docs/readme/it.md">Italiano</a> · <a href="docs/readme/pt.md">Português</a> · <a href="docs/readme/ru.md">Русский</a>
</p>

A keyboard from one brand, a mouse from another and a headset from a third usually mean three programs, each with its own services running in the background. AllPeripheral is a free, open source alternative: one small service on your computer with a page to configure them all.

**Alpha version:** two devices tested on real hardware so far, both on Windows. Most of the code was written by AI agents, and [this is how](docs/how-ai-was-used.md).

- No account, no cloud, no telemetry. It only goes online if you ask it to look for new versions, which is off by default, or to look for firmware with fwupd on Linux, and [you can check it](docs/verify.md).
- A single 12 MB executable written in Rust, with no browser inside. At rest it used 4 MB of private memory, and 0.03 seconds of processor time in 30 seconds (Windows 11).
- It never writes firmware, only settings, profiles and macros. Before the first change it saves the original value, when the device lets it be read, so you can go back.
- Your settings are a file you can export, and the code is free software.

<picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/images/keyboard-light.png">
  <img src="docs/images/keyboard-dark.png" alt="Keyboard page: each key shows its actuation depth">
</picture>

> [!IMPORTANT]
> Tested on real hardware, on Windows: Razer Huntsman V3 Pro TKL and Logitech PRO X SUPERLIGHT 2c. Not tested on real hardware either: USB adapters, cameras, the vibration of controllers other than the Xbox Series X, controller emulation, Equalizer APO and firmware through fwupd. Not yet tested on those two: macro playback, the color of each key, reconnecting, waking from sleep and running next to Synapse or G HUB. The others come from the public work of other free projects and are waiting for someone who owns them. The app marks them as untested and asks before the first change. [Tell us how yours works](CONTRIBUTING.md#report-a-device).

## What you can change

| | Depending on the model |
|---|---|
| **Keyboards** | Lighting and color of each key, what each key does, actuation point, Rapid Trigger, SOCD (Snap Tap on Razer), macros, onboard profiles |
| **Mice** | DPI and its stages, polling rate, lift-off distance, buttons, wheel, sensor, lighting, macros, onboard profiles, battery |
| **Headsets** | Equalizer, sidetone, microphone, game and chat mix, noise canceling, auto power off, lighting, battery |
| **USB adapters for wired earphones** | Equalizer by bands, with the frequency and width of each one, saved in the adapter |
| **Controllers** (Xbox, PlayStation, Nintendo and compatible) | Test of buttons, sticks and drift, vibration, lights, dead zones, curves, triggers, what each button does |
| **Stream controllers** (Elgato Stream Deck, Ajazz, Mirabox and relatives) | What each key, dial or pedal does, its text and its color, brightness |
| **Cameras** | Exposure, color, focus, zoom, field of view and HDR, profiles, preview with grid and histogram |

Every device has its own page with a drawing of it: press a button, a key or the wheel to change what it does. The other settings are in cards that you can move, resize and hide, and an overview gathers your devices, the audio and the scenes. You can search any setting (Ctrl+K), undo changes, test buttons and keys, and set the same light on all your devices or turn it off while the screen is locked and, on Windows, when the computer is not used. You can also turn them off at night, between the hours you choose, or with a shortcut.

A configurable button or key can also launch a shortcut, a scene or a macro of the program. Those macros only exist on Windows and are off by default. While you set up a shortcut you can create the scene or the macro it needs.

The keys of a stream controller do the same as a shortcut: change a profile, apply a scene, switch the audio, mute the microphone, turn the lights off, change a setting, launch a macro or open something. The program draws the name of what each one does, or the text and color you choose; pictures of your own are not supported. Each profile keeps all the keys, so a key that changes the profile of the stream controller gives you pages. The screens go off with the other lights, while the computer is locked the keys only change the page, the brightness, the lights and the audio output and, when the program closes, the device goes back to its own screen. Close the program of its maker first: both would answer to the same keys. On a Linux system that does not say whether it is locked (without logind), they are always limited to that: they do not open anything, launch macros or scenes or mute the microphone. None of them has been tested on real hardware yet.

Some models have a second layer of functions, used while a key or button is held: Fn on keyboards, and G-Shift (Logitech), Hypershift (Razer) or Easy-Shift (ROCCAT) on mice. If the model of a keyboard, mouse or headset is not known, it still has its page: its keys can launch macros, scenes, programs and audio changes, and on Windows so can the middle and side buttons of a mouse. The computer does that, so nothing inside the device changes. If a known one cannot be opened, the overview says why: another program is using it or permission is missing. Each device also has a **Save** button that lists what could not be saved and the reason.

There are pages for the rest of the desk too, and you can turn off the ones you do not use:

- **Sound:** volume, balance and default device of each output and microphone, a speaker test and a microphone test. If you install [Equalizer APO](https://sourceforge.net/projects/equalizerapo/), also an equalizer for the whole computer, noise reduction and voice effects. It is optional.
- **Microphones:** volume, balance and default device of each one, a live test, and its boost and automatic gain when the system offers them. What a headset keeps about its own microphone is here too. With Equalizer APO, any microphone gets voice presets.
- **Lights:** one effect, palette or saved look for all your devices.
- **Controllers:** the dead zones, curves and button changes need the emulation, which is off by default and uses drivers that you install yourself. [Many games forbid it](docs/anti-cheat.md). The models in the list of devices keep them themselves and do not need it.
- **Updates:** the version each device has and the official page of its maker. On Linux it can also install firmware through fwupd.

Also: your own profiles for each device, which you can share one by one in a file, export and import, start with the computer, ten themes with your own colors, transparency and sizes, and ten languages.

The icon next to the clock opens a small panel with the profile and battery of each device and the audio devices of the system. Pointing at it shows every battery, and it can show the level of one device, or the lowest one, in place of the logo (on macOS, next to it): choose it in **Preferences > Battery in the icon**. Global shortcuts change profiles, raise, lower or switch one setting of a device (the DPI, the brightness, the sidetone), switch the default audio output or input (for sound, for calls or for both), mute the microphone and open a program, a file or a web page, and a scene changes several things at once. On Linux and macOS the panel is the menu of the icon. The equalizer has six ready-made curves and keeps your own.

<table>
  <tr>
    <td colspan="2"><img src="docs/images/overview-dark.png" alt="Overview page: devices, audio, microphone and scenes"></td>
  </tr>
  <tr>
    <td><img src="docs/images/mouse-dark.png" alt="Mouse page with DPI, lift-off distance and polling rate"></td>
    <td><img src="docs/images/headset-dark.png" alt="Headset page with the equalizer"></td>
  </tr>
  <tr>
    <td><img src="docs/images/controllers-dark.png" alt="Controllers page with the test of buttons and sticks"></td>
    <td><img src="docs/images/sound-dark.png" alt="Sound page with each output and microphone"></td>
  </tr>
</table>

These screenshots show example devices, the same as the [live demo](https://iveliank.github.io/AllPeripheral/), which runs in your browser without touching your devices. The headset has not been tested.

## Supported devices

**[Search your model in the full list](docs/devices.md)**, with what can be changed in each one and whether it has been tested.

More than 2,900 models from over 300 brands:

| | Brands with the most models |
|---|---|
| **Mice** (over 950) | ATK, Razer, Rapoo, SteelSeries, DAREU, ASUS, Corsair, VXE, VGN, Logitech, ROCCAT, Attack Shark, MCHOSE |
| **Keyboards** (over 1,700) | Razer, Akko, Royal Kludge, Attack Shark, HATOR, Corsair, Epomaker, YUNZII, FL ESPORTS, CHERRY, MonsGeek, KeyCool, ASUS |
| **Headsets and audio** (over 200) | SteelSeries, Razer, Corsair, HyperX, Logitech, ASUS, MCHOSE, Audeze, and USB adapters from FiiO, Moondrop, Tanchjim and others |
| **Controllers** (16) | GameSir, Razer, Flydigi, 8BitDo, Logitech, BIGBIG WON, EasySMX and the Sony DualSense Edge, the ones that keep their settings themselves |
| **Stream controllers** (over 40) | Elgato, Ajazz, Mirabox, Soomfon, Mad Dog, Mars Gaming |
| **Mats, docks and stands** (over 40) | Razer, SteelSeries, ASUS, Cooler Master, Corsair, ROCCAT: only their lights |

How much you can change varies a lot. In about 500 of them it is only the lighting or the battery level: look yours up before you install.

Two drivers work without a list, because the device says what it can do: Logitech HID++, and keyboards with VIA or Vial firmware of any brand. The second has not been tested on real hardware. Over 2,000 VIA keyboards already have their drawing built in, and the rest need a definition file. The lights of devices that follow the dynamic lighting standard of Windows 11 (HID LampArray) work without a list too, and have not been tested on real hardware either. Settings are kept per model: two identical devices connected at once show up as one, and a second unit gets the settings and the original values of the first. Stream Decks are told apart. If yours is not there, [ask for it](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml).

## Install

**Windows 10 and 11.** Download the installer from the [latest release](https://github.com/IvelianK/AllPeripheral/releases). It does not ask for administrator rights. It is not signed yet, so Windows may show a warning: [check the file](docs/verify.md) before opening it. To open the page again, use the icon next to the clock or the Start menu. To remove it, use **Settings > Apps**.

**Linux.** Download the `.deb`, `.rpm`, `.apk` or `.pkg.tar.zst` for your distribution, or the `.tar.gz` for any other, from the [latest release](https://github.com/IvelianK/AllPeripheral/releases). The packages include the udev rules that give your user access to the devices; with the `.tar.gz` you copy them yourself. Keyboards with VIA or Vial may need [a line of their own](docs/packaging.md#keyboards-with-via-or-vial). While you are logged in at the computer, any program running as your user can then talk to the devices in those rules, keyboards included. Nobody has tried it with a real device on Linux yet. [Which systems have been checked, and how](docs/packaging.md).

**macOS 11 or later.** Download `macos-universal.zip` from the [latest release](https://github.com/IvelianK/AllPeripheral/releases), for Apple silicon and Intel. It starts on GitHub's Macs, but nobody has tried it with a real device on a Mac yet. It is not signed with an Apple certificate, so macOS blocks it the first time: [how to open it, and the permission it needs](docs/packaging.md#macos).

Close the software of the manufacturer before using it: two programs talking to the same device get in each other's way. You can uninstall it if you do not need its firmware updates or the functions that are missing here. What a device saves in its own memory stays when you quit AllPeripheral; the rest needs it running.

## How it works

```mermaid
flowchart LR
  P["Page in your browser"] <-->|"127.0.0.1, with a key"| S["AllPeripheral service"]
  S <-->|HID| K["Keyboard"]
  S <-->|HID| M["Mouse"]
  S <-->|HID| H["Headset"]
  S --- F[("Your settings, in a file")]
```

1. It recognizes your devices by their USB identifier. Some, such as Logitech HID++ and VIA, say what they support; for the rest it uses a table for each model.
2. Each change is checked, sent and, if the device allows it, read again to confirm it. What cannot be read is marked: many headsets only accept changes.
3. It is made to apply your settings again when you connect the device, sign in or wake the computer. Reconnecting and waking have not been tested on real devices yet.

It does not install drivers or look at other processes. Controllers are read with XInput, evdev or HID, and cameras through the controls of the system. It leaves an icon next to the clock; close the page whenever you want.

From a terminal, `--background` starts it without opening the browser and `--quit` closes the running copy.

`allperipheral --restore [file]` starts with the last copy of your settings, or with that file. Repeating it switches between the last two. The copies are next to `config.json` and are made by themselves when the version changes. Do not use it with a file from someone else: import that one from Preferences, which first shows what it brings.

`--scene "Name"` applies a scene in the copy that is running, for a shortcut of the desktop, a Stream Deck or a scheduled task. The page of the scenes has a button that copies the whole command; in PowerShell, write `&` before it. It waits until the scene is applied and ends with 0 if all went well, 1 if something failed, 2 if AllPeripheral is not running, 3 if there is no scene with that name and 4 if after two and a half minutes it is still at it.

`--set DEVICE SETTING CHANGE` changes one setting in the copy that is running, prints the value it has now and ends with the same numbers, with 3 if the device, the setting or the change makes no sense. The device is its identifier in `--status` or its name, and if the setting does not exist it lists those there are. The change can be:

| Change | What it does |
|---|---|
| `800`, `on`, `off` or an option | Sets that value |
| `+100` or `-100` | Raises or lowers it, up to its limit |
| `800 1600 3200` | The next one of the list on each use |
| `next` or `previous` | The next or the previous option |
| `=-3` | Sets a negative value |

For example, `allperipheral --set "Razer Huntsman V3 Pro TKL" brightness +10`. The page of the shortcuts copies the whole command of those that change a setting. A model that nobody has tested is only changed from here once you have accepted its notice in its page.

`--status` prints your devices in JSON, with their battery, whether they are charging and their profile, for a status bar or a script. It ends with 0, with 2 if AllPeripheral is not running and with 1 if something failed. On Windows, send it to another program or to a file, for example `allperipheral --status | ConvertFrom-Json`.

## Games and anti-cheat

AllPeripheral does not read games or inject code, but no program can guarantee what an anti-cheat will do. Snap Tap and macros can break the rules of a game even when the device itself runs them. [Read this before you play](docs/anti-cheat.md).

## Security and privacy

- Report a vulnerability in private: [SECURITY.md](SECURITY.md).
- What is stored and where: [PRIVACY.md](PRIVACY.md). Macros are stored unencrypted, so do not record passwords.
- How to verify a download and that nothing leaves your computer: [docs/verify.md](docs/verify.md).

The protocols are not official. A wrong command could leave a device misconfigured or, in the worst case, unusable, and the warranty terms of your device may matter. AllPeripheral is offered without warranty, to the extent permitted by law, as sections 15 to 17 of the [license](LICENSE) explain. This does not limit the rights the law gives you.

## Compared with other projects

Others are more mature in their field, and may suit you better:

| If you want | Look at |
|---|---|
| Lighting for the whole computer, with effects and plugins | [OpenRGB](https://openrgb.org) |
| Razer on Linux, with its own drivers | [OpenRazer](https://openrazer.github.io) with [Polychromatic](https://polychromatic.app) |
| Logitech on Linux, with receiver pairing and rules | [Solaar](https://pwr-solaar.github.io/Solaar/) |
| Gaming mice on Linux, from the packages of your distribution | [Piper](https://github.com/libratbag/piper) |
| Headsets from the command line or a script | [HeadsetControl](https://github.com/Sapd/HeadsetControl) |
| Mice and keyboards from a web page, with nothing to install | [OpenMouse](https://github.com/OpenMouse-Project/openmouse) |

AllPeripheral is for those who want keyboard, mouse, headset and controller in one program, without an account or a cloud.

## How AI was used

AI agents wrote most of the code, directed by the maintainer: agents are told never to write a byte of a protocol from memory, which is a rule and not a proof, so each driver names its source for you to compare; every change passes the same tests; separate agents try to prove the work wrong; and only a real device counts as tested. Most of the device support was written in a very short time and no independent person has reviewed it. [The full method, and its limits](docs/how-ai-was-used.md).

## Build and contribute

```sh
cargo test
cargo build --release --locked
```

You need Rust 1.89 or later, from [rustup](https://rustup.rs), and a C compiler. Testing a device, translating or fixing a bug are all welcome: start with [CONTRIBUTING.md](CONTRIBUTING.md).

## Credits

This project exists because others published what they learned: [OpenRazer](https://github.com/openrazer/openrazer), [OpenRGB](https://github.com/CalcProgrammer1/OpenRGB), [Solaar](https://github.com/pwr-Solaar/Solaar), [libratbag](https://github.com/libratbag/libratbag), [HeadsetControl](https://github.com/Sapd/HeadsetControl), [EasyRazer](https://github.com/janeblower/easyrazer), [QMK](https://github.com/qmk/qmk_firmware), [Hubless](https://github.com/Ynnad242/hubless) and [many more](THIRD_PARTY.md). [OpenMouse](https://github.com/OpenMouse-Project/openmouse) inspired the idea.

## Trademarks

AllPeripheral is an independent project, not affiliated with, sponsored or approved by any manufacturer. Names of brands, products and functions belong to their owners and are only used to say which devices it is compatible with. "Compatible" means that the app includes a protocol for the device, tested or not. It does not mean that its manufacturer has certified it. [More details](docs/trademarks.md).

## License

GPL-3.0. Our own code is GPL-3.0-or-later; what was adapted from HeadsetControl, OpenLinkHub, VIA and the other projects listed as such in THIRD_PARTY.md is GPL-3.0-only. Parts adapted from MIT and Apache-2.0 projects keep those notices in [THIRD_PARTY.md](THIRD_PARTY.md). Each file states its own.
