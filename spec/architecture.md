# Architecture

rust-via is one Tauri v2 process:

- the **Rust core** owns the keyboard connection and runs per-app profiles;
- a **web view** shows the Svelte UI.

The UI never touches HID itself: every VIA report goes through the core.

```mermaid
flowchart LR
  subgraph UI["Web view (Svelte 5)"]
    Tabs[Tabs] --> Controller[KeyboardController]
    Tabs --> Store[ProfilesStore]
    Controller --> Client[ViaClient → CommandChannel]
    Client --> NK[NativeKeyboard]
  end
  subgraph Core["Rust core"]
    Cmd[Tauri commands] --> Conn[device::Connection]
    Watch[device::watch] --> Conn
    BG[Background] --> Engine[Engine]
    BG --> Light[Lighting] --> Conn
    Keys[platform key watcher] --> Engine
  end
  NK -- via_request --> Cmd
  Store -- get/save/pause profiles --> Cmd
  Watch -- keyboard-changed --> UI
  BG -- profiles-status --> UI
  Conn -- raw HID --> KB[(Keyboard)]
```

## Rust core (`src-tauri/src`)

| Module                | Responsibility                                                                                                                |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------- |
| `main.rs`             | Tauri setup: plugins, commands, window and tray wiring; puts lighting back on exit                                            |
| `device.rs`           | Finds VIA interfaces, opens one, sends a request and waits for its reply; `Connection` is shared and serializes requests      |
| `profiles.rs`         | The settings file (`Config`), checking it (`compile`) into lookup-ready `Compiled` profiles, atomic saving                    |
| `engine.rs`           | Pure logic: given the app in front and a key event, pass the key or return the steps to perform                               |
| `keys.rs`             | Keys as QMK basic keycodes, with evdev and Windows scan codes; modifiers                                                      |
| `macros.rs`           | Parses macro text into steps                                                                                                  |
| `screen.rs`           | Screen colour: its settings, and turning screen samples into an eased keyboard colour                                         |
| `lighting.rs`         | Applies profile lighting with VIA `set_value`, remembering and restoring the keyboard's own values                            |
| `background.rs`       | The background service: follows the app in front, rests in its own window, applies lighting and screen colour, reports status |
| `platform/mod.rs`     | Runs commands; performs steps; sends quick steps at once and slow ones to a worker                                            |
| `platform/windows.rs` | Low-level keyboard hook, `SendInput`, foreground process name, GDI screen sampling                                            |
| `platform/linux.rs`   | evdev grab plus uinput virtual keyboard, X11 active-window process name, X11 screen sampling                                  |
| `tray.rs`             | Tray icon and menu                                                                                                            |

### Threads

| Thread                              | Period or trigger                                                     | Work                                                                                                                           |
| ----------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| Tauri main                          | events                                                                | Window, tray, commands from the UI                                                                                             |
| `device::watch`                     | every 1 s                                                             | Connects to the first VIA keyboard that opens; drops it when unplugged; emits `keyboard-changed`                               |
| `Background::watch`                 | every 250 ms, or at the screen colour rate while following the screen | Reads the app in front, sets the engine's app and resting state, samples the screen when asked, applies lighting, emits status |
| Step worker                         | queued steps                                                          | Performs steps that wait or start programs, in order                                                                           |
| Windows hook thread                 | key events                                                            | Runs the low-level hook's message loop; asks the engine and performs quick steps inside the hook                               |
| Linux key supervisor                | every 1 s                                                             | Grabs the keyboard's input devices while any profile binds keys, and lets go when none do                                      |
| Linux reader (one per input device) | key events                                                            | Reads events, asks the engine, and passes keys through the virtual keyboard or performs the steps                              |

`engine` is the only lock taken on every key press. It is held only for the engine call, never
across I/O. `Connection` holds its lock for a whole request and reply, so the UI's requests and the
background's lighting changes never interleave.

### Commands and events

The UI reaches the core through Tauri commands (`src/lib/native/index.ts`):

| Command           | Does                                                                                                          |
| ----------------- | ------------------------------------------------------------------------------------------------------------- |
| `keyboard`        | The connected keyboard (`path`, `vendorId`, `productId`, `name`), or `null`                                   |
| `via_request`     | Sends one 32-byte VIA report and returns the 32-byte reply                                                    |
| `get_profiles`    | The profiles settings (`Config`)                                                                              |
| `save_profiles`   | Checks and saves edited profiles; fails with a readable reason when one is invalid                            |
| `profiles_status` | The current `Status`                                                                                          |
| `pause_profiles`  | Pauses or resumes every profile; also updates the tray                                                        |
| `screen_displays` | The displays screen colour can follow (`name`, `width`, `height`, `primary`), primary first                   |
| `usage_status`    | Settings, latest readings, provider setup path and light bar status for the [usage monitor](usage-monitor.md) |
| `save_usage`      | Validates and saves monitor settings separately from profiles                                                 |

The core emits two events:

- `keyboard-changed` carries the connected keyboard or `null`.
- `profiles-status` carries a `Status` whenever it changes. A `Status` holds:
  - `paused` and `resting`;
  - `app`, the last app in front other than rust-via;
  - `profile`;
  - `screen`, whether the keyboard's colour follows the screen now;
  - `recentApps`, up to 12;
  - `problems`, the messages shown in the Profiles tab.

The capability file allows only `core:default`, and the content security policy allows only the
app's own resources and IPC.

## Background service

- **Single instance:** a second launch shows the existing window instead of starting again.
- **Start at login:** turned on at the first launch of a release build, and toggled from the tray.
  It starts the app with `--hidden`, which keeps the window hidden.
- **Close to tray:** closing the window hides it. The app quits only from the tray's _Quit_.
- **Tray menu:** _Open rust-via_, _Pause profiles_, _Start at login_ and _Quit_. Left-clicking
  the icon opens the window.
- **Quitting:** the keyboard's own lighting is put back.
- **Usage monitor** runs on a separate worker in `src-tauri/src/usage/`. It uses the background
  service's foreground, resting and paused state. The `--usage` status line and task helpers
  exit before Tauri starts so they never open or refocus the window.

## UI (`src`)

The UI is layered so everything above the device can run against a simulated keyboard:

```text
components/          tabs and widgets
lib/state            KeyboardController, ProfilesStore, toasts, confirmations
lib/services         KeyboardService: reads and writes keymap, macros, menu values
lib/via              ViaClient: VIA commands, protocol versions, buffer reads and writes
lib/hid              CommandChannel: one request at a time, reply matching, timeouts
RawHidDevice         NativeKeyboard (via the core) | SimulatedKeyboard (demo, tests)
```

- `App.svelte` follows `keyboard-changed` and connects automatically.
- The profiles store lives as long as the app, so unsaved profile edits survive switching tabs.
- While profiles rest, the app reads the lighting values again, so the Lighting tab shows the
  keyboard's own values.
- In a plain browser there is no core: the UI offers the demo keyboard and says that the desktop
  app is needed for a real one.
