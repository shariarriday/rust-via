# Configurator

The configurator UI edits what lives on the keyboard: keymap, macros, lighting and layout
options. Changes take effect at once and need no "flash" step. Everything is driven by the
keyboard's VIA definition, so another VIA keyboard needs only its definition. Code is in
`src/components/` and `src/lib/`.

## Connecting

- **Automatic:** the desktop app connects as soon as a VIA keyboard is plugged in, and follows it
  being unplugged and plugged back in.
- **Waiting:** with no keyboard the connect screen says it is waiting, and suggests using the USB
  cable, since VIA does not work over Bluetooth or 2.4 GHz.
- **Definitions:** a known keyboard uses its built-in definition. For an unknown one the screen asks
  for its VIA definition JSON; once added in Settings, the definition is kept in local storage.
- **Demo:** a simulated NUT65-like keyboard lets anyone try every tab without hardware. In a plain
  browser, where there is no Rust core, only the demo works.
- **Header:** shows the keyboard, and has buttons to blink its lighting (VIA device indication)
  and to disconnect.

## Tabs

### Keymap

- **Layout:** the keyboard is drawn from the definition's KLE layout, in the selected layout
  option. The layer selector switches between layers.
- **Assigning a key:** select a key, then choose a keycode in one of these ways:
  - **picker:** categories with search: basic, media and mouse, layers, lighting, macros,
    special, extended and the keyboard's own custom keycodes;
  - **builder:** modifier plus key, mod-tap, layer-tap, one-shot modifier, and layer with
    modifiers;
  - **any keycode:** type an expression such as `LCTL(KC_C)` or `LT(1,KC_SPC)`. Errors are
    explained as you type;
  - **press to assign:** press a key on the computer's keyboard.
- **Encoding:** QMK keycodes are encoded for the keyboard's protocol: the legacy layout below
  protocol 12, the QMK 0.19 layout from 12. Unknown values are shown in hex and kept as they are.

### Lighting

- **Controls** come from the definition's custom menus: sliders, dropdowns, colour pickers and
  toggles. `showIf` conditions hide controls that do not apply; they go through a small safe
  evaluator, never `eval`.
- **Preview:** an approximate animation of the current effect, colour and speed.
- **Applying and saving:** a change is sent at once. Rapid changes, such as dragging a slider, are
  coalesced, and the channel is saved to EEPROM about 600 ms after the last change.
- **NUT65 light bar** shows shared matrix effects and the current shortcuts on the selected
  layer. Assigning a shortcut shows which mapping it will replace and writes one key on confirmation.
  The demo and [compatible firmware](via-protocol.md#the-light-bar) also expose the bar's own mode,
  brightness and microphone input. The preview approximates the colour and brightness. On stock
  firmware the separate bar is illustrative because the app cannot read its state.
- **Usage monitor** previews Claude Code and Codex quotas and task progress on NUT65 boards.
  It has an explicit save button. See [usage-monitor.md](usage-monitor.md) for setup.

### Macros

- **Storage:** the keyboard's own macros, which run on the keyboard even without the app. The
  editor shows how many bytes of the keyboard's macro memory are used.
- **Syntax:**
  - `Hello` types ASCII text; `\{` types a literal brace;
  - `{KC_ENT}` taps a key, and `{KC_LCTL,KC_C}` presses a chord;
  - `{+KC_LSFT}` and `{-KC_LSFT}` hold and release a key;
  - `{250}` waits, up to 9999 ms, on protocol 11 and later.
- **Editing:** _Insert key_ and _Insert 100 ms delay_ help write a macro. Each macro is checked as
  you type, and saving is refused while any macro has an error.
- **Buttons:** _Save_, _Revert_ and _Clear all_.

The desktop app's per-app macros use the same syntax, but run on the computer and allow longer
waits (see [profiles.md](profiles.md)).

### Profiles

Only in the desktop app. See [profiles.md](profiles.md#profiles-tab).

### Key tester

- **Physical keys:** reads the keyboard's switch matrix about every 25 ms, and highlights keys
  that are down and keys that have been pressed. _Reset_ clears the history.
- **Unmapped positions:** matrix positions not drawn in the layout are listed, so a stuck or
  hidden switch is still visible.
- **Demo:** the computer's keyboard drives the simulated one.

### Settings

- **Keyboard:** name, definition source, VIA protocol, firmware version, vendor and product id,
  and the USB device.
- **Backup:** exports a JSON file and restores it. The file holds:
  - layers as QMK keycode names, so it moves between firmware versions;
  - macros as text;
  - layout options;
  - custom menu values.

  The core fields match VIA's own saved layouts. A restore reports, rather than skips silently,
  keys or macros it could not apply.

- **Layout options:** for keyboards with physical variants, written to the keyboard.
- **Keyboard definitions:** add a VIA definition JSON, for a new keyboard or a firmware variant,
  or remove one you added. Built-in definitions cannot be removed.
- **Danger zone:** _Reset keymap_, which restores the firmware's default keymap, and _Factory
  reset_, VIA's EEPROM reset. Both ask first.

## Robustness

- **One command at a time:** `CommandChannel` sends one command at a time, with a timeout, so a
  keyboard that stops answering gives a clear error instead of hanging the UI.
- **Unplugging:** the controller cancels pending saves and returns to the connect screen.
- **Messages and confirmations:** errors and confirmations appear as toasts. Destructive actions
  use a confirmation dialog.
