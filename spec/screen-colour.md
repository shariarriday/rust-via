# Screen colour

The lights follow what is on a display: the light bar continues its bottom edge, and the keys take one
colour. There is one way of following it, the **Screen light** under
[Live lights](plugins.md#the-screen-light), and three that use it:

- **the light bar**, while the Screen light is on;
- **the keys, whatever profile is in use**, while the Screen light is on and _Light the keys too_ is ticked;
- **the keys, in some apps**, while a [profile](profiles.md) that matches the screen's colour is in use.
  The Screen light may be off for that.

| Part                                  | Code                                                                |
| ------------------------------------- | ------------------------------------------------------------------- |
| Settings, and making one of two       | `src-tauri/src/screen.rs`                                           |
| From samples to colours               | `src-tauri/src/screen/colour.rs`                                    |
| Reading displays, once for everybody  | `src-tauri/src/screen/displays.rs`                                  |
| Following it for profiles             | `src-tauri/src/screen/follower.rs`                                  |
| Following it for the bar and all apps | `src-tauri/src/plugins/ambient.rs`                                  |
| Which profile matches                 | `Compiled::screen` in `src-tauri/src/profiles.rs`, `Engine::screen` |
| Screen sampling                       | `Capture` and `monitors` in `src-tauri/src/platform/`               |
| UI                                    | `ScreenLightEditor.svelte`; _Match the screen's colour_ in Profiles |

## Settings

The settings are those of the plugin `ambient` in `plugins.json`:

```json
{
  "display": 0,
  "mode": "vivid",
  "rate": 20,
  "smoothing": 60,
  "saturation": 130,
  "followBrightness": false,
  "keys": false
}
```

| Field              | Range                      | Meaning                                                                                            |
| ------------------ | -------------------------- | -------------------------------------------------------------------------------------------------- |
| `display`          | 0…                         | The display to follow, by its place in the display list: the primary one first, then left to right |
| `mode`             | `vivid`, `average`, `edge` | The colour of the keys: see [below](#from-screen-to-colour)                                        |
| `rate`             | 1–30                       | Updates per second                                                                                 |
| `smoothing`        | 0–95                       | Percent of the previous colour each update keeps; higher is calmer                                 |
| `saturation`       | 0–300                      | The keyboard's saturation as a percentage of the screen's                                          |
| `followBrightness` | true, false                | The keys also get as bright as the screen; otherwise they keep the brightness they have            |
| `keys`             | true, false                | Light the keys whatever profile is in use, while the plugin is on                                  |

Each profile has `matchScreen` (default `false`). `profiles.json` holds one `screen` object for all of
them, which says what shows a colour on this keyboard:

```json
{
  "screen": {
    "color": [3, 4],
    "brightness": [3, 1],
    "solid": { "command": [3, 2], "value": [1] }
  }
}
```

| Field                           | Range             | Meaning                                                                                    |
| ------------------------------- | ----------------- | ------------------------------------------------------------------------------------------ |
| `color`                         | `[channel, id]`   | The keyboard's colour setting, holding QMK hue and saturation                              |
| `brightness`                    | `[channel, id]`   | The keyboard's brightness setting                                                          |
| `solid`                         | setting or `null` | The effect that shows one solid colour, set while following                                |
| `display` to `followBrightness` | As above          | From [older versions](#two-that-became-one): a way of their own, unless `shared` is `true` |

**Where the values come from:**

- The defaults suit QMK's RGB matrix, which is the NUT65's lighting.
- When _Match the screen's colour_ is ticked, the UI takes `color`, `brightness` and `solid` from
  the keyboard's definition: its colour and brightness controls, and the effect named like
  "Solid Color".
- A keyboard without a colour control cannot match the screen, and the UI says so.

Saving checks the ranges and setting shapes. In profiles, errors start with `screen colour:`, as in
`screen colour: updates per second must be 1 to 30`.

The card of the Screen light is open while it is on, and also while it is off and a profile matches the
screen, as its settings count then. It names those profiles.

## Two that became one

Before, profiles followed the screen in a way of their own, set up in a _Screen colour_ card in the Profiles
tab, and the plugin _Ambient screen light_ in another. Both could colour the keys, each from its own display,
at its own rate, smoothing and saturation. Now the plugin's settings are for both. Files from before, also in
backups and restore points, mean the same as they did:

- **The plugin:** a file without `mode` and `followBrightness` is from before. If it lit the keys, they had
  the colour of the edge and its brightness, so it gets `edge` and `true`. If not, nobody saw what the keys
  would get, and it gets the usual values. The bar is drawn as before.
- **Profiles:** a `screen` that says how to follow the screen keeps its word: `Follower` prefers it to the
  Screen light's settings. Missing values are the ones profiles began with then.

Then the app makes one of the two where nobody sees a difference (`screen::unite`), when it starts and after
a backup was restored:

| What was in use                               | What happens                                                                                                             |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| Neither, or only the plugin                   | The profiles' settings no longer count: they are the ones everybody had, and no profile used them                        |
| Only profiles, or their settings were changed | The Screen light takes on their settings. It stays off, and the keys look the same                                       |
| Both, with the same settings                  | The profiles' settings no longer count                                                                                   |
| Both, or both were set up in different ways   | Both keep what they have, and look as before. The card says how profiles follow the screen, and has a button to end that |

- **In use means ever, not now:** a Screen light that was on and is off again keeps what its user saw. That is
  [`begun`](plugins.md#the-first-time) in `plugins.json`. An older version left some open: off, and without
  settings of its own, but with an entry in the file. Such a light may have been on at its defaults, so both keep
  what they have. Nobody can see a difference from that; the other way round, a light turned on again could look
  different. One without an entry has never been on. After a restore, what the backup says counts.
- **Going back to an older version** works: the profiles' settings stay in `profiles.json`, next to
  `"shared": true`, which says that they no longer count. An older version uses them as before, and leaves that
  word out when it saves; then they are a way of their own again.

Exported profiles never held any of these settings.

## Who gets the keys

Making it one card did not change who goes first:

1. **RGB off and [lights out](architecture.md#lights)** beat everything. The screen is not read then.
   Dimming at night applies to whatever is shown.
2. **The Screen light, on the keys**, like any other live light: before scenes and profiles, and among live
   lights by their order. It is the last one to begin with, since it always has something to show. A file with
   another order keeps it.
3. **A [scene](profiles.md#lighting-scenes):** profiles do not follow the screen while one is shown.
4. **The profile that matches the screen.** An app profile that does follows it. One with fixed lighting of
   its own and no screen matching does not. Otherwise the default profile decides.

So with both on, the Screen light has the keys if it is to light them. If it is not, it has the bar and the
profile the keys, as before. Profiles do not follow the screen while they are paused, while rust-via's own
window is in front (resting), or when no keyboard is connected.

## From screen to colour

Every `1 / rate` seconds, while anybody follows the screen:

1. **Sample** a grid over the display, 16 across and 12 down. Where only the bottom matters, for the bar
   and `edge`, the lower half with 6 rows is enough:
   - **Windows:** GDI `StretchBlt` with `HALFTONE` shrinks the area into a bitmap of that size,
     averaging as it goes.
   - **Linux (X11):** RandR gives the display's area. Then patches of 8 × 8 pixels, centred on
     the grid, are read with `GetImage` and averaged. All requests go out before any answer is
     awaited, so one round trip reads about 49 KB.
   - **Linux (Wayland):** the desktop portal's ScreenCast. The desktop asks the user which screen to
     share and hands over a PipeWire stream; `gst-launch-1.0` turns it into pictures of 160 × 90, and
     the grid averages those. There is one stream, which ends ten seconds after
     the last use. The desktop's token in `screen-token` keeps it from asking again; a refusal is
     respected until the app starts again.
2. **The bar:** the two lowest rows that are not black, so the black borders of films are skipped, give 8
   colours. Each is saturated and eased by itself.
3. **The keys**, by `mode`:
   - _average:_ the mean of the samples;
   - _vivid:_ a mean weighted by (saturation × value)², plus a small floor, so a grey screen still
     averages out;
   - _edge:_ the mean of the bar's 8 colours.
4. **Hold through darkness:** when brightness does not follow the screen and the colour is darker
   than 4%, the last colour is kept, so dark scenes do not turn the keyboard white.
5. **Ease:** `new = old × smoothing + target × (1 − smoothing)`.
6. **Show it:**
   - scale saturation by `saturation`, capped at full;
   - convert from the screen's scale to the LEDs' (power 2.2, `color::to_led`): screens dim colours
     that LEDs would show too bright and too pale;
   - convert to HSV;
   - send the `solid` effect, then `color` as `[hue × 256 / 360, saturation × 255]`;
   - with `followBrightness`, also send `brightness` as `value × 255`.

For profiles, the resulting settings are laid over the profile's fixed lighting. The Screen light hands its
colour to [Lights](architecture.md#lights), and says with `steady` that the brightness is not its business.
Either way:

- **Set, not saved:** values are set with VIA `set_value` and never saved, so nothing wears the
  keyboard's memory.
- **Originals remembered:** the keyboard's own values are read once and put back when screen
  colour stops.
- **Rests in the dark:** the screen is not sampled while every light is off or no keyboard is connected.
- **Only changes sent:** a value is sent only when it changed, so a still screen sends nothing.

### Threads

- **`Displays`** is one thread that opens, reads and closes displays, and starts with the first question. The
  bar and the profiles ask it, and what one of them saw less than half an update ago is good enough for the
  other. A display nobody asked for in two seconds is closed; one that fails is closed too, and opened anew.
- **`Follower`** is the thread for profiles. `Background::watch` tells it every 250 ms what the profile in use
  wants. It sleeps while that is not the screen, and otherwise works at `rate`, without the engine's lock: a
  key press never waits for the screen. While it does not follow, what `watch` says goes straight to `Lights`.

## Problems

When the screen cannot be read for profiles, the Profiles tab shows `Screen light: …`. The core tries again
after 5 seconds, and meanwhile the profile's other lighting applies. The Screen light's own card says the same
while it is on. Common causes:

- on Wayland, a screen not chosen yet or refused, or GStreamer without its PipeWire plugin;
- the chosen display is no longer connected;
- Windows refusing to read the screen.

The card also shows why displays could not be listed.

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
