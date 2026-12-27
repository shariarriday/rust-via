# Plugins

Plugins draw on the keyboard's lights: progress, the Claude and Codex limits, music, temperatures
and ambient screen light are all plugins. They run in the Rust core, in the background, while the window is closed. All of
them are off until turned on in the **Plugins** tab.

| Part                                      | Code                                                         |
| ----------------------------------------- | ------------------------------------------------------------ |
| `Plugin`, `Effect`, the list of built-ins | `src-tauri/src/plugins/mod.rs`                               |
| Running them, and their settings          | `src-tauri/src/plugins/host.rs`                              |
| Programs as plugins                       | `src-tauri/src/plugins/external.rs`                          |
| Who gets the lights                       | `src-tauri/src/lighting/`                                    |
| UI                                        | `src/components/plugins/`, `src/lib/state/plugins.svelte.ts` |

## Who gets the lights

A plugin returns a `Paint`: what to draw on the light bar (`strip`), one colour for the keys
(`keys`), either or neither. Whatever it leaves out stays free for others.

- **Order:** the first with something to show gets the bar; the keys are decided separately. The
  order to begin with is progress, Claude and Codex limits, external plugins by name, music, system
  monitor, ambient. So a download shows while it lasts, and temperatures show while the music is
  silent. The user can change the order in the Plugins tab. It is kept in `plugins.json` as each
  plugin's `place`; one that is new since then takes its usual place.
- **RGB off** beats everything. Pausing in the tray pauses plugins too.
- **This app in front:** the bar keeps showing plugins. The keys show the keyboard's own lighting,
  so it can be edited.
- **Light bar:** needs the [firmware extension](../firmware/nut65/README.md) on the NUT65. Without
  it, plugins can still colour the keys, which works over plain VIA.

Settings live in `plugins.json` beside `profiles.json`, by plugin id. Refused settings change
nothing, and the reason shows in the plugin's card. A plugin that fails shows why there too, and is
tried again after five seconds.

## Built-in plugins

### Progress

`progress` fills the bar with what is under way, once a second. Up to two things share it: tasks
from the left, then media. A task that cannot say how far it is shows as a moving light. The keys
can brighten along with the first.

| What                        | Windows                                                                                                               | Linux                                                                                                                |
| --------------------------- | --------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Copies, downloads, installs | The progress on taskbar buttons, which the Windows 11 taskbar describes to screen readers (UI Automation)             | What programs announce to docks on the session bus (`com.canonical.Unity.LauncherEntry`), such as browsers and Files |
| Songs and films             | The system media controls (`GlobalSystemMediaTransportControlsSessionManager`), moved on by the time since the report | Players on the session bus (MPRIS)                                                                                   |

- Windows offers no function for reading another program's taskbar progress, so an update of the
  taskbar could break this. Windows 10's taskbar does not describe it; only media works there.
- A program that shows no progress on its taskbar button cannot be followed, nor can a live stream,
  which has no end. Paused media lets go of the bar.
- Titles and program names are shown in the Plugins tab and go nowhere else.

### System monitor

`system` shows how warm or how busy the processor and the graphics card are, every two seconds and
halfway eased, because processors jump by several degrees. Colours pass through the hues between the
cool and the hot one, as on a heat map. With both chips shown, the processor has the left half; the
keys follow the warmer one.

| Reading               | Windows                                                                                     | Linux                                                                        |
| --------------------- | ------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------- |
| Processor temperature | LibreHardwareMonitor's web server on port 8085, or else the warmest ACPI thermal zone       | `hwmon`: `coretemp`, `k10temp` and others                                    |
| Graphics temperature  | The graphics kernel (`D3DKMT_ADAPTER_PERFDATA`), as Task Manager; else LibreHardwareMonitor | `hwmon`: `amdgpu`, `i915`, `xe`, `nouveau`; `nvidia-smi` for NVIDIA's driver |
| Loads                 | Performance counters; for graphics, the busiest engine                                      | `/proc/stat`; `gpu_busy_percent` or `nvidia-smi`                             |

