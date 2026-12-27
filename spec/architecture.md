# Architecture

rust-via is one Tauri v2 process:

- the **Rust core** owns the keyboard connection, and runs per-app profiles and plugins;
- a **web view** shows the Svelte UI.

The UI never touches HID itself: every VIA report goes through the core.

```mermaid
flowchart LR
  subgraph UI["Web view (Svelte 5)"]
    Tabs[Tabs] --> Controller[KeyboardController]
    Tabs --> Stores[ProfilesStore, PluginsStore]
    Controller --> Client[ViaClient → CommandChannel]
    Controller --> Model[KeyboardModel]
    Client --> NK[NativeKeyboard]
  end
  subgraph Core["Rust core"]
    Cmd[commands] --> BG[Background] --> Engine
    Cmd --> Host[Plugin host] --> Plugins[Plugin × n]
    Keys[platform key watcher] --> Engine
    BG -- profile settings --> Lights
    Host -- paint --> Lights
    Lights --> Painter --> Driver
    Painter --> Conn[Connection]
    Cmd --> Conn
  end
  NK -- via_request --> Cmd
  Stores -- commands --> Cmd
  Conn -- raw HID --> KB[(Keyboard)]
```

## Rust core (`src-tauri/src`)

| Module          | Responsibility                                                                                                                            |
| --------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| `main.rs`       | `start` builds the parts and connects them; each part knows only the ones it is given. Also the window, and putting lights back on exit   |
| `commands.rs`   | What the UI, the tray and hotkeys can ask for, in one place, so all of them stay in step                                                  |
| `device/`       | Finding, opening and talking to keyboards (`Connection`, the `Via` trait); `driver.rs` and one file per model that needs its own `Driver` |
| `lighting/`     | `Lights`: who gets the lights. `painter.rs` shows it on one keyboard; `overrides.rs` remembers and restores the keyboard's own values     |
| `plugins/`      | The `Plugin` and `Effect` interfaces, the host, the built-in plugins and external ones. See [plugins.md](plugins.md)                      |
| `background.rs` | Follows the app in front, rests in its own window, asks for profile lighting and screen colour, reports status                            |
| `profiles.rs`   | The profiles file (`Config`), checked (`compile`) into lookup-ready `Compiled` profiles                                                   |
| `engine.rs`     | Pure logic: given the app in front and a key event, pass the key or return the steps to perform                                           |
| `keys.rs`       | Keys as QMK basic keycodes, with evdev and Windows scan codes; modifiers                                                                  |
| `macros.rs`     | Parses macro text into steps                                                                                                              |
| `screen.rs`     | Screen colour: its settings, and turning screen samples into an eased keyboard colour                                                     |
| `color.rs`      | Colour conversions, and the difference between screens and LEDs                                                                           |
| `store.rs`      | Reads and atomically writes the settings files                                                                                            |
| `platform/`     | The same small API for Windows and Linux: key watching and typing, the app in front, screen sampling, sound, sensors, what is under way   |
| `tray.rs`       | Tray icon and menu                                                                                                                        |

### Interfaces

| Trait      | Implemented by                                    | Lets the rest of the core ignore                         |
| ---------- | ------------------------------------------------- | -------------------------------------------------------- |
| `Via`      | An open keyboard; `FakeKeyboard` in tests         | How a report travels                                     |
| `Driver`   | `Nut65`, `Generic`                                | Which keyboard it is                                     |
| `Strip`    | The NUT65's light bar                             | How a firmware draws on extra lights                     |
| `Plugin`   | `Builtin<E>`, `External`                          | What a plugin does, and whether it is a separate program |
| `Effect`   | `Progress`, `Usage`, `Music`, `System`, `Ambient` | How a built-in plugin's settings are stored and checked  |
| `Settings` | Each effect's settings                            | What valid settings are                                  |

Rust has no class inheritance. Default methods play that part: `Driver`'s suit any QMK keyboard, and
a model overrides what is different. In the UI, `KeyboardModel` is an abstract class that
`GenericKeyboard` and `Nut65` extend.

### Lights

Profiles, plugins, "RGB off" and the window in front each say what they want; none of them talks to
the keyboard. `Lights` settles the wishes into one `Scene`, and a single painter thread shows it:

1. **RGB off:** effect 0 for the keys and an empty bar. Remembered across restarts in `lights.json`.
   It is set, never saved, so the keyboard's own lighting survives; meanwhile the Lighting tab is
   locked, because saving an edit would save "off" along with it.
2. **Keys:** the first plugin with a key colour, over the profile's lighting, over the keyboard's
   own. While this app is in front, the keyboard's own.
3. **Light bar:** the first plugin with something to draw; otherwise the keyboard's own animation.

The painter sends only changes, renews a drawing every two seconds because the firmware lets go of
it after six, and starts afresh when another keyboard is connected.

### Supporting another keyboard

Any VIA keyboard works through `Generic` and its definition: keymap, macros, lighting, profiles,
hotkeys, RGB off and key colours from plugins. The core looks for RGB matrix lighting (channel 3),
then RGB light (channel 2). To add more:

1. **Core:** implement `Driver` in `device/<model>.rs` and list it in `DRIVERS` in
   `device/driver.rs`. Return a `Strip` if its firmware can draw on extra lights.
2. **UI:** extend `KeyboardModel` in `src/lib/device/<model>.ts` and list it in `models.ts`: LED
   numbers and places, the highest brightness, effects of its own, a light bar.

With several keyboards plugged in, the header lets the user choose one; the choice is kept in
`keyboard.json`.

