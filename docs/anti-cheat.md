# Games and anti-cheat

No program can guarantee what an anti-cheat will do. AllPeripheral does not try to hide from any of them.

## What it does and does not do

- It configures the device over HID, as the software of the manufacturer does.
- It does not read the memory of games, inject code, install drivers or look at other processes.
- **Shortcuts** are registered with the system, the same way as those of any other program. It does not install keyboard hooks or see what you type, and a shortcut never presses a key: it only changes profiles, audio devices or the microphone.
- The **button and key test** only sees what you press while its page is in front and the test is on, like any web page. Nothing is stored.
- A key or a button with an **action of AllPeripheral** makes the device itself send a key from F13 to F24, which is registered as a shortcut.
- The **sign on the screen** is a normal window of its own, which ignores the mouse and never takes the focus. It does not draw inside the game. You can turn it off in Preferences.
- It only simulates input if you turn on **software macros**. They only exist on Windows and are off by default. Windows does not let them reach the windows of programs run as administrator.

## Features of the device that some games forbid

These run inside the keyboard or the mouse, even with AllPeripheral closed, and can still break the rules of a game or a tournament:

| Feature | Why |
|---|---|
| Snap Tap and similar (SOCD) | Valve removes players from official Counter-Strike 2 matches for automating movement and asks to turn it off |
| Macros, in the device or in software | Many games forbid several actions with a single press |
| Rapid Trigger | Usually allowed, but a tournament can decide otherwise |

Rules change. Read those of each game before playing and turn off what they do not allow.

## Before a match

1. Turn off software macros in their page. A shortcut that changes profile can also turn on features of the device that the game forbids. The menu shows whether they are on.
2. Turn off Snap Tap if the game does not allow it.
3. If you want no doubts, quit AllPeripheral. Devices keep what they hold in their memory; some, such as the Razer Huntsman V3 Pro TKL, lose part of it when unplugged and need the program open to get it back.

Features meant to cheat or to avoid an anti-cheat are not accepted in this project.
