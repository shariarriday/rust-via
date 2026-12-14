# VIA protocol

How rust-via talks to a VIA keyboard. The command ids follow QMK's `quantum/via.h`. The TypeScript
client is `src/lib/via/`, the Rust transport is `src-tauri/src/device.rs`, and profile lighting is
in `src-tauri/src/lighting.rs`.

## Transport

- **Interface:** VIA uses a vendor-defined raw HID interface, usage page `0xFF60` and usage `0x61`.
  The core lists only interfaces with that usage, so the keyboard's normal typing interface is
  never opened.
- **Reports:** 32-byte reports in both directions, without report ids. hidapi needs a leading `0`
  report id on writes, so 33 bytes are written. Shorter commands are padded with zeros.
- **Replies:** one request, one reply. A reply starts with the request's command id, or with
  `0xFF` when the firmware does not know the command. For commands `0x07`–`0x09` the reply must
  also echo the request's channel and id, so a late answer about another setting is not mistaken
  for this one. Other reports are skipped. With no matching reply within 500 ms the request fails.
- **One request at a time:** the core's `Connection` holds a lock for each request and reply, so
  the UI and the background service never interleave.
- **Connection:** the core polls for keyboards every second and connects to the first one that
  opens. A failed HID read or write drops the connection, so the next poll opens the keyboard
  again; this also covers a quick replug on the same path. Unplugging is noticed on the next poll.
- **Cable only:** the NUT65 also works over Bluetooth and 2.4 GHz, but VIA is only reachable over
  the USB cable, and the connect screen says so.

## Commands

| Id     | Command                    | Used for                                                                   |
| ------ | -------------------------- | -------------------------------------------------------------------------- |
| `0x01` | get protocol version       | Picks the keycode and macro encoding                                       |
| `0x02` | get keyboard value         | Layout options (`0x02`), switch matrix (`0x03`), firmware version (`0x04`) |
| `0x03` | set keyboard value         | Layout options; device indication (`0x05`, blinks the lighting)            |
| `0x04` | dynamic keymap get keycode | Single keys                                                                |
| `0x05` | dynamic keymap set keycode | Assigning a key                                                            |
| `0x06` | dynamic keymap reset       | Settings → Reset keymap                                                    |
| `0x07` | custom set value           | Lighting and other menu values; profile lighting                           |
| `0x08` | custom get value           | Reading menu values; remembering values before profile lighting            |
| `0x09` | custom save                | Saving a channel to EEPROM after the user's own edits                      |
| `0x0A` | EEPROM reset               | Settings → Factory reset                                                   |
| `0x0C` | macro get count            | Number of macro slots                                                      |
| `0x0D` | macro get buffer size      | Macro memory size                                                          |
| `0x0E` | macro get buffer           | Reading macros, 28 bytes at a time                                         |
| `0x0F` | macro set buffer           | Writing macros                                                             |
| `0x10` | macro reset                | Clearing all macros                                                        |
| `0x11` | dynamic keymap layer count | Number of layers                                                           |
| `0x12` | dynamic keymap get buffer  | Reading the whole keymap, 28 bytes at a time                               |
| `0x13` | dynamic keymap set buffer  | Writing many keys at once                                                  |

The core itself sends only `0x07` and `0x08`, for profile lighting. Everything else comes from the
UI through `via_request`.

### Protocol versions

| Version | Change                                                                                         |
| ------- | ---------------------------------------------------------------------------------------------- |
| < 11    | Lighting is addressed by fixed value ids (`LEGACY_LIGHTING_IDS` in `src/lib/via/constants.ts`) |
| 11      | Custom menu channels; macros can contain delays                                                |
| 12      | QMK 0.19 keycode layout; switch matrix reads take a row offset                                 |

Both keycode generations are encoded and decoded (`src/lib/keycodes/`). Keymaps and backups use
QMK names, so they move between firmware versions.

## Custom values

A custom value is addressed by `[channel, id]` from the definition's menus:

```text
set:  0x07 channel id value…    the keyboard applies it at once, in RAM
get:  0x08 channel id           reply: 0x08 channel id value…
save: 0x09 channel              writes the channel to EEPROM
```

| Channel | Meaning           |
| ------- | ----------------- |
| 0       | Keyboard-specific |
| 1       | QMK backlight     |
| 2       | QMK RGB light     |
| 3       | QMK RGB matrix    |
| 4       | QMK audio         |
| 5       | QMK LED matrix    |

**Rules:**

- The configurator saves a channel about 600 ms after the user's last change to it, so dragging a
  slider does not wear out the EEPROM.
- Profile lighting is only ever set, never saved. Unplugging the keyboard also brings its saved
  lighting back.

## Weikav NUT65

- **Ids:** vendor `0x342D`, product `0xE51A`.
- **Matrix and layout:** 6 rows × 15 columns, one physical layout, no layout options.
- **Definition:** built in, at `src/lib/definition/builtin/nut65.json`.

Its lighting menu is QMK RGB matrix, channel 3:

| Setting      | Command  | Value                                 |
| ------------ | -------- | ------------------------------------- |
| Brightness   | `[3, 1]` | 1 byte, 0–255                         |
| Effect       | `[3, 2]` | 1 byte, index into the effect list    |
| Effect speed | `[3, 3]` | 1 byte, 0–255                         |
| Colour       | `[3, 4]` | 2 bytes: hue, saturation (0–255 each) |

The definition also declares custom keycodes, which perform their action on the keyboard when a
key assigned to them is pressed:

- wireless: BT1–BT3, 2.4G, USB, battery check;
- lighting: indicator LED on or off, _Side light mode switch_, _Music mode switch_;
- other: latency mode, system mode, a few test functions.

## The light bar

The light bar under the NUT65 is not in its VIA definition, so VIA cannot set its colour or mode.
Today the app shows how it is controlled on the keyboard itself (`src/lib/device/extras.ts`):

- **Fn + Backspace** cycles its modes;
- **Fn + Delete** toggles music (rhythm) mode;
- _Side light mode switch_ and _Music mode switch_ can be put on any key from the Keymap tab.

### What is known

Weikav's own web driver uses the same raw HID interface, with keyboard-specific commands on
channel 0. Its code shows these commands, which are **not yet tried on a keyboard**:

| Purpose              | Report bytes                                 |
| -------------------- | -------------------------------------------- |
| Set one key's colour | `0x07 0x00 0x03 0x00 row col saturation hue` |
| Get one key's colour | `0x08 0x00 0x03 0x00 row col`                |
| Save                 | `0x07 0x00 0x02 0x00`                        |
| Sleep setting        | `0x08 0x00 0x01`                             |

No light bar command was found in the driver. The next step (feature 5) is a read-only probe of
channel 0 values on the real keyboard: get commands only, nothing set or saved. If that finds
nothing, the light bar can only be driven by the firmware's own modes.
