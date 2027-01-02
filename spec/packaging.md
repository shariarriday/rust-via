# Development, CI and releases

## Development environment

Everything builds and runs in Docker; the host needs only Docker and git. The image (`Dockerfile`)
is based on `rust:1-bookworm` and adds:

- Node 24;
- the libraries Tauri needs on Linux: WebKitGTK 4.1, AppIndicator, librsvg, libxdo and libudev;
- `mingw-w64` and the `x86_64-pc-windows-gnu` target, so the Windows code is linted locally;
- `clippy` and `rustfmt`.

`docker-compose.yml` defines four services that share the source folder:

| Service | Runs                                                                         |
| ------- | ---------------------------------------------------------------------------- |
| `check` | `npm run verify`: everything CI checks                                       |
| `dev`   | A shell with Node and Rust                                                   |
| `ui`    | Vite on <http://localhost:5173> (browser build, demo keyboard), with polling |
| `e2e`   | Playwright in Microsoft's Playwright image                                   |

Build data stays in named Docker volumes, never on the host drive:

- `node_modules`;
- the cargo registry and git checkouts;
- `CARGO_TARGET_DIR=/cargo/target`.

Keeping it off the host keeps builds fast on Windows hosts. The entrypoint reinstalls
`node_modules` only when `package-lock.json` changes.

### Quality gates

`npm run verify`, which `check` runs, stops at the first failure:

1. ESLint and Prettier;
2. `svelte-check` with warnings as errors, and `tsc` for the Node config;
3. Vitest with coverage: unit and component tests, in jsdom;
4. the Vite production build;
5. `verify:rust`:
   - `cargo fmt --check`;
   - clippy for Linux and for Windows, with warnings as errors;
   - `cargo test`.

The e2e suite (`docker compose run --rm e2e`) drives the browser build in Chromium: the connect
screen, the demo keyboard and the main flows.

### Tests on Windows

`docker compose run --rm dev npm run build:windows-tests` builds the core's tests for Windows and puts them in
`windows-tests/`: `rust-via-tests.exe`, and `WebView2Loader.dll`, which has to stay beside it. Nothing is
installed for it. To run them on a Windows computer:

- **`rust-via-tests.exe`** runs the default tests, which disturb nobody. With `--nocapture` they say what they
  found.
- **`rust-via-tests.exe --ignored --list`** lists the others, and **`--ignored --exact <name>`** runs one of them.
- **Never a bare `--ignored`:** it runs all of those at once. They watch the keys for an instant, tap one that no
  app knows, show a tiny window, start programs, use the clipboard, change the brightness, ask the sound devices
  and listen on the computer's own network.

What the default tests do on the computer they run on:

- **They read:** how many apps the Start menu has and how many windows are open, whether an app is in front, and
  whether their names can be told; whether the desktop answers; the keyboard layouts; the size, place and scale
  of the displays; which HID devices there are, by asking each who it is, as the app does; the loads and
  temperatures; how long nobody has used the computer, and whether it is locked; the time; and how the computer
  sleeps.
- **They say** only numbers, sizes and yes or no: no names of programs, windows, keyboards, displays or people,
  and no paths. Only one that fails may name its own temporary folder, which has the name of the user in it.
- **They write** only to folders of their own in the temporary folder, and remove them.
- **They never** press or watch keys, show a window, look at the screen, listen, use the clipboard or the
  network, start a program, change a setting, or send anything to a keyboard's lights or keymap.

New tests have to keep to that: whatever a user at the computer could notice, or would want to be asked about,
is `#[ignore]`d, with the reason.

## CI (`.github/workflows/ci.yml`)

It runs on pushes to `main` and on pull requests, in three jobs:

