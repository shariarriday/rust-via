# Configurator

The configurator UI edits what lives on the keyboard: keymap, keyboard macros, lighting and layout
options. Changes take effect at once and need no "flash" step. Everything is driven by the
keyboard's VIA definition, so another VIA keyboard needs only its definition. Code is in
`src/components/` and `src/lib/`.

## Connecting

- **Automatic:** the desktop app connects as soon as a VIA keyboard is plugged in, and follows it
  being unplugged and plugged back in.
- **Without a keyboard,** the desktop app still shows its tabs: _Hotkeys_, _Profiles_, _Live lights_ and
  _Settings_ work as usual, except for what needs a keyboard, which says so. The first tab, _Connect_,
  holds the connect screen in the place of the tabs that edit the keyboard. A tab in use stays in use
  when the keyboard comes and goes; one that needs the keyboard is back when the keyboard is.
- **Waiting:** with no keyboard the connect screen says it is waiting, and suggests using the USB
  cable, since VIA does not work over Bluetooth or 2.4 GHz.
- **No access:** when a VIA keyboard is plugged in but cannot be opened, the connect screen shows the
  system's own reason and what to do: on Linux the udev rule for this keyboard, ready to copy, and where
  it goes; on Windows, to close the program that may be using it. The app connects as soon as it can.
