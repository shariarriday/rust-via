# rust-via specification

What rust-via does today, and how. Each file covers one area; update it when behaviour changes.
The status table below is the source of truth for what is done.

| File                                 | Covers                                                                  |
| ------------------------------------ | ----------------------------------------------------------------------- |
| [architecture.md](architecture.md)   | Processes, modules, threads, and how the UI and Rust core talk          |
| [via-protocol.md](via-protocol.md)   | The VIA raw HID protocol as used here, and NUT65 specifics              |
| [configurator.md](configurator.md)   | The configurator UI: keymap, lighting, macros, tester, settings         |
| [profiles.md](profiles.md)           | Per-app profiles and hotkeys: settings file, bindings, macros, lighting |
| [screen-colour.md](screen-colour.md) | Backlight that follows the screen                                       |
| [plugins.md](plugins.md)             | Plugins: who gets the lights, what each shows, writing your own         |
| [usage-monitor.md](usage-monitor.md) | Claude Code and Codex usage, hooks and task progress                    |
| [packaging.md](packaging.md)         | Development environment, CI, releases, installers, OS setup             |

## Goals

- Keep keyboard configuration local and offline. Optional provider integrations use the user's
  installed clients and their existing accounts.
- Install and use easily on Windows and Linux; macOS may follow.
- Start with the Weikav NUT65 (vendor `0x342D`, product `0xE51A`) and grow to other VIA
  keyboards through their VIA definitions.
- Keep running in the background, so per-app behaviour works while the window is closed.

## Status

