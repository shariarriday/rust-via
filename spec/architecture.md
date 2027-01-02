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

| Module              | Responsibility                                                                                                                                                                                             |
| ------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `main.rs`           | `start` builds the parts and connects them; each part knows only the ones it is given. Also the window, and putting lights back on exit                                                                    |
| `commands.rs`       | What the UI, the tray and hotkeys can ask for, in one place, so all of them stay in step                                                                                                                   |
| `device/`           | Finding, opening and talking to keyboards (`Connection`, the `Via` trait); `keymap.rs` reads keycodes and switches; `driver.rs` and one file per model that needs its own `Driver`                         |
| `lighting/`         | `Lights`: who gets the lights. `painter.rs` shows it on one keyboard; `overrides.rs` and `notes.rs` keep and restore its own values; `quiet.rs` turns the lights off or down by themselves                 |
| `plugins/`          | The `Plugin` and `Effect` interfaces, the host, the built-in plugins and external ones. See [plugins.md](plugins.md)                                                                                       |
| `background.rs`     | Follows the app in front, rests in its own window, sets automations off, asks for profile lighting, reports status                                                                                         |
| `actions.rs`        | What hotkeys can do besides pressing keys: `Act`, carried out by `platform` and `commands`                                                                                                                 |
| `titles.rs`         | Which words of a profile the title of the window in front has. Titles are compared and dropped here                                                                                                        |
| `overlay.rs`        | The window that shows the hotkeys or a layer while a key is held, or a label for a moment                                                                                                                  |
| `label.rs`          | A word on the screen about what a hotkey did or why it failed: what it says, for how long, and whether the user wants it                                                                                   |
| `layers.rs`         | Works out which layer's key is held, and has the overlay show that layer                                                                                                                                   |
| `typing.rs`         | Typing statistics: counts per key, and keys that fire twice, whose second press it can hold back                                                                                                           |
| `snippets.rs`       | Text shortcuts: the last characters typed, and what takes their place                                                                                                                                      |
| `rules.rs`          | Automations: pure logic that is told how things are, and says what to do about changes                                                                                                                     |
| `talk.rs`           | Push to talk and its opposite: turns the microphone on and off while a key is held, and makes sure that it goes back                                                                                       |
| `listening.rs`      | Whether a program listens to the microphone, for the plugin and for automations, while either wants to know                                                                                                |
| `profiles.rs`       | The profiles file (`Config`), checked (`compile`) into lookup-ready `Compiled` profiles                                                                                                                    |
| `profiles/aside.rs` | What is not active, as it is unfinished, wrong or clashes: tells it apart, leaves it out of `compile`, and keeps it in the file                                                                            |
| `profiles_file.rs`  | The profiles on disk: sets a damaged file aside, and lets the app run when nothing can be written                                                                                                          |
| `engine.rs`         | Pure logic: given the app in front and a key event, pass the key or return the steps to perform                                                                                                            |
| `engine/`           | Its parts: `gestures.rs` tells a tap from a hold, `held.rs` and `modifiers.rs` know what is down, `microphone.rs` which keys hold it, `going_on.rs` what repeats, `step.rs` what comes out                 |
| `worker.rs`         | Carries out what takes time, for keys and scripts on one thread and for automations on another, and remembers what failed                                                                                  |
| `trial.rs`          | Hotkeys at work in the app's own window while its box asks for them: when they begin, and when they rest again                                                                                             |
| `keys.rs`           | Keys as QMK basic keycodes, with evdev and Windows scan codes; modifiers                                                                                                                                   |
| `paste.rs`          | Puts text into the app in front: types it or, through the borrowed clipboard, pastes it; the shortcuts of terminals                                                                                        |
| `text.rs`           | What can be done to selected text: other cases, and lines made into one. Pure logic                                                                                                                        |
| `last_word.rs`      | The keys of the last word, while a hotkey needs them, and what ends it. Pure logic                                                                                                                         |
| `retype.rs`         | Types the last word, or what is selected, as in another keyboard layout                                                                                                                                    |
| `macros.rs`         | Parses macro text into steps, and the actions in it                                                                                                                                                        |
| `screen.rs`         | [Screen colour](screen-colour.md): its settings, and making one of the two there were. `screen/` turns samples into colours, reads displays once for everybody, and follows one for profiles               |
| `color.rs`          | Colour conversions, and the difference between screens and LEDs                                                                                                                                            |
| `history.rs`        | Restore points: the last 20 copies of the setup, which the UI collects and puts back                                                                                                                       |
| `check.rs`          | Whether everything works here: looks at each part on a thread of its own. `check/parts.rs` has the parts, `check/uses.rs` what the user's setup relies on                                                  |
| `report.rs`         | The problem report: what it says, and what it leaves out                                                                                                                                                   |
| `store.rs`          | Reads and atomically writes the settings files                                                                                                                                                             |
| `platform/`         | The same small API for Windows and Linux: key watching and typing, what keys write, the clipboard, the app in front, the apps there are, screen sampling and brightness, sound, sensors, what is under way |
| `tray.rs`           | Tray icon and menu                                                                                                                                                                                         |

