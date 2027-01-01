# rust-via

A small desktop app that configures VIA keyboards and makes them follow the app you are using.
It is built for the Weikav NUT65 and works with other VIA keyboards once you load their VIA
definition. It is not affiliated with the VIA project.

- **Configure the keyboard:** keymap and layers, macros, lighting and a key tester. The app talks
  to the keyboard over USB. Keyboard configuration works offline.
- **Per-app profiles and hotkeys:** remap keys, play macros, open apps, move windows, set the volume
  and switch the lighting, depending on the app in front. One key can do three things: tapped, held
  and double-tapped. Any key can be a modifier: hold Caps Lock or Space and press another key, such as
  `CAPS+T`. Fast typing does not set it off. Hold a key to see all your hotkeys on a picture of the keyboard.
- **Text shortcuts:** type `,,mail` in any app and your address takes its place.
- **Routines:** a macro can do things as well as type: `{do open zoom}{800}{do window left}`. _Add action_
  writes it for you.
- **Automations:** things that happen without a key: at a time on the days you choose, when an app comes
  to the front, when the computer is locked or unlocked, or when the keyboard is plugged in. Pausing
  stops them.
- **Any key can do something on the computer:** click a key on any layer in the Keymap tab and pick an
  app, a macro, the volume or a lighting scene.
- **See your Fn layer:** hold Fn, and the screen shows what every key does there. Off until you turn it
  on, and which keys you press is never kept.
- **Lights that show something:** a program that wants your attention, the progress of a download or a
  film, Claude and Codex limits, temperatures, music, the volume, the edge of your screen, a focus
  timer, a live microphone, Caps Lock, your keyboard language, or a signal from any script. One click turns every light off, and they can go out by themselves while you are away.
- **True colours:** the Lighting tab works out what every LED shows with the firmware's own
  arithmetic, or reads it from the keyboard where the firmware allows that.
- **Made to grow:** new live lights are plugins, in any language, and new keyboards are small
  drivers.
- **A way back:** the app keeps dated copies of your setup, one before every reset or restore and one a
  day when something changed. Go back to one under Settings, _Restore points_. They stay on this
  computer.
- **No keyboard needed:** hotkeys, profiles, live lights and settings can be changed without one connected,
  and if a keyboard may not be opened, the app says why and what to do.
- **Typing statistics,** if you want them: a heatmap of your keys, and which ones fire twice. The app can
  ignore those second presses until you have cleaned or replaced the switch.
- **A profile for one website or project:** add words from the window's title, such as `chrome.exe` with
  `YouTube`. Titles are compared and forgotten.
- **Keys as you know them:** the keymap shows what each key writes in your computer's layout, and names the US
  key beside it.
- **Apps by their names:** choose _Word_ from a list instead of knowing that it is `WINWORD.EXE`. Press an app's key
  again for its next window; a single window is minimised.
- **Keyboard layouts:** switch to one with a key, or automatically for an app. Typed in the wrong one? Another key
  types the last word again in the right one: `ghbdtn` becomes `привет`. The word is kept in memory only.
- **Out of the way:** in a game or a remote desktop, let only that profile's hotkeys work, or have a key such as the
  Windows key do nothing.
- **Notices a reset:** when an update of the firmware has cleared your keymap, the app offers your latest copy, and
  writes only after a click.
- **Push to talk:** hold a key to talk, or to mute yourself for a cough. Automations can act when a call begins
  or ends, such as keeping the computer awake.
- **Volume of one app:** a hotkey can turn just the app in front up or down.
- **Changes the selected text:** a key turns it into upper, lower, title or sentence case, joins its lines, or
  pastes without formatting. Your clipboard is put back afterwards.
- **Writes any character on Linux too:** macros and text shortcuts can contain `é`, `→` or an emoji.
- **Share a profile:** export one to a file for somebody else. Importing one shows everything it would run,
  open or type before you agree, and its commands come in switched off.
- **Finds and checks hotkeys:** press a key to see what it does in every profile, or that it is free. The
  Hotkeys tab also points out hotkeys that can never work, or that hide something you may need.
- **Does everything work here?** Settings checks each part that the app relies on, and says what to do where one
  does not work.
- **Try them at once:** a box in the Hotkeys tab lets saved hotkeys work there, without leaving the window.
- **Says what it did:** after a hotkey, a few words on the screen say what came of it, such as _Volume 40%_,
  or why it failed.
