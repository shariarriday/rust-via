# AGENTS.md

Guidance for coding agents and contributors working on rust-via. What the app does, and how, is
in [spec/](spec/README.md); keep it in step with the code.

rust-via is a desktop app for VIA keyboards, starting with the Weikav NUT65. It is a Tauri app:

- a Rust core in `src-tauri/` talks to the keyboard over raw HID and runs per-app profiles in the
  background, and plugins that draw on its lights;
- a Svelte 5 + TypeScript UI in `src/` configures the keyboard.

It targets Windows and Linux. It should stay easy to extend to other VIA keyboards.

## Ground rules

- **Build and test in Docker only.** Do not install Rust, Node or build tools on the host. Cargo's
  registry, git checkouts and target directory live in Docker volumes, not on the host drive, to
  keep builds fast. Windows binaries come from GitHub Actions; locally, the Windows code is
  checked with clippy for `x86_64-pc-windows-gnu`.
- **Keep code concise and easy to read.**
  - Prefer small modules, plain data and short functions.
  - Comments explain why, not what.
  - Every `unsafe` block has a `// SAFETY:` comment.
- **Every change comes with tests**, and `docker compose run --rm check` must pass before a
  commit. Run the e2e suite too when a UI flow changes.
- **Make small, focused commits** with imperative subjects, for example "Add the Profiles tab".
  Add a body when the reason is not obvious.
- **No AI attribution anywhere.** No `Co-Authored-By` trailers for an AI, and no "generated
  with" or "written by" lines, in commits, pull requests, code or docs.
- **Never commit** build output or secrets: `node_modules`, `dist`, `coverage`, `test-results`,
  `playwright-report`, `src-tauri/target`, `src-tauri/gen`, `.env` files and keys.
- **Never wear out the keyboard's memory.**
  - Profile lighting uses VIA `set_value` without `save`, and is put back when profiles rest,
    pause or the app quits.
  - Only the user's own edits in the configurator are saved, and they are debounced.
- **Both platforms, always.** Rust code must lint cleanly for Linux and Windows; `verify:rust`
  checks both. Platform code lives in `src-tauri/src/platform/` behind the same small API, and
  helpers used by one OS only are `cfg`-gated so the other has no dead code.

## Commands

| Task                                             | Command                                              |
| ------------------------------------------------ | ---------------------------------------------------- |
| Everything CI checks (lint, types, tests, build) | `docker compose run --rm check`                      |
| End-to-end tests (Playwright)                    | `docker compose run --rm e2e`                        |
| UI in a browser, demo keyboard                   | `docker compose up ui`, then <http://localhost:5173> |
| Shell with Node and Rust                         | `docker compose run --rm dev`                        |
| Rust only (inside `dev`)                         | `npm run verify:rust`                                |
| Tests for Windows, to run there (inside `dev`)   | `npm run build:windows-tests`                        |
| Linux packages (inside `dev`)                    | `npx tauri build --bundles deb,rpm`                  |
| Format (inside `dev`)                            | `npm run format`, and `cargo fmt` in `src-tauri/`    |

Rebuild the image with `docker compose build check` after changing the `Dockerfile`. On Git Bash
for Windows, prefix commands with `MSYS_NO_PATHCONV=1` so container paths are not rewritten.

## Where things are