### Interfaces

| Trait         | Implemented by                                                                                                                                   | Lets the rest of the core ignore                         |
| ------------- | ------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------- |
| `Via`         | An open keyboard; `FakeKeyboard` in tests                                                                                                        | How a report travels                                     |
| `Driver`      | `Nut65`, `Generic`                                                                                                                               | Which keyboard it is                                     |
| `Strip`       | The NUT65's light bar                                                                                                                            | How a firmware draws on extra lights                     |
| `KeyLights`   | The NUT65's keys                                                                                                                                 | How a firmware lights single keys                        |
| `Desktop`     | X11, wlroots, KWin, GNOME                                                                                                                        | Which Linux desktop it is                                |
| `Plugin`      | `Builtin<E>`, `External`                                                                                                                         | What a plugin does, and whether it is a separate program |
| `Effect`      | `Signals`, `Volume`, `Microphone`, `Notifications`, `CapsLock`, `Timer`, `Breaks`, `Progress`, `Usage`, `Music`, `System`, `Language`, `Ambient` | How a built-in plugin's settings are stored and checked  |
| `Microphones` | This computer's; a fake in tests                                                                                                                 | How a microphone is found and muted                      |
| `Settings`    | Each effect's settings                                                                                                                           | What valid settings are                                  |

Rust has no class inheritance. Default methods play that part: `Driver`'s suit any QMK keyboard, and
a model overrides what is different. In the UI, `KeyboardModel` is an abstract class that
`GenericKeyboard` and `Nut65` extend.

### Lights

Profiles, plugins, "RGB off" and the window in front each say what they want; none of them talks to
the keyboard. `Lights` settles the wishes into one `Scene`, and a single painter thread shows it:

1. **RGB off:** effect 0 for the keys and an empty bar. Remembered across restarts in `lights.json`.
   It is set, never saved, so the keyboard's own lighting survives; meanwhile the Lighting tab is
   locked, because nobody would see an edit. So are backups, restore points and
   the factory reset in the Settings tab.
2. **Lights out** (`quiet.rs`): the same while the computer is locked, its screen is off or nobody has
   used it for some minutes, if the user wants that. At night, brightness and drawings are dimmed to a
   percentage. Both are off to begin with, are kept in `lights.json`, and are never saved on the
   keyboard.
