# Per-app profiles and hotkeys

Profiles change what keys do and how the keyboard lights up, depending on the app in front. They
run in the Rust core, in the background, while the window is closed.

| Part                            | Code                                                                                                           |
| ------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| Settings file and checking      | `src-tauri/src/profiles.rs`                                                                                    |
| Key logic                       | `src-tauri/src/engine.rs`                                                                                      |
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
      "bindings": [{ "trigger": "CAPS", "action": "remap", "value": "ESC" }],
      "lighting": [],
      "matchScreen": false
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
  "screen": { "display": 0, "mode": "vivid", "rate": 10 }
}
```

| Field                    | Meaning                                                                                                        |
| ------------------------ | -------------------------------------------------------------------------------------------------------------- |
| `paused`                 | Turns every profile off without forgetting them. Changed only by _Pause_, never by a save.                     |
| `profiles[].name`        | Shown in the UI and in the status                                                                              |
| `profiles[].apps`        | Program names it is for. Empty means the default profile                                                       |
| `profiles[].bindings`    | Key bindings; see below                                                                                        |
| `profiles[].lighting`    | VIA custom values to set while the profile is in use: `command` is `[channel, id]`, `value` is 1–29 bytes      |
| `profiles[].matchScreen` | The keyboard's colour follows the screen while the profile is in use; see [screen-colour.md](screen-colour.md) |
| `macros`                 | The macro library: macros that any profile can play by name                                                    |
| `screen`                 | How profiles that match the screen follow it; see [screen-colour.md](screen-colour.md)                         |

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
  - on Linux, the process of X11's active window, through `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`
    and `/proc/<pid>/exe`.

  It is checked every 250 ms.

- **Which profiles apply:** the default profile (the one without apps) always applies. The profile
  listing the app in front adds to it:
  - **bindings:** the app profile's binding for a trigger wins; otherwise the default's applies;
  - **lighting:** the default's settings, with each setting the app profile also lists replaced
    by the app profile's value.
- **Uniqueness:** at most one profile may have no apps, and an app may appear in only one profile.
  Saving refuses anything else.
- **Unknown app:** when the app in front cannot be told, such as on Wayland, only the default
  profile applies.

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

A binding, or hotkey, is `{ "trigger", "action", "value", "enabled" }`. One that is not enabled is
kept and checked, but does nothing. `enabled` may be left out for one that is.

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
- **Duplicates:** a trigger may appear only once per profile, not counting bindings that are off.

### Actions

| Action   | Value                              | Effect                                                                                  |
| -------- | ---------------------------------- | --------------------------------------------------------------------------------------- |
| `remap`  | A key name                         | The key acts as that key: down, repeat and up follow the physical key                   |
| `macro`  | Macro text                         | Plays the macro once per press; the key itself is swallowed                             |
| `run`    | A command line                     | Starts it without waiting: `cmd /C` with no console window on Windows, `sh -c` on Linux |
| `play`   | The name of a macro in the library | Plays that macro, as `macro` does                                                       |
| `toggle` | `rgb` or `plugin:<id>`             | Turns [every light](architecture.md#lights) or a [plugin](plugins.md) off or back on    |

### Macro text

This is the same syntax as the keyboard's own macros:

| Text             | Effect                                                   |
| ---------------- | -------------------------------------------------------- |
| `Hello`          | Types the text                                           |
| `{KC_ENT}`       | Taps a key                                               |
| `{KC_LCTL,KC_C}` | Presses the keys in order, then releases them in reverse |
| `{+KC_LSFT}`     | Holds a key down                                         |
| `{-KC_LSFT}`     | Releases a held key                                      |
| `{250}`          | Waits 250 ms, from 1 to 60000                            |
| `\{`, `\\`       | A literal `{` or `\`                                     |

How text is typed depends on the platform:

- **Windows:** text is typed as Unicode characters, with `\n` and `\t` sent as Enter and Tab.
- **Linux:** text is typed as a US layout would; characters outside ASCII are skipped.

## How keys are handled

The engine decides each key press when it goes down, and remembers the decision until the key
comes up. The key is then:

- **Passed:** no binding matched, so the key reaches the system unchanged;
- **Remapped:** the target key goes down, repeats and comes up with the physical key;
- **Swallowed:** a macro or command ran; the key's repeats and release are swallowed too.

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
- Macros that wait, commands and toggles go to a worker thread, which runs them in order.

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

- **When the keyboard is taken over:** only while some profile binds a key, and only once every key
  is up, so no key is left repeating.
- **What is grabbed:** the VIA keyboard's input devices, matched by vendor and product id, with
  keys and no pointer axes. This includes its media-key device but not its mouse.
- **The virtual keyboard:** unbound keys pass through `rust-via virtual keyboard`, a uinput device.
  Bound keys are performed through the same device. Only the VIA keyboard is affected.
- **Access:** both the grab and uinput need the udev rule (see
  [packaging.md](packaging.md#linux-access)). Without it the Profiles tab explains what is missing.
- **Limits:**
  - on Wayland the app in front is unknown, so only the default profile applies, and profiles
    do not rest while the rust-via window is in front;
  - Caps Lock and Num Lock lights may stop updating while the keyboard is taken over. This is not
    yet checked on hardware.

## Hotkeys tab

Also only in the desktop app. It shows the same settings from the side of the keys:

- **Hotkeys:** the bindings of every profile in one list, with a search box. Each can be turned off
  without losing it. A note says when keys are used twice in a profile, which cannot be saved, and
  when an app's hotkey stands in for the default profile's.
- **Macro library:** macros kept on the computer, as many and as long as needed. _Record_ adds keys
  as they are typed. Renaming a macro renames it in every hotkey that plays it.
- **Saving:** hotkeys, macros and profiles are saved together, from either tab.

## Profiles tab

The tab is only in the desktop app, and its state lives as long as the app, so switching tabs keeps
unsaved edits.

- **Status line:** shows which profile is in use and for which app, or that profiles are paused or
  resting. Below it, every current problem is listed, for example an unusable settings file,
  missing Linux access, a refused Windows hook or a lighting error.
- **Pause box:** turns profiles off and on. If pausing fails, the box goes back to the real state.
- **Profile list:** each profile with its apps, or _Every app_. _New profile_ adds one, and chips
  for recent apps that have no profile create one for that app.
- **Editor:**
  - name;
  - apps, added from recent apps or typed;
  - key rows, each with an on/off box, a trigger, an action and its value;
  - lighting, with _Use current lighting_, _Clear lighting_ and _Match the screen's colour_.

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
| `profile "Code": lighting needs a [channel, id] command and 1-29 value bytes` | Malformed lighting entry                 |
| `"A" and "B" both have no apps; add the apps each one is for`                 | Two default profiles                     |
| `"code" is in both "A" and "B"`                                               | An app in two profiles                   |