- **verify:** builds the image and runs `check`;
- **windows:** runs the [core's tests on Windows](#tests-on-windows), without Docker;
- **e2e:** runs Playwright, and uploads the report when it fails.

The others use the same Docker setup as local development.

## Releases (`.github/workflows/release.yml`)

- **Trigger:** pushing a `v*` tag, or starting the workflow by hand.
- **Builds:** on `windows-latest` and `ubuntu-22.04`. The older Ubuntu keeps the Linux builds
  compatible with older distributions.
- **Tools:** `tauri-apps/tauri-action`, with Node 24, stable Rust and a Rust cache.
- **Output:** a **draft** release named `rust-via v<version>`, to review before publishing.

| Artifact    | Notes                                                                                                 |
| ----------- | ----------------------------------------------------------------------------------------------------- |
| NSIS `.exe` | Installs for the current user, no administrator needed. Not code-signed yet, so SmartScreen may warn. |
| `.deb`      | Installs the udev rule and reloads udev (`postinst.sh`)                                               |
| `.rpm`      | Same as the deb                                                                                       |
| `.AppImage` | Portable; the udev rule is installed by hand                                                          |

The version comes from `package.json` (`tauri.conf.json` points at it). Release builds use LTO,
`opt-level = "s"` and stripped symbols. The Linux binary is about 6 MB, and the deb about 2.6 MB.

**App identity:**

- product name `rust-via`, identifier `io.github.rustvia`, which also names the config folder;
- the main window is 1280×860, at least 720×560, and starts hidden when launched with `--hidden`;
- the icon is one SVG in `scripts/generate-icons.mjs`. The script renders the favicon and
  `src-tauri/icons/app-icon.png`, which `tauri icon` turns into the platform icons.

## Linux access

`udev/70-rust-via.rules` gives the logged-in user (`uaccess`) access to three things:

| Rule                                | Needed for                                       |
| ----------------------------------- | ------------------------------------------------ |
| `hidraw` nodes of 342d:e51a         | VIA: the whole configurator and profile lighting |
| `input` `event*` nodes of 342d:e51a | Reading the keyboard's keys for key bindings     |
| `/dev/uinput`                       | The virtual keyboard that types for bindings     |

Access to `/dev/uinput` lets any program of that user type, as Steam's controller support also
does; the README says so.

The deb and rpm install the rule to `/usr/lib/udev/rules.d/`. After installing, `postinst.sh`
reloads the rules and re-triggers only the `hidraw`, `input` and `misc` subsystems. To support
another keyboard, add its two id lines.

The packages also recommend, and work without:

- `pulseaudio-utils`: `parec` lets the music plugin hear the computer's sound, and `pactl` sets and
  follows the volume, switches the sound output and tells whether the microphone is in use;
- GStreamer with its PipeWire plugin: reading the screen on Wayland.

## Files on the user's machine

| What              | Windows                                                                    | Linux                                       |
| ----------------- | -------------------------------------------------------------------------- | ------------------------------------------- |
| Profiles          | `%APPDATA%\io.github.rustvia\profiles.json`                                | `~/.config/io.github.rustvia/profiles.json` |
| Unusable settings | `profiles.json.broken`, then `-2` to `-10`; the same for other files       | same                                        |
| Unread notice     | `profiles.notice.json`, same folder                                        | same                                        |
| Other settings    | `plugins.json`, `lights.json`, `keyboard.json`, `typing.json`, same folder | same, and `screen-token` on Wayland         |
| Your own lighting | `own-lighting.json`, same folder, while something else shows               | same                                        |
| On the screen     | `layers.json`, `label.json`, same folder                                   | same                                        |
| Restore points    | `history\`, same folder: the last 20 copies of the setup                   | `history/`, same folder                     |
| Word from scripts | `%USERPROFILE%\.rust-via\`                                                 | `~/.rust-via/`                              |
| External plugins  | `plugins\`, same folder                                                    | `plugins/`, same folder                     |
| Added definitions | The web view's local storage                                               | same                                        |
| First start seen  | The web view's local storage                                               | same                                        |
| US legends chosen | The web view's local storage                                               | same                                        |
| Keyboards seen    | The web view's local storage: first keymap, serial number, fingerprint     | same                                        |
| Start at login    | Registry run key, from the autostart plugin                                | `~/.config/autostart/` entry                |

Nothing here leaves the computer. Profiles and restore points are plain JSON and hold everything typed
into the app, including text shortcuts: mind that before passing them on.

A keyboard without a rule on Linux is noticed by the app, which shows the lines to add for its ids
(`src/lib/device/access.ts`, tested against the rules file). They go into a file of their own, because a
file in `/etc/udev/rules.d/` replaces the packaged one of the same name. The app never runs anything as
administrator.
