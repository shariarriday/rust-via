# Plugins

Plugins draw on the keyboard's lights: signals from scripts, a focus timer, progress, the Claude and
Codex limits, music, temperatures and more. They run in the Rust core, in the background, while the
window is closed. All of them are off until turned on in the **Live lights** tab, right beside _Lighting_. It
has that name because people look for music there, and not for plugins. In the app, "plugin" is the word for what
people add themselves; in the code, the files and the scripts it is the word for all of them.

| Part                                      | Code                                                         |
| ----------------------------------------- | ------------------------------------------------------------ |
| `Plugin`, `Effect`, the list of built-ins | `src-tauri/src/plugins/mod.rs`                               |
| Running them, and their settings          | `src-tauri/src/plugins/host.rs`                              |
| Programs as plugins, and their settings   | `src-tauri/src/plugins/external.rs`, `fields.rs`             |
| Who gets the lights                       | `src-tauri/src/lighting/`                                    |
| UI                                        | `src/components/plugins/`, `src/lib/state/plugins.svelte.ts` |

## Who gets the lights

A plugin returns a `Paint`: what to draw on the light bar (`strip`), one colour for the keys
(`keys`), colours of single keys (`marks`), or none of them. Whatever it leaves out stays free for
others.

- **Order:** the first with something to show gets the bar; the keys are decided separately. The
  order to begin with is signals, volume, microphone, notifications, Caps Lock, focus timer, break reminder, progress,
  Claude and Codex limits, external plugins by name, music, system monitor, keyboard language, screen light. So a download shows while it lasts, and temperatures show while the music is
  silent. The user can change the order in the Live lights tab, where the arrows go past plugins that are off. It is kept in `plugins.json` as each
  plugin's `place`; one that is new since then takes its usual place.