- Windows keeps most processors' temperatures to itself: reading them takes a kernel driver. This
  app installs none, and asks a running
  [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) instead. It
  brings its own driver, and has to run as administrator with _Options > Remote Web Server > Run_ on, on the usual port and
  without a password. The card says so when a temperature is missing, and shows what it does have.
- Thermal zones are what laptops use for their fans. They are not always the processor's.

### Limits, music and ambient light

**Claude and Codex limits** (`usage`): see [usage-monitor.md](usage-monitor.md).

**Music light** (`music`) reacts to what the computer plays, not to the microphone.

- **Sound:** WASAPI loopback on Windows; `parec` on Linux, which PulseAudio and PipeWire offer
  (package `pulseaudio-utils`). Nothing is recorded or stored.
- **Analysis:** 30 times a second, the latest sound is split into 8 bands from bass to treble. Each
  is measured against how loud the music has been lately, so quiet songs move the bar too.
- **Styles:** _Spectrum_ (bass left, treble right), _Pulse_ (the whole bar beats with the bass) and
  _Level_ (the bar fills with loudness). Sensitivity, smoothing and colours can be set.

**Ambient screen light** (`ambient`) continues the bottom edge of a display on the bar.

- The lower half of the display is sampled as 8 × 6 patches. The lowest two rows that are not black
  give 8 colours; black borders of films are skipped.
- Display, updates per second (1–30), smoothing and saturation can be set.
- On Linux it needs X11, as [screen colour](screen-colour.md) does.

Music and ambient can light the keys with one colour as well.

## Adding a built-in plugin

1. Implement `Effect` in a new module of `src-tauri/src/plugins/`: a settings type with a `check`, an
   id, a name, a description, and `tick`, which returns what to show and when to ask again.
   `Builtin<E>` turns it into a `Plugin` and looks after loading, checking and storing settings.
2. List it in `plugins::all`. The place in the list is its rank
   until the user changes the order. Reserve its id in `external.rs`.
3. Optionally add a settings editor to `src/components/plugins/editors.ts`. Without one, the
   settings are edited as JSON.

`tick` runs on the plugin's own thread, so it may wait a little. `rest` runs when the plugin is
turned off: by default the effect is dropped and starts afresh, which closes what it holds.

## Writing a plugin as a program

A plugin can be a program in any language, without rebuilding the app. The Plugins tab shows the
folder for them, `plugins` beside `profiles.json`. Each plugin has a folder of its own there with a
`plugin.json`, as in [examples/plugins/clock](../examples/plugins/clock):

```json
{
  "id": "clock",
  "name": "Clock",
  "description": "Shown under the name.",
  "command": ["python", "clock.py"],
  "settings": { "day": "#ffb429" }
}
```

`id` may have `a-z`, `0-9` and `-`. The command runs in that folder, and a program found there comes
first. Plugins are found when the app starts.

The program runs while the plugin is on. It **reads** one JSON object per line, at the start and
whenever something changes:

```json
{ "app": "Code.exe", "colors": 8, "settings": { "day": "#ffb429" } }
```

It **prints** one JSON object per line for each picture, and flushes its output:

| Field     | Meaning                                                                               |
| --------- | ------------------------------------------------------------------------------------- |
| `colors`  | 1–8 colours such as `"#ff8800"`, blended from left to right                           |
| `meters`  | Instead of `colors`: one or two of `{ "fill": 0–100, "color" }`; no `fill` means busy |
| `keys`    | One colour for the keys                                                               |
| `problem` | Something the user should know, shown in the plugin's card                            |

A picture stays until the next one. `{}` lets go of the lights. Colours are as a screen shows them;
the app converts them for the LEDs. Only the latest picture is drawn, at most about 30 a second.

External plugins are ordinary programs with the user's own rights. Only add ones you trust; nothing
runs until its plugin is turned on.
