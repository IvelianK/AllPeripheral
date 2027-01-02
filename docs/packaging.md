# Systems and packages

What runs where, how it was checked, and how each package is built. Last checked on December 26, 2026, with version 0.1.0.

"Container" means: the package was installed in a clean container, the program was started, the interface and its API were read, `--quit` closed it, and removing the package left none of its files. Containers have no devices, no desktop session and no running udev, so access to real devices is not covered by these checks.

## Support matrix

| System | Version | File | How it was checked |
|---|---|---|---|
| Debian | 13, 12 | `.deb` | Container, x86_64 |
| Ubuntu | 26.04, 24.04, 22.04 | `.deb` | Container, x86_64 |
| Fedora | 45 | `.rpm` | Container, x86_64 |
| Rocky Linux | 9.9 | `.rpm` | Container, x86_64 |
| openSUSE | Leap 16.0, Tumbleweed | `.rpm` | Container, x86_64 |
| Arch Linux | rolling | `.pkg.tar.zst`, `packaging/aur/PKGBUILD` | Container, x86_64; the PKGBUILD was built there too |
| Alpine | 3.25 | `.apk` | Container, x86_64 |
| NixOS and Nix | nixpkgs 26.11 | `packaging/nix/flake.nix` | Package built and started in a container; the NixOS module was not tested |
| Homebrew on Linux | 7.0 | `packaging/homebrew/allperipheral.rb` | Installed from source and tested in the official container; not tried on macOS |
| Other Linux | kernel 3.2 or later (Rust's minimum) | `linux-x86_64.tar.gz` | The same static binary ran in every container above |
| Linux on ARM64 | the same | the ARM64 variant of each file | Container, on an ARM64 computer: Debian, Fedora and Alpine |
| Windows, x64 | 10 version 1607 or later, 11 | `setup.exe` | Installed, started, updated and removed on Windows 11. Minimum deduced from its imports, not tested on old versions |
| Windows, ARM64 | 10 version 1607 or later, 11 | `windows-arm64.zip` | Started, read and closed on Windows 11 on ARM, without devices |
| Windows, 32-bit | | None | Not supported, see below |
| macOS, Intel and Apple silicon | 11 or later | None | Not tested: the bundle is only built by the workflow, and is not offered until someone tries it |

The tests of the code also run on GitHub, on every push, on Linux and Windows for x64 and ARM64, and on macOS for both processors.

## Linux

`packaging/linux.sh` builds everything into `dist/`. The binary is static (musl), so one file per processor serves every distribution. It reads devices through sysfs and needs neither libudev nor any other library. `ENGINE=podman packaging/smoke.sh <image> <file>` repeats the container check.

Each package installs the program, the udev rules, the menu entry, the icon and the licenses, and depends on `xdg-utils` to open the browser. The packages are not signed: `apk` needs `--allow-untrusted`, and `zypper` asks before installing. Check them as explained in [verify.md](verify.md).

### Access to the devices

The rules tag the devices with `uaccess`, and the login manager gives access to whoever is sitting at the computer. The number in the file name has to be lower than 73, because `73-seat-late.rules` is what applies the tag; 60 is right.

| System | What happens |
|---|---|
| systemd | Works, with no groups to join |
| elogind (Alpine with a desktop, for example) | Works if elogind provides its own `73-seat-late.rules`, as in Alpine |
| Neither, or a session over SSH | The tag is ignored and only root can open the devices |
| mdev instead of udev | The rules are not read |

Without systemd or elogind, use a group instead. As root, with your user name in the last command:

```sh
sed 's/TAG+="uaccess"/GROUP="plugdev", MODE="0660"/' /usr/lib/udev/rules.d/60-allperipheral.rules > /etc/udev/rules.d/60-allperipheral.rules
groupadd -r -f plugdev
udevadm control --reload
udevadm trigger --subsystem-match=hidraw --action=change
usermod -aG plugdev USER
```

On Alpine, the user commands are `addgroup -S plugdev` and `addgroup USER plugdev`. The file in `/etc` replaces the packaged one with the same name, so copy it again after an update that adds devices. Log out and back in. Every program run by a member of the group can read those devices at any time, keyboards included; with `uaccess`, only while the user is at the computer.

### Keyboards with VIA or Vial

Each author chooses the USB id of the keyboard, so yours may not be in the rules. Find it with `lsusb`, for example `ID feed:6060`, and create `/etc/udev/rules.d/61-allperipheral-mine.rules` with one line, changing the two numbers, in capitals:

```text
KERNEL=="hidraw*", KERNELS=="0003:FEED:6060.*", TAG+="uaccess"
```

Then run, as root, `udevadm control --reload` and `udevadm trigger --subsystem-match=hidraw --action=change`.

### Emulation of controllers

The emulation of Controllers creates a virtual controller through `/dev/uinput`, which on most systems only root can open. The packages do not change that. To give access to whoever is at the computer, load the module, now and at every start, and add a rule. As root:

```sh
modprobe uinput
echo uinput > /etc/modules-load.d/uinput.conf
echo 'KERNEL=="uinput", SUBSYSTEM=="misc", TAG+="uaccess", OPTIONS+="static_node=uinput"' > /etc/udev/rules.d/61-uinput.rules
udevadm control --reload
udevadm trigger --subsystem-match=misc --action=change
```

Without systemd or elogind, write `GROUP="plugdev", MODE="0660"` instead of `TAG+="uaccess"`, with the group from above. From then on, any program run by that user can simulate a keyboard, a mouse or a controller. To undo it, delete the two files and restart. Nothing else needs it: reading, testing and vibration work without it.

### Icon, shortcuts and audio

| Part | Needs |
|---|---|
| Icon | A desktop with StatusNotifierItem, such as KDE Plasma. GNOME needs the [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/), which Ubuntu includes |
| Shortcuts on X11 | Nothing else |
| Shortcuts on Wayland | A desktop whose portal offers [GlobalShortcuts](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.GlobalShortcuts.html). It asks for permission, may assign other keys and recognizes the program by its desktop file, so with the `.tar.gz` copy it to `~/.local/share/applications` |
| Audio | `pactl`, from `pulseaudio-utils` or `libpulse`, which also works with PipeWire |
| New versions | `curl` |

Without them, the rest of the program works. None of this has been tried on a real desktop yet, on Linux or on macOS.

### Start with the session

The option in Preferences writes an [XDG autostart entry](https://specifications.freedesktop.org/autostart-spec/latest/), which desktop environments start when the session opens. There is no systemd service: systemd can already [turn those entries into user services](https://www.freedesktop.org/software/systemd/man/latest/systemd-xdg-autostart-generator.html). It has not been tried on every desktop. If yours does not read them, as is usual with bare window managers, add `allperipheral --background` to their configuration.

### Formats that are not offered

- **AppImage.** It cannot install the udev rules, and the binary is already a single static file, so it adds nothing to the `.tar.gz`.
- **Flatpak.** Its [documented permissions](https://docs.flatpak.org/en/latest/sandbox-permissions.html) have none for `hidraw` alone, so it would need the broadest one, `--device=all`, plus network access for the interface. The udev rules still have to be installed outside, and the autostart option would write inside the sandbox.

### AUR, Nix and Homebrew

- **AUR.** Run `makepkg --printsrcinfo > .SRCINFO` in a copy of `packaging/aur`.
- **Nix.** `nix --extra-experimental-features 'nix-command flakes' run 'github:IvelianK/AllPeripheral?dir=packaging/nix'`. On NixOS, import `nixosModules.default`: it also installs the udev rules. The autostart entry points at a path in the store, so turn the option off and on after an update.
- **Homebrew.** `packaging/homebrew/allperipheral.rb` is for a tap of our own. It compiles on the user's computer, so there is no downloaded app for Gatekeeper to check.

## Windows

Windows 10 version 1607 (build 14393) is the minimum: the program imports `SetThreadDpiAwarenessContext`, which [appeared there](https://learn.microsoft.com/windows/win32/api/winuser/nf-winuser-setthreaddpiawarenesscontext). On an older version it does not start. Rust itself requires Windows 10.

- **ARM64.** `packaging/windows-arm64.sh` cross-compiles it on Linux with [llvm-mingw](https://github.com/mstorsjo/llvm-mingw) for `aarch64-pc-windows-gnullvm`. The installer is x64 only, which Windows 11 on ARM emulates and Windows 10 on ARM does not, so there it refuses to install. The workflow also tests the code natively on `windows-11-arm`, with the MSVC toolchain.
- **32-bit.** Not offered. The code needs a small change to compile, and Windows 11 requires a 64-bit processor.

## macOS

`packaging/macos/bundle.sh` builds `AllPeripheral.app` for both processors, and every release brings it in `macos-universal.zip`. Each one is started and its page read on GitHub's Macs, with Apple silicon and with Intel, but nobody has tried it with a real device on a Mac.

- **First start.** The app is not signed by a developer registered with Apple, so macOS warns and does not open it. Move it to Applications, open it once and, within the next hour, allow it in System Settings, Privacy & Security, [Open Anyway](https://support.apple.com/guide/mac-help/mh40616/mac).
- **Input Monitoring.** macOS probably asks for this permission before the app can open a keyboard or a mouse, and again after an update. Not checked: nobody has tried the app on a Mac yet.
- **To remove those warnings** the app has to be signed with a Developer ID certificate, which requires the paid [Apple Developer Program](https://developer.apple.com/programs/), and notarized by Apple. The official Homebrew repository [only takes apps that pass Gatekeeper](https://docs.brew.sh/Acceptable-Casks).

## Browsers

| Browser | Minimum | Set by |
|---|---|---|
| Chrome, Edge and others based on Chromium | 123 | `light-dark()` |
| Firefox | 121 | `:has()` |
| Safari | 17.5 | `light-dark()` |

These come from [MDN's compatibility data](https://github.com/mdn/browser-compat-data), not from tests with those versions. Firefox ESR 128 and later qualify.

## Releases

`packaging/windows.sh` builds the Windows installer, and `packaging/smoke.ps1` repeats its check.

A `v*` tag in `main` starts `release.yml`. `tools/bump.py` changes the version everywhere first. The jobs that compile and try the files, one for each system, only have read permission; a last one, which runs no code from the project, writes `SHA256SUMS`, attests every file and leaves a draft. Publishing is manual. With the same Rust version and commit, two builds of the Linux packages and the ARM64 zip in different folders gave identical files.
