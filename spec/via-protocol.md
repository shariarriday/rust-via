# VIA protocol

How rust-via talks to a VIA keyboard. The command ids follow QMK's `quantum/via.h`. The TypeScript
client is `src/lib/via/`, the Rust transport is in `src-tauri/src/device/`, and profile lighting in
`src-tauri/src/lighting/`.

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
- **Connection:** the core [looks for keyboards](architecture.md#finding-keyboards) when the system tells of
  something new, and connects to the first one that opens. A failed HID read or write drops the connection,
  and the core looks at once and opens the keyboard again; this also covers a quick replug on the same path.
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
| `0x06` | dynamic keymap reset       | Settings → This keyboard → Reset keymap                                    |
| `0x07` | custom set value           | Lighting and other menu values; profile lighting                           |
| `0x08` | custom get value           | Reading menu values; remembering values before profile lighting            |
| `0x09` | custom save                | Saving a channel to EEPROM after the user's own edits                      |
| `0x0A` | EEPROM reset               | Settings → This keyboard → Factory reset                                   |
| `0x0C` | macro get count            | Number of macro slots                                                      |
| `0x0D` | macro get buffer size      | Macro memory size                                                          |
| `0x0E` | macro get buffer           | Reading macros, 28 bytes at a time                                         |
| `0x0F` | macro set buffer           | Writing macros, see [below](#macro-memory)                                 |
| `0x11` | dynamic keymap layer count | Number of layers                                                           |
| `0x12` | dynamic keymap get buffer  | Reading the whole keymap, 28 bytes at a time                               |
| `0x13` | dynamic keymap set buffer  | Writing many keys at once                                                  |

The core itself sends only commands that read or that are not saved:

- `0x07` and `0x08`, for lighting;
- `0x12`, to find the places of keys it lights one by one;
- `0x01`, `0x11`, `0x12` and `0x02 03`, to [show a layer](profiles.md#layers) while its key is held.

Everything else comes from the UI through `via_request`, which names the keyboard it is for, by its path, vendor
and product id: the core may have gone on to another one a moment before the UI hears of it, and then it refuses. Linux
may even give that one the same path. The one save of the core's own is for edits of the user's that are not saved yet
when the app quits.

### Switch matrix

```text
protocol 12 on:  0x02 0x03 row    reply: 0x02 0x03 row bytes…
before:          0x02 0x03        reply: 0x02 0x03 bytes…
```

Each row takes one byte for every eight columns, the highest columns first; bit n is column n. A reply has
28 bytes at most, so from protocol 12 on a larger matrix is read in parts, from `row` on. The key tester
and the layers on the screen use this.

### Macro memory

The macros lie in one block of memory, one after the other, and each ends with a zero byte. While the last byte
of the memory is not zero, QMK plays none (`dynamic_keymap_macro_send`). That is meant for programs that are writing.
Memory that was never written may be `0xFF` throughout. A macro that runs into the mark without a zero is taken as empty.

VIA clears all of it with `0x10`, sets the last byte to `0xFF`, writes everything and sets the last byte to zero.
The app does without the clearing (`ViaClient.writeMacroBuffer`), since the mark alone keeps half a write from being
played, whatever was there before:

1. Read the memory. When it is as it should be, there is nothing to do.
2. Set the last byte to `0xFF`.
3. Write the blocks of 28 bytes that differ.
4. Read all of it again, and write what was not kept once more. After three times it is an error, and the mark stays.
5. Set the last byte to zero, and read that again.

QMK writes only bytes that change (`eeprom_update_byte`). Clearing defeats that: changing one letter in macros of N bytes
then costs 2N + 2 bytes of wear, all of them cleared and written again. Now it costs three, whatever N is: the letter,
and the mark twice. A macro that gets longer still moves those after it. `client.test.ts` counts both.

What a cable that is pulled in between leaves, and how the app goes on, is in
[the configurator](configurator.md#keyboard-macros).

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
- A save writes the whole channel. The core makes sure that all of it is the user's own at that moment:
  see [architecture.md](architecture.md#saving).
- Profile lighting is only ever set, never saved. A keyboard without a battery is back to its saved
  lighting when it is unplugged.
- QMK rounds brightness: it scales 0-255 to the keyboard's own maximum and back, 160 on the NUT65, and
  rounds down each time. What it tells can be lower than what was set.

## Weikav NUT65

- **Ids:** vendor `0x342D`, product `0xE51A`.
- **Matrix and layout:** 6 rows × 15 columns, one physical layout, no layout options.
- **Definition:** built in, at `src/lib/definition/builtin/nut65.json`.

### Layers

From the manufacturer's [default keymap](https://github.com/hangshengkeji/qmk_firmware/blob/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65/keymaps/default/keymap.c):

| Layer | For        | Reached with                                           |
| ----- | ---------- | ------------------------------------------------------ |
| 0     | Windows    | The base layer, as it comes                            |
| 1     | Windows Fn | `MO(1)` on layer 0                                     |
| 2     | Mac        | The base layer, once the keyboard is switched to Mac   |
| 3     | Mac Fn     | `MO(3)` on layer 2                                     |
| 4     | Service    | `MO(4)` on both Fn layers; it has the key for flashing |

Holding the _System mode switching_ key for three seconds switches between Windows and Mac. The firmware
remembers it as the default layer, which VIA cannot read. The number of layers is asked of the keyboard, as
other firmware may have fewer.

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

### Stock NUT65

The [manufacturer's matrix handler](https://github.com/hangshengkeji/qmk_firmware/blob/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65/nut65.c#L1667-L1673)
skips its separate bar animation for effects 31 and 36–44. **Keys and bar** selects these
effects through the existing matrix control `[3, 2]`. They affect both areas and vary with typing.
Separate lighting restores the previous matrix effect selected through this card, or Solid Color
if the tab opened with a shared effect. The microphone can override the LED output.

The [default keymap](https://github.com/hangshengkeji/qmk_firmware/blob/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65/keymaps/default/keymap.c)
uses Fn + Backspace for `RL_MOD` (exit music or cycle), Fn + Delete for `MUS_CUT` (enter or
cycle music) and, on newer boards, Fn + Page Up/Down for independent bar brightness. The app
shows the actual keymap and looks up actions by the definition's short names. With the older
bundled JSON, it recognises brightness only if both newer custom codes 16 and 17 are present
at their factory Fn positions. Assignments use one keymap edit and take effect on physical press.

The [vendor VIA handler](https://github.com/hangshengkeji/qmk_firmware/blob/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65/wls/wls.c#L302-L364)
exposes sleep and recorded matrix colours. Its channel 0 value 3 writes individual colours to
EEPROM, and value 2 switches recording banks. Neither sets the independent bar. The app leaves
these commands and the hidden matrix row alone when adjusting the bar.

### Optional direct control

The [firmware extension](../firmware/nut65/README.md) uses a dedicated custom channel, `4C`. On the
NUT65 with VIA 11 or later, the app reads `08 4C 42` when it reads lighting. Only a reply with
the matching header, signature `52 56 01`, and three valid bytes enables direct control.
Unknown commands, timeouts and malformed replies leave the stock controls available.

| Report (hex)                       | Meaning                                                              |
| ---------------------------------- | -------------------------------------------------------------------- |
| `08 4C 42`                         | Returns the signature, mode (0–12), brightness (0–4) and music (0/1) |
| `07 4C 42 52 56 01 mode level mic` | Applies the complete state in RAM                                    |
| `09 4C`                            | Saves changed keyboard settings after the user's edits settle        |

The extension uses the existing firmware modes and configuration layout. Bar settings are
separate from profile lighting and definition-based backups. The simulator implements the same
reports. Hardware behaviour has not been verified.

### Drawing on the bar

The app can draw on the bar for a few seconds at a time, in two shapes. It asks for each once per
connection, on the NUT65 only, and uses only what answers.

| Report (hex)                            | Meaning                                                     |
| --------------------------------------- | ----------------------------------------------------------- |
| `08 4C 50`                              | Meters? Answers `08 4C 50 52 56 01 50`: version 1, 80 LEDs  |
| `07 4C 50 52 56 01 count (fill r g b)…` | One meter over the whole bar, or two halves                 |
| `08 4C 53`                              | Colours? Answers `08 4C 53 52 56 01 08`: version 1, up to 8 |
| `07 4C 53 52 56 01 count (r g b)…`      | 1–8 colours from left to right, blended into each other     |

- **Meters:** `fill` is 0–100 percent, or 101 for a light that moves.
- **Letting go:** count 0 of either shape ends the drawing. So does the firmware by itself six
  seconds after the last report, even if the app crashes.
- **Colours** are LED values: the app converts them from screen colours. The firmware scales them by
  the bar's brightness, and paints LEDs 71–150 after the normal effects.
- **Microphone:** a drawing takes the LEDs over from the keyboard's music mode, which returns after.
- **Nothing is saved:** there is no save command for drawings.

### Lighting single keys

| Report (hex)                           | Meaning                                                                       |
| -------------------------------------- | ----------------------------------------------------------------------------- |
| `08 4C 4B`                             | Single keys? Answers `08 4C 4B 52 56 01 06 0F`: version 1, 6 rows, 15 columns |
| `07 4C 4B 52 56 01 01 r g b (bits)×12` | Lights the keys whose bit is set in this colour                               |
| `07 4C 4B 52 56 01 00 0 0 0 (bits)×12` | Gives these keys back to the keyboard's own effect                            |

- **Bits:** the place in the switch matrix, `row × 15 + column`, lowest bit first.
- The app knows keys by what they send, so it reads the first layer (`0x12`) to find their places, and
  again every 30 seconds at most.
- The firmware scales the colours by the keyboard's brightness and draws them over its effect. They
  end six seconds after the last report, like drawings on the bar, and nothing is saved.

### Reading the LEDs

`08 4C 4C first` answers `08 4C 4C first 52 56 01 count (r g b)…` with the colours that `count` LEDs
show now, up to eight from `first` on. The NUT65 has 151 LEDs, so 19 reports read them all. The
Lighting tab uses this for its live preview while it is open.
