# Privacy

Last updated: 2026-12-26.

AllPeripheral runs on your computer. It has no accounts, ads or telemetry, and it does not connect to the internet. The author receives no data about you. [You can check it](docs/verify.md).

## What it stores

One file with the settings of your devices: identifier and name of the model, the values you chose, those the device had before the first change, your profiles and macros, and the language and theme of the interface.

| System | Folder |
|---|---|
| Windows | `%APPDATA%\AllPeripheral` |
| Linux | `$XDG_CONFIG_HOME/AllPeripheral`, or `~/.config/AllPeripheral` if it is not set |
| macOS | `~/Library/Application Support/AllPeripheral` |

The VIA keyboard definitions you import are copied to the `via` subfolder. While it runs, the `address` file holds the address and the key of the interface; the file stays after closing, but that key no longer works. An empty `lock` file keeps two copies from running at once.

The start entry of your user is created if you leave that box ticked in the Windows installer or turn on "Start with the computer". If the settings file gets damaged, it is set aside in the same folder and a new one is started, without the original values: after that, "Restore original" goes back to what the device had at that moment.

The file is not encrypted. Any program that runs as your user can read it.

## Macros

A macro contains the keys you recorded, as they are. It is stored unencrypted in the settings file. If you save it to the keyboard or the mouse, it also stays in its memory and could be read by whoever connects it to another computer.

Do not record passwords, codes or other secrets. Before selling or lending the device, delete its macros.

## The device report

"Create device report" shows a text with your devices, the settings found in each one and the HID interfaces of the computer. It has no serial numbers, no values of your settings and no names of Bluetooth devices. It is not sent anywhere: you decide whether to copy it.

## The interface in the browser

The interface is served from `127.0.0.1`, is only reachable from your computer and needs a key that changes on every start. It uses no cookies and loads nothing from other sites. Your browser may keep the address in its history, with its key, which stops working when the program closes.

## How to delete it

On Windows, uninstall AllPeripheral and tick "Also delete my settings". On other systems, turn off the start with the computer, quit the program and delete the settings folder. What was already written to a device may stay in it: restore the original values first if you want them back.

## GitHub

Downloads, issues and pull requests go through GitHub, which applies its [privacy statement](https://docs.github.com/en/site-policy/privacy-policies/github-general-privacy-statement). Issues are public: do not paste serial numbers, passwords or personal data.

## Changes

If a future version needs to connect to the internet or store other kinds of data, this text will be updated before publishing it and the release notes will say so.
