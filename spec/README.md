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

| #   | Feature                                                     | Status                                                                                                                                                                              |
| --- | ----------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| —   | Configurator: keymap, macros, lighting, key tester, backups | Done. Carried over from the earlier web app; runs on the Rust core's HID. See [configurator.md](configurator.md).                                                                   |
| 1   | Per-app customization and macros                            | Done. See [profiles.md](profiles.md). Not yet tried on the real keyboard; the Windows code is compile- and lint-checked only.                                                       |
| 2   | Backlight that follows what is on screen                    | Done. See [screen-colour.md](screen-colour.md). Not yet tried on the real keyboard; the Windows code is compile- and lint-checked only.                                             |
| 3   | Light bar that follows music                                | Done, as a [plugin](plugins.md#built-in-plugins). Needs the firmware extension; without it, it can light the keys. Not yet tried with real sound or on the keyboard.                |
| 4   | Always on in the background                                 | Done: tray icon, close to tray, start at login. See [architecture.md](architecture.md#background-service).                                                                          |
| 5   | Control the light bar where VIA cannot                      | Shared effects and shortcuts on stock firmware. Direct settings need the [extension](via-protocol.md#the-light-bar). Hardware untested.                                             |
| 6   | Public repository and releases anyone can install           | Repository and release workflow done; no release published yet, and no licence chosen                                                                                               |
| 7   | Claude Code and Codex usage monitor                         | Done, as a [plugin](usage-monitor.md). Needs the firmware extension. Live accounts and hardware untested.                                                                           |
| 8   | Preview shows the colours the keyboard shows                | Done: calculated as the firmware does, or read from the LEDs with the firmware extension. See [configurator.md](configurator.md#lighting). Not yet compared with the real keyboard. |
| 9   | Hotkeys, macros and several keyboards                       | Done. See [profiles.md](profiles.md#hotkeys-tab).                                                                                                                                   |
| 10  | One-click RGB off                                           | Done: header, tray and hotkey. See [architecture.md](architecture.md#lights).                                                                                                       |
| 11  | Ambient light from the screen on the light bar              | Done, as a [plugin](plugins.md#built-in-plugins). Same limits as 3.                                                                                                                 |
| 12  | Plugins, and drivers for other keyboards                    | Done. See [plugins.md](plugins.md) and [architecture.md](architecture.md#supporting-another-keyboard).                                                                              |
| 13  | Lights that follow processor and graphics card temperatures | Done, as a [plugin](plugins.md#system-monitor). Colours the keys on stock firmware too. Readings checked on a Windows 11 PC, except the processor's temperature.                    |
| 14  | Progress of copies, downloads, songs and films              | Done, as a [plugin](plugins.md#progress). Readings checked on Windows 11 and on a Linux message bus. Same limits as 3 on the keyboard.                                              |

### Verified so far

All of this runs in Docker and on CI:

- 351 UI unit and component tests, at about 94% statement coverage;
- 12 Playwright end-to-end tests;
- a standalone C test for the optional firmware extension;
- 107 Rust unit tests;
- clippy with warnings as errors for Linux and Windows;
- Linux deb and rpm packages build.

Not yet verified: running on the real keyboard, running on Windows, building and flashing the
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
