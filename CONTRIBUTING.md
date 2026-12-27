# Contributing

You can help by testing devices, translating, reporting errors or sending code. For a large change, open an issue first and we will talk about it.

Security problems do not go in public issues: follow [SECURITY.md](SECURITY.md).

## Report a device

No programming needed. This is what helps the project most, because only a few models have been tested on real hardware.

1. Close the software of the manufacturer, change some settings and look at whether the device obeys. The app warns before the first change to an untested model. **Restore original**, at the top right, puts back the values it could read.
2. Go to **Preferences > Device report > Create**.
3. Read the text and copy it. It has no serial numbers and none of your settings.
4. Paste it in a [device report](https://github.com/IvelianK/AllPeripheral/issues/new?template=device.yml) and say what works and what does not.

## Translate

Each language is a file in `ui/lang/`, with the English text on the left and the translation on the right.

1. Edit the file of your language, or copy `ui/lang/es.json` to start a new one and add it to `LANGS` in `ui/app.js` and `src/web.rs`.
2. Keep each `{}`: the program replaces it with a value, in order.
3. `cargo test translations` checks that nothing is missing. `python3 tools/strings.py es` lists the texts of the drivers that a language lacks. Names of technologies and of some light effects stay in English: they are in `ENGLISH`, in `src/catalog.rs`.

## Send code

1. Create a branch from `main`.
2. One change per pull request.
3. Check that everything passes:

   ```sh
   cargo clippy --all-targets -- -D warnings
   cargo test
   ```

   You need Rust 1.89 or later, which [rustup](https://rustup.rs) installs, and a C compiler. On Windows that means the [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the C++ workload, which includes the Windows SDK.

4. Explain what changes and with which device you tested it. If you do not have the device, say so.

New code that reads data or prepares commands needs tests. The code is a single crate: `src/device.rs` defines what a device and a setting are, each family of devices is a module, and the interface in `ui/` draws itself from the settings, so a new setting needs no interface code. The `id` of a device or a setting is what the settings file remembers it by: once released, it never changes.

### Add a model

If a family already speaks its protocol, a model is one line in a table: `src/mice/models.rs`, `src/keyboards/models.rs`, `src/headsets/models.rs`, `src/razer_mice.rs`, `src/razer_boards.rs`, or the one at the top of its family's file. Copy the line of a similar model and change the name and the USB ids. The comments of the table explain the other fields: get them from a source, never by guessing.

Then update the list of devices, the udev rules and the list of setting ids (`src/store/saved/ids.txt`), which are made from the tables:

```sh
UPDATE=1 cargo test --lib files_made_from_the_tables
```

In PowerShell:

```powershell
$env:UPDATE = 1; cargo test --lib files_made_from_the_tables; Remove-Item Env:UPDATE
```

If the test says "a setting without a word", give the new setting its word in `word()`, in `src/catalog.rs`.

An id in `ids.txt`, or its kind, never changes: the saved settings of people go by it. One that was a mistake goes in `RETIRED`, in `src/catalog.rs`, with the reason. The same folder has a settings file for each published version, which every later one has to read whole. After raising the version in `Cargo.toml`, the same command writes the one of the new version: add to it what that version can save.

### Mark a model as tested

Add its name to `TESTED`, in `src/device.rs`, and update the list as above. It takes someone who has the device and says, in the issue or the pull request, that with the software of the manufacturer closed:

- each kind of setting it offers was changed and seen to work on the device,
- **Restore original** brought the previous values back,
- the settings are still right after unplugging it and plugging it in again.

### Try the interface without devices

```sh
python3 tools/demo.py
python3 -m http.server -d target/demo -b 127.0.0.1
```

## Rules to talk to devices

- Never write firmware or use update modes.
- Read first, then write, then read again to check.
- Save the original value before the first change.
- Prefer temporary memory to permanent memory.
- A model nobody has tested is marked as untested.
- Do not try random commands on devices that are not yours.

## Where a protocol can come from

Accepted:

- Public documentation.
- USB traffic captured on your own device.
- Free projects with a compatible license: MIT, BSD, Apache-2.0, GPL-2.0-or-later or GPL-3.0. A file that is GPL-2.0-only is not compatible. Ask before using AGPL code.

Not accepted:

- Code, firmware, images or texts of the manufacturers, or decompiled code.
- Leaked or confidential material, or material under a non-disclosure agreement.
- Code to bypass protections, hide from an anti-cheat or cheat.

Some projects we learned from studied the software of the manufacturers, including by decompiling it. We take facts about the protocol and code under their free licenses, never the code of the manufacturers.

Look at the license of each file, not only that of the project. Always say where the information comes from. If you adapt code, keep the original copyright, add the project to `tools/third_party.py` and start the file with a header like this one:

<!-- REUSE-IgnoreStart -->
```rust
// SPDX-FileCopyrightText: <YEAR> <ORIGINAL AUTHOR>
// SPDX-FileCopyrightText: <YEAR> <YOUR NAME OR ALIAS>
// SPDX-License-Identifier: GPL-3.0-or-later
// Adapted to Rust in <YEAR>. Origins and versions: THIRD_PARTY.md.
```
<!-- REUSE-IgnoreEnd -->

Every file needs a copyright and a license. Those that cannot carry a header go in `REUSE.toml`; check it with `pipx run reuse==6.3.0 lint`.

## Dependencies

Add one only if it saves a good amount of work. Its license must be compatible with GPL-3.0, and `THIRD_PARTY.md` has to be generated again with `python3 tools/third_party.py`. The CI checks licenses, security advisories and origins with `cargo deny --locked check`.

## If you use AI

You can. You answer for what you send: understand it, test it, say which source each protocol byte comes from and never invent one. [How AI is used here](docs/how-ai-was-used.md) explains the method.

## License of your contributions

By sending a change you confirm that you may do so and that you offer it under the license stated in each file, or GPL-3.0-or-later if it is new. You keep your copyright. There is no agreement to sign.

Your Git name and e-mail will be public in the history. GitHub lets you use a private address.

## Conduct

Read the [code of conduct](CODE_OF_CONDUCT.md).
