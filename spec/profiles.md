# Per-app profiles and hotkeys

Profiles change what keys do and how the keyboard lights up, depending on the app in front. They
run in the Rust core, in the background, while the window is closed.

| Part                            | Code                                                                                                           |
| ------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Settings file and checking      | `src-tauri/src/profiles.rs`                                                                                    |
| Key logic                       | `src-tauri/src/engine.rs`                                                                                      |
| What hotkeys can do             | `src-tauri/src/actions.rs`                                                                                     |
| Overlay                         | `src-tauri/src/overlay.rs`, `src-tauri/src/layers.rs`, `src/components/overlay/`                               |
| Key names                       | `src-tauri/src/keys.rs`                                                                                        |
| Macro text                      | `src-tauri/src/macros.rs`                                                                                      |
| Lighting                        | `src-tauri/src/lighting/`                                                                                      |
| Background service              | `src-tauri/src/background.rs`                                                                                  |
| Platform input and app tracking | `src-tauri/src/platform/`                                                                                      |
| UI                              | `src/components/profiles/`, `src/components/hotkeys/`, `src/lib/profiles/`, `src/lib/state/profiles.svelte.ts` |

## Settings file

`profiles.json` lives in the app's config folder:

- **Windows:** `%APPDATA%\io.github.rustvia\profiles.json`
- **Linux:** `~/.config/io.github.rustvia/profiles.json`

```json
{
  "paused": false,
  "profiles": [
    {
      "name": "Default",
      "apps": [],
      "bindings": [
        { "trigger": "CAPS", "when": "tap", "action": "remap", "value": "ESC" },
        { "trigger": "CAPS", "when": "hold", "action": "remap", "value": "LCTL" }
      ],
      "lighting": [],
      "matchScreen": false,
      "hotkeyLight": { "color": "#ffffff", "only": true }
    },
    {
      "name": "Code",
      "apps": ["Code.exe", "code"],
      "bindings": [
        { "trigger": "Ctrl+Shift+M", "action": "macro", "value": "Hello{KC_ENT}" },
        { "trigger": "F13", "action": "play", "value": "Greeting", "enabled": false }
      ],
      "lighting": [
        { "command": [3, 2], "value": [1] },
        { "command": [3, 4], "value": [170, 255] }
      ],
      "matchScreen": false
    }
  ],
  "macros": [{ "name": "Greeting", "text": "Kind regards{KC_ENT}" }],
  "snippets": [{ "typed": ";now", "text": "{date} {time}" }],
  "scenes": [{ "name": "Film night", "lighting": [{ "command": [3, 1], "value": [40] }] }],
  "screen": { "display": 0, "mode": "vivid", "rate": 10 },
  "tapTime": 200
}
```

