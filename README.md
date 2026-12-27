# rust-via

A small desktop app that configures VIA keyboards and makes them follow the app you are using.
It is built for the Weikav NUT65 and works with other VIA keyboards once you load their VIA
definition. It is not affiliated with the VIA project.

- **Configure the keyboard:** keymap and layers, macros, lighting and a key tester. The app talks
  to the keyboard over USB. Keyboard configuration works offline.
- **Per-app profiles and hotkeys:** remap keys, bind shortcuts to macros or commands, and switch the
  lighting, depending on the app in front.
- **Lights that show something:** the progress of a download or a film, Claude and Codex limits,
  temperatures, the music that is playing or the edge of your screen, and one click to turn every
  light off.
- **True colours:** the Lighting tab works out what every LED shows with the firmware's own
  arithmetic, or reads it from the keyboard where the firmware allows that.
- **Made to grow:** new light effects are plugins, in any language, and new keyboards are small
  drivers.
- **Always ready:** the app lives in the tray and starts at login, so all of this keeps working with
  the window closed.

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

| Action           | Value                                                   | Example      |
| ---------------- | ------------------------------------------------------- | ------------ |
| Act as key       | A key name                                              | `ESC`        |
| Type macro       | Text and keys, in the same syntax as keyboard macros    | `Hi{KC_ENT}` |
| Run command      | A command line (run by `cmd` on Windows, `sh` on Linux) | `calc`       |
| Play saved macro | A macro from the library in the **Hotkeys** tab         | `Greeting`   |
| Turn on or off   | Every light, or a plugin                                | `All lights` |

Macro syntax: plain text is typed, `{KC_ENT}` taps a key, `{KC_LCTL,KC_C}` presses a chord,
`{+KC_LSFT}` and `{-KC_LSFT}` hold and release a key, and `{250}` waits 250 ms.

The **Hotkeys** tab lists the hotkeys of every profile in one place, points out clashes, and keeps a
library of macros that you can record and use in several profiles.

**Lighting:** set the lighting up in the Lighting tab, then choose _Use current lighting_ in the
profile. A profile's lighting is applied without saving it to the keyboard. The keyboard's own
lighting comes back when you switch away, pause profiles or quit.

**Screen colour:** tick _Match the screen's colour_ in a profile, and the keyboard's colour follows
what is on screen while that profile is in use. Tick it in the Default profile to have it everywhere.
The _Screen colour_ card sets which display to follow, whether colourful areas count most (_Vivid_)
or the whole screen evenly (_Average_), how often it updates, how smoothly it changes, a saturation
boost, and whether brightness follows the screen too. Like profile lighting, nothing is saved to the
keyboard.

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
- **Screen colour:** the whole keyboard shows one colour. It needs X11 on Linux. Some protected
  video and exclusive full-screen games show as black to other apps, so the colour holds instead.

## The NUT65 light bar

Connect by USB and open **Lighting → Light bar**.

- Choose **Keys and bar → Splash** and type to try a shared effect. This also changes the key
  backlight. Choose **Separate lighting** to return to the keyboard's own bar animation.
- For independent control on stock firmware, check **Shortcuts**. Usually **Fn + Backspace**
  cycles the bar modes and **Fn + Delete** starts music mode. Press **Fn + Backspace** to leave
  music mode. **Assign a shortcut** lets you put either action on a different key.
- The demo and keyboards with the [optional firmware extension](firmware/nut65/README.md)
  also offer **Bar mode**, five brightness levels and a **Music mode** switch, which uses the
  keyboard's own microphone. The app never
  installs firmware. Hardware behaviour may vary by firmware revision.

## Plugins: progress, limits, temperatures, music and ambient light

Open the **Plugins** tab and turn on what you like. When several are on, the first one in the list
with something to show gets the lights. The arrows change the order.

- **Progress:** the bar fills up with a file copy, a download, an installation, a song or a film.
  Two at once share it. On Windows this needs Windows 11.
- **Claude and Codex limits:** how much of your limits is used, Claude on the left and Codex on the
  right, or the progress of a task. Codex uses the signed-in Codex CLI on PATH, which may contact
  OpenAI. For Claude Code, expand **Connect Claude Code and Codex** and add the settings it shows.
  See the [setup guide](spec/usage-monitor.md).
- **Music light:** the bar moves with what the computer plays. On Linux this needs `parec`, from the
  package `pulseaudio-utils`.
- **System monitor:** the lights change from a cool to a hot colour with the temperature, or the
  load, of your processor and graphics card. You choose both colours and temperatures.
- **Ambient screen light:** the bar continues the bottom edge of your screen. On Linux this needs
  X11.

**Processor temperature on Windows:** Windows does not hand it out. Most PCs need the free
[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) running as
administrator, with _Options > Remote Web Server > Run_ turned on. The graphics card's temperature
and all loads work without it.

Drawing on the light bar needs the [firmware extension](firmware/nut65/README.md), because the
keyboard's own firmware keeps the bar to itself. The app never installs firmware. Without it, the
plugins except the limits can still colour the keys: tick **Light the keys too**.

**RGB off** in the header, in the tray menu or on a hotkey turns every light off, and back on as it
was. Nothing is saved on the keyboard.

To write a plugin of your own, see [spec/plugins.md](spec/plugins.md) and the
[example](examples/plugins/clock).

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

| Path                                 | What                                                             |
| ------------------------------------ | ---------------------------------------------------------------- |
| `src/`                               | The UI: Svelte 5 and TypeScript                                  |
| `src-tauri/src/device/`              | VIA over raw HID, plugging in and out, and drivers for keyboards |
| `src-tauri/src/profiles.rs`          | The profiles file and its checks                                 |
| `src-tauri/src/engine.rs`            | What happens to each key press                                   |
| `src-tauri/src/keys.rs`, `macros.rs` | Key names and the macro syntax                                   |
| `src-tauri/src/lighting/`            | Who gets the lights, and putting the original back               |
| `src-tauri/src/plugins/`             | Plugins, built in and external                                   |
| `src-tauri/src/background.rs`        | Follows the app in front                                         |
| `src-tauri/src/platform/`            | Windows keyboard hook, and Linux evdev, uinput and X11; sound    |

## Releasing

Set the version in `package.json`, then push a matching tag, such as `v0.1.0`. The Release workflow
builds the installers and attaches them to a draft release for you to review and publish.
