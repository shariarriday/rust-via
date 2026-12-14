# rust-via

A small desktop app that configures VIA keyboards and makes them follow the app you are using.
It is built for the Weikav NUT65 and works with other VIA keyboards once you load their VIA
definition. It is not affiliated with the VIA project.

- **Configure the keyboard:** keymap and layers, macros, lighting and a key tester. The app talks
  to the keyboard over USB and nothing goes online.
- **Per-app profiles:** remap keys, bind shortcuts to macros or commands, and switch the lighting,
  depending on the app in front.
- **Always ready:** the app lives in the tray and starts at login, so profiles keep working with the
  window closed.

## Install

Download the file for your system from the [Releases](../../releases) page.

| System                    | File                                                            |
| ------------------------- | --------------------------------------------------------------- |
| Windows 10 and 11         | `rust-via_<version>_x64-setup.exe`                              |
| Debian, Ubuntu, Mint      | `rust-via_<version>_amd64.deb`                                  |
| Fedora, openSUSE          | `rust-via-<version>-1.x86_64.rpm`                               |
| Other Linux distributions | `rust-via_<version>_amd64.AppImage` (needs the udev rule below) |

**Windows:** the installer is not code-signed yet, so SmartScreen may warn about it. Choose
_More info_, then _Run anyway_.

**Linux:** the deb and rpm packages install a udev rule that lets the logged-in user reach the
keyboard and `/dev/uinput`. Replug the keyboard after installing. `/dev/uinput` lets rust-via type
for you; note that any program of the logged-in user can then type, as with Steam's controller
support. With the AppImage, install the
rule yourself:

```sh
sudo cp udev/70-rust-via.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

For another VIA keyboard, copy the rule's first two lines with its vendor and product id, as shown
by `lsusb`.

## Per-app profiles

Open the **Profiles** tab. The _Default_ profile, the one profile without apps, applies everywhere.
An app profile adds to it while its app is in front; each app belongs to one profile. Apps are matched by program name, such as `code.exe` or `firefox`, ignoring
case and `.exe`, so the same profile works on Windows and Linux.

Each key binding has a trigger and an action. A trigger is a key or a shortcut such as
`Ctrl+Shift+F1` or `CAPS`. You can record it, or type QMK key names (with or without `KC_`) and the
modifiers `Ctrl`, `Shift`, `Alt` and `Win`. The actions are:

| Action      | Value                                                   | Example      |
| ----------- | ------------------------------------------------------- | ------------ |
| Act as key  | A key name                                              | `ESC`        |
| Type macro  | Text and keys, in the same syntax as keyboard macros    | `Hi{KC_ENT}` |
| Run command | A command line (run by `cmd` on Windows, `sh` on Linux) | `calc`       |

Macro syntax: plain text is typed, `{KC_ENT}` taps a key, `{KC_LCTL,KC_C}` presses a chord,
`{+KC_LSFT}` and `{-KC_LSFT}` hold and release a key, and `{250}` waits 250 ms.

**Lighting:** set the lighting up in the Lighting tab, then choose _Use current lighting_ in the
profile. A profile's lighting is applied without saving it to the keyboard. The keyboard's own
lighting comes back when you switch away, pause profiles or quit.

Profiles rest while the rust-via window is in front: keys pass unchanged and the keyboard shows its
own lighting, so you can record keys and change lighting safely. Pause profiles from the tray menu
or the Profiles tab. Problems, such as missing access to the keyboard, show in the Profiles tab. Profiles are stored in `profiles.json`:

- **Windows:** `%APPDATA%\io.github.rustvia\`
- **Linux:** `~/.config/io.github.rustvia/`

**Limits**

- **Windows:** bindings apply to every keyboard, because the system's keyboard hook cannot tell
  keyboards apart. Apps running as administrator only see changed keys if rust-via also runs as
  administrator.
- **Linux:** bindings apply to the VIA keyboard only. Telling which app is in front needs X11; on
  Wayland only the Default profile applies. Macros type text as a US layout would.
- **Keys:** Pause, LNG1 and LNG2 cannot be bound yet.

## The NUT65 light bar

The light bar under the keyboard is not part of the NUT65's VIA definition, so the app cannot set
it yet. On the keyboard, **Fn + Backspace** cycles its modes and **Fn + Delete** toggles music
mode.

## Development

Everything builds and runs in Docker; nothing else needs installing. [AGENTS.md](AGENTS.md) has the
project's rules and conventions, and [spec/](spec/README.md) describes what is implemented and how.

```sh
docker compose run --rm check     # all checks: lint, types, UI tests, build, Rust lints and tests
docker compose run --rm e2e       # end-to-end UI tests in Chromium
docker compose up ui              # the UI with a demo keyboard at http://localhost:5173
docker compose run --rm dev bash  # a shell with Node and Rust
```

Rust code is linted for both Linux and Windows inside the container. The installers are built by
the Release workflow on GitHub.

| Path                                 | What                                                   |
| ------------------------------------ | ------------------------------------------------------ |
| `src/`                               | The UI: Svelte 5 and TypeScript                        |
| `src-tauri/src/device.rs`            | VIA over raw HID, and plugging in and out              |
| `src-tauri/src/profiles.rs`          | The profiles file and its checks                       |
| `src-tauri/src/engine.rs`            | What happens to each key press                         |
| `src-tauri/src/keys.rs`, `macros.rs` | Key names and the macro syntax                         |
| `src-tauri/src/lighting.rs`          | Profile lighting, and putting the original back        |
| `src-tauri/src/background.rs`        | Follows the app in front and runs bound keys           |
| `src-tauri/src/platform/`            | Windows keyboard hook, and Linux evdev, uinput and X11 |

## Releasing

Set the version in `package.json`, then push a matching tag, such as `v0.1.0`. The Release workflow
builds the installers and attaches them to a draft release for you to review and publish.