| #   | Feature                                                                       | Status                                                                                                                                                                                                                       |
| --- | ----------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| —   | Configurator: keymap, macros, lighting, key tester, backups                   | Done. Carried over from the earlier web app; runs on the Rust core's HID. See [configurator.md](configurator.md).                                                                                                            |
| 1   | Per-app customization and macros                                              | Done. See [profiles.md](profiles.md). Not yet tried on the real keyboard; the Windows code is compile- and lint-checked only.                                                                                                |
| 2   | Backlight that follows what is on screen                                      | Done. See [screen-colour.md](screen-colour.md). Not yet tried on the real keyboard; the Windows code is compile- and lint-checked only.                                                                                      |
| 3   | Light bar that follows music                                                  | Done, as a [plugin](plugins.md#built-in-plugins). Needs the firmware extension; without it, it can light the keys. Not yet tried with real sound or on the keyboard.                                                         |
| 4   | Always on in the background                                                   | Done: tray icon, close to tray, start at login. See [architecture.md](architecture.md#background-service).                                                                                                                   |
| 5   | Control the light bar where VIA cannot                                        | Shared effects and shortcuts on stock firmware. Direct settings need the [extension](via-protocol.md#the-light-bar). Hardware untested.                                                                                      |
| 6   | Public repository and releases anyone can install                             | Repository and release workflow done; no release published yet, and no licence chosen                                                                                                                                        |
| 7   | Claude Code and Codex usage monitor                                           | Done, as a [plugin](usage-monitor.md). Needs the firmware extension. Live accounts and hardware untested.                                                                                                                    |
| 8   | Preview shows the colours the keyboard shows                                  | Done: calculated as the firmware does, or read from the LEDs with the firmware extension. See [configurator.md](configurator.md#lighting). Not yet compared with the real keyboard.                                          |
| 9   | Hotkeys, macros and several keyboards                                         | Done. See [profiles.md](profiles.md#hotkeys-tab).                                                                                                                                                                            |
| 10  | One-click RGB off                                                             | Done: header, tray and hotkey. See [architecture.md](architecture.md#lights).                                                                                                                                                |
| 11  | Ambient light from the screen on the light bar                                | Done, as a [plugin](plugins.md#built-in-plugins). Same limits as 3.                                                                                                                                                          |
| 12  | Plugins, and drivers for other keyboards                                      | Done. See [plugins.md](plugins.md) and [architecture.md](architecture.md#supporting-another-keyboard).                                                                                                                       |
| 13  | Lights that follow processor and graphics card temperatures                   | Done, as a [plugin](plugins.md#system-monitor). Colours the keys on stock firmware too. Readings checked on a Windows 11 PC, except the processor's temperature.                                                             |
| 14  | Progress of copies, downloads, songs and films                                | Done, as a [plugin](plugins.md#progress). Readings checked on Windows 11 and on a Linux message bus. Same limits as 3 on the keyboard.                                                                                       |
| 15  | Signals from scripts                                                          | Done, as a [plugin](plugins.md#signals). Same limits as 3 on the keyboard.                                                                                                                                                   |
| 16  | Lights out while away, dimmer at night                                        | Done. See [architecture.md](architecture.md#lights). The sources were checked on Windows 11 and on Sway.                                                                                                                     |
| 17  | Tap, hold and double-tap hotkeys                                              | Done. See [profiles.md](profiles.md#tap-hold-and-double-tap). Tried on Windows 11 with a made-up key; on Linux only in unit tests.                                                                                           |
| 18  | Overlay with the hotkeys                                                      | Done. See [profiles.md](profiles.md#overlay). Tried on Linux (X11) only.                                                                                                                                                     |
| 19  | Microphone light and mute hotkey                                              | Done, as a [plugin](plugins.md#microphone). Reading it was checked on Windows 11; muting was not tried.                                                                                                                      |
| 20  | Hotkeys for apps, windows, volume and profiles                                | Done. See [profiles.md](profiles.md#actions). Apps and windows tried on Windows 11, KDE and Sway.                                                                                                                            |
| 21  | One backup for everything                                                     | Done. See [configurator.md](configurator.md#settings).                                                                                                                                                                       |
| 22  | Focus timer                                                                   | Done, as a [plugin](plugins.md#focus-timer). Same limits as 3 on the keyboard.                                                                                                                                               |
| 23  | Forms for external plugins, found while running                               | Done. See [plugins.md](plugins.md#writing-a-plugin-as-a-program).                                                                                                                                                            |
| 24  | Typing statistics                                                             | Done. See [configurator.md](configurator.md#key-tester).                                                                                                                                                                     |
| 25  | Lights on single keys                                                         | Done, with the [firmware extension](via-protocol.md#lighting-single-keys) only. Hardware untested.                                                                                                                           |
| 26  | Wayland                                                                       | Done for [apps and windows](profiles.md#wayland) and [screen colour](screen-colour.md). Apps and windows tried on KDE and Sway; GNOME not tried. Screen colour tried with a stand-in for the desktop's own window.           |
| 27  | Ignoring double presses                                                       | Done. See [configurator.md](configurator.md#key-tester). Tried in unit tests only.                                                                                                                                           |
| 28  | Text shortcuts                                                                | Done. See [profiles.md](profiles.md#text-shortcuts). Tried in unit tests only.                                                                                                                                               |
| 29  | Hotkeys for sound output, lock, sleep, screen off, staying awake              | Done. See [profiles.md](profiles.md#actions). Outputs were switched on a Linux sound server; on Windows 11 they were listed, and the one in use chosen again. Locking, sleep and screen off were not tried.                  |
| 30  | Actions from a script                                                         | Done. See [profiles.md](profiles.md#actions-from-a-script). Tried with the whole app on Linux (X11).                                                                                                                         |
| 31  | Light for notifications                                                       | Done, as a [plugin](plugins.md#notifications). Hearing them was tried on Windows 11 and on a Linux message bus. Same limits as 3 on the keyboard.                                                                            |
| 32  | Lights for volume, Caps Lock and keyboard language                            | Done, as plugins: [volume](plugins.md#volume), [Caps Lock](plugins.md#caps-lock), [language](plugins.md#keyboard-language). Volume was tried on Windows 11 and Linux, the language on Windows 11 and with one layout on X11. |
| 33  | Lighting scenes                                                               | Done. See [profiles.md](profiles.md#lighting-scenes). Tried in unit tests only.                                                                                                                                              |
| 34  | Undo, swap and copying layers in the keymap                                   | Done. See [configurator.md](configurator.md#keymap).                                                                                                                                                                         |
| 35  | Break reminder                                                                | Done, as a [plugin](plugins.md#break-reminder). Tried in unit tests only.                                                                                                                                                    |
| 36  | Computer actions on any key, from the Keymap tab                              | Done. See [configurator.md](configurator.md#keymap). Tried with a simulated keyboard only.                                                                                                                                   |
| 37  | The Fn layer on the screen                                                    | Done. See [profiles.md](profiles.md#layers). Tried with a simulated keyboard only; the window itself was not tried with it.                                                                                                  |
| 38  | Layer names, and a check for mistakes in the keymap                           | Done. See [configurator.md](configurator.md#keymap-check).                                                                                                                                                                   |
| 39  | Working without a keyboard                                                    | Done. See [configurator.md](configurator.md).                                                                                                                                                                                |
| 40  | Restore points                                                                | Done. See [configurator.md](configurator.md#settings). Tried with a simulated keyboard only.                                                                                                                                 |
| 41  | Saying why a keyboard cannot be opened                                        | Done. See [configurator.md](configurator.md). Not tried: a keyboard that another program holds on Windows.                                                                                                                   |
| 42  | Routines: actions inside macros                                               | Done. See [profiles.md](profiles.md). Tried in unit tests and in the browser only.                                                                                                                                           |
| 43  | Automations                                                                   | Done. See [profiles.md](profiles.md#automations). Tried in unit tests and in the browser only: real locking, sleep and app switches were not.                                                                                |
| 44  | Keeping the user's own lighting safe                                          | Done. See [architecture.md](architecture.md#the-users-own-lighting). Tried with a simulated keyboard only, whose rules were checked against QMK's source.                                                                    |
| 45  | Any key as a modifier                                                         | Done. See [profiles.md](profiles.md). Tried in unit tests, also with many random sequences of keys, and in the browser only: not yet with the real Windows key hook.                                                         |
| 46  | Store apps, and a Windows key hook that recovers                              | Done. See [profiles.md](profiles.md). Not tried live.                                                                                                                                                                        |
| 47  | Labels: a word on the screen after a hotkey                                   | Done. See [profiles.md](profiles.md#labels). Tried in the browser only: that the window never takes the focus on Windows was not.                                                                                            |
| 48  | The App card, the problem report and quitting                                 | Done. See [configurator.md](configurator.md#settings). Tried in unit tests and in the browser only.                                                                                                                          |
| 49  | Sharing a profile                                                             | Done. See [profiles.md](profiles.md#sharing-a-profile). Tried in unit tests, with files made to do harm, and in the browser.                                                                                                 |
| 50  | Hotkeys worth a look, and finding one by its keys                             | Done. See [profiles.md](profiles.md). What Windows keeps to itself was not tried live.                                                                                                                                       |
| 51  | Changing the selected text                                                    | Done. See [profiles.md](profiles.md#changing-the-selected-text). Tried with a stand-in for apps, and the clipboard itself in containers (X11, Sway, Wine); not in real apps.                                                 |
| 52  | Any character on Linux, through the borrowed clipboard                        | Done. See [profiles.md](profiles.md#borrowing-the-clipboard). Not tried on GNOME and KDE.                                                                                                                                    |
| 53  | Push to talk, and muting while a key is held                                  | Done. See [profiles.md](profiles.md#push-to-talk). Tried with a stand-in for the sound service; not with a real microphone.                                                                                                  |
| 54  | Automations when a call begins or ends                                        | Done. See [profiles.md](profiles.md#automations). Not tried in a real call.                                                                                                                                                  |
| 55  | The volume of the app in front                                                | Done. See [profiles.md](profiles.md#the-volume-of-the-app-in-front). Not tried live.                                                                                                                                         |
| 56  | Profiles for windows with some title only                                     | Done. See [profiles.md](profiles.md#windows-with-some-title-only). Tried on X11 in a container; not on Windows, KDE, Sway or GNOME.                                                                                          |
| 57  | Legends in the computer's layout                                              | Done. See [configurator.md](configurator.md). Tried on X11 in a container with nine layouts; not on Windows. Wayland does not tell the layout.                                                                               |
| 58  | A key for each keyboard layout, and typing the last word again in another one | Done. See [profiles.md](profiles.md#typed-in-the-wrong-layout). Tried on X11 in a container; on Windows, KDE Plasma and GNOME only compiled.                                                                                 |
| 59  | Apps chosen by their names                                                    | Done. See [profiles.md](profiles.md#opening-apps). Not tried with a real Start menu, Store app or Linux menu.                                                                                                                |
| 60  | An app's key pressed again goes to its next window                            | Done. See [profiles.md](profiles.md#pressing-the-key-again). Not tried live; not possible on GNOME with Wayland.                                                                                                             |
| 61  | Profiles where only their own hotkeys work, and keys that do nothing          | Done. See [profiles.md](profiles.md#only-this-profiles-hotkeys). The swallowed Windows key was not tried live.                                                                                                               |
| 62  | Offering the keymap back that a firmware update has reset                     | Done. See [configurator.md](configurator.md#after-a-firmware-update). Not tried with a real reset.                                                                                                                           |
| 63  | A list of what works on this computer                                         | Done. See [configurator.md](configurator.md#does-everything-work-here). Not tried on a real desktop.                                                                                                                         |
| 64  | Trying hotkeys in the app's own window                                        | Done. See [profiles.md](profiles.md#trying-hotkeys). Not tried live.                                                                                                                                                         |

### Verified so far

All of this runs in Docker and on CI:

- 779 UI unit and component tests, at about 95% statement coverage;
- 35 Playwright end-to-end tests;
- a standalone C test for the optional firmware extension;
- 451 Rust unit tests;
- clippy with warnings as errors for Linux and Windows;
- Linux deb and rpm packages build.

Not yet verified: running on the real keyboard, the whole app on Windows (only parts of its core were tried there), building and flashing the
firmware extension, recording real sound, and the AppImage and NSIS
builds, which only the release workflow produces.

## Terms

| Term         | Meaning                                                                                       |
| ------------ | --------------------------------------------------------------------------------------------- |
| VIA          | QMK's protocol and JSON format for configuring a keyboard live, over raw HID                  |
| Definition   | A keyboard's VIA JSON: matrix, layout, and custom menus such as lighting                      |
| Custom value | A setting in a definition's menus, addressed as `[channel, id]`; NUT65 brightness is `[3, 1]` |
| Profile      | Key bindings and lighting for some apps, or for every app (the default profile)               |
| Resting      | Profiles step aside while the rust-via window is in front                                     |
| Plugin       | A feature that draws on the lights in the background, built in or a program of its own        |
| Driver       | What the core knows about a model of keyboard beyond plain VIA                                |
| Core         | The Rust side of the app (`src-tauri/`)                                                       |