- **Definitions:** a known keyboard uses its built-in definition. For an unknown one the screen asks
  for its VIA definition JSON. It says where to find one, on the maker's download page or in
  [VIA's collection](https://github.com/the-via/keyboards/tree/master/v3), which a button opens in the browser, and
  shows the vendor and product id to look for, ready to copy. Once added there or in the last card of Settings, the definition is kept in local storage.
  One for another keyboard is refused on the connect screen, and not kept.
- **Demo:** a simulated NUT65-like keyboard lets anyone try every tab without hardware. In a plain
  browser, where there is no Rust core, only the demo works.
- **Header:** shows the keyboard, and has buttons to turn every light off or back on (_RGB off_, also
  for a keyboard without a definition), to
  blink its lighting (VIA device indication) and to disconnect. With several keyboards plugged in, a
  menu there switches between them; the choice is remembered.

### First start

Closing the window does not quit the desktop app, and release builds start at login by themselves. A card at
the top says so, with the switch for it and how to quit, until _Got it_ is clicked. That is remembered in
local storage, so whoever used the app before there was this card sees it once, too.

### After a firmware update

QMK puts its default keymap back and clears the macros and layout options when the firmware's build date is another
one than before, as after an update. The lighting stays. Nothing tells the user or the app. So when a keyboard
connects in the desktop app, its keymap and macros are compared with the latest
[restore point](#settings) that has them (`src/lib/backup/reset.ts`, `src/lib/state/lost-keys.svelte.ts`). A card then
asks _Was your keymap reset?_ and says what the copy has that the keyboard no longer has.

- **It looks reset when** no macros are left, more than half of the keys that the user had changed are what they
  were before that, and either there were macros or at least three keys went back. Two keys may as well have been
  changed with another program.
- **What the keys were before** the user changed them is known for sure after _Reset keymap_ or _Factory reset_
  in the app, and for the NUT65 from the maker's source, except for keys with the maker's own keycodes.
  Otherwise it is taken to be what the app saw first. Where the user had set up the keyboard before that, only
  the loss of the macros tells.
- **What would come back** is listed by layer. The macros are only named, as they may hold passwords.
- **_Put it back_** writes what the user had changed, one key at a time, the macros if there are none now, and the
  layout options. Keys that had the firmware's own keycode are left out where that is known for sure, since new
  firmware may have another one there. A restore point of the present keeps the way back, and the keys and
  macros can be undone. The lighting is not touched. Nothing is ever written without the click.
- **Cut off** by a cable, sleep, quitting or an error, it is not over: the app remembers from before the first write
  that it has begun. The card comes back, says so, and has the keys that are still missing. Macros that were
  being written [finish by themselves](#keyboard-macros). If the app does not know any more what was being written,
  or nothing of it is there yet, they count as missing while they are marked so, as the firmware then plays none.
  Restoring by hand from Settings only says that it failed, and has to be done again.
- **_Keep it as it is_** ends the question, and that copy is not offered again. Until one of them is clicked, the card
  comes back with the keyboard, and the copy is kept, however many newer ones there are. It goes away when
  everything is back by hand.
- **When the copies cannot be read,** nothing counts as seen. They are looked at again with the next change of a key,
  or when the keyboard connects again.
- **Once for each reset:** the web view's local storage has, for each model, a fingerprint of the keys and macros as
  the app last saw them, so a keyboard that is as it was, or as it was kept, raises no question.
- **A reset in the app** is expected, also when the keyboard goes away for it. Copies from before it are not offered.
- **How sure it is:** the app cannot see that a reset happened. A copy may be up to a day older than the last edits,
  and the card has its date. Without a copy, or the first time the app sees a keyboard, it says nothing.
- **Another keyboard of the same model** looks the same. The app says nothing about a model any more once it has seen
  two at once, an earlier serial number again, or the old keymap again after _Keep it as it is_. Many keyboards have no
  serial number, and then a second one that is plugged in for the first time does raise the question. The card says so.
- **A new serial number** is another keyboard, or an update that changed it. Nobody can tell, so nothing is offered that
  time, even if the update did reset the keymap: the restore points still have it. From then on the app
  goes by what it sees and the copies it makes with that number.

## Tabs

### Keymap

- **Layout:** the keyboard is drawn from the definition's KLE layout, in the selected layout
  option. The layer selector switches between layers, and says what the maker made each one for
  where the app knows it, such as _Mac Fn_ on the NUT65.
- **Legends** are what the keys write in [your layout](#legends).
- **Assigning a key:** select a key, then choose a keycode in one of these ways:
  - **picker:** categories with search: basic, media and mouse, layers, lighting, macros,
    special, extended and the keyboard's own custom keycodes;
  - **builder:** modifier plus key, mod-tap, layer-tap, one-shot modifier, and layer with
    modifiers;
  - **any keycode:** type an expression such as `LCTL(KC_C)` or `LT(1,KC_SPC)`. Errors are
    explained as you type;
  - **press to assign:** press a key on the computer's keyboard.
- **Do something on the computer** (desktop app only, and not in the demo) lets the selected key, on any layer, open an
  app, play a macro, change the volume or do anything else a [hotkey](profiles.md#actions) can. A
  keyboard cannot do that by itself, so the key sends one of F13 to F24, and the app has a hotkey for
  it in the profile for every app.
  - The app picks the first of the twelve that is on no layer, not even with a modifier, in none of the
    keyboard's macros, and in no hotkey of any profile, saved or not, not even held for another key.
  - Both are saved at once, the hotkey first: when the core refuses it, nothing changes on the
    keyboard. When the keyboard refuses the key or was unplugged, a new hotkey is taken away again.
  - Such a key shows what it does instead of "F13". Undo puts the old key back and leaves the hotkey, which is a step
    to undo [in the Hotkeys tab](profiles.md#saving-and-undoing).
  - These keys do nothing while the app is not running, while profiles are paused, while the app's own window is in
    front, or in a profile where [only its own hotkeys](profiles.md#only-this-profiles-hotkeys) work. The card
    names those.
  - When all twelve are taken the tab says so. One is free again once it is off its key and its hotkey
    is removed in the Hotkeys tab.
  - A key that is tapped, held or double-tapped for different things is changed in the Hotkeys tab.
- **Undo and redo:** the last 100 changes of keys and [keyboard macros](#keyboard-macros), with buttons or
  Ctrl+Z and Ctrl+Y. A reset, a restored backup or another keyboard starts afresh.
- **Swap:** select a key, choose _Swap_, then click the key it should trade places with.
- **Copy layer to…** makes another layer the same as this one, and shows it. It is one step to undo.
- **Print…** prints the keyboard once for each layer that has anything on a key that is drawn, with the layer's name
  and what the tab shows on the keys, and nothing else of the app.
  - It is black on white, also in dark mode, and made of lines, so nothing is lost without colours and background
    graphics.
  - Keys are 16 mm apart on a page on its side, or less where the keyboard would not fit on A4 or Letter. On an upright
    page the web view scales it all down to fit. No keyboard is cut in two (`break-inside`).
  - Paper has no tooltips, so hotkeys whose name is too long for their key are listed in full under their layer. Such a
    key then has its own name as well, such as `F13`. What is too long is found by laying out the page just before it is
    printed.
  - The page (`PrintLayers.svelte`) stands beside the app in the document, and only shows in print. `window.print()`
    opens the preview of WebView2 or the dialog of WebKitGTK, which can also save a PDF or leave out pages. The app
    itself writes nothing.
- **Encoding:** QMK keycodes are encoded for the keyboard's protocol: the legacy layout below
  protocol 12, the QMK 0.19 layout from 12. Unknown values are shown in hex and kept as they are.

#### Legends

A keyboard sends the same code for `Z` on a US keyboard and `Y` on a German one: the computer's layout decides
what is written. In the desktop app the keys show that, wherever they are drawn: in the keymap, the picker, the
key tester, the lighting preview and the overlay.

- **What shows:** what the key writes by itself, and above it with Shift. A letter shows once, as a capital.
  A key that puts an accent on the next letter shows that accent. AltGr is left out, and so is the keypad.
- **The US key** is in the key's details, such as _KC_Y: Z (Y on a US keyboard)_, so that guides written for US names
  still help. The search in the picker finds a key by what is on it here and there, with and without Shift.
- **Only what is drawn** changes. Keycodes, what is written to the keyboard, and the names of keys in hotkeys
  and files stay as they are.
- **Which layout:** the one in use when the window gets the focus, or when the overlay appears.
  - Windows is asked what each key writes in the window that has the keys (`ToUnicodeEx`), without disturbing an accent
    that waits for its letter. Windows before 10 (1607) cannot do that.
  - X11 tells through XKB.
  - Wayland tells only the window that has the keys, not this app's core. There, and in the browser, the keys
    are those of a US keyboard. The Settings tab says so.
- **The switch** in the Settings tab brings the US legends back. It is remembered in local storage.

#### Keymap check

A folded list under the keyboard points at likely mistakes. It only advises, since any of them may be
meant; choosing one shows the key or the layer. It looks for (`src/lib/keycodes/check.ts`):

- **no way back:** a key that stays on a layer (`TO`, `TG`, `TT`, `DF`, `PDF`) when no key there, or on
  a layer reached from there, leads away again. Empty layers and base layers do not count;
- **lost layers:** a layer that has keys, but that no key leads to from a base layer;
- **missing keys:** a base layer without Enter or Backspace;
- **empty macros:** a key that plays a macro of the keyboard with nothing in it.

Base layers are those the keyboard goes to by itself. That is layer 0, unless `KeyboardModel` knows
better: [the NUT65 has two](via-protocol.md#layers).

#### Keyboard macros

The keyboard keeps these and types them by itself, also on other computers and without the app. Computer macros, in the
[Hotkeys tab](profiles.md#hotkeys-tab), are others: the desktop app plays them on this computer while it runs. They use
the same syntax, allow longer waits, and can do what hotkeys do. One sentence in each place tells them apart. The code is
in `src/lib/macros/`, `src/lib/state/macro-memory.svelte.ts` and `src/components/keymap/KeyboardMacros.svelte`.

- **Folded** under the picker until somebody needs them, or there is something to see: a macro that is not saved, or
  a write that was cut off. Firmware without macros has no such part.
- **A line for each** that there is says in words what it does, such as _Type “Hello”, press Enter_, and which keys play
  it. Empty ones take no room. _New macro_ takes the first empty one that is on no key.
- **From a key to its macro:** a selected key that plays one has a button for it, _Edit macro M0_, or _Write_ for an
  empty one. The key stays selected when a macro is picked for it, so that this is at hand; any other pick goes on to
  the next key. **From a macro to its keys:** a button for each shows the key on its layer and gives it the focus.
- **Syntax:**
  - `Hello` types ASCII text; `\{` types a literal brace;
  - `{KC_ENT}` taps a key, and `{KC_LCTL,KC_C}` presses a chord;
  - `{+KC_LSFT}` and `{-KC_LSFT}` hold and release a key;
  - `{250}` waits, up to 9999 ms, on protocol 11 and later.

  _Insert key_ and _Insert 100 ms delay_ put these where the cursor is.

- **They save themselves** when the entry is left, as [hotkeys](profiles.md#saving-and-undoing) do and by the same
  `occasions`, also when the window is closed or the app quits. Never while somebody types and never when nothing
  has changed, as the memory of the keyboard wears: see [how they are written](via-protocol.md#macro-memory). The line
  below says what is saved, and how much of the memory is in use.
- **Undo and redo** are those of the keymap. Each entry that was left is a step, and so is a deletion, which asks nothing
  and offers _Undo_. What is undone is saved, too, and this part unfolds to show it.
- **What cannot be saved** stays on its line with the reason: wrong syntax, a key the keyboard does not have, or too long
  for the memory. It is not written, and the line says what the keyboard goes on with. The others are saved. One that
  was too long is saved as soon as there is room for it.
- **Screen readers** hear what is not saved when an entry is left (`role="status"`), and nothing of what is.
- **Codes the app cannot read,** which another program may have put into a macro, are not in its text. The form says so
  before it is changed: they are gone then, until that is undone, and backups do not have them.
- **When the keyboard does not take them,** the app tries once more, then says why, here and in a message, with
  _Try again_. Leaving any entry tries again, too.
- **Another program** may change macros while the app runs. They are read again before each write, and only those that
  were edited here are replaced, whatever else is edited meanwhile. A restored backup replaces all of them.
- **Unplugged while they are written,** the next connection finds out (`MacroMemory.open`):
  - The app [remembers](#what-is-kept-of-a-write) what it is writing, until it has come to its end. A keyboard that is
    marked as half written, with nothing in its memory but bytes from before and after, is that one. The app finishes the
    write by itself and says so, also after a restart.
  - Marked, and with nothing else in it: VIA leaves any keyboard like that between clearing it and writing. The app asks,
    and if it was writing to one like this, _Write them again_ does that.
  - Marked, but by another program or on another computer: the keyboard plays none, and the app says so. Nobody knows what
    is missing, so it asks the user to look them through. _They are right_ or a change to one takes the mark away. Until
    then nothing takes them for the truth: backups and restore points leave them out, and a backup says so.
  - Not marked yet: nothing of the write is there, and it could be another keyboard of the same model. What was typed is
    back on its line, and is saved with a click or when it is edited.
- **Unplugged while somebody types,** the text is kept for that keyboard until the app quits, and is back with it as above.
  No other keyboard gets it. The demo's macros are never kept.
- **Quitting** asks only when something would be lost: a macro that cannot be saved, or that waits for its keyboard.

##### What is kept of a write

Macros may hold passwords. While they are on their way to the keyboard, the web view's local storage
(`rust-via.macros`) has, unencrypted and only on this computer:

- **the bytes that change,** as they were and as they are to be. Macros behind one that gets longer or shorter move, so
  theirs are among them;
- **of everything else a checksum,** to know the keyboard by; and its vendor and product id, and the time.

That is usually for less than a second. It is gone once the keyboard has the macros, or something else is written in
their place. After a cut it stays until that keyboard is back, but for three days at most: it is deleted then the next time
the app starts, a keyboard connects or macros are written. There are never more than four.

#### Layers on the screen

Desktop app only, off until turned on, for each model of keyboard. While a layer key is held, the
[overlay](profiles.md#layers) shows what every key does there. The card sets:

- **Shows after:** how long the key is held first, 250 ms to begin with, so that quick use of Fn does
  not flash;
- **Base layer:** the layer that is typed on while no layer key is held. A keyboard that was switched to
  Mac uses another one, and VIA does not tell which.

The card says so when the firmware does not tell which keys are down. The app finds that out only once
another window is in front.

### Lighting

- **Controls** come from the definition's custom menus: sliders, dropdowns, colour pickers and
  toggles. `showIf` conditions hide controls that do not apply; they go through a small safe
  evaluator, never `eval`.
- **Preview:** the colours the keyboard shows now, key by key and along the light bar. A line above it
  says how the app knows:
  - _Live from the keyboard:_ read from the LEDs, several times a second, where the
    [firmware](via-protocol.md#reading-the-leds) allows it.
  - _Calculated like the firmware does:_ the UI runs the same arithmetic as QMK's effects
    (`src/lib/lighting/qmk`), with this keyboard's LED positions and brightness limit, on the
    keyboard's own clock (VIA's uptime). It should move in step with the keyboard; that is not yet
    checked on hardware.
  - _At rest:_ effects that react to typing show how they look between key presses.
  - _Approximate:_ six effects are random on the keyboard, so no calculation can match them.
  - _Lights off._

  Settings changed with the keyboard's own keys show within about a second. LEDs look brighter than
  the same value on a screen, so the preview converts between the two. What a plugin draws on the
  bar shows as well.

- **Applying and saving:** a change is sent at once. Rapid changes, such as dragging a slider, are
  coalesced, and the channel is saved to EEPROM about 600 ms after the last change, or at once when the
  window loses the focus. Only the user's own lighting is ever saved, whatever else shows: see
  [architecture.md](architecture.md#saving).
- **NUT65 light bar** shows shared matrix effects and the current shortcuts on the selected
  layer. Assigning a shortcut shows which mapping it will replace and writes one key on confirmation.
  The demo and [compatible firmware](via-protocol.md#the-light-bar) also expose the bar's own mode,
  brightness and microphone input. On stock firmware the preview leaves the separate bar blank and
  says so, because the app cannot read its state. The card leads to the _Live lights_.
- **Lighting scenes** (desktop app only): saves the look of the keyboard under a name, at once. See
  [profiles.md](profiles.md#lighting-scenes).
- **Lights out:** off while the computer is locked, its screen is off or nobody uses it, and dimmer
  between two times of day. See [architecture.md](architecture.md#lights).
- **RGB off:** while every light is off, the controls are locked, since nobody would see an edit. Profiles cannot
  take the current lighting then: it would be "off".

### Live lights

Lights that show something: signals, a focus timer, progress, limits, music, temperatures, the colours of the
screen and more. All are plugins, and programs of your own can be: see [plugins.md](plugins.md). "Plugin" is
the word for those only. One that is off takes one line, with its switch. One that is on says what it does
now, and has its settings, which apply by themselves, and any problem it has. Arrows move it past the others
that are on: the first with something to show gets the lights.

- **Screen readers:** the switch says that it unfolds the settings (`aria-expanded`, `aria-controls`), which are
  a group with the name of the light. That it lights the keys the first time is read out. _Use these settings for
  them too_ gives way to a sentence that says what came of it, and the focus goes there.
- **Narrow windows:** what a light does wraps, and is never cut off.

### Hotkeys and Profiles

Only in the desktop app. See [profiles.md](profiles.md#hotkeys-tab).

### Key tester

- **Physical keys:** reads the keyboard's switch matrix about every 25 ms, and highlights keys
  that are down and keys that have been pressed. _Reset_ clears the history.
- **During a test the keys do nothing else** in this window, so Tab, Enter, Alt, Esc and the F-keys can be tested,
  too: none of them presses _Reset_ or leads out of the tab. A test begins with a click on the tab, or with _Start
  testing_ for whoever gets there with the arrow keys. It ends with _Stop testing_, with another tab, with Esc pressed
  twice in a row, when no key went down for 30 seconds, and when the window is closed. The page names the last three, so
  nobody without a mouse is trapped when Esc is broken. A key that is stuck does not count as going down again. Alt+F4,
  [Ctrl with plus, minus or 0](#settings) and a question that is open still get their keys, and what the system keeps to
  itself, such as the Windows key, is out of reach.
- **Unmapped positions:** matrix positions not drawn in the layout are listed, so a stuck or
  hidden switch is still visible.
- **Demo:** the computer's keyboard drives the simulated one.
- **Typing statistics** (desktop app only, off until turned on): how often each key was pressed, as a
  heatmap on the first layer, and keys that fire twice for one press. A press counts as a second one
  when it comes within 25 ms of letting go, which no finger does; keys with three or more are listed.
  - Only counts per key are kept, in `typing.json`: never the order, the time or the text. _Forget
    them_ clears the counts.
  - On Windows every keyboard counts, because the hook cannot tell them apart. On Linux only the VIA
    keyboard does, and without hotkeys it is only read along with, not taken over.

- **Ignore the second press** keeps those double presses from the apps, with or without counting. It
  works while profiles are not paused. On Linux this takes the keyboard over, as hotkeys do.

### Settings

What people come for goes first, so that nobody has to scroll past USB ids to find it:

- **App** (desktop app only): the version and
  - **_Start at login_,** which is the same as in the tray;
  - **_Say on the screen what a hotkey did_,** the switch for [labels](profiles.md#labels), which the Hotkeys tab has, too;
  - **whether keys are drawn** with the [computer's layout](#legends);
  - **how large everything is drawn,** from 50% to 200% in steps, and how to change that: with Ctrl and plus, minus or 0,
    also on the number pad, as in a browser. It is remembered on this computer. Whoever records a shortcut gets these
    keys as keys;
  - **_Quit_,** which asks first when the last edits of hotkeys and profiles, or of [keyboard macros](#keyboard-macros),
    [could not be saved](profiles.md#saving-and-undoing). Changes still on their way to the keyboard are written before.
- **Backup:** exports a JSON file and restores it. The file holds:
  - layers as QMK keycode names, so it moves between firmware versions;
  - keyboard macros as text;
  - layout options;
  - custom menu values;
  - in the desktop app, also `desktop`: the profiles with their hotkeys, automations, computer macros, text shortcuts and scenes, the plugins with
    their settings and order, and the lights-out settings.

  A single profile can be [exported by itself](profiles.md#sharing-a-profile).

  The core fields match VIA's own saved layouts. A restore reports, rather than skips silently,
  keys or macros it could not apply, and plugins that are not installed here. Because hotkeys can start
  programs, the question before a restore names every program the file could start, also from
  automations and from actions in macros. It also says how many automations are on, since they act by
  themselves, and what they type cannot be told from starting a program.

  Without a keyboard, a backup holds the `desktop` part alone. A file with both parts restores only that
  part when no keyboard, or another model, is connected, and the question says so. Files that do not fit
  or are damaged are refused before anything is asked or changed.

  While _RGB off_ is on, backups, restore points and the factory reset are locked: the keyboard tells
  "off" as its lighting then. When a profile or a plugin shows instead of the keyboard's own lighting, as
  can happen on desktops that do not tell which window is in front, the lighting is left out of the
  backup, and the app says so. So are keyboard macros that are [half written](#keyboard-macros).

- **Restore points** (desktop app only), in the same card: dated copies of the setup, to go back to after a mistake.
  - One is kept before a keymap reset, a factory reset and any restore, and once a day when something
    changed. If none can be kept, the app asks before going on without. Edits that save themselves make no more
    copies than that, and the one before a restore has the last of them.
  - The last 20 are kept, the one that is being restored, and any that a
    [question about a reset](#after-a-firmware-update) is still open for. A copy that adds nothing to the last one is
    not kept.
  - The keymap and the keyboard macros are read from the keyboard for each, as another program may have changed them.
    The NUT65 light bar's own mode and brightness are not in them, nor in backups.
  - Each holds what a backup file holds, and goes back the same way, with the same question. Without a
    keyboard, or with the demo's, it holds this computer's part only.
  - The daily copy waits until the keyboard shows its own lighting, which it does while this window is
    in front. After half an hour it does without, for desktops that do not tell which window is in front.
    A copy before a reset does not wait, and the question says when the lighting is left out.
  - They stay on this computer, in [`history`](packaging.md#files-on-the-users-machine), and contain
    your text shortcuts as you wrote them. The files are backup files: _Restore backup_ reads them, too.

- **Does everything work here?** (desktop app only): see [below](#does-everything-work-here).
- **This keyboard,** folded away, as few need it often:
  - **Details:** name, USB device, vendor and product id, VIA protocol, firmware version, and where its definition
    is from.
  - **Layout options:** for keyboards with physical variants, written to the keyboard.
  - **VIA definitions:** add a VIA definition JSON, for a new keyboard or a firmware variant,
    or remove one you added. Built-in definitions cannot be removed. A keyboard that waits for the one
    added is connected at once.
  - **Resets:** _Reset keymap_, which restores the firmware's default keymap, and _Factory
    reset_, VIA's EEPROM reset. Both ask first.

  Without a keyboard it is called _Keyboards_ and has the definitions only.

### Does everything work here?

A card in _Settings_, only in the desktop app, for when a hotkey does nothing (`src-tauri/src/check.rs`,
`src/components/settings/CheckCard.svelte`). _Check everything_ lists each part the app relies on, in one of
these states:

- **Works,** and what shows that it does.
- **Does not work,** why, and what to do.
- **Not checked:** what to do to find out. Nothing is ever said to work on a guess, so what only a real key
  press can show waits for one, and the line then turns into _Works_ by itself.
- **Not used:** nothing in the user's setup needs it. When it could not work either, it says so quietly.

| Part              | Works when                                                                                                                                                                                                                                                                                                                                       |
| ----------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Keyboard          | It answers with its VIA protocol version                                                                                                                                                                                                                                                                                                         |
| Key presses       | One has arrived since the user asked, or in the second before, as Space or Enter may have pressed the button: on Windows from any keyboard, on Linux from the VIA keyboard. Hotkeys, typing statistics and holding back double presses need them. On Windows it also says how often the [hook seems to have been dropped](profiles.md#platforms) |
| Typing for you    | The system took the last keys the app pressed. Before the first ones it is not checked                                                                                                                                                                                                                                                           |
| App in front      | The desktop tells which app it is                                                                                                                                                                                                                                                                                                                |
| Titles of windows | One was told. Not used unless a profile asks for words in a title                                                                                                                                                                                                                                                                                |
| Keyboard layout   | The system tells which one is in use                                                                                                                                                                                                                                                                                                             |
| Sound volume      | There is a sound device, and its volume can be read                                                                                                                                                                                                                                                                                              |
| Screen brightness | The display that this window is on tells how bright it is. It is only asked                                                                                                                                                                                                                                                                      |
| Microphone        | There is one, and whether it is muted can be read                                                                                                                                                                                                                                                                                                |
| Clipboard         | It can be opened. What is in it is not read                                                                                                                                                                                                                                                                                                      |
| Lights            | The keyboard answers when asked how it is lit, and took what it was sent last                                                                                                                                                                                                                                                                    |
| Light bar         | The firmware has the [extension](via-protocol.md#the-light-bar) for drawing on it                                                                                                                                                                                                                                                                |
| Temperatures      | The processor's can be read; otherwise it says what that takes                                                                                                                                                                                                                                                                                   |
| Live lights       | None that is on has a problem. Not checked while one rests, because everything is paused or the lights are out                                                                                                                                                                                                                                   |
| Settings folder   | A file can be written there; it is removed at once                                                                                                                                                                                                                                                                                               |
| Start at login    | It is on                                                                                                                                                                                                                                                                                                                                         |

- **Looking is harmless.** Nothing is played, muted, pressed, copied, opened or sent to the keyboard except
  questions.
- **When:** as the user asks, and never by itself. While the list is open it is read twice a second, and only
  the lines that are not checked yet are looked at again.
- **Nothing holds it up:** each part has a thread of its own. One that has not answered after five seconds
  does not work, and is not asked again until it has.
- **Help** is the one that is shown elsewhere: the udev rule for keys that cannot be read, and the
  [advice](#connecting) for a keyboard that cannot be opened.
- **Copy a problem report…** shows plain text first, and copies it with a second click: the version, the
  system and the desktop, the keyboard with its ids, how many profiles, hotkeys and the like there are, this
  list, and problems that are not on it. It is only put on the clipboard.
- **Nothing private is in it:** messages have in quotes whatever the user typed or named, and all from the
  first quote to the last is left out. So are the way to their folders, device paths, which can hold a
  serial number, and the names and messages of plugins they added. New messages have to keep to that:
  put names in quotes.

## Robustness

- **One command at a time:** `CommandChannel` sends one command at a time, with a timeout, so a
  keyboard that stops answering gives a clear error instead of hanging the UI.
- **Unplugging:** the controller cancels pending saves, and says so if there are any. The desktop app stays in the tab in use when that
  needs no keyboard, and shows the _Connect_ tab otherwise.
- **Narrow windows and 200% zoom:** no page is wider than the window, down to 320 pixels. The smallest window has 360
  at 200%. In the header, the name of the keyboard gives way.
- **High contrast:** the focus ring is a shadow, which high contrast modes drop, so there is an outline as
  well, invisible elsewhere.
- **Messages and confirmations:** errors and confirmations appear as toasts. One with a button stays for ten
  seconds, and each stays while the mouse or the focus is on it. Destructive actions use a confirmation dialog.