### Threads

| Thread                              | Period or trigger                                                     | Work                                                                                                         |
| ----------------------------------- | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ |
| Tauri main                          | events                                                                | Window, tray, commands from the UI                                                                           |
| `device::watch`                     | every 1 s                                                             | Connects to the chosen keyboard, or the first that opens; drops it when unplugged; emits `keyboard-changed`  |
| `Background::watch`                 | every 250 ms, or at the screen colour rate while following the screen | Reads the app in front, sets the engine's app and resting state, samples the screen when asked, emits status |
| `Lights` painter                    | a change, or every 500 ms                                             | The only one that sends lighting to the keyboard on the core's behalf                                        |
| One per plugin                      | when the plugin asks to be called again; every 500 ms while off       | Calls `tick` and hands the result to `Lights`                                                                |
| Step worker                         | queued steps                                                          | Performs steps that wait, start programs or turn things on and off, in order                                 |
| Windows hook thread                 | key events                                                            | Runs the low-level hook's message loop; asks the engine and performs quick steps inside the hook             |
| Linux key supervisor                | every 1 s                                                             | Grabs the keyboard's input devices while any profile binds keys, and lets go when none do                    |
| Linux reader (one per input device) | key events                                                            | Reads events, asks the engine, and passes keys through the virtual keyboard or performs the steps            |

`engine` is the only lock taken on every key press. It is held only for the engine call, never
across I/O. `Connection` holds its lock for a whole request and reply, so the UI's requests and the
background's lighting changes never interleave.

### Commands and events

The UI reaches the core through Tauri commands (`src/lib/native/index.ts`):

| Command                                        | Does                                                                                      |
| ---------------------------------------------- | ----------------------------------------------------------------------------------------- |
| `keyboard`, `keyboards`                        | The keyboard in use (`path`, `vendorId`, `productId`, `name`) or `null`; all plugged in   |
| `choose_keyboard`                              | Uses another plugged-in model, and remembers it                                           |
| `via_request`                                  | Sends one 32-byte VIA report and returns the 32-byte reply                                |
| `get_profiles`, `save_profiles`                | The profiles settings (`Config`); saving fails with a readable reason when one is invalid |
| `profiles_status`, `pause_profiles`            | The current `Status`; pauses or resumes profiles and plugins, also in the tray            |
| `screen_displays`                              | The displays that can be followed (`name`, `width`, `height`, `primary`), primary first   |
| `lights_status`, `turn_lights_off`             | What the lights show and which plugin draws it; RGB off, also in the tray                 |
| `plugins`, `configure_plugin`, `enable_plugin` | Every plugin with its settings, readings and problem; changes one                         |
| `order_plugins`                                | Sets which plugins go first; kept in `plugins.json`                                       |
| `plugins_folder`                               | Where external plugins go                                                                 |

The core emits events:

- `keyboard-changed` carries the keyboard in use or `null`, and `keyboards-changed` all of them. The
  first may repeat the keyboard already in use.
- `lights-off` carries whether RGB is off, whoever changed it.
- `profiles-status` carries a `Status` whenever it changes. A `Status` holds:
  - `paused` and `resting`;
  - `app`, the last app in front other than rust-via;
  - `profile`;
  - `screen`, whether the keyboard's colour follows the screen now;
  - `recentApps`, up to 12;
  - `problems`, the messages shown in the Profiles and Hotkeys tabs.

The capability file allows only `core:default`, and the content security policy allows only the
app's own resources and IPC.

## Background service

- **Single instance:** a second launch shows the existing window instead of starting again.
- **Start at login:** turned on at the first launch of a release build, and toggled from the tray.
  It starts the app with `--hidden`, which keeps the window hidden.
- **Close to tray:** closing the window hides it. The app quits only from the tray's _Quit_.
- **Tray menu:** _Open rust-via_, _Turn off RGB_, _Pause profiles and plugins_,
  _Start at login_ and _Quit_. Left-clicking
  the icon opens the window.
- **Quitting:** the keyboard's own lighting is put back.
- **`--usage`:** the status line and task helpers of the [usage monitor](usage-monitor.md) exit before
  Tauri starts, so they never open or refocus the window.

## UI (`src`)

The UI is layered so everything above the device can run against a simulated keyboard:

```text
components/          tabs and widgets
lib/state            KeyboardController, LiveLighting, ProfilesStore, PluginsStore, toasts, confirmations
lib/lighting         what each LED shows: QMK's effects, the preview, the light bar
lib/device           KeyboardModel: what is special about a model; SimulatedKeyboard
lib/services         KeyboardService: reads and writes keymap, macros, menu values
lib/via              ViaClient: VIA commands, protocol versions, buffer reads and writes
lib/hid              CommandChannel: one request at a time, reply matching, timeouts
RawHidDevice         NativeKeyboard (via the core) | SimulatedKeyboard (demo, tests)
```

- `App.svelte` follows `keyboard-changed` and connects automatically.
- **Core interfaces:** `KeyboardBackend`, `ProfilesBackend` and `PluginBackend` (`lib/native`,
  `lib/plugins/model.ts`) say what the UI needs from the core. `tauriNative` implements them all;
  `DemoPlugins` stands in for plugins in the demo, and `FakeNative` for everything in tests.
- The profiles store lives as long as the app, so unsaved profile edits survive switching tabs.
- While profiles rest, the app reads the lighting values again, so the Lighting tab shows the
  keyboard's own values.
- In a plain browser there is no core: the UI offers the demo keyboard and says that the desktop
  app is needed for a real one.