- **Always ready:** the app lives in the tray and starts at login, so all of this keeps working with
  the window closed. Tabs mark edits you have not saved, and _Quit_ asks before it loses them.

## Install

Download the file for your system from the [Releases](../../releases) page.

| System                    | File                                                            |
| ------------------------- | --------------------------------------------------------------- |
| Windows 10 and 11         | `rust-via_<version>_x64-setup.exe`                              |
| Debian, Ubuntu, Mint      | `rust-via_<version>_amd64.deb`                                  |
| Fedora, openSUSE          | `rust-via-<version>-1.x86_64.rpm`                               |
| Other Linux distributions | `rust-via_<version>_amd64.AppImage` (needs the udev rule below) |

**Windows:** the installer is not code-signed yet, so SmartScreen may warn about it. Choose
_More info_, then _Run anyway_.

**Linux:** the deb and rpm packages install a udev rule that lets the logged-in user reach the
keyboard and `/dev/uinput`. Replug the keyboard after installing. `/dev/uinput` lets rust-via type
for you; note that any program of the logged-in user can then type, as with Steam's controller
support. With the AppImage, install the
rule yourself:

```sh
sudo cp udev/70-rust-via.rules /etc/udev/rules.d/
sudo udevadm control --reload-rules && sudo udevadm trigger
```

For another VIA keyboard, copy the rule's first two lines with its vendor and product id, as shown
by `lsusb`.

## Per-app profiles

Open the **Profiles** tab. The _Default_ profile, the one profile without apps, applies everywhere.
An app profile adds to it while its app is in front; each app belongs to one profile. Apps are matched by program name, such as `code.exe` or `firefox`, ignoring
case and `.exe`, so the same profile works on Windows and Linux.

Each key binding has a trigger, a way to press it, and an action. A trigger is a key or a shortcut such as
`Ctrl+Shift+F1` or `CAPS`. You can record it, or type QMK key names (with or without `KC_`) and the
modifiers `Ctrl`, `Shift`, `Alt` and `Win`. One ordinary key can join them: `CAPS+T`, `SPACE+J`. It acts when _pressed_, or only when _tapped_, _held_ or
_double-tapped_: Caps Lock can be Esc when tapped and Ctrl when held. The actions are:

| Action                             | Value                                                                                                                            | Example             |
| ---------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | ------------------- |
| Act as key                         | A key name                                                                                                                       | `ESC`               |
| Type macro                         | Text and keys, in the same syntax as keyboard macros                                                                             | `Hi{KC_ENT}`        |
| Run command                        | A command line (run by `cmd` on Windows, `sh` on Linux)                                                                          | `calc`              |
| Play computer macro                | One of the macros in the **Hotkeys** tab                                                                                         | `Greeting`          |
| Open or focus app                  | An app by its name, a program or a link: brings its window to the front, or starts it; pressed again, goes on to its next window | `Word`              |
| Set the volume                     | Louder, quieter, an exact value, or mute. Louder and quieter go on while the key is held                                         | `Louder by 5%`      |
| Set the screen brightness          | Brighter, darker or an exact value, for the display you work on                                                                  | `Darker by 10%`     |
| Switch sound output                | A device, or the next one. Calls keep theirs                                                                                     | `Headset`           |
| Switch the layout                  | One of your keyboard layouts, or the next one                                                                                    | `Greek`             |
| Lock, sleep, screen off            | One of them                                                                                                                      | `Lock the computer` |
| Move the window, or keep it on top | A half or quarter of the display, maximise, minimise, next display, above all others                                             | `Left half`         |
| Turn on or off                     | Every light, the microphone, staying awake, or a live light                                                                      | `All lights`        |
| Stay with a profile                | A profile to keep, whatever app is in front; press again to let go                                                               | `Games`             |
| Show a lighting scene              | A saved look, or the next one; press again to end it                                                                             | `Film night`        |
| Show my hotkeys                    | Shows them on the screen for as long as the key is held                                                                          |                     |
| Do nothing                         | Keeps the key from every app                                                                                                     |                     |

Macro syntax: plain text is typed, `{KC_ENT}` taps a key, `{KC_LCTL,KC_C}` presses a chord,
`{+KC_LSFT}` and `{-KC_LSFT}` hold and release a key, and `{250}` waits 250 ms. `{date}`, `{time}`
and `{clipboard}` type what they are at that moment.

