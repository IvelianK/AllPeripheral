# How AI was used

Most of the code and documentation of AllPeripheral was written by an AI coding agent, Claude Code, directed by the person who maintains the project. This page explains how the work was divided, what was checked and what was not, so that you can judge it.

## Who did what

| The maintainer | The agents |
|---|---|
| Decided what to build, for whom, and what it will never do: accounts, telemetry, firmware, hiding from an anti-cheat | Proposed designs, wrote the code, the tests and the documentation |
| Chose the license, the name and the logo | Read the source of free projects to learn each protocol |
| Owns the devices used for the tests | Ran the tests on those devices, reading first and restoring afterwards |
| Decides what is published and answers for it | Reviewed the work of other agents |

## The method

**1. Decisions.** The agent had to ask about scope, risk, license and anti-cheat before writing code. The answers became written rules that every later session read first.

**2. Sources.** A language model can invent a byte that looks right. So the rule is that no command comes from its memory: each protocol has to come from a free project with a compatible license, noted with its commit in [THIRD_PARTY.md](../THIRD_PARTY.md), or from talking to our own device. Some of those projects [decompiled the software of the manufacturers](../CONTRIBUTING.md#where-a-protocol-can-come-from). When no source had the bytes, the function was left out. That is why some functions are missing on some devices.

**3. Design.** Devices only describe their settings as data, and the interface draws itself from them. There is a single path to change something: check the value, save the original if it can be read, write, and read again when the device allows it. New families of devices inherit all of that.

**4. Parallel work.** Independent parts were done at the same time, each in its own copy of the repository, with the same written rules and glossary. Nothing was merged without compiling, passing the linter with zero warnings and passing the tests.

**5. Review.** Separate agents reviewed the result without seeing the reasoning of its author, from fixed points of view: security, architecture, a first-time user, and a critic told to find why it would fail. Their reports were treated as claims to check, not as orders.

**6. Hardware tests.** The two devices of the maintainer found errors that no test with simulated devices had: late answers mixed up with new ones, for example.

## What this does not prove

- **Only two models have been tested on real hardware**: Razer Huntsman V3 Pro TKL and Logitech PRO X SUPERLIGHT 2c. The rest follow their sources and pass tests with simulated devices, which is not the same. The app says so on each device.
- An agent reviewing another agent is not an independent human audit. There has not been one, and most of the device support was written in a very short time.
- The translations were made by AI and no native speaker has reviewed them yet.

You can help with all three: [report a device](../CONTRIBUTING.md#report-a-device), [review the code](../SECURITY.md) or [fix a translation](../CONTRIBUTING.md#translate).

## What AI does not do here

The program has no AI inside, does not connect to any model and sends nothing to anyone. AI was a tool to build it, not a part of it.