3. **Keys:** the first plugin with a key colour, over a [lighting scene](profiles.md#lighting-scenes),
   over the profile's lighting, over the keyboard's own. While this app is in front, the keyboard's own, except for a
   plugin that is [tried out](plugins.md#on-the-keyboard).
4. **Single keys:** marks of the profile (its hotkeys) and of plugins, where the firmware can.
5. **Light bar:** the first plugin with something to draw; otherwise the keyboard's own animation.

The painter sends only changes, renews a drawing every two seconds because the firmware lets go of
it after six, and starts afresh when another keyboard is connected.

Whatever is shown, the keyboard tells it as its lighting when asked. `own` in the lights' status says
whether that is the user's own: nothing is off, dimmed or shown by a profile, a scene or a plugin, and
every value is back. Backups and restore points hold lighting only then.

#### The user's own lighting

Before the first change of a setting, the keyboard's own value is read, and noted in `own-lighting.json`
by model of keyboard. It has to outlive the connection and the app: a keyboard with a battery keeps showing
what was set while its cable is out, or after the app has crashed. A note is forgotten only once the
keyboard has the value again, or says that it no longer has such a setting, as with other firmware. When it
does not answer, that is tried again every five seconds, and the status says so; the other values do not
wait for it.

The file holds the user's `own` value of each setting, and what the keyboard tells instead, `shown`. After
connecting, each value is decided by itself:

- **The keyboard tells just what is noted as `shown`:** the app's value is still there, so `own` counts.
- **It tells anything else:** that counts. The user changed it with the keyboard's own keys or on another
  computer, or the keyboard lost its power and is back to what is saved on it.
- **`shown` is `null`, because the value was the same for less than 30 seconds:** plugins and the screen's
  colour change values many times a second, and the file is not written for that. Then `own` counts, unless
  the other values tell that the keyboard has started afresh: at least one is back to its `own`, and none
  still shows the app's. That is what the effect is good for: it stays the same while colours change. So a
  wrong guess can bring back an older lighting of the user's, such as after a new colour was chosen on another
  computer, but does not take a plugin's colour for theirs.

Two keyboards of the same model cannot be told apart, so they share their notes. Swapping them while
something else shows can bring one's lighting to the other.

`shown` is what the keyboard tells, not what was set, because QMK rounds brightness. For the same reason
the app asks after putting brightness back, and adds a little if needed: otherwise the keys would get
darker each time. The file is written before anything is replaced, and otherwise at most every 30
seconds, so a plugin causes no more than two writes in that time.

QMK confirms brightness and colour while its lighting is off (effect 0), but ignores them. So an effect that
turns the lights on is set before them, and one that turns them off after them. While the app keeps the
lights off, what is to be put back waits, and so do the user's edits. If the lights have to go on to put a
value back, they do for an instant. Restoring a backup follows the same order.

#### Saving

VIA's save writes a whole channel, whatever it shows. So the UI's commands that set or save lighting go
through `Lights::request`, which never lets them mix with a profile, a scene, a plugin or "off":

- **Setting** a value that is overridden changes the remembered one. It shows once the override ends.
- **Saving** puts the user's own values of that channel back, saves, and shows the rest again. The keys
  may flicker for an instant. If a value cannot be put back, nothing is saved, and the UI says why.
- **Edits that are not saved yet** when the app quits are saved then.

The UI also saves at once when its window loses the focus, so the flicker is rare, and says so when the
keyboard is unplugged before an edit is saved.

#### Nothing to see

While every light is off or no keyboard is connected, the screen is not sampled, and plugins that only
light the keyboard (`rests_in_the_dark`: music and the screen light) rest. The others go on, so that a timer or a
notification is right when the lights are back.

### Supporting another keyboard

Any VIA keyboard works through `Generic` and its definition: keymap, macros, lighting, profiles,
hotkeys, RGB off and key colours from plugins. The core looks for RGB matrix lighting (channel 3),
then RGB light (channel 2). To add more:

1. **Core:** implement `Driver` in `device/<model>.rs` and list it in `DRIVERS` in
   `device/driver.rs`. Return a `Strip` if its firmware can draw on extra lights.
2. **UI:** extend `KeyboardModel` in `src/lib/device/<model>.ts` and list it in `models.ts`: LED
   numbers and places, the highest brightness, effects of its own, a light bar, base layers and the
   names of layers.

With several keyboards plugged in, the header lets the user choose one; the choice is kept in
`keyboard.json`.

### Threads

| Thread                              | Period or trigger                                                                        | Work                                                                                                                                                                                                                                                                                                                                                           |
| ----------------------------------- | ---------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Tauri main                          | events                                                                                   | Window, tray, commands from the UI                                                                                                                                                                                                                                                                                                                             |
| `device::watch`                     | something was plugged in or out, or every 30 s; every 1 s [at times](#finding-keyboards) | Connects to the chosen keyboard, or the first that opens; drops it when unplugged; emits `keyboard-changed`                                                                                                                                                                                                                                                    |
| `Background::watch`                 | every 250 ms, and for the keys at once when another window comes to the front            | Reads the app in front, sets the engine's app and resting state, reads what automations need and sets them off, says what profiles want the lights to show, emits status                                                                                                                                                                                       |
| `screen::Follower`                  | at the screen light's rate, while the profile in use matches the screen                  | Asks for the display's colour and shows it over the profile's lighting. Never takes the engine's lock                                                                                                                                                                                                                                                          |
| `screen::Displays`                  | when the follower or the screen light asks                                               | The only one that opens, reads and closes displays. Starts with the first question                                                                                                                                                                                                                                                                             |
| `Lights` painter                    | a change, or every 500 ms                                                                | The only one that sends lighting to the keyboard on the core's behalf                                                                                                                                                                                                                                                                                          |
| One per plugin                      | when the plugin asks to be called again; every 500 ms while paused; never while off      | Calls `tick` and hands the result to `Lights`                                                                                                                                                                                                                                                                                                                  |
| `quiet`                             | every 1 s                                                                                | Turns the lights off or down while nobody is there, and at night                                                                                                                                                                                                                                                                                               |
| Plugin folder                       | every 2 s                                                                                | Takes in plugins the user added, changed or removed                                                                                                                                                                                                                                                                                                            |
| `layers`                            | every 40 ms while on, every 500 ms without a keyboard it is on for; never while off      | Asks which switches are down, unless this app is in front, and shows the layer whose key is held                                                                                                                                                                                                                                                               |
| Labels                              | what became of hotkeys, and the end of a label                                           | Looks at how things are after a hotkey, and has the overlay show it for a moment                                                                                                                                                                                                                                                                               |
| Typing statistics                   | every 60 s                                                                               | Saves the counts, if there are new ones                                                                                                                                                                                                                                                                                                                        |
| Step worker                         | queued steps                                                                             | Performs steps that wait, fill something in, start programs or turn things on and off, in order; also what scripts ask for                                                                                                                                                                                                                                     |
| Automations                         | those that are set off, and the end of their waits                                       | Performs their steps, one automation after the other, until they are paused                                                                                                                                                                                                                                                                                    |
| Microphone key                      | a key that is held for the microphone or let go, and until it has worked                 | Turns the microphone on or mutes it, and puts it back                                                                                                                                                                                                                                                                                                          |
| Brightness                          | a hotkey about it, from the first one on                                                 | Asks a display how bright it is, and sends each at most one value every 0.3 s                                                                                                                                                                                                                                                                                  |
| Listening                           | every 1 s, every 400 ms while a program listens, and only while somebody asks            | Looks whether a program listens to the microphone                                                                                                                                                                                                                                                                                                              |
| Notifications plugin                | news from the system                                                                     | Hears which programs want attention: a hidden window on Windows, the session bus on Linux                                                                                                                                                                                                                                                                      |
| Hotkeys being tried out             | an end of the asking                                                                     | Has hotkeys rest again once the window has not asked for a second                                                                                                                                                                                                                                                                                              |
| One per part of the check           | when the user asks what works                                                            | Looks at that part, once; one that hangs is not joined by another                                                                                                                                                                                                                                                                                              |
| Windows hook thread                 | key events, another window in front, and a timer while a key may be a tap or a hold      | Runs the low-level hook's message loop; asks the engine and performs quick steps inside the hook, longer texts between keys. Rings a bell for `Background::watch` when another window comes to the front (`SetWinEventHook`). Goes before every other thread. Renews the hook every minute, and sooner after a late answer or while a key holds the microphone |
| Linux key supervisor                | every 1 s                                                                                | Grabs the keyboard's input devices while any profile binds keys; only reads along when just counting them                                                                                                                                                                                                                                                      |
| Linux reader (one per input device) | key events                                                                               | Reads events, asks the engine, and passes keys through the virtual keyboard or performs the steps                                                                                                                                                                                                                                                              |

`engine` is the only lock taken on every key press. It is held only for the engine call, never
across I/O. `Connection` holds its lock for a whole request and reply, so the UI's requests and the
background's lighting changes never interleave.

### Finding keyboards

Looking for keyboards opens every HID device for a moment to ask what it is. So `device::watch` looks only
when there may be something new (`device/bell.rs`):

- **The system tells** of every HID device that comes or goes: `CM_Register_Notification` on Windows, and on
  Linux the `hidraw` files in `/dev`, which also tell when the user is let in (`platform/*/plugs.rs`). A
  quarter of a second later the core looks, as a keyboard is several devices, and then every second for
  another five.
- **The app itself asks** for a look when the user chooses another keyboard, or one fails while it is used.
- **Every second** while a keyboard cannot be opened that comes before the one in use, if any, and where the
  system tells nothing.
- **Every 30 seconds** otherwise, should the system have missed something.

### A keyboard that cannot be opened

`device::watch` tries again every second. When no keyboard can be used, the reason for the best one is
kept, once it has come twice in a row: just after plugging one in, Linux may still be settling who may
use it. On Windows, a keyboard that another program keeps to itself opens all the same and refuses only
once it is talked to, so opening one includes asking for its protocol version. This is not yet checked
with such a program.

### Commands and events

The UI reaches the core through Tauri commands (`src/lib/native/index.ts`):

| Command                                                     | Does                                                                                                                                                           |
| ----------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `keyboard`, `keyboards`                                     | The keyboard in use (`path`, `vendorId`, `productId`, `name`) or `null`; all plugged in                                                                        |
| `choose_keyboard`                                           | Uses another plugged-in model, and remembers it                                                                                                                |
| `refused_keyboard`                                          | Why no keyboard is in use, if one was found that cannot be opened; else `null`                                                                                 |
| `via_request`                                               | Sends one 32-byte VIA report to the keyboard it names and returns the 32-byte reply                                                                            |
| `get_profiles`, `save_profiles`                             | The profiles settings (`Config`). Saving sets aside what cannot work and returns its places; with `finished` it fails with the reason when that is new         |
| `check_profiles`                                            | What is [not active](profiles.md#unfinished-entries) in settings being edited, with the reasons (`list`, `profile`, `at`, `unfinished`, `text`). Saves nothing |
| `profiles_status`, `pause_profiles`                         | The current `Status`; pauses or resumes profiles and plugins, also in the tray                                                                                 |
| `dismiss_profiles_notice`                                   | The user has read that their profiles were set aside                                                                                                           |
| `screen_displays`                                           | The displays that can be followed (`name`, `width`, `height`, `primary`), primary first                                                                        |
| `lights_status`, `turn_lights_off`                          | What the lights show and which plugins have the bar, the keys and single keys; RGB off, also in the tray                                                       |
| `plugins`, `configure_plugin`, `enable_plugin`              | Every plugin with its settings, readings and problem; changes one, or puts it back as it was                                                                   |
| `turn_on_plugin`                                            | Turns a plugin on for the user. Says whether it is the [first time](plugins.md#the-first-time), and if it lights the keys                                      |
| `share_screen_light`                                        | Has profiles follow the screen [as the screen light does](screen-colour.md#two-that-became-one)                                                                |
| `order_plugins`                                             | Sets which plugins go first; kept in `plugins.json`                                                                                                            |
| `plugins_folder`                                            | Where external plugins go, and what is wrong with those that cannot be used                                                                                    |
| `send_signal`                                               | Flashes the lights, as `rust-via --signal` does                                                                                                                |
| `show_plugin`                                               | Lets a plugin go first for five seconds, also on the keys                                                                                                      |
| `quiet_lights`, `configure_quiet_lights`                    | When the lights go out or dim by themselves                                                                                                                    |
| `stay_with_profile`                                         | Stays with a profile; `null` follows apps again                                                                                                                |
| `try_hotkeys`                                               | Lets hotkeys work in the app's own window [for a second longer](profiles.md#trying-hotkeys); `null` has them rest at once                                      |
| `end_scene`                                                 | Goes back from a lighting scene to the profile's lighting                                                                                                      |
| `sound_outputs`                                             | The devices that can play sound (`name`, `current`)                                                                                                            |
| `keyboard_layouts`                                          | What the user's keyboard layouts are called                                                                                                                    |
| `installed_apps`                                            | The [apps to open](profiles.md#opening-apps) (`name`, `program` or `null`, `switches`), read anew                                                              |
| `layer_overlay`, `configure_layer_overlay`                  | Whether and how the connected keyboard shows its layers, and why it cannot                                                                                     |
| `typing_stats`, `enable_typing_stats`, `clear_typing_stats` | Counts of key presses; turns counting on; forgets them                                                                                                         |
| `keep_restore_point`                                        | Keeps a copy of the whole setup, unless nothing changed since the last one                                                                                     |
| `restore_points`, `read_restore_point`                      | The copies, the latest first; what one of them holds                                                                                                           |
| `fix_double_presses`                                        | Holds back the second press of keys that fire twice, or lets it through again                                                                                  |
| `overlay_view`                                              | What the overlay's window shows: hotkeys, a layer, a label or nothing                                                                                          |
| `labels`, `turn_labels`                                     | Whether a [label](profiles.md#labels) says what a hotkey did; turns that on and off                                                                            |
| `key_legends`                                               | What the keys write with the layout in use, plain and with Shift, by keycode; `null` if unknown                                                                |
| `about`, `start_at_login`                                   | The version, and whether the app starts at login; changes that, also in the tray                                                                               |
| `check_everything`                                          | How each part does, as far as it is known (`name`, `state`, `text`, `help`); looks at all of them again if asked to                                            |
| `problem_report`                                            | Plain text to pass on when [something is wrong](configurator.md#does-everything-work-here)                                                                     |
| `open_page`                                                 | Opens a page the core knows in the browser; the UI cannot name an address                                                                                      |
| `window_shown`                                              | Whether the window is open, for the page when it loads                                                                                                         |
| `zoom`                                                      | Draws everything in the window larger or smaller, by a `factor`                                                                                                |
| `note_unsaved`, `quit_heard`, `quit`                        | Tells whether there is something to save or to ask about first; says that the window has heard of quitting; quits, whatever is not saved                       |

The core emits events:

- `keyboard-changed` carries the keyboard in use or `null`, and `keyboards-changed` all of them. The
  first may repeat the keyboard already in use.
- `keyboard-refused` carries why no keyboard is in use, or `null`: `keyboard`, the one that cannot be
  opened, or `null` when none can even be looked for; `reason`, in the system's own words; and
  `system`, `linux` or `windows`.
- `overlay-shown` goes to the overlay's window each time what it shows changes. `show` in it is `hotkeys`,
  `layer`, with the `layer` and those `below` it, or `label`, with its `text` and whether it `failed`. It
  carries `null` when the window goes away.
- `start-at-login` carries whether the app starts at login, whoever changed it.
- `quit-asked` says that _Quit_ was chosen in the tray while there are edits to lose, or that the system ends the app.
- `window-shown` carries whether the window is open, each time it opens or the user closes it, while the app
  goes on in the tray.
- `lights-off` carries whether RGB is off, whoever changed it.
- `profiles-status` carries a `Status` whenever it changes. A `Status` holds:
  - `paused` and `resting`;
  - `app`, the last app in front other than rust-via;
  - `profile`, and `pinned` when the user stays with it;
  - `scene`, the lighting scene shown, or `null`;
  - `screen`, whether the keyboard's colour follows the screen now;
  - `recentApps`, up to 12;
  - `notice`, that damaged profiles were set aside, until the user has read it, also after a restart, or
    `null`;
  - `problems`, the messages shown in the Profiles and Hotkeys tabs.

The capability file allows only `core:default`, and the content security policy allows only the
app's own resources and IPC.

## Background service

- **Single instance:** a second launch shows the existing window instead of starting again. With
  [`--do`](profiles.md#actions-from-a-script) it hands over what a script wants done, and no window
  opens.
- **Start at login:** turned on at the first launch of a release build, and toggled from the tray.
  It starts the app with `--hidden`, which keeps the window hidden. A card in the window
  [says so once](configurator.md#first-start).
- **Close to tray:** closing the window hides it. The app quits only from _Quit_, in the tray or in
  Settings, for desktops without a tray such as stock GNOME.
- **Tray menu:** _Open rust-via_, _Turn off RGB_, _Pause profiles and live lights_,
  _Keep the computer awake_, _Start at login_ and _Quit_. Left-clicking
  the icon opens the window.
- **Quitting:** a microphone that [a key holds](profiles.md#push-to-talk) is let go, and the
  keyboard's own lighting is put back. On Linux, `SIGTERM` and `SIGHUP`, as at logout, quit
  the app the same way. After anything more sudden, the lighting is put back at the
  [next start](#the-users-own-lighting).
- **Edits on their way:** hotkeys and profiles [save themselves](profiles.md#saving-and-undoing), but what is being typed
  is not saved yet, and only the UI knows of it: it tells the core whenever that changes, and the tray's _Quit_ then
  brings the window to the front, which saves and quits. The same goes for
  [keyboard macros](configurator.md#keyboard-macros). It asks first only for what it could not save. If the window
  hangs and does not say that it has heard, choosing _Quit_ once more quits. `SIGTERM` and `SIGHUP` have the window save in the same way, but wait for a second at most, whatever
  it asks.
- **`--usage` and `--signal`:** the helpers of the [usage monitor](usage-monitor.md) and of
  [signals](plugins.md#signals) leave word in `~/.rust-via` and exit before Tauri starts, so they never
  open or refocus the window.

## UI (`src`)

The UI is layered so everything above the device can run against a simulated keyboard:

```text
components/          tabs and widgets
lib/state            KeyboardController, LiveLighting, ProfilesStore, PluginsStore, RestorePointsStore,
        LegendsStore, AppStore, InstalledApps, HotkeyTrial, MacroMemory, Matters, Edits,
        Naming, Folds, toasts, confirmations
lib/backup           backup files: what they hold, collecting it, and what restoring one would do
lib/lighting         what each LED shows: QMK's effects, the preview, the light bar
lib/device           KeyboardModel: what is special about a model; SimulatedKeyboard
lib/services         KeyboardService: reads and writes keymap, macros, menu values
lib/via              ViaClient: VIA commands, protocol versions, buffer reads and writes
lib/hid              CommandChannel: one request at a time, reply matching, timeouts
RawHidDevice         NativeKeyboard (via the core) | SimulatedKeyboard (demo, tests)
```

- `App.svelte` follows `keyboard-changed` and connects automatically. In the desktop app it always shows
  the workspace; without a keyboard, the connect screen is one of its tabs.
- **Two pages:** `index.html` is the app, `overlay.html` the overlay's window.
- **While the window is closed,** or not open yet after a start at login, there are no tabs, so nothing in them is
  drawn and nothing is read only to be looked at, such as the key tester's keys or the LEDs. The core says when that is
  (`window-shown`), as WebView2 goes on as if its page were visible in a window that is hidden. `AppStore.shown` holds it, and
  `Workspace` is the only one to ask. What was being typed counts as done then. Everything above the tabs goes on:
  the stores and their saving, edits on their way to the keyboard, restore points, and following the keyboard. When the window
  is back, so are the tab, the profile that was chosen and the place the page was scrolled to, and the focus is on the
  tab's button. What a tab forgets when another one is opened, such as what was unfolded, it forgets here, too, and a
  key test ends. A question that waits for an answer is above the tabs, so it stays, with its focus and, for a
  [profile from a file](profiles.md#sharing-a-profile), its ticks. A minimised window does not rest, because what the
  tabs forget would be lost each time.
- **The size of everything** in the window is a matter of `zoom`, as the browser's own keys for it are off. `App.svelte` hears
  them (`lib/app/zoom.ts`), and `AppStore` keeps the size in local storage and sets it at each start. In a browser
  it is the browser's.
- **Keys of the browser** that load the page anew, search or print are turned off on Windows (`browserAcceleratorKeys` in
  `tauri.conf.json`), since a page that is loaded anew loses edits; WebKitGTK has none. The web view's own menu, which can do
  that, too, only comes up on a field to type in and on selected text, also in a field that can only be read.
- **Core interfaces:** `KeyboardBackend`, `ProfilesBackend`, `PluginBackend`, `TypingBackend`,
  `LayerBackend`, `HistoryBackend` and `AppBackend` (`lib/native`, `lib/plugins/model.ts`, `lib/typing/stats.ts`,
  `lib/layers/model.ts`, `lib/backup/history.ts`, `lib/app/model.ts`) say what the UI needs from the core. `tauriNative`
  implements them all;
  `DemoPlugins` stands in for plugins in the demo, and `FakeNative` for everything in tests.
- The profiles store lives as long as the app, so its steps to undo survive switching tabs. `Edits` holds them, and
  those of the keymap with its keyboard macros; `occasions` is the one place that decides
  [when edits are saved](profiles.md#saving-and-undoing).
- `Matters` holds what the core says about entries while they are edited, by the entry and not by its place, so
  that it stays with one that moves. `Folds` knows which entries of a list are unfolded and where its Tab stop is.
- While profiles rest, the app reads the lighting values again, so the Lighting tab shows the
  keyboard's own values. It does the same when the lights come back on after _RGB off_.
- In a plain browser there is no core: the UI offers the demo keyboard and says that the desktop
  app is needed for a real one.