| Path                     | What                                                                     |
| ------------------------ | ------------------------------------------------------------------------ |
| `src-tauri/src/`         | Rust core: profile engine, background service, tray                      |
| `src-tauri/src/device`   | HID, and a driver for each keyboard that needs one                       |
| `src-tauri/src/lighting` | Who gets the lights; the only code that sends lighting to the keyboard   |
| `src-tauri/src/plugins`  | Plugins, built in and external: signals, timer, progress, music and more |
| `src-tauri/src/platform` | Windows and Linux: keys, windows, screen, sound, sensors, presence       |
| `src/lib/via`            | VIA protocol client in TypeScript                                        |
| `src/lib/definition`     | VIA definition parsing, layouts, menus; built-in definitions             |
| `src/lib/device`         | What is special about a keyboard model; the simulated keyboard           |
| `src/lib/lighting`       | QMK's effects in TypeScript, and the preview that uses them              |
| `src/lib/plugins`        | Plugin settings and readings; stand-ins for the demo                     |
| `src/lib/profiles`       | Profiles and hotkeys, and what hotkeys can do                            |
| `src/lib/typing`         | Typing statistics                                                        |
| `src/lib/keycodes`       | QMK keycode names and encoding for both generations; the keymap check    |
| `src/lib/layers`         | Layers on the screen while their key is held                             |
| `src/lib/app`            | The app itself: starting at login, quitting, labels, the problem report  |
| `src/lib/state`          | UI state: keyboard controller, profiles, plugins, toasts, confirmations  |
| `src/lib/native`         | Bridge to the Rust core (Tauri commands and events)                      |
| `src/components`         | Svelte components, one folder per tab                                    |
| `src/test`               | Test helpers: simulated keyboard fixtures, `FakeNative`                  |
| `e2e/`                   | Playwright tests against the browser build, some with a stand-in core    |
| `examples/plugins`       | An external plugin to start from                                         |
| `firmware/nut65`         | Optional firmware extension: drawing on the light bar, reading the LEDs  |
| `udev/`                  | Linux udev rule shipped in the deb and rpm packages                      |
| `spec/`                  | What is implemented, and how                                             |

[spec/architecture.md](spec/architecture.md) explains how the pieces fit together.

## Conventions

**Rust**

- Edition 2024. Errors use `anyhow`, with context that names what failed, such as
  `profile "Code": binding "F1": unknown key "nope"`. These messages reach the user unchanged.
- Shared state is `Arc<Mutex<_>>`, locked through `crate::lock`, which survives poisoning. The
  engine lock is taken for every key press, so hold it briefly and never across I/O.
- Only `lighting/` changes the keyboard's lighting. Everything else tells `Lights` what it wants.
- Depend on the traits (`Via`, `Driver`, `Strip`, `Plugin`, `Effect`), not on what implements them.
  Parts are connected in `main.rs::start` only.
- The engine (`engine.rs`) is pure logic with unit tests. Platform code only feeds it key events
  and performs the steps it returns.
- Keys are QMK basic keycodes (`keys::Key`). The table in `keys.rs` maps each one to an evdev
  code and a Windows scan code; add new keys there, with a test.

**TypeScript and Svelte**

- Use Svelte 5 runes. State lives in classes in `src/lib/state` and components stay thin.
- Hardware sits behind `RawHidDevice` (`src/lib/hid/types.ts`). Tests use `SimulatedKeyboard`
  and `FakeNative` instead of real devices, so the whole UI runs in jsdom and in the browser
  demo.
- Test through what the user sees: roles, labels and text (`@testing-library/svelte`).
- Formatting is Prettier and ESLint; `npm run lint` must be clean.

## Adding another VIA keyboard

1. Add its VIA definition JSON to `src/lib/definition/builtin/` and list it in `index.ts`. Users
   can also load a definition at runtime in Settings.
2. If the keyboard has more than its definition describes, such as the NUT65 light bar, extend
   `KeyboardModel` in `src/lib/device/` and list it in `models.ts`.
3. If the core should use that too, implement `Driver` in `src-tauri/src/device/` and list it in
   `DRIVERS`.
4. Add its vendor and product id to `udev/70-rust-via.rules`, for the hidraw and input lines.

Profiles, hotkeys, RGB off and plugins that light the keys work from the definition alone.

## Adding a plugin

See [spec/plugins.md](spec/plugins.md#adding-a-built-in-plugin).

## Releasing

Bump `version` in `package.json`; Tauri reads it from there. Then push a `v*` tag. The release
workflow builds the Windows installer (NSIS) and the Linux deb, rpm and AppImage into a draft
GitHub release to review and publish.