- **Single keys:** the first plugin with marks lights them, over the keys' colour and over the profile's
  lit hotkeys. This needs the [firmware extension](via-protocol.md#lighting-single-keys), and is simply
  left out without it.
- **RGB off** beats everything, and so do [lights out](architecture.md#lights) while nobody is there.
  Pausing in the tray pauses plugins too.
- **This app in front:** the bar keeps showing plugins. The keys show the keyboard's own lighting,
  so it can be edited, except while a plugin is [tried out](#on-the-keyboard).
- **Light bar:** needs the [firmware extension](../firmware/nut65/README.md) on the NUT65. Without
  it, plugins can still colour the keys, which works over plain VIA.

### On the keyboard

A plugin that is off takes one line: its name, what it does, and its switch. The card of one that is on says
what the user can see of it (`src/lib/plugins/visible.ts`):

- **What it does now:** _On the light bar_, _On the keys_, or both; _once you leave this window_, as the keys
  wait for that; _Nothing to show now_; or _Waits: Focus timer goes first_. `lights_status` has the plugins that
  have the bar, the keys and single keys, whatever window is in front, and `showing` tells for each plugin
  whether it has anything to show. While everything is paused, it says _Paused_, the tab says so at the top, and
  nothing is tried out.
- **Nothing:** the keyboard has no light bar the app can draw on, as the NUT65 with stock firmware, and the
  plugin does not light the keys. The card says so, and _Light the keys_ turns that on. This is told from
  the setting `keys`, which any plugin may have. An external plugin without it counts as needing a bar when
  the last thing it showed was for the bar only (`onlyOnStrip`).
- **Show for 5 seconds:** the plugin's real output goes before that of all others and also reaches the
  keys, although this window is in front. Then everything is as before. A plugin with nothing to show at
  that moment says so. _Flash_ in the Signals card does the same.

### The first time

Turning a plugin on has to show something, or people think that it does not work. So the first time ever that
the user turns one on (`Host::turn`), in the window, with a hotkey or from a script:

- Where the app cannot draw on a light bar, one that has the setting `keys` and leaves it off gets it turned
  on. The card says so. Elsewhere the bar shows it, and the setting stays.
- In the window, it then shows for five seconds as with _Show for 5 seconds_. It has a second to find
  something to show; if there is nothing, such as no music, the app says that it shows by itself later.

Whether a plugin has been on is noted as `begun` in `plugins.json`, so what the user chooses afterwards is
never changed again:

- **Files from before that:** a plugin that is on or that has settings of its own has begun. One that is off
  without any may have been on at its defaults. That stays open (no `begun`), and turning it on counts as the
  first time: with stock firmware it never showed anything.
- **Backups** hold `begun` too, so a "no" counts on another computer as well. In one from before that,
  `keys: false` is taken for a no. Restoring never makes a plugin forget that it has begun.

### Its settings

An edit applies by itself a moment later. What something else changes meanwhile, such as a hotkey that turns
the plugin on for the first time, shows in the open card and is not undone by the next edit (`Draft.follow`).
Only an edit that is waiting, or was refused, goes before it.
Settings live in `plugins.json` beside `profiles.json`, by plugin id. Refused settings change
nothing, and the reason shows in the plugin's card, also when it is off. A file that cannot be read is
set aside as `plugins.json.broken`, as [profiles](profiles.md#loading-and-saving) are, and the tab says
so. A plugin that fails shows why there too, and is tried again after five seconds.

## Built-in plugins

### Signals

`signals` flashes the lights when a script asks for it:

```sh
rust-via --signal red          # flashes three times; #rrggbb works too
rust-via --signal orange stay  # flashes, then stays on until the next signal
rust-via --signal off
```

- The command leaves word in `~/.rust-via/signal.json` and ends; it needs neither the app nor a
  window. The plugin looks there five times a second. A signal sent while the app was not running is
  ignored after five seconds.
- Names: red, orange, yellow, green, cyan, blue, purple, pink and white. How often it flashes (1–20),
  and whether the keys flash too, can be set.
- The card can try it, and shows hooks that let Claude Code flash green when it is done and orange when
  it needs an answer.

### Microphone

`microphone` shows one colour while a program listens, and another while it listens but the microphone
is muted. A hotkey can [mute it](profiles.md#actions), or do so [while it is held](profiles.md#push-to-talk).

- **One look for all:** [automations about calls](profiles.md#automations) want to know the same, so
  `src-tauri/src/listening.rs` looks for both, once a second and more often while a program listens. It
  stops a few seconds after nobody has asked.
- **Windows:** a running recording session on any microphone (WASAPI). Windows' own notice can
  differ: some games and chat programs keep a session running without being listed there.
- **Linux:** `pactl` (package `pulseaudio-utils`) lists who records. Recordings of the computer's own
  sound, such as the music plugin's, do not count.

### Volume

`volume` shows how loud the computer is for a second and a half after that changes: the bar fills up,
the keys brighten, and another colour stands for mute. How loud it is to begin with is not news.

- **Windows:** the main output is asked ten times a second.
- **Linux:** `pactl subscribe` tells when something changed, and only then is `pactl` asked.

### Notifications

`notifications` flashes the lights when a program wants attention, and keeps them lit until its window
comes to the front, or for twelve hours at most. Programs can have colours of their own; the others share
one, or are left out. When several wait, the bar shows all their colours and the keys the newest.

- **Windows:** a program whose taskbar button flashes. Windows tells that to windows that ask for it, as
  taskbars do (`RegisterShellHookWindow`). Programs that only show a banner do not count.
- **Linux:** a program that asks the desktop to show a notification. The session bus lets others
  listen (`BecomeMonitor`); only the name of the program is read.
- What a notification says is never looked at, and nothing is stored but the colours.
- A program that keeps flashing is one notification; it flashes the lights again after ten quiet
  seconds.
- Names are compared loosely, because desktops call one program `Discord.exe`, `discord` or
  `com.discordapp.Discord`.

### Caps Lock

`caps-lock` lights the bar, all keys or, with the firmware extension, only the Caps Lock key while Caps
Lock is on. On Linux it reads the keyboard's own indicator light in `/sys/class/leds`.

### Keyboard language

`language` has a colour for each language you type in, for people who switch between several. It sits
low in the list, because it always has something to show. The card names the language in use and offers
to give it a colour; languages without one leave the lights alone.

- **Windows:** the keyboard language of the window that has the keys.
- **Linux:** the layout in use on X11 and on KDE Plasma. Other Wayland desktops do not tell, and the card
  says so.

### Focus timer

`timer` drains the bar while you work (1–180 minutes, usually 25), flashes, and drains it again while
you rest (0–60, usually 5), over and over. It begins when it is turned on, so a hotkey that toggles the
plugin starts and ends it. The keys can dim along, and the number row can show it too.

### Break reminder

`breaks` counts how long you have worked, not how late it is. After 50 minutes (10–180) without a real
rest, the lights slowly take on a colour. They go back once nobody has touched keyboard or mouse for 5
minutes (2–60), and meanwhile the bar shows how much of the rest is done.

- A pause of up to a minute counts as work, and a longer one neither as work nor as a rest until it is
  long enough. Watching a film counts as resting.
- A computer that sleeps rests as well. Nothing is stored.
- How long nothing was touched comes from the system, as for
  [lights out](architecture.md#lights). A desktop that does not tell gets no reminders, and the card says so.

### Progress

`progress` fills the bar with what is under way, once a second. Up to two things share it: tasks
from the left, then media. A task that cannot say how far it is shows as a moving light. The keys
can brighten along with the first, and the keys 1 to 0 can show the same as the bar.

| What                        | Windows                                                                                                               | Linux                                                                                                                |
| --------------------------- | --------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------- |
| Copies, downloads, installs | The progress on taskbar buttons, which the Windows 11 taskbar describes to screen readers (UI Automation)             | What programs announce to docks on the session bus (`com.canonical.Unity.LauncherEntry`), such as browsers and Files |
| Songs and films             | The system media controls (`GlobalSystemMediaTransportControlsSessionManager`), moved on by the time since the report | Players on the session bus (MPRIS)                                                                                   |

- Windows offers no function for reading another program's taskbar progress, so an update of the
  taskbar could break this. Windows 10's taskbar does not describe it; only media works there.
- A program that shows no progress on its taskbar button cannot be followed, nor can a live stream,
  which has no end. Paused media lets go of the bar.
- Titles and program names are shown in the Live lights tab and go nowhere else.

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

### Limits and music

**Claude and Codex limits** (`usage`): see [usage-monitor.md](usage-monitor.md).

**Music light** (`music`) reacts to what the computer plays, not to the microphone.

- **Sound:** WASAPI loopback on Windows; `parec` on Linux, which PulseAudio and PipeWire offer
  (package `pulseaudio-utils`). Nothing is recorded or stored.
- **Analysis:** 30 times a second, the latest sound is split into 8 bands from bass to treble. Each
  is measured against how loud the music has been lately, so quiet songs move the bar too.
- **Styles:** _Spectrum_ (bass left, treble right), _Pulse_ (the whole bar beats with the bass) and
  _Level_ (the bar fills with loudness). Sensitivity, smoothing and colours can be set.

It can light the keys with one colour as well. The bar of the NUT65 has a music mode of its own, which works
with any firmware and listens with the keyboard's microphone. Where the app cannot draw on the bar, the card
names the keys for it, from the keymap: Fn + Delete as the maker ships it. Windows and Mac have layers of their
own, and the keyboard does not tell which it is set to. So where they differ, the card says on which system the
keys work (`musicKeys` in `src/lib/device/light-bar.ts`).

### The screen light

`ambient` continues the bottom edge of a display on the bar, and can light the keys with the colour of the
whole screen or of that edge. Its settings are also for profiles that match the screen's colour, even while it is
off, so its card is open then as well. See [screen-colour.md](screen-colour.md).

## Adding a built-in plugin

1. Implement `Effect` in a new module of `src-tauri/src/plugins/`: a settings type with a `check`, an
   id, a name, a description, and `tick`, which returns what to show and when to ask again.
   `Builtin<E>` turns it into a `Plugin` and looks after loading, checking and storing settings.
2. List it in `plugins::all`. The place in the list is its rank
   until the user changes the order.
3. For simple settings, describe them in `fields`, and the UI makes a form, as for external plugins.
   Otherwise add an editor to `src/components/plugins/editors.ts`. Without either, the settings are
   edited as JSON. What is not right yet stays as it was typed, with the error, also while another tab is open or the
   window is closed, until it is right or _Put the last right ones back_ is clicked. It is forgotten when the app quits.

`tick` runs on the plugin's own thread, so it may wait a little. `rest` runs when the plugin is
turned off: by default the effect is dropped and starts afresh, which closes what it holds.
An effect that does nothing but light the keyboard, and has nothing to remember, sets `RESTS_IN_THE_DARK`:
then it also rests while [nobody can see it](architecture.md#nothing-to-see).

## Writing a plugin as a program

A plugin can be a program in any language, without rebuilding the app. The Live lights tab shows the
folder for them, `plugins` beside `profiles.json`. Each plugin has a folder of its own there with a
`plugin.json`, as in [examples/plugins/clock](../examples/plugins/clock):

```json
{
  "id": "clock",
  "name": "Clock",
  "description": "Shown under the name.",
  "command": ["python", "clock.py"],
  "settings": { "day": "#ffb429", "hours": 12 },
  "fields": [
    { "key": "day", "label": "Day colour", "type": "color" },
    { "key": "hours", "label": "Hours", "type": "number", "min": 12, "max": 24, "step": 12 }
  ]
}
```

- `id` may have `a-z`, `0-9` and `-`, and must not be another plugin's.
- The command runs in that folder, and a program found there comes first.
- `settings` are what the program gets to begin with.
- `fields` describe the settings, and the Live lights tab makes a form of them. Without `fields` they are
  edited as JSON.

| Type     | Also has                                    | Value               |
| -------- | ------------------------------------------- | ------------------- |
| `text`   |                                             | Text                |
| `switch` |                                             | `true` or `false`   |
| `color`  |                                             | Such as `"#ff8800"` |
| `number` | `min`, `max`, maybe `step` and `unit`       | A number            |
| `choice` | `choices`: a list of `{ "value", "label" }` | One of the values   |

The folder is looked at every two seconds: a new plugin shows up by itself, one whose `plugin.json`
changed starts anew with the user's settings, and one that was removed ends. The Live lights tab says what
is wrong with a plugin it cannot use.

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
| `marks`   | Colours of single keys, such as `{ "F1": "#ff0000" }`; needs the firmware extension   |
| `problem` | Something the user should know, shown in the plugin's card                            |

A picture stays until the next one. `{}` lets go of the lights. Colours are as a screen shows them;
the app converts them for the LEDs. Only the latest picture is drawn, at most about 30 a second.

External plugins are ordinary programs with the user's own rights. Only add ones you trust; nothing
runs until its plugin is turned on.
