# Privacy

Last updated: 2026-12-27.

AllPeripheral runs on your computer. It has no accounts, ads or telemetry, and it only connects to the internet if you turn on "Look for new versions" or, on Linux, if you ask it to look for firmware with fwupd. The author receives no data about you. [You can check it](docs/verify.md).

## What it stores

One file with the settings of your devices: identifier and name of the model, the values you chose, those the device had before the first change, your profiles, equalizer curves, macros, shortcuts and scenes, with the names of the audio devices you choose in them and the paths or addresses they open, the equalizers of your audio devices, the profiles of your controllers and cameras, your preferences and themes, and the notices you closed or accepted, by model.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\AllPeripheral` |
| Linux | `$XDG_CONFIG_HOME/AllPeripheral`, or `~/.config/AllPeripheral` if it is not set |
| macOS | `~/Library/Application Support/AllPeripheral` |

The VIA keyboard definitions you import are copied to the `via` subfolder. While it runs, the `address` file holds the address and the key of the interface; the file stays after closing, but that key no longer works. An empty `lock` file keeps two copies from running at once.

If you turn on Equalizer APO, its folder gets the file `AllPeripheral.txt` with your equalizers and one more line in `config.txt`. A copy of that file as it was stays in the folder of AllPeripheral, as `equalizer-apo-config.txt`. Turning it off in the Sound page removes the line and the file, and so does the uninstaller. If you use the program without installing it, turn it off before deleting it.

While the emulation hides a controller from games, a file in the folder of AllPeripheral says which one, so that it can be shown again. It is not part of what you export.

The start entry of your user is created if you leave that box ticked in the Windows installer or turn on "Start with the computer". The first time a new version starts, it keeps a copy of the settings file in the same folder, named `config.backup-` and a number. The last five are kept, and `--restore` adds one too. If the settings file gets damaged, it is set aside in the same folder, named `config.unreadable-` and a code, and the last copy is used. Without any copy a new file is started, without the original values: after that, "Restore original" goes back to what the device had at that moment.

The file is not encrypted. Any program that runs as your user can read it.

## Macros

A macro contains the keys you recorded, as they are. It is stored unencrypted in the settings file. If you save it to the keyboard or the mouse, it also stays in its memory and could be read by whoever connects it to another computer.

Do not record passwords, codes or other secrets. Before selling or lending the device, delete its macros.

## The device report

"Create device report" shows a text with your devices, the settings found in each one and the HID interfaces of the computer. It has no serial numbers, no values of your settings and no names of Bluetooth devices. It is not sent anywhere: you decide whether to copy it.

"Did it work for you?" and "Ask for support" open a form on GitHub in your browser with the model, its USB identifier, the version of AllPeripheral and your system already written in the address, which GitHub receives when the page opens. There are no serial numbers. Nothing is published unless you send the form.

## The interface in the browser

The interface is served from `127.0.0.1`, is only reachable from your computer and needs a key that changes on every start. It uses no cookies and loads nothing from other sites. Your browser may keep the address in its history, with its key, which stops working when the program closes.

The microphone test and the preview of the cameras happen inside the page, after your browser asks for permission. The sound and the picture are not sent to the program or anywhere else, and nothing is saved unless you press "Save a photo". They stop when you leave the page.

Links to makers and to other projects open their websites, which apply their own policies.

## Looking for new versions

It is off by default. If you turn it on in Preferences, the program asks GitHub for the list of versions of this project each time it starts, with the `curl` of your system, and tells you if there is a newer one. It sends no identifier, nothing about your devices and not even which version you have. GitHub sees your IP address, as any website does, and applies its privacy statement. Nothing is downloaded or installed: the notice opens the page of the version in your browser.

## Looking for firmware on Linux

The Updates page only asks fwupd, the updater of your system, when you press "Check for updates" and confirm. fwupd downloads the list, and later what you choose to install, from the LVFS, which sees your IP address. If you turned on its automatic reports, fwupd sends them as usual. On Windows and macOS the page only shows versions and links.

## How to delete it

On Windows, uninstall AllPeripheral and tick "Also delete my settings". On other systems, turn off the start with the computer, quit the program and delete the settings folder. What was already written to a device may stay in it: restore the original values first if you want them back.

## GitHub

Downloads, issues and pull requests go through GitHub, which applies its [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Issues are public: do not paste serial numbers, passwords or personal data.

## Changes

- 2026-12-27: the paths or addresses that a shortcut opens are stored with it.
- 2026-12-27: the copies of the settings file, and what happens if it gets damaged.
- 2026-12-26: equalizers, controllers, cameras and themes among what is stored; what is written for Equalizer APO; the microphone and camera tests; firmware with fwupd.
- 2026-12-26: "Look for new versions", which is off by default, and the shortcuts, scenes and curves among what is stored.

If a future version needs to connect to the internet for anything else or store other kinds of data, this text will be updated before publishing it and the release notes will say so.