| Field                    | Meaning                                                                                                                                                                     |
| ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `paused`                 | Turns every profile off without forgetting them. Changed only by _Pause_, never by a save.                                                                                  |
| `profiles[].name`        | Shown in the UI and in the status                                                                                                                                           |
| `profiles[].apps`        | Program names it is for. Empty means the default profile                                                                                                                    |
| `profiles[].bindings`    | Key bindings; see below                                                                                                                                                     |
| `profiles[].lighting`    | VIA custom values to set while the profile is in use: `command` is `[channel, id]`, `value` is 1–29 bytes                                                                   |
| `profiles[].matchScreen` | The keyboard's colour follows the screen while the profile is in use; see [screen-colour.md](screen-colour.md)                                                              |
| `profiles[].hotkeyLight` | Lights the keys that have hotkeys in this colour, with `only` keeping the others dark; `null` for not. Needs the [firmware extension](via-protocol.md#lighting-single-keys) |
| `tapTime`                | Milliseconds that tell a tap from a hold, and two taps from a double one: 50–1000, usually 200                                                                              |
| `macros`                 | The macro library: macros that any profile can play by name                                                                                                                 |
| `snippets`               | [Text shortcuts](#text-shortcuts): `typed` becomes `text`. `enabled` may be left out for one that is on                                                                     |
| `scenes`                 | [Lighting scenes](#lighting-scenes): lighting with a name, in the form of `profiles[].lighting`                                                                             |
| `screen`                 | How profiles that match the screen follow it; see [screen-colour.md](screen-colour.md)                                                                                      |

Missing fields take their defaults, so a hand-written file can be short.

### Loading and saving

- **No file:** the first launch creates one with an empty _Default_ profile. A release build also
  turns on start-at-login then.
- **Unusable file:** a file that is not valid JSON, or whose profiles are invalid, is renamed to
  `profiles.json.broken`. The app starts with fresh profiles and shows the reason in the Profiles
  tab; it never fails to start because of the file.
- **Atomic saves:** a save writes `profiles.json.tmp`, flushes it to disk, then renames it over the
  old file. A crash or power cut leaves either the old or the new file, never an empty one.
- **One change at a time:** a UI save and a tray pause happen one after the other, so neither
  loses the other's change.
- **Checked before saving:** an invalid set of profiles is refused with a reason, and the profiles
  in use stay as they were.

## Choosing the profile

- **App names:** an app is named by its program file, such as `Code.exe` or `firefox`. Names
  match ignoring case, surrounding spaces and a trailing `.exe`, so one profile can list an app
  for Windows and Linux.
- **The app in front:**
  - on Windows, the process of the foreground window;
  - on X11, the process of the active window, through `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`
    and `/proc/<pid>/exe`;
  - on Wayland, whatever the desktop offers; see [Wayland](#wayland).

  It is checked every 250 ms.

- **Which profiles apply:** the default profile (the one without apps) always applies. The profile
  listing the app in front adds to it:
  - **bindings:** the app profile's binding for a trigger wins; otherwise the default's applies;
  - **lighting:** the default's settings, with each setting the app profile also lists replaced
    by the app profile's value.
- **Uniqueness:** at most one profile may have no apps, and an app may appear in only one profile.
  Saving refuses anything else.
- **Unknown app:** when the app in front cannot be told, only the default profile applies.
- **Staying with a profile:** a hotkey, or the menu in the Profiles tab, keeps one profile in use
  whatever app is in front. It is forgotten when the app quits, or when the profile is gone.

### Resting

While rust-via's own window is in front, profiles rest:

- every key passes through unchanged;
- profile lighting is taken off, so the keyboard shows its own lighting.

This means recording a shortcut records the real key, and editing lighting edits the keyboard's own
values, so a profile's lighting is never saved into the keyboard by mistake. The status keeps
showing the last other app and its profile. When resting starts, the UI reads the lighting values
again.

### Pausing

Pausing turns every binding and all profile lighting off until resumed. It is available from the
tray menu and the Profiles tab, it is remembered across restarts, and the tray and the tab stay in
step.

## Bindings

A binding, or hotkey, is `{ "trigger", "when", "action", "value", "enabled" }`. One that is not
enabled is kept and checked, but does nothing. `enabled` may be left out for one that is.

### Tap, hold and double-tap

`when` says how the trigger is pressed:

| `when`   | Acts                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------- |
| `press`  | At once. The default                                                                                       |
| `tap`    | When the key comes up within `tapTime` and, if it has a `double` too, is not pressed again within it       |
| `hold`   | After `tapTime`, or as soon as another key is pressed meanwhile. A remap stays down until the key comes up |
| `double` | When the key is pressed again within `tapTime` of a tap                                                    |

- One trigger can have a tap, a hold and a double-tap in a profile, but not together with `press`.
- A key without a `tap` still types itself when tapped, and one without a `hold` when held.
- Because the key has to wait, a tap comes when the key is let go, not when it goes down. Typing that
  goes on meanwhile keeps its order.
- **Where the wait is decided:** the engine tells when it needs to be asked again. On Windows a timer
  on the hook's own thread does so; on Linux each reader thread waits for keys only that long.

### Triggers

A trigger is a key, optionally with modifiers: `CAPS`, `F13`, `Ctrl+Shift+F1`, `Win+KC_E`.

- **Keys** are QMK basic keycode names, with or without `KC_`, using short or long names (`ENT`,
  `ENTER`), in any case. They cover:
  - letters and digits, punctuation, F1–F24;
  - navigation, editing and lock keys;
  - the keypad, including `PEQL` and `PCMM`;
  - `NUBS`, and `NUHS` (an alias of `BSLS`, which sends the same code);
  - `APP`, the international keys `INT1`–`INT5`, media keys and modifiers.

  Pause, `LNG1` and `LNG2` are not supported yet.

- **Modifiers:**
  - `Ctrl`, `Shift`, `Alt` and `Win`, where `Win` can also be written `Meta`, `Super`, `Gui` or
    `Cmd`;
  - matching is exact: `Ctrl+F1` does not fire while Shift is also held;
  - left and right modifiers are not told apart.
- **Duplicates:** a trigger may appear only once per profile and `when`, not counting bindings that
  are off.

### Actions

| Action    | Value                                                                                                                            | Effect                                                                                                                         |
| --------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------ |
| `remap`   | A key name                                                                                                                       | The key acts as that key: down, repeat and up follow the physical key                                                          |
| `macro`   | Macro text                                                                                                                       | Plays the macro once per press; the key itself is swallowed                                                                    |
| `run`     | A command line                                                                                                                   | Starts it without waiting: `cmd /C` with no console window on Windows, `sh -c` on Linux                                        |
| `play`    | The name of a macro in the library                                                                                               | Plays that macro, as `macro` does                                                                                              |
| `open`    | A program's name or path, or a link                                                                                              | Brings the last used window of that program to the front, or else starts it                                                    |
| `volume`  | `30`, `+5`, `-5` or `mute`                                                                                                       | Sets, raises or lowers the computer's volume in percent, or mutes it and back                                                  |
| `output`  | A device's name, or `next`                                                                                                       | Plays sound through that device, or the next one. Calls keep the device chosen for them                                        |
| `system`  | `lock`, `sleep` or `screen-off`                                                                                                  | Locks the computer, sends it to sleep, or turns the screen off until a key or the mouse is used                                |
| `window`  | `left`, `right`, `top`, `bottom`, `top-left`, `top-right`, `bottom-left`, `bottom-right`, `maximize`, `minimize`, `next-display` | Moves the window in front. A half or quarter leaves room for the taskbar; `maximize` again puts it back                        |
| `toggle`  | `rgb`, `microphone`, `awake` or `plugin:<id>`                                                                                    | Turns [every light](architecture.md#lights), the computer's microphone, staying awake or a [plugin](plugins.md) off or back on |
| `scene`   | The name of a scene, or `next`                                                                                                   | Shows a [lighting scene](#lighting-scenes) until pressed again                                                                 |
| `profile` | The name of a profile                                                                                                            | Stays with that profile until pressed again                                                                                    |
| `overlay` | None                                                                                                                             | Shows the [overlay](#overlay) while the key is held                                                                            |

An action that fails, such as a program that does not exist, is reported in the Profiles tab until the
next one works.

- **Staying awake** keeps the computer from sleeping and its screen from turning off by themselves,
  until it is turned off or the app quits. The tray menu shows it too. Windows is asked with a power
  request; Linux through `org.freedesktop.ScreenSaver` and logind, whichever answer.
- **Sound output on Windows** goes through `IPolicyConfig`, which Microsoft does not document. Every
  tool that switches devices uses it, and it has kept its form since Windows 7.
- **Screen off on Linux** needs X11. On Wayland only the desktop itself can do that, and the action
  says so.

### Actions from a script

`rust-via --do <action> [value]` has the running app do what a hotkey can:

```sh
rust-via --do volume +5
rust-via --do play Greeting
rust-via --do profile My games
rust-via --do toggle plugin:timer
```

- The words after the action are its value, so names with spaces need no quotes.
- Every action works except `remap` and `overlay`, which follow a key.
- An unknown action is explained right away. A value that does not work is explained in the Profiles
  tab, because the running app finds out. When the app is not running, the command says so and fails;
  it does not start the app.

### Macro text

This is the same syntax as the keyboard's own macros:

| Text                         | Effect                                                       |
| ---------------------------- | ------------------------------------------------------------ |
| `Hello`                      | Types the text                                               |
| `{KC_ENT}`                   | Taps a key                                                   |
| `{KC_LCTL,KC_C}`             | Presses the keys in order, then releases them in reverse     |
| `{+KC_LSFT}`                 | Holds a key down                                             |
| `{-KC_LSFT}`                 | Releases a held key                                          |
| `{250}`                      | Waits 250 ms, from 1 to 60000                                |
| `{date}`, `{time}`           | Types `2026-12-27` or `22:30`, as it is when the macro plays |
| `{year}`, `{month}`, `{day}` | Types that part of the date, for another order               |
| `{clipboard}`                | Types the text in the clipboard, up to 10,000 characters     |
| `\{`, `\\`                   | A literal `{` or `\`                                         |

How text is typed depends on the platform:

- **Windows:** text is typed as Unicode characters, with `\n` and `\t` sent as Enter and Tab.
- **Linux:** text is typed as a US layout would; characters outside ASCII are skipped.

## Text shortcuts

A text shortcut turns a few typed characters into something longer, in every app: `;mail` becomes an
address, `;now` the date and time. `text` is [macro text](#macro-text).

- **How it works:** the last 32 characters typed are remembered, and compared with the shortcuts after
  each key. The key that completes one is held back, the others are taken away with Backspace, and the
  text is played. Upper and lower case are the same.
- **What is remembered** stays in memory, and only while there are shortcuts. Backspace corrects it.
  Anything that may move the cursor forgets it: other keys, shortcuts, a hotkey, another app in front,
  resting, and a pause of three seconds, since the mouse is not watched.
- **What can be typed:** 2 to 32 letters, digits and symbols, read as on a US keyboard. On another
  layout, use characters that are in the same place.
- **Refused:** two that are the same, and one that contains another, because the shorter one would
  always come first.
- They rest and pause together with the hotkeys.

## How keys are handled

The engine decides each key press when it goes down, and remembers the decision until the key
comes up. The key is then:

- **Passed:** no binding matched, so the key reaches the system unchanged;
- **Remapped:** the target key goes down, repeats and comes up with the physical key;
- **Swallowed:** a macro or command ran; the key's repeats and release are swallowed too. So is the
  second press of a key that [fires twice](configurator.md#key-tester), when the user wants that.

**Consistency:**

- Because the decision is remembered, switching apps or saving profiles mid-press never leaves a
  key stuck.
- When the keyboard is taken over or let go on Linux, the remembered keys are cleared.
- On Windows, modifiers whose release the hook never saw, such as one released on the lock screen
  or in an administrator window, are forgotten when Windows reports them up. Without this, later
  shortcuts would not match.

**Macros and shortcuts:**

- Before a macro plays, the modifiers held for its shortcut are released, so `Ctrl+M` typing
  `hi` types `hi` and not `Ctrl+H Ctrl+I`.
- When a shortcut with Win or Alt is swallowed, a harmless key is tapped first: virtual key `0xE8`
  on Windows, Ctrl on Linux. This stops the system treating the lone Win or Alt release as a
  request to open the Start menu, the overview or a menu bar.

**Timing:**

- Remaps, keys and text are sent immediately from the key handler, so they keep their order with
  other typing.
- Macros that wait or fill something in, and everything that is not about keys, go to a worker thread,
  which runs them in order.

## Overlay

Holding a key with the action `overlay` shows the hotkeys that work right now, over the default
profile's, on a picture of the keyboard. It is a second window of the app, made the first time it is
needed: see-through, always on top, near the bottom of the display the mouse is on. It lets clicks
through and never becomes the window in front, which would change the profile.

- Hotkeys on a single key are drawn on it. Those with modifiers, or on a key the first layer does not
  have, are listed below; the keys that shortcuts use are tinted.
- The page (`overlay.html`) reads the profiles, the status and the first layer each time it appears.
- For a keyboard without a definition it shows the list alone.

### Layers

The same window can show a layer of the keyboard while the key of that layer is held: what every key
does there, with keys that have nothing there dimmed and showing what the layers below it have. Keys with a
hotkey show what that does. It is turned on in the
[Keymap tab](configurator.md#layers-on-the-screen).

- **How it knows:** about every 40 ms the core asks the keyboard which switches are down, and works out
  the layer from the keymap as the firmware does. `MO`, `LT`, `LM` and `TT` count, also one that is on
  the layer of another.
- **When it asks:** only while this is on, and never while the app's own window is in front.
- **What is kept:** the number of the layer. Which keys are down is looked at and forgotten: it is never
  stored, logged or sent to the UI.
- **The keymap** is read once for a connection, and again after the UI changed it. As VIA or another
  program may change it too, it is also read again after a minute.
- **Together with the hotkeys:** while the key of the `overlay` action is held, the hotkeys show, also
  when that key is on the layer itself. After that the layer shows again, if its key is still held.
- **What it cannot see:** layers that stay on after their key is let go (`TG`, `TO`, `DF`, and `TT` once it is
  tapped often enough) or for one key (`OSL`), the older tri-layer keys (`FN_MO13`, `TL_LOWR` and the
  like), and which base layer a keyboard was switched to. Choose the base layer in the card. When
  several layer keys are held it cannot see which came first either, and takes the highest layer they
  lead to.
- **Without an answer:** after three failures in a row the keyboard is asked every 5 seconds only, so
  layers come back after it slept. For firmware that never tells which switches are down, the card says so.

The settings are in `layers.json`, next to `profiles.json`, for each model of keyboard:

```json
[
  {
    "vendorId": 13357,
    "productId": 58650,
    "rows": 6,
    "cols": 15,
    "enabled": true,
    "delay": 250,
    "base": 0
  }
]
```

`rows` and `cols` are the size of the switch matrix, which the UI takes from the VIA definition. `delay`
is at most 2000 ms and `base` at most 31. Entries that make no sense are ignored.

## Lighting

- **Capturing:** _Use current lighting_ in the Profiles tab captures the keyboard's current
  brightness, effect, effect speed and colour, from the Lighting tab's values.
- **Applying:** when a profile's lighting comes into use, each setting's current value is read
  once with VIA `get`, remembered, and then the profile's value is set with VIA `set`.
- **Restoring:** settings no longer wanted get their remembered value back. That happens on an app
  switch, when resting starts, on pause and when the app quits.
- **Unplugging:** remembered values are forgotten, and the keyboard restores its own saved lighting
  on power-up anyway.
- **Never saved:** nothing is written to the keyboard's EEPROM.
- **Failures:** a failed lighting change is reported in the Profiles tab. It is tried again when
  the keyboard reconnects or the wanted lighting changes.

### Lighting scenes

A scene is a look with a name, saved from the Lighting tab. The action `scene` shows one over the
lighting of whatever profile is in use, until it is pressed again; `next` goes through all of them.

- While a scene is shown, the keyboard does not follow the screen's colour. Plugins still come first.
- Like profile lighting, it is never saved on the keyboard, and it ends when the app quits.
- _Use_ in the Lighting tab is different: it makes the scene the keyboard's own lighting, as if set
  there by hand.
- Renaming a scene renames it in every hotkey that shows it.

## Platforms

**Windows**

- **Input:** keys are watched by a low-level keyboard hook (`WH_KEYBOARD_LL`). Keys typed by
  software, including rust-via's own, are ignored, so they are never bound twice.
- **Output:** keys are typed with `SendInput` scan codes, and text as Unicode.
- **Limits:**
  - bindings apply to every keyboard, because the hook cannot tell keyboards apart;
  - apps running as administrator only see changed keys if rust-via also runs as administrator.
- **Problems:** if Windows refuses the hook, the Profiles tab says so.

**Linux**

- **When the keyboard is taken over:** only while some profile binds a key, there are text shortcuts,
  or double presses are ignored; and only once every key is up, so no key is left repeating.
- **What is grabbed:** the VIA keyboard's input devices, matched by vendor and product id, with
  keys and no pointer axes. This includes its media-key device but not its mouse.
- **The virtual keyboard:** unbound keys pass through `rust-via virtual keyboard`, a uinput device.
  Bound keys are performed through the same device. Only the VIA keyboard is affected.
- **Access:** both the grab and uinput need the udev rule (see
  [packaging.md](packaging.md#linux-access)). Without it the Profiles tab explains what is missing.
- **Limits:**
  - Caps Lock and Num Lock lights may stop updating while the keyboard is taken over. This is not
    yet checked on hardware.

### Wayland

Wayland leaves it to each desktop what programs may know and do. The core tries these in order
(`platform/linux/desktop/`):

| Desktop                          | Through                                                               | App in front | Focus an app | Move windows                                       |
| -------------------------------- | --------------------------------------------------------------------- | ------------ | ------------ | -------------------------------------------------- |
| Sway, Hyprland, labwc and others | `zwlr_foreign_toplevel_management_v1`, wlroots' protocol for taskbars | Yes          | Yes          | Maximise and minimise, where the desktop allows it |
| KDE Plasma                       | Small KWin scripts, which answer over the session bus                 | Yes          | Yes          | Yes                                                |
| GNOME                            | The extension "Focused Window D-Bus"                                  | With it      | No           | No                                                 |

- Wayland names apps like `org.gnome.Nautilus`. The last part counts as the program's name, unless
  the desktop also tells the process.
- When none works, the Profiles tab says what to install, as long as some profile is for certain apps.

## Hotkeys tab

Also only in the desktop app. It shows the same settings from the side of the keys:

- **Hotkeys:** the bindings of every profile in one list, with a search box. Each can be turned off
  without losing it. A note says when keys are used twice in a profile, which cannot be saved, and
  when an app's hotkey stands in for the default profile's.
- **Held after:** the `tapTime` of every hotkey.
- **Keys of the keyboard itself:** the [Keymap tab](configurator.md#keymap) makes hotkeys too, on F13 to
  F24, for keys that should do something on the computer. They show up here like any other.
- **Macro library:** macros kept on the computer, as many and as long as needed. _Record_ adds keys
  as they are typed. Renaming a macro renames it in every hotkey that plays it.
- **Text shortcuts:** what is typed and what takes its place, each with an on/off box.
- **Saving:** hotkeys, macros, text shortcuts and profiles are saved together, from either tab.

## Profiles tab

The tab is only in the desktop app, and its state lives as long as the app, so switching tabs keeps
unsaved edits.

- **Status line:** shows which profile is in use and for which app, or that profiles are paused or
  resting. Below it, every current problem is listed, for example an unusable settings file,
  missing Linux access, a refused Windows hook or a lighting error.
- **Use:** follows the app in front, or always stays with one profile.
- **Pause box:** turns profiles off and on. If pausing fails, the box goes back to the real state.
- **Profile list:** each profile with its apps, or _Every app_. _New profile_ adds one, and chips
  for recent apps that have no profile create one for that app.
- **Editor:**
  - name;
  - apps, added from recent apps or typed;
  - key rows, each with an on/off box, a trigger, how it is pressed, an action and its value;
  - _Light the keys that have hotkeys_, where the firmware can;
  - lighting, with _Use current lighting_, _Use a scene_, which copies one, _Clear lighting_ and _Match
    the screen's colour_.

  A second profile without apps is flagged until it gets an app.

- **Recording a trigger:** _Record key n_ records the next key or shortcut pressed. Esc cancels
  and Tab moves on; type `ESC` or `TAB` to bind those keys.
- **Screen colour card:** sets how matching profiles follow the screen: the display, chosen from
  those connected, plus mode, rate, smoothing, saturation and brightness. It is saved with the
  profiles.
- **Saving:** _Save profiles_ checks and saves everything, showing the reason if anything is
  invalid; _Revert_ drops unsaved edits. Deleting a profile asks first.

## Errors

Errors name the place at fault, so they can be shown as they are:

| Example                                                                       | Cause                                    |
| ----------------------------------------------------------------------------- | ---------------------------------------- |
| `profile "Code": unknown key "nope" in "Ctrl+nope"`                           | Trigger key not recognised               |
| `profile "Code": unknown modifier "Hyper" in "Hyper+A"`                       | Modifier not recognised                  |
| `profile "Code": "F1" is bound twice`                                         | Duplicate trigger                        |
| `profile "Code": binding "F1": unknown key "nope"`                            | Remap target or macro key not recognised |
| `profile "Code": binding "F1": the command is empty`                          | `run` without a command                  |
| `profile "Code": binding "F1": waits must be 1 to 60000 ms`                   | Macro wait out of range                  |
| `profile "Code": binding "F1": there is no macro called "Hi"`                 | `play` with an unknown name              |
| `profile "Code": binding "F1": the volume can be 0 to 100, +5, -5 or mute`    | A `volume` that means nothing            |
| `profile "Code": binding "F1": there is no lighting scene called "Calm"`      | `scene` with an unknown name             |
| `text shortcut ";mails" cannot be typed, because ";mail" comes first`         | One text shortcut inside another         |
| `profile "Code": lighting needs a [channel, id] command and 1-29 value bytes` | Malformed lighting entry                 |
| `"A" and "B" both have no apps; add the apps each one is for`                 | Two default profiles                     |
| `"code" is in both "A" and "B"`                                               | An app in two profiles                   |
