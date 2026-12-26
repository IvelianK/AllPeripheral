# Security

## Supported versions

Only the latest published version receives security fixes.

## Reporting a vulnerability

Do not open a public issue. Use GitHub's private report:

1. Go to <https://github.com/IvelianK/AllPeripheral/security/advisories/new>.
2. Describe the problem, the version, the operating system and the device.
3. Add the steps to reproduce it and what an attacker could gain.

Remove serial numbers and personal data before sending logs.

## What to expect

The project is maintained in spare time, so these are goals and not guarantees:

- A first answer within 14 days.
- If it is confirmed, a fix and a public advisory on GitHub, with your name if you want.

Please do not publish the details until there is a fix or we have agreed on a date. There are no monetary rewards.

## In scope

- A web page, another user of the computer or the local network controlling the interface or reading its key.
- An imported file or a malicious USB device running code or blocking the service.
- The installer or the start with the session allowing someone to gain privileges.
- A command that leaves a device unusable.
- Flaws in the build chain or in the downloads.

## Out of scope

- An attacker who already runs programs as your user or as an administrator.
- Flaws in the firmware or the software of the manufacturers: report those to them.
- Third-party systems. Do not test anything against computers that are not yours.

## How the project defends itself

- **It stays offline by default.** It only listens on `127.0.0.1`, and only connects to itself, to close a running copy. If you turn on "Look for new versions", it runs the `curl` of the system against a fixed address of GitHub when it starts, reads the version numbers and builds the link itself. It never downloads or runs an update. [Check it yourself](docs/verify.md).
- **The interface needs a key** of 256 random bits that changes on every start, and the service checks the `Host` of every request and the `Origin` of every change, so another web page cannot use it.
- **No firmware.** There is no code to update or write firmware.
- **Few dependencies, pinned.** `Cargo.lock` fixes every version and checksum, and `cargo deny` rejects unknown origins, known vulnerabilities and incompatible licenses.
- **Changes are visible.** Pushes to `main` and pull requests run the automated checks, whose actions are pinned to a full commit.
- **Releases are built in public.** GitHub Actions builds them from a tag and publishes the checksums, the list of components and an attestation of the commit and workflow they come from. The Windows installer has no code signature yet.

## Checking a download

Download only from the [releases of this repository](https://github.com/IvelianK/AllPeripheral/releases). Then follow [docs/verify.md](docs/verify.md) to compare the checksum and the origin.