The **Hotkeys** tab has the hotkeys of every profile, one line each; click one to change it. It offers a few
ready-made ones to start with, points out clashes, and has the _Computer macros_ that you can record and use in
several profiles. What is not finished yet is kept, and never stops you from saving the rest.

**Text shortcuts,** in the same tab, work while you type: `,,mail` turns into your address, or `,,now`
into the date and time. Begin them with a symbol, so that no normal word sets one off. To notice them,
the app remembers the last 32 characters in memory, and only while you have shortcuts.

**From a script:** `rust-via --do volume +5` does what a hotkey can, with
[every action](spec/profiles.md#actions-from-a-script) that does not follow a key.

**Lighting:** set the lighting up in the Lighting tab, then choose _Use current lighting_ in the
profile. A profile's lighting is applied without saving it to the keyboard. The keyboard's own
lighting comes back when you switch away, pause profiles or quit, and also after a crash or a pulled cable.

**Lighting scenes:** the Lighting tab saves a look under a name, such as _Film night_. A hotkey then
shows it in any app, until you press it again.

**Screen colour:** tick _Match the screen's colour_ in a profile, and the keyboard's colour follows
what is on screen while that profile is in use. Tick it in the Default profile to have it everywhere.
How it follows is set once, for the keys and the light bar, in the **Live lights** tab under _Screen light_: which
display, whether colourful areas count most (_Vivid_) or the whole screen evenly (_Average_), how often it updates,
how smoothly it changes, a saturation boost, and whether the keys are as bright as the screen. Nothing is
saved to the keyboard.

Profiles rest while the rust-via window is in front: keys pass unchanged and the keyboard shows its
own lighting, so you can record keys and change lighting safely. Pause profiles from the tray menu
or the Profiles tab. Problems, such as missing access to the keyboard, show in the Profiles tab. To ask
for help, copy a problem report under Settings, _Does everything work here?_: it leaves out whatever you typed or named.
Profiles are stored in `profiles.json`:

- **Windows:** `%APPDATA%\io.github.rustvia\`
- **Linux:** `~/.config/io.github.rustvia/`

**Lights out:** the card in the Lighting tab turns the lights off while the computer is locked, its
screen is off or nobody uses it, and dims them at night.

**Backup:** _Settings → Backup_ saves the keyboard together with your profiles, hotkeys and live
lights. Before restoring, it lists the programs that the hotkeys in the file can start.

**Limits**

- **Windows:** bindings apply to every keyboard, because the system's keyboard hook cannot tell
  keyboards apart. Apps running as administrator only see changed keys if rust-via also runs as
  administrator.
- **Linux:** bindings apply to the VIA keyboard only. Macros type
  text as a US layout would.
- **Wayland:** which app is in front is known on KDE Plasma, Sway, Hyprland and others like them. GNOME
  needs the extension "Focused Window D-Bus"; without it only the Default profile applies. Moving
  windows and keeping one on top work on X11 and KDE; elsewhere hotkeys can only maximise and minimise.
- **Screen brightness:** laptops, and monitors that take it over their cable, if that is turned on in their menu. On
  Linux, monitors need KDE Plasma 6.2 or later.
- **Keys:** Pause, LNG1 and LNG2 cannot be bound yet.
- **Screen colour:** the whole keyboard shows one colour. On Wayland
  your desktop asks once which screen to share, and it needs GStreamer (`gstreamer1.0-tools` and
  `gstreamer1.0-pipewire`). Some protected
  video and exclusive full-screen games show as black to other apps, so the colour holds instead.

## The NUT65 light bar

Connect by USB and open **Lighting → Light bar**.

- Choose **Keys and bar → Splash** and type to try a shared effect. This also changes the key
  backlight. Choose **Separate lighting** to return to the keyboard's own bar animation.
- For independent control on stock firmware, check **Shortcuts**. Usually **Fn + Backspace**
  cycles the bar modes and **Fn + Delete** starts music mode. Press **Fn + Backspace** to leave
  music mode. **Assign a shortcut** lets you put either action on a different key.
- The demo and keyboards with the [optional firmware extension](firmware/nut65/README.md)
  also offer **Bar mode**, five brightness levels and a **Music mode** switch, which uses the
  keyboard's own microphone. The app never
  installs firmware. Hardware behaviour may vary by firmware revision.

## Live lights

Open the **Live lights** tab and turn on what you like. The first time, a light shows at once: on the light bar where
the app can draw on it, and on the keys otherwise. When several are on, the first one in the list
with something to show gets the lights. The arrows change the order.

- **Signals:** any script flashes the lights with `rust-via --signal red`: when a build is done, say.
  Add `stay` to leave the light on, and use `--signal off` to end it. The card has buttons to try it,
  and ready-made hooks that make Claude Code flash when it is done or needs you.
- **Microphone:** the lights turn red while a program listens to your microphone, and orange while it
  is muted. Some games and chat programs keep listening all the time.
- **Notifications:** the lights flash when a program wants your attention, in a colour you choose for
  it, and stay lit until you look at it. On Windows that is a program whose taskbar button flashes; on
  Linux, one that shows a notification. What it says is never read.
- **Volume, Caps Lock, Keyboard language:** the lights show the volume while it changes, that Caps Lock is
  on, or which language you type in.
- **Focus timer:** the bar drains over 25 minutes of work, then over 5 minutes of rest.
- **Break reminder:** the lights slowly change colour after 50 minutes of work, until you have really
  rested for five.
- **Progress:** the bar fills up with a file copy, a download, an installation, a song or a film.
  Two at once share it. On Windows this needs Windows 11.
- **Claude and Codex limits:** how much of your limits is used, Claude on the left and Codex on the
  right, or the progress of a task. Codex uses the signed-in Codex CLI on PATH, which may contact
  OpenAI. For Claude Code, expand **Connect Claude Code and Codex** and add the settings it shows.
  See the [setup guide](spec/usage-monitor.md).
- **Music light:** the lights move with what the computer plays. The light bar also has a music mode of its own,
  which listens with the keyboard's microphone: usually **Fn + Delete**. On Linux this needs `parec`, from the
  package `pulseaudio-utils`.
- **System monitor:** the lights change from a cool to a hot colour with the temperature, or the
  load, of your processor and graphics card. You choose both colours and temperatures.
- **Screen light:** the bar continues the bottom edge of your screen, and the keys can take on its colour.

**Processor temperature on Windows:** Windows does not hand it out. Most PCs need the free
[LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor) running as
administrator, with _Options > Remote Web Server > Run_ turned on. The graphics card's temperature
and all loads work without it.

Drawing on the light bar needs the [firmware extension](firmware/nut65/README.md), because the
keyboard's own firmware keeps the bar to itself. The app never installs firmware. Without it, all
of them except the limits can still colour the keys: tick **Light the keys too**. The extension also
lets the app light single keys: only those with hotkeys, or the number row as a gauge.

**RGB off** in the header, in the tray menu or on a hotkey turns every light off, and back on as it
was. Nothing is saved on the keyboard.

To add a live light of your own, a plugin, put its folder where the tab says; it shows up by itself. To write one, see [spec/plugins.md](spec/plugins.md) and the
[example](examples/plugins/clock).

## Development

Everything builds and runs in Docker; nothing else needs installing. [AGENTS.md](AGENTS.md) has the
project's rules and conventions, and [spec/](spec/README.md) describes what is implemented and how.

```sh
docker compose run --rm check     # all checks: lint, types, UI tests, build, Rust lints and tests
docker compose run --rm e2e       # end-to-end UI tests in Chromium
docker compose up ui              # the UI with a demo keyboard at http://localhost:5173
docker compose run --rm dev bash  # a shell with Node and Rust
```

Rust code is linted for both Linux and Windows inside the container. The installers are built by
the Release workflow on GitHub.

| Path                                 | What                                                             |
| ------------------------------------ | ---------------------------------------------------------------- |
| `src/`                               | The UI: Svelte 5 and TypeScript                                  |
| `src-tauri/src/device/`              | VIA over raw HID, plugging in and out, and drivers for keyboards |
| `src-tauri/src/profiles.rs`          | The profiles file and its checks                                 |
| `src-tauri/src/engine.rs`            | What happens to each key press                                   |
| `src-tauri/src/keys.rs`, `macros.rs` | Key names and the macro syntax                                   |
| `src-tauri/src/lighting/`            | Who gets the lights, and putting the original back               |
| `src-tauri/src/plugins/`             | Plugins, built in and external                                   |
| `src-tauri/src/background.rs`        | Follows the app in front                                         |
| `src-tauri/src/platform/`            | Windows and Linux: keys, windows, the screen, sound, sensors     |

## Releasing

Set the version in `package.json`, then push a matching tag, such as `v0.1.0`. The Release workflow
builds the installers and attaches them to a draft release for you to review and publish.
