# Check it yourself

You do not have to trust this project. Each claim below can be checked.

## The download is the one built from this code

1. Download the installer and `SHA256SUMS` from the same [release](https://github.com/IvelianK/AllPeripheral/releases). Do not open the installer yet.
2. In PowerShell, in the folder of the download, get its checksum:

   ```powershell
   Get-FileHash .\AllPeripheral-0.1.0-alpha.10-setup.exe
   ```

   The `Hash` must be the same as the one on the line of that file in `SHA256SUMS`. Upper or lower case does not matter. If it differs, delete the file.

   On Linux: `sha256sum -c SHA256SUMS --ignore-missing`.

3. Ask GitHub which code and which workflow produced it. You need the [GitHub CLI](https://cli.github.com) and a GitHub account: run `gh auth login` first.

   ```sh
   gh attestation verify AllPeripheral-0.1.0-alpha.10-setup.exe -R IvelianK/AllPeripheral --signer-workflow IvelianK/AllPeripheral/.github/workflows/release.yml --source-ref refs/tags/v0.1.0-alpha.10 --deny-self-hosted-runners
   ```

   A file changed by anyone, us included, after leaving the workflow does not pass. Neither does one made by another workflow or from another version.
4. The installer is not signed yet, so Windows may say that it protected your PC. If the checks above pass, choose **More info** and **Run anyway**.

## It does not talk to the internet unless you ask

A shortcut can open an address if you set it up: your browser does it, not AllPeripheral. There are two exceptions, and both wait for you. "Look for new versions" in Preferences, which is off by default: when it is on, each start runs the `curl` of the system once, which connects to `api.github.com`. The code is in `src/updates.rs`. And, only on Linux, "Check for updates" and "Install from here" in Updates, which ask fwupd, the updater of the system, after you confirm. The code is in `src/firmware/fwupd.rs`. Without them:

- **In the code.** Outside the tests, the only network code is the local server and the orders for the copy that is running (`--quit`, `--scene`, `--set` and `--status`), in `src/http.rs` and `src/web.rs`. Search it: `grep -rn "TcpStream\|TcpListener\|UdpSocket" src`. A [rule](../clippy.toml) makes the checks fail if new code opens connections, and no HTTP client is among the [dependencies](../Cargo.toml). On Linux, the icon, the notifications and the shortcuts use the D-Bus and X11 connections of your own session.
- **While it runs, on Windows.** `LocalAddress` must always be `127.0.0.1`. The row in state `Listen` shows `0.0.0.0` as the remote address: nobody is connected to it yet. In every other row the remote address must also be `127.0.0.1`.

   ```powershell
   Get-NetTCPConnection -OwningProcess (Get-Process allperipheral).Id | Select-Object LocalAddress, RemoteAddress, State
   ```

- **While it runs, on Linux.** The same with `ss -tupna | grep allperipheral`, where the listening row ends in `0.0.0.0:*`.
- **Block it.** Deny it any outgoing connection in your firewall. Everything else keeps working.

The interface is a page of the service itself. Its [content security policy](../src/web.rs) stops it from loading or sending anything elsewhere. The links open in your browser only when you click them.

## What it writes

- Your settings and their copies, in the folder listed in [PRIVACY.md](../PRIVACY.md).
- The start entry of your user, if you leave that box ticked in the installer or turn on "Start with the computer".
- If you turn on Equalizer APO, its file `AllPeripheral.txt` and one line of its `config.txt`. If you turn on the emulation of a controller and hide the real one, the list of HidHide, until it stops.
- Your devices: the settings you change, import or load from a profile, which are sent again when the device reconnects; the original values, when you restore them; and all the current settings, when you save them to an onboard profile. They are read back afterwards when the device allows it.

## Which components it contains

Each release includes a CycloneDX list (`.cdx.json`). `cargo tree --target all` shows the same from the code, and [THIRD_PARTY.md](../THIRD_PARTY.md) lists the licenses and the projects the protocols come from.

## Build your own

```sh
git clone https://github.com/IvelianK/AllPeripheral
cd AllPeripheral
cargo build --release --locked
```
