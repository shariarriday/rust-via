# Screen colour

Feature 2: the keyboard's backlight follows what is on screen, in one colour. For a light bar that
continues the edge of the screen, see the ambient [plugin](plugins.md#built-in-plugins). It is part of per-app profiles
([profiles.md](profiles.md)): a profile can match the screen, and the shared settings say how.

| Part                   | Code                                                                   |
| ---------------------- | ---------------------------------------------------------------------- |
| Settings, colour logic | `src-tauri/src/screen.rs`                                              |
| Which profile matches  | `Compiled::screen` in `src-tauri/src/profiles.rs`, `Engine::screen`    |
| Screen sampling        | `Capture` and `monitors` in `src-tauri/src/platform/`                  |
| Running it             | `Screen` in `src-tauri/src/background.rs`                              |
| UI                     | Profiles tab: _Match the screen's colour_ and the _Screen colour_ card |

## Settings

Each profile has `matchScreen` (default `false`). `profiles.json` holds one `screen` object for all
of them:

```json
{
  "screen": {
    "display": 0,
    "mode": "vivid",
    "rate": 10,
    "smoothing": 60,
    "saturation": 150,
    "followBrightness": false,
    "color": [3, 4],
    "brightness": [3, 1],
    "solid": { "command": [3, 2], "value": [1] }
  }
}
```

| Field              | Range              | Meaning                                                                                            |
| ------------------ | ------------------ | -------------------------------------------------------------------------------------------------- |
| `display`          | 0…                 | The display to follow, by its place in the display list: the primary one first, then left to right |
| `mode`             | `vivid`, `average` | `vivid` lets colourful areas count most; `average` treats the whole screen alike                   |
| `rate`             | 1–30               | Updates per second                                                                                 |
| `smoothing`        | 0–95               | Percent of the previous colour each update keeps; higher is calmer                                 |
| `saturation`       | 0–300              | The keyboard's saturation as a percentage of the screen's                                          |
| `followBrightness` | true, false        | Also set the keyboard's brightness from the screen's                                               |
| `color`            | `[channel, id]`    | The keyboard's colour setting, holding QMK hue and saturation                                      |
| `brightness`       | `[channel, id]`    | The keyboard's brightness setting                                                                  |
| `solid`            | setting or `null`  | The effect that shows one solid colour, set while following                                        |

**Where the values come from:**

- The defaults suit QMK's RGB matrix, which is the NUT65's lighting.
- When _Match the screen's colour_ is ticked, the UI takes `color`, `brightness` and `solid` from
  the keyboard's definition: its colour and brightness controls, and the effect named like
  "Solid Color".
- A keyboard without a colour control cannot match the screen, and the UI says so.

Saving checks the ranges and setting shapes. Errors start with `screen colour:`, as in
`screen colour: updates per second must be 1 to 30`.

## Which profile follows the screen

- **App profile first:** an app profile that matches the screen follows it.
- **Fixed lighting wins:** an app profile with fixed lighting of its own and no screen matching
  does not follow it.
- **Otherwise the default decides:** whether the default profile matches the screen decides.

Screen colour is off whenever profiles are paused, while rust-via's own window is in front
(resting), and when no keyboard is connected.

## From screen to colour

Every `1 / rate` seconds, while some profile follows the screen:

1. **Sample** a 16 × 9 grid over the chosen display:
   - **Windows:** GDI `StretchBlt` with `HALFTONE` shrinks the display into a 16 × 9 bitmap,
     averaging as it goes.
   - **Linux (X11):** RandR gives the display's area. Then 144 patches of 8 × 8 pixels, centred on
     the grid, are read with `GetImage` and averaged. All requests go out before any answer is
     awaited, so one round trip reads about 37 KB.
   - **Linux (Wayland):** the desktop portal's ScreenCast. The desktop asks the user which screen to
     share and hands over a PipeWire stream; `gst-launch-1.0` turns it into pictures of 160 × 90, and
     the grid averages those. All profiles and plugins share one stream, which ends ten seconds after
     the last use. The desktop's token in `screen-token` keeps it from asking again; a refusal is
     respected until the app starts again.
2. **Pick a colour** from the samples:
   - _average:_ the mean of the samples;
   - _vivid:_ a mean weighted by (saturation × value)², plus a small floor, so a grey screen still
     averages out.
3. **Hold through darkness:** when brightness does not follow the screen and the colour is darker
   than 4%, the last colour is kept, so dark scenes do not turn the keyboard white.
4. **Ease:** `new = old × smoothing + target × (1 − smoothing)`.
5. **Show it:**
   - scale saturation by `saturation`, capped at full;
   - convert from the screen's scale to the LEDs' (power 2.2, `color::to_led`): screens dim colours
     that LEDs would show too bright and too pale;
   - convert to HSV;
   - send the `solid` effect, then `color` as `[hue × 256 / 360, saturation × 255]`;
   - with `followBrightness`, also send `brightness` as `value × 255`.

The resulting settings are laid over the profile's fixed lighting, and go through the same
[Lights](architecture.md#lights) as profile lighting:

- **Set, not saved:** values are set with VIA `set_value` and never saved, so nothing wears the
  keyboard's memory.
- **Originals remembered:** the keyboard's own values are read once and put back when screen
  colour stops.
- **Rests in the dark:** the screen is not sampled while every light is off or no keyboard is connected.
- **Only changes sent:** a value is sent only when it changed, so a still screen sends nothing.

The background loop runs at `rate` while following the screen, and every 250 ms otherwise.

## Problems

When the screen cannot be read, the Profiles tab shows `Screen colour: …`. The core tries again
after 5 seconds, and meanwhile the profile's other lighting applies. Common causes:

- on Wayland, a screen not chosen yet or refused, or GStreamer without its PipeWire plugin;
- the chosen display is no longer connected;
- Windows refusing to read the screen.

The _Screen colour_ card also shows why displays could not be listed.

## Limits

- **One colour:** the keys show one colour. The firmware extension could light keys one by one, but
  matching zones of the screen with it is not done.
- **Display on Wayland:** the one chosen in the desktop's own window, so the display setting does not
  apply.
- **Protected content:** DRM-protected video and some exclusive full-screen games read as black,
  so the colour holds, or dims when brightness follows the screen.
- **Cost on Windows:** GDI reads the composed desktop, which costs more on very large displays.
  DXGI desktop duplication would be cheaper and is a possible improvement.
- **Not yet on hardware:** not yet tried on the real keyboard or on Windows. Speed and CPU use
  are not measured yet.
