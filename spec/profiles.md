# Per-app profiles and hotkeys

Profiles change what keys do and how the keyboard lights up, depending on the app in front. They
run in the Rust core, in the background, while the window is closed.

| Part                                             | Code                                                                                                                                     |
| ------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------- |
| Settings file and checking                       | `src-tauri/src/profiles.rs`, `src-tauri/src/profiles_file.rs`                                                                            |
| What is not active, and why                      | `src-tauri/src/profiles/aside.rs`, `src/lib/state/matters.svelte.ts`                                                                     |
| Saving and undoing                               | `src/lib/state/occasions.ts`, `src/lib/state/profiles.svelte.ts`, `src/lib/state/edits.svelte.ts`                                        |
| Titles of windows                                | `src-tauri/src/titles.rs`                                                                                                                |
| Key logic                                        | `src-tauri/src/engine.rs` and `src-tauri/src/engine/`; whole sequences of keys are tested in `engine/arrives.rs`                         |
| What hotkeys can do                              | `src-tauri/src/actions.rs`                                                                                                               |
| Overlay                                          | `src-tauri/src/overlay.rs`, `src-tauri/src/layers.rs`, `src/components/overlay/`                                                         |
| Labels                                           | `src-tauri/src/label.rs`, `src-tauri/src/overlay.rs`                                                                                     |
| Key names                                        | `src-tauri/src/keys.rs`                                                                                                                  |
| Macro text                                       | `src-tauri/src/macros.rs`                                                                                                                |
| Typing, pasting, changing text                   | `src-tauri/src/paste.rs`, `src-tauri/src/text.rs`, `src-tauri/src/platform/*/clipboard*`                                                 |
| Keyboard layouts, and typing the last word again | `src-tauri/src/platform/layouts.rs`, `src-tauri/src/platform/*/language.rs`, `src-tauri/src/last_word.rs`, `src-tauri/src/retype.rs`     |
| Trying hotkeys out                               | `src-tauri/src/trial.rs`, `src/lib/state/trial.svelte.ts`                                                                                |
| Automations                                      | `src-tauri/src/rules.rs`                                                                                                                 |
| The microphone while a key is held               | `src-tauri/src/talk.rs`                                                                                                                  |
| The volume of an app                             | `src-tauri/src/platform/app_sound.rs`                                                                                                    |
| Louder and quieter while a key is held           | `src-tauri/src/engine/going_on.rs`                                                                                                       |
| Moving a window                                  | `src-tauri/src/platform/places.rs`, `src-tauri/src/platform/windows/desktop.rs`, `src-tauri/src/platform/linux/desktop/`                 |
| Keeping a window on top                          | `src-tauri/src/platform/windows/desktop.rs`, `src-tauri/src/platform/linux/desktop/`                                                     |
| The brightness of a display                      | `src-tauri/src/platform/brightness.rs`, `src-tauri/src/platform/*/brightness.rs`                                                         |
| Apps to open                                     | `src-tauri/src/platform/apps.rs`, `src-tauri/src/platform/*/apps.rs`, `src-tauri/src/platform/start_menu.rs`, `src/lib/profiles/apps.ts` |
| Opening them                                     | `src-tauri/src/platform/opening.rs`                                                                                                      |
| Going through windows                            | `src-tauri/src/platform/round.rs`                                                                                                        |
| What takes time, and what failed                 | `src-tauri/src/worker.rs`                                                                                                                |
| Lighting                                         | `src-tauri/src/lighting/`                                                                                                                |
| Background service                               | `src-tauri/src/background.rs`                                                                                                            |
| Platform input and app tracking                  | `src-tauri/src/platform/`                                                                                                                |
| UI                                               | `src/components/profiles/`, `src/components/hotkeys/`, `src/lib/profiles/`, `src/lib/state/profiles.svelte.ts`                           |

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
      "bindings": [
        { "trigger": "CAPS", "when": "tap", "action": "remap", "value": "ESC" },
        { "trigger": "CAPS", "when": "hold", "action": "remap", "value": "LCTL" }
      ],
      "lighting": [],
      "matchScreen": false,
      "hotkeyLight": { "color": "#ffffff", "only": true }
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
    },
    { "name": "Videos", "apps": ["chrome.exe", "firefox"], "titleWords": ["YouTube"] },
    {
      "name": "Game",
      "apps": ["game.exe"],
      "onlyOwnHotkeys": true,
      "bindings": [{ "trigger": "LGUI", "action": "nothing", "value": "" }]
    }
  ],
  "macros": [
    { "name": "Greeting", "text": "Kind regards{KC_ENT}" },
    { "name": "Meeting", "text": "{do open zoom}{800}{do window left}{do scene Film night on}" }
  ],
  "snippets": [{ "typed": ",,now", "text": "{date} {time}" }],
  "scenes": [{ "name": "Film night", "lighting": [{ "command": [3, 1], "value": [40] }] }],
  "rules": [
    {
      "trigger": { "on": "time", "at": "09:00", "days": ["mon", "tue", "wed", "thu", "fri"] },
      "action": "open",
      "value": "outlook"
    },
    {
      "trigger": { "on": "appFront", "app": "zoom.exe" },
      "action": "volume",
      "value": "40",
      "enabled": false
    }
  ],
  "screen": { "color": [3, 4], "brightness": [3, 1] },
  "tapTime": 200
}
```

| Field                       | Meaning                                                                                                                                                                     |
| --------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `paused`                    | Turns every profile off without forgetting them. Changed only by _Pause_, never by a save.                                                                                  |
| `profiles[].name`           | Shown in the UI and in the status                                                                                                                                           |
| `profiles[].apps`           | Program names it is for. An app [chosen by its name](#opening-apps) is kept as its program. Empty means the default profile                                                 |
| `profiles[].titleWords`     | Only for windows of these apps with one of these texts [in the title](#windows-with-some-title-only). Empty means every window                                              |
| `profiles[].onlyOwnHotkeys` | While the profile is in use, [no other hotkeys work](#only-this-profiles-hotkeys)                                                                                           |
| `profiles[].bindings`       | Key bindings; see below                                                                                                                                                     |
| `profiles[].lighting`       | VIA custom values to set while the profile is in use: `command` is `[channel, id]`, `value` is 1–29 bytes                                                                   |
| `profiles[].matchScreen`    | The keyboard's colour follows the screen while the profile is in use; see [screen-colour.md](screen-colour.md)                                                              |
| `profiles[].hotkeyLight`    | Lights the keys that have hotkeys in this colour, with `only` keeping the others dark; `null` for not. Needs the [firmware extension](via-protocol.md#lighting-single-keys) |
| `tapTime`                   | Milliseconds that tell a tap from a hold, and two taps from a double one: 50–1000, usually 200                                                                              |
| `macros`                    | [Computer macros](#hotkeys-tab), which any profile can play by name                                                                                                         |
| `snippets`                  | [Text shortcuts](#text-shortcuts): `typed` becomes `text`. `enabled` may be left out for one that is on                                                                     |
| `scenes`                    | [Lighting scenes](#lighting-scenes): lighting with a name, in the form of `profiles[].lighting`                                                                             |
| `rules`                     | [Automations](#automations): `trigger` says when, `action` and `value` what. `enabled` may be left out for one that is on                                                   |
| `screen`                    | What shows the screen's colour on this keyboard; see [screen-colour.md](screen-colour.md)                                                                                   |
| `unfinished`                | What is [only begun](#unfinished-entries), apart from the rest. Not there when nothing is                                                                                   |
| `aside`                     | In the same form, what is [wrong](#unfinished-entries), and the profiles that are not active. Not there when nothing is                                                     |

Missing fields take their defaults, so a hand-written file can be short.

### Loading and saving

- **No file:** the first launch creates one with an empty _Default_ profile. A release build also
  turns on start-at-login then.
- **Unusable file:** a file that is not valid JSON, or whose profiles are invalid, is renamed to
  `profiles.json.broken`. The app starts with fresh profiles and shows the reason in the Profiles
  and Hotkeys tabs until the user presses _Got it_. Nothing else takes the notice away, as edits save
  themselves, and so it is there after a restart, too: it is kept in `profiles.notice.json`.
- **Earlier copies stay,** since one may hold the only profiles the user made: the next ones are called
  `profiles.json.broken-2` up to `-10`. After that the latest replaces the tenth. This goes for every
  settings file.
- **A folder that cannot be written:** the app starts all the same, and the Profiles tab says why
  profiles cannot be saved until a save works. A damaged file that cannot be renamed is never
  written over: saving fails until it can be set aside.
- **Atomic saves:** a save writes `profiles.json.tmp`, flushes it to disk, then renames it over the
  old file. A crash or power cut leaves either the old or the new file, never an empty one.
- **One change at a time:** a UI save and a tray pause happen one after the other, so neither
  loses the other's change.
- **Nothing for nothing:** a save that changes nothing writes no file and leaves the engine alone, unless the last one
  failed. Any other leaves alone what it does not change: a key that is held, waits for its second tap or
  [goes on](#louder-and-quieter-while-the-key-is-held) does so while the user edits another hotkey, and lights that stay the same
  are not sent again.
- **Checked before saving:** an entry that cannot work [is set aside](#unfinished-entries), and the others work. Only what
  belongs to no entry is refused with a reason, such as a scene without a name or a `tapTime` of 5 ms. The
  profiles in use stay as they were then. So they do when a save fails, except that [pausing](#pausing) always works.
- **By hand it is stricter:** in the file, anything wrong among the entries that are to work makes it unusable, and the
  reason names the entry, as somebody is there to read it.

### Unfinished entries

A hotkey, automation, computer macro, text shortcut or profile that cannot work is not active. It is saved with the
rest, stays in its place in the list with the reason beside it, and does nothing until that is put right. It keeps
nobody from using the others.

Most of these lack something. They are _unfinished_:

| Text                                                                | What lacks it                                           |
| ------------------------------------------------------------------- | ------------------------------------------------------- |
| `it has no keys yet`                                                | A hotkey, also one with modifiers only, such as `Ctrl+` |
| `choose the key it acts as`, `say what it types`, `say how loud`, … | An action without its value; each says what to do       |
| `there is no macro called "Hi"`, `the macro "Hi" is empty`          | `play` for a macro that is gone or not written yet      |
| `there is no profile called "Code"`, … lighting scene …             | `profile` and `scene` for one that is gone              |
| `choose a time`, `choose at least one day`, `choose the app`        | An automation                                           |
| `it has no name yet`                                                | A computer macro                                        |
| `say what you type for it`, `say what takes its place`              | A text shortcut                                         |
| `add the apps it is for, as only one profile can have none`         | A second profile without apps                           |

The others are _wrong_: what is filled in means nothing, such as an unknown key, or cannot go together with something
else. The reason is the one among the [errors](#errors). A macro that calls something that is gone is wrong, too, as
half of it would be done.

- **Of two that clash, the one that was there first goes on working:** two hotkeys on the same key, two macros of the
  same name, two text shortcuts that cannot be told apart, or two profiles for one app. First is the one that
  was active the last time something was saved, whatever the order in the list, also after a restart. Of two that
  are both new it is the one higher up. Once it goes away, is switched off or gets other keys, the other one works.
- **Going back has the same one active again.** With the entries goes `inactive`, the places of those that were not
  active, such as `{ "list": "bindings", "profile": 0, "at": 2 }` (`Whole`). Each step to undo, each backup and each
  restore point has it, and when the core gets it, it ranks by that alone. So undoing a deletion gives the key back to
  who had it, and a backup works on another computer as it did on the first. An older backup does not say, and there it
  is the one higher up.
- **What needs something that is not active** is not active either: a hotkey that plays a macro which cannot be
  read, or one that calls a profile without apps. The hotkeys of such a profile are kept in it.
- **One judge:** the core alone decides, in `Config::matters`. The UI asks for it with `check_profiles` 150 ms
  after an edit, and shows what it hears. `Config::part` leaves out just what `matters` tells of, so
  hotkeys, automations, macros and `rust-via --do` cannot meet with anything half typed.
- **Being switched off changes nothing** about it, as with everything else that is checked. But a hotkey that is off
  takes no keys from another.
- **In the file** they are not among the others but in lists of their own, each with its place:

  ```json
  "unfinished": [
    { "list": "bindings", "profile": 0, "at": 2, "entry": { "trigger": "", "action": "open", "value": "" } }
  ]
  ```

  `list` is `bindings`, `macros`, `snippets` or `rules`, and only the first has a `profile`, by its place among those at
  work. What is wrong is in `aside` in the same way, and so are `profiles`, also unfinished ones: versions that know
  `unfinished` would refuse the whole file for them. Such a profile names in `inactive` which of its own hotkeys wait,
  for when it works again. A version of the app from before this does not know a
  field and works with the rest; it would set the whole file aside for a hotkey without keys among the others. What
  it saves no longer has them. Reading puts each back into its place, and leaves out one that it cannot read, as
  from a later version.

- **Elsewhere** they are in their places: in what the UI gets and sends, in backups and in restore points. So
  whoever restores a backup sees them, too. An earlier version refuses such a backup, and changes nothing.
- **Older files** that have some among the others are read as if they were in the list, but for one thing. Before
  there was _Do nothing_, a macro without text was how to switch a key off. So a hotkey among the others with an empty
  `macro`, or with `play` of an empty one, becomes `nothing`: Caps Lock stays off when it is tapped, and F1 in a
  game's profile goes on standing in for the default one. It is the same in backups and restore points without a
  `version` in their `desktop` part, and in files with a profile (`src/lib/profiles/older.ts`). One that
  is left empty from now on is unfinished.
- **The name of what is gone stays taken.** A hotkey that is unfinished because its macro, scene or profile is gone
  must not come to call another one (`src/lib/profiles/rename.ts`). What an import brings, a new macro and a new
  profile get a name that nothing calls, as in `Macro 2`. While a name is typed, letter by letter,
  only what called it at first follows, and nothing follows to a blank name. Who gives something just the name
  that is called brings it back.
- **A name that another one has is not accepted** (`src/lib/state/naming.ts`): what calls the one would get the other.
  When the field of a macro, a profile or a lighting scene is left with such a name, it is what it was before, so is
  what calls it, and a message says why. On the way to a longer name it may be there for a moment.
- **Not from others:** an [imported profile](#sharing-a-profile), a hotkey made in the
  [Keymap tab](configurator.md#keymap) and the removal of a lighting scene are refused when they would leave something
  not active that was before, or that is new, with the same text and the place.

## Choosing the profile

- **App names:** an app is named by its program file, such as `Code.exe` or `firefox`. Names
  match ignoring case, surrounding spaces and a trailing `.exe`, so one profile can list an app
  for Windows and Linux.
- **The app in front:**
  - on Windows, the process of the foreground window. Store apps, such as Calculator, all show in a
    window of `ApplicationFrameHost.exe`; the app is the one whose own window is in it, or, while it is
    minimised, whose window has the same title. While such an app is still starting, no app is known;
  - on X11, the process of the active window, through `_NET_ACTIVE_WINDOW`, `_NET_WM_PID`
    and `/proc/<pid>/exe`, and its title through `_NET_WM_NAME`;
  - on Wayland, whatever the desktop offers; see [Wayland](#wayland).

  It is checked every 250 ms, and where the system tells that another window came to the front, at once:

  - **who tells:** Windows (`EVENT_SYSTEM_FOREGROUND`), X11 (when `_NET_ACTIVE_WINDOW` changes) and the script in KDE
    Plasma. On wlroots' desktops and GNOME it takes the regular look;
  - **at once** only keys belong to the new app or window, or rest in the app's own. So a hotkey right after Alt+Tab does
    what it does there, and `volume` with `app` means that app;
  - **with the next regular look** comes all else: lights, automations, the status and the list of recent apps. They
    would flicker with windows that flash by, such as the one that Alt+Tab shows, and that one would count as the last
    app on the way to rust-via;
  - **whoever asks for the status** is told the app and the profile that the keys have by then (`status_now`), so the
    [overlay](#overlay) never shows the hotkeys of the app before;
  - **between two windows,** when none is in front, keys stay with the one before until the regular look.

- **Which profiles apply:** the default profile (the one without apps) always applies. The profile
  listing the app in front adds to it:
  - **bindings:** the app profile's binding for a trigger wins; otherwise the default's applies, unless
    the app profile wants [only its own](#only-this-profiles-hotkeys);
  - **lighting:** the default's settings, with each setting the app profile also lists replaced
    by the app profile's value.
- **Uniqueness:** at most one profile may have no apps, and an app may appear in only one profile, or in
  several that ask for different words in the title. Any other one [is not active](#unfinished-entries). So that one app
  too many does not stop all hotkeys of a profile, the Profiles tab does not add an app or words that would do that, and
  names the profile that has them. Only a new profile without apps gets such an app, as it stops nothing and may be
  about to get words for the title.
- **Unknown app:** when the app in front cannot be told, only the default profile applies.
- **Staying with a profile:** a hotkey, or the menu in the Profiles tab, keeps one profile in use
  whatever app is in front. It is forgotten when the app quits, or when the profile is gone.

### Windows with some title only

A profile can be for one website or project: `chrome.exe` with `YouTube`, or `Code.exe` with `rust-via`.

- **Words** match anywhere in the title, ignoring case and what nobody sees: browsers put invisible characters
  and odd spaces into their titles. There are no patterns. With several, one is enough.
- **Which goes first:** one whose words are in the title takes the place of the one for the whole app,
  whatever their order. Its hotkeys and lighting add to the default profile's, not to those of the
  app's, so that one profile and the default are in use, as ever. When several match, the longest words win:
  `YouTube Music` before `YouTube`.
- **Following:** the title is read together with the app in front, so another tab counts at once.
- **Titles that blink,** such as between the name of a page and "New message", do not switch back and forth:
  words that are gone from the title count for another 1.5 s. So leaving a tab takes that long. Another
  window counts at once.
- **A key that is held** while the profile changes ends what it began, as when another app comes to the front.
- **Titles are private:** they name people, mails and pages. One is only read while a profile asks for words
  in the app in front, is compared and dropped. What the engine keeps are the words from the profile. A title
  is never saved, logged or shown, nor passed to the UI, to plugins or into a message, the problem report or
  typing statistics; its type can be neither printed nor written to a file. wlroots' desktops and KDE Plasma
  tell titles by themselves. There, listening for them begins when a profile that asks for words is needed, and
  ends when no profile does any more, or profiles are paused. In between they tell those of other apps, too:
  only the last one is kept on KDE, and each window's on wlroots, and none is looked at.
- **Where titles cannot be known,** the Profiles tab says so as soon as one mattered, and the profile for the
  whole app applies.

### Only this profile's hotkeys

In a game or a remote desktop, the user's own Caps Lock tricks and text shortcuts are in the way. A profile for
apps can have `onlyOwnHotkeys`, in the UI _Only this profile's hotkeys_:

- **What rests** while it is in use: the hotkeys of the default profile, also where they have a key wait for a
  tap, a hold or another key, and every text shortcut. What was typed there does not begin one elsewhere.
- **What goes on:** the profile's own hotkeys; automations, which do not come from a key; and ignoring
  double presses, which is about the keyboard.
- **Lighting is a separate matter:** the default profile's still applies, as in any app, and the UI says so. Whoever
  wants another one gives the profile its own. Only [keys with hotkeys](via-protocol.md#lighting-single-keys)
  are lit differently: those that rest are not lit. When no key is left to light, the others are not kept dark.
- **A profile for some windows** decides for itself, as only one profile and the default are in use.
- **Staying with** such a profile has the others rest in every app, also the one that began it.
  [Worth a look](#hotkeys-tab) names a hotkey of the default profile that could not end it again.
- **In the default profile** it means nothing, and the editor does not offer it. In a file it does no harm.
- **It promises nothing about anti-cheat software.** The key hook on Windows stays installed, and on Linux the
  keyboard stays taken over: keys pass through the app, which only does nothing with them. The same goes for
  [pausing](#pausing). Only quitting takes it away.

### Resting

While rust-via's own window is in front, profiles rest, except in the box for
[trying hotkeys](#trying-hotkeys):

- every key passes through unchanged;
- profile lighting is taken off, so the keyboard shows its own lighting.

This means recording a shortcut records the real key, and editing lighting shows and edits the
keyboard's own values. Where the desktop does not tell which app is in front, the window itself says
whether it is. The status keeps
showing the last other app and its profile. When resting starts, the UI reads the lighting values
again.

### Trying hotkeys

_Try them here_ in the [Hotkeys tab](#hotkeys-tab) is a box in which the hotkeys work although the
app's own window is in front, as they do in the first app of a chosen profile, and with its first words in
the title.

- **It is lent, not turned on.** While the box has the focus, the window asks for the hotkeys every 300 ms
  and gets them for one second. They rest at once when the box loses the focus, when another window comes to
  the front and when this one is closed or hidden. If the page hangs, crashes or is loaded anew, nobody asks
  any more, and they rest when the second is over.
- **When they cannot work,** the box says why instead: everything is paused, the hook or the input devices
  are refused, or, on Linux, the VIA keyboard is not on its cable.
- **Leaving:** Tab leaves the box, and Shift+Tab does when Tab is a hotkey. The card says so.
- **Pasting** goes to this window, not to the profile's app, so the shortcuts of a terminal are not used
  even for a terminal's profile.
- **Recording is never affected:** its button takes the focus from the box.
- **What they do is real,** and the box says so. The lighting goes on resting.
- **Once a hotkey begins to work,** a message in the Hotkeys tab says so, such as `F9 works now.`, and offers
  _Try it_, which leads into the box, with the profile of that hotkey.
- **Only what is active** works there. Any other hotkey says [on its line](#hotkeys-tab) why it is not. While
  the user [stays with a profile](#choosing-the-profile), that one's hotkeys work, as they do everywhere.

### Pausing

Pausing turns every binding and all profile lighting off until resumed. It is available from the
tray menu and the Profiles tab, it is remembered across restarts, and the tray and the tab stay in
step.

- **Automations stop,** also in the middle: steps that are still to come are left out, and keys that an
  automation holds down are let go. What a hotkey or a script has begun is finished.
- **It comes before saving,** so it works on a full disk, too. The Profiles tab then says that it could
  not be saved.

## Bindings

A binding, or hotkey, is `{ "trigger", "when", "action", "value", "enabled" }`. One that is not
enabled is kept and checked, but does nothing. `enabled` may be left out for one that is.

### Tap, hold and double-tap

`when` says how the trigger is pressed:

| `when`   | Acts                                                                                                       |
| -------- | ---------------------------------------------------------------------------------------------------------- |
| `press`  | At once. The default                                                                                       |
| `tap`    | When the key comes up within `tapTime` and, if it has a `double` too, is not pressed again within it       |
| `hold`   | After `tapTime`, or as soon as another key is pressed meanwhile. A remap stays down until the key comes up |
| `double` | When the key is pressed again within `tapTime` of a tap                                                    |

- One trigger can have a tap, a hold and a double-tap in a profile, but not together with `press`.
- A key without a `tap` still types itself when tapped, and one without a `hold` when held.
- Because the key has to wait, a tap comes when the key is let go, not when it goes down. Typing that
  goes on meanwhile keeps its order.
- **Where the wait is decided:** the engine tells when it needs to be asked again. On Windows a timer
  on the hook's own thread does so; on Linux each reader thread waits for keys only that long.

### Any key as a modifier

A trigger can have one ordinary key among its modifiers: `CAPS+T`, `SPACE+J`, `Ctrl+TAB+1`. While Caps
Lock is held, T then does its hotkey. This uses the same waiting as a tap or a hold:

- **By itself** the first key does what it always did, or its own `tap`, once it is let go: once, however
  long it was held. So it does not repeat.
- **It may have a `hold` too,** such as showing the hotkeys. That starts after `tapTime`, or with a key it
  is not held for. When it is pressed together with its other key right away, only the hotkey is set off,
  unless the hold makes it Ctrl, Shift, Alt or Win.
- **Typing fast** often has the next key go down before the last one is up. So when the first key is one
  used in typing (what writes, Tab, Enter, Backspace, Delete and the arrows), and was held for less than
  `tapTime`, the second one waits, too. They belong together if

  - the second one comes up while the first is still held, or
  - both are held for `tapTime`.

  Otherwise both are typed, in the order they were pressed, with whatever else was pressed meanwhile. Any
  other first key, such as Caps Lock, sets the hotkey off at once.

- **Modifiers** count for the first key if they went down before it: `Ctrl+Tab` stays that when Ctrl is let go
  first. One that goes down after it does not, so Space and then `Alt+Tab` does not open the window's menu.
- **A key it is not held for** is typed after it, as ever. Only Caps Lock, Num Lock and Scroll Lock, once
  held for `tapTime`, are left out then: they do not switch when they are used as a modifier.
- **Text shortcuts and typing statistics** see each key once, when it is clear what it was.
- **Refused:** two ordinary keys as modifiers, a modifier as the last key, `LCTL+T` instead of `Ctrl+T`, and
  a key that also acts at once (`press`) in the same profile. When the default profile has it act at
  once, that comes when it is tapped. [The microphone](#push-to-talk) comes when it is held. When the app's profile does, it is no modifier in that app.

### Triggers

A trigger is a key, optionally with modifiers: `CAPS`, `F13`, `Ctrl+Shift+F1`, `Win+KC_E`, `CAPS+T`.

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
  - left and right modifiers are not told apart;
  - one [ordinary key](#any-key-as-a-modifier) can be among them.
- **Duplicates:** a trigger may appear only once per profile and `when`, not counting bindings that
  are off.

### Actions

| Action       | Value                                                                                                                                                                                                    | Effect                                                                                                                                                                                                                                                                        |
| ------------ | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `remap`      | A key name                                                                                                                                                                                               | The key acts as that key: down, repeat and up follow the physical key. It comes [without the shortcut's modifiers](#how-keys-are-handled)                                                                                                                                     |
| `macro`      | Macro text                                                                                                                                                                                               | Plays the macro once per press; the key itself is swallowed                                                                                                                                                                                                                   |
| `run`        | A command line                                                                                                                                                                                           | Starts it without waiting: `cmd /C` with no console window on Windows, `sh -c` on Linux                                                                                                                                                                                       |
| `play`       | The name of a computer macro                                                                                                                                                                             | Plays that macro, as `macro` does                                                                                                                                                                                                                                             |
| `open`       | The name of an app, such as `Word`, a program's name or path, or a link                                                                                                                                  | [Brings the last used window](#opening-apps) of that app to the front, or else starts it. [Pressed again](#pressing-the-key-again), it goes on to the next window                                                                                                             |
| `volume`     | `30`, `+5`, `-5`, `mute`, `mute on` or `mute off`                                                                                                                                                        | Sets, raises or lowers the computer's volume in percent, or mutes it and back. Louder and quieter [go on](#louder-and-quieter-while-the-key-is-held) while the key is held. With `app` before it, as in `app +5`, that of [the app in front](#the-volume-of-the-app-in-front) |
| `brightness` | `40`, `+10` or `-10`                                                                                                                                                                                     | Sets, raises or lowers [how bright the display is](#the-brightness-of-a-display) that the window in front is on, in percent                                                                                                                                                   |
| `output`     | A device's name, or `next`                                                                                                                                                                               | Plays sound through that device, or the next one. Calls keep the device chosen for them                                                                                                                                                                                       |
| `language`   | A layout's name, or `next`                                                                                                                                                                               | Has the app in front use that [keyboard layout](#keyboard-layouts), or the next one                                                                                                                                                                                           |
| `system`     | `lock`, `sleep` or `screen-off`                                                                                                                                                                          | Locks the computer, sends it to sleep, or turns the screen off until a key or the mouse is used                                                                                                                                                                               |
| `text`       | `plain`, `upper`, `lower`, `words`, `sentence`, `join` or `retype`                                                                                                                                       | [Changes the selected text](#changing-the-selected-text); `plain` pastes without formatting                                                                                                                                                                                   |
| `window`     | [A place](#moving-a-window), such as `left` or `middle-third`; `left-cycle` or `right-cycle`; `maximize`, `maximize on`, `maximize off`, `minimize`, `next-display`; `on-top`, `on-top on`, `on-top off` | [Moves the window](#moving-a-window) in front; `maximize` again puts it back. `on-top` [keeps it above the others](#keeping-a-window-on-top), and lets go of it again                                                                                                         |
| `toggle`     | `rgb`, `microphone`, `awake` or `plugin:<id>`, and [which way](#on-off-or-the-other-way)                                                                                                                 | Turns [every light](architecture.md#lights), the computer's microphone, staying awake or a [plugin](plugins.md) off or back on                                                                                                                                                |
| `scene`      | The name of a scene and [which way](#on-off-or-the-other-way), `next` or `none`                                                                                                                          | Shows a [lighting scene](#lighting-scenes) until pressed again                                                                                                                                                                                                                |
| `profile`    | The name of a profile and [which way](#on-off-or-the-other-way), or `none`                                                                                                                               | Stays with that profile until pressed again                                                                                                                                                                                                                                   |
| `overlay`    | None                                                                                                                                                                                                     | Shows the [overlay](#overlay) while the key is held                                                                                                                                                                                                                           |
| `talk`       | `push` or `mute`                                                                                                                                                                                         | Turns the microphone on, or mutes it, [while the key is held](#push-to-talk)                                                                                                                                                                                                  |
| `nothing`    | None                                                                                                                                                                                                     | [Keeps the key](#do-nothing) from every app                                                                                                                                                                                                                                   |

An action that fails, such as a program that does not exist, is reported in the Profiles tab until the
next one works, and for a moment [on the screen](#labels).

- **Several at once:** when a macro does several things, the first failure is the one shown, and later
  steps do not hide it. The other steps are still carried out.
- **Automations** have a place of their own there, since nobody was looking: the next hotkey does not
  hide what went wrong at night.
- **`run` does not wait,** so a command counts as failed when it ends with an error within five seconds.
  One that ran for longer did start, and how it ends is not reported. Explorer always ends with an
  error on Windows, so that one is ignored.

- **Sleep on Windows:** many laptops have Modern Standby, and refuse to be sent to sleep
  (`SetSuspendState`). There `sleep` turns the screen off, and the label says so: _Screen off_. Windows sends
  such a computer to sleep by itself, but only once the time is over that the user chose for that, and while no
  program keeps it awake. So _Staying awake_ is turned off first. With sleep on _Never_, it only gets dark. Which
  kind a computer is, Windows tells (`GetPwrCapabilities`). One without either way, such as a virtual machine,
  says that it offers none.
- **Staying awake** keeps the computer from sleeping and its screen from turning off by themselves,
  until it is turned off or the app quits. The tray menu shows it too. Windows is asked with a power
  request; Linux through `org.freedesktop.ScreenSaver` and logind, whichever answer.
- **Sound output on Windows** goes through `IPolicyConfig`, which Microsoft does not document. Every
  tool that switches devices uses it, and it has kept its form since Windows 7.
- **Screen off on Linux** needs X11. On Wayland only the desktop itself can do that, and the action
  says so.

### Do nothing

`nothing` swallows a key or a shortcut, such as the Windows key in a game or Caps Lock everywhere. The computer
sees neither the key nor its release. Only a key can do it: macros, automations and scripts refuse it.

- **The Windows key and Alt** by themselves open no menu then. Their shortcuts are gone, too: with the Windows
  key swallowed, `Win+E` is a plain `E` for the app, and hotkeys with `Win` do not work with that key. The left
  and the right one are two keys, `LGUI` and `RGUI`.
- **Only the menu:** with `LGUI` tapped doing nothing and held acting as `LGUI`, the Start menu stays closed and
  `Win+E` works. A tap longer than `tapTime` opens the menu all the same.
- **AltGr,** the right Alt in many layouts, is `RALT`. Without it the characters it writes are gone, too. Windows sends a
  left Ctrl of its own ahead of it (scan code `0x21D`), which stays away whenever a hotkey takes the key. Otherwise
  AltGr and Q would arrive as `Ctrl+Q`. This is not yet checked on such a layout.
- **A shortcut** such as `Alt+F4` can do nothing by itself. Alt stays held for the next one, and lets no menu open.
- **What Windows keeps to itself** cannot be stopped: `Win+L` locks the computer and `Ctrl+Alt+Del` works,
  whatever happens to the keys in them. The editor says so, and what becomes of the shortcuts.

### Push to talk

`talk` turns the computer's microphone on while a key is held (`push`), or mutes it that long (`mute`), as
for a cough. In the UI it is called _Microphone while held_.

- **Before:** the microphone is as the user left it, so with `push` they are heard until they press the key for
  the first time. The hotkey's row says so.
- **Afterwards:** after `push` the microphone is off, however it was before, and stays so when the app quits.
  After `mute` it is as it was. Whoever mutes themself in another way meanwhile is not noticed, as it is muted
  already. With both keys held it is muted.
- **How it is pressed:** at once, held or double-tapped. `tap` is refused, as nobody can talk in it.
- **Which microphone:** the one the system uses for input, for every program, like _Turn on or off →
  Microphone_. On Windows also the one chosen for calls, where that is another. They are muted again, and also
  those in use by then, should others have taken their place. One that was unplugged meanwhile is muted once
  it is back.

**When the key is let go, it goes off.** The key that is held is remembered by the engine, not its profile or
the app in front, so letting go counts whatever has changed since. Where nobody can see the key come up, it
counts as let go, and has to be pressed again:

| What happens                                      | The microphone goes back                                                           |
| ------------------------------------------------- | ---------------------------------------------------------------------------------- |
| Another app or profile, a deleted hotkey, resting | When the key is let go                                                             |
| Pausing                                           | At once                                                                            |
| The VIA keyboard is unplugged, or another is used | Within about a second                                                              |
| Lock screen, a question for the administrator     | Within a fifth of a second on Windows. Linux still tells about the key             |
| An app with more rights than rust-via is in front | The same: Windows does not tell about the keys it gets                             |
| Windows drops the keyboard hook                   | After a second or two without a key, when a new hook takes its place               |
| Any other release that goes unseen                | Three seconds after the key stopped to repeat, if no other key moved meanwhile     |
| Quitting, also by `SIGTERM` on Linux              | Before the app ends, which waits up to four seconds for that                       |
| The sound service hangs or fails                  | As soon as it answers. Until then it is tried again and again, and the tabs say so |

- **On a thread of its own:** the engine leaves word of what the keys want, and `talk.rs` does it. So
  neither a macro that waits nor another action that takes long comes in between.
- **When the app is killed** or crashes while the key is held, or Windows ends it at sign-out, the microphone
  stays on until the app starts again. Then it is muted: which one it was is noted in `microphone.json` meanwhile,
  beside the profiles.
- **What it cannot catch:** a release that goes unseen while other keys are used, or before the key began to
  repeat. That takes Windows not telling about it just then, or another keyboard that is unplugged while its
  key is held. Pressing the key once more ends it.

### Opening apps

`open` takes the name of an app as the Start menu or the desktop's menu shows it, such as `Word`, although its
program is `winword.exe`. A program's name or path and a link work as well:

- **An app the computer lists** under that name comes to the front or, without a window, is started as its menu
  would, with the arguments and the folder it has there.
- **Anything else** comes to the front by its program's name, or is started or opened.
- **When there is nothing of that name** or in that place (`platform/opening.rs`), the list is read again, once: for
  an app that is new, whose shortcut was moved, or that is only known by its program, such as `CalculatorApp.exe`.
  Any other failure is told as it is. Whoever says no to Windows' question about an administrator is not asked twice.
- **In front of the others:** Windows lets a program come to the front only when the one in front allows it, started it,
  or nobody has typed for a while. So rust-via allows it to all before it starts something
  (`AllowSetForegroundWindow`), which it may as the one who typed last: it taps a key that no app knows, as when it
  brings a window to the front. That ends with the next key or click that goes to another program, so an app that takes
  long to start may still open behind a window the user types in. `run` allows nothing.
- **Only for somebody who has just pressed a key,** also for a macro: Windows takes that tap for somebody at the
  computer, so lights that are [out while nobody is there](architecture.md#lights) would come back on. What
  automations, `rust-via --do` and their macros open or bring up may therefore stay behind other windows on Windows.
  That is no failure: nobody is told.
- **A program's own name always means that program,** as it did before there was a list. So no app in the list has the
  name of another one's program: with both Outlooks there, `outlook` is `OUTLOOK.EXE`, and the new one is called
  `Outlook (olk.exe)`. One whose program is not known is left out then.

**The list** (`platform/apps.rs`) is read when a field for an app gets the focus, at most once a minute, or when
`open` first needs it, so that a name means the same before and after. It takes a moment, off the threads of the
window and the keys, so the first press of a key may, too. Without it anything can still be typed.

- **On Windows** it holds the shortcuts in the Start menu, the user's and everybody's, and the apps from the
  Store, which the shell tells and whose manifest names their program. Shortcuts to manuals, folders and
  uninstallers are left out, and so is everything for Windows' installer (`msiexec`). Links to web pages and to
  games of Steam, which are `.url` files, are not in it.
- **On Linux** it holds the `.desktop` files that a menu would show, in the user's language, also those of Flatpak
  and Snap. Left out are those that are hidden, for another desktop, or whose program is missing (`TryExec`), and
  programs for a terminal, which have no window of their own.
- **Which program** an app's windows belong to is a guess where it is started by a script or another program.
  The core knows the usual ones: updaters as Discord has, the scripts of Chrome and its relatives, `env` and
  Flatpak. On wlroots' desktops it is the id of the app, as that is what they tell. What only runs something else,
  such as `javaw` or `python`, is not taken for the app: on Linux never, on Windows not when it has arguments, as
  `cmd` without any is the Command Prompt. Such an app is opened anew each time.
- **Several apps with one program,** such as Steam and its games: only the one without arguments counts as that
  program. The others can be opened, always anew, but no profile can be for them.
- **Programs of the same file name in different places,** such as Firefox and Firefox Nightly: a window belongs to
  the app whose program has the window's whole path. Windows tells that, and so do X11 and KDE. Where it is not known
  which file an app runs, as with a script, a Flatpak or on wlroots' desktops, none is brought to the front: the
  app is started, as it could be the other one. Profiles only know file names, so one is for both.
- **Two of the same name** are told apart by their program: `Outlook` and `Outlook (olk.exe)`.

**What is saved** is the name for `open`, and the program for profiles and automations, as that is what the
system tells about the app in front. So the file and the list of hotkeys stay readable. Neither a path nor an id
is saved: they change with updates, and a path can hold the user's name, which an exported profile would pass on.
A path that the user typed stays as it is, also in an exported profile. The name depends on the computer: where an
app has another one, as in another language, it has to be chosen again.

**Choosing one** is the same field everywhere (`AppField.svelte`): for `open`, the apps of a profile, automations
about an app, and an imported profile. It suggests what fits while the user types, by name or program, those seen
lately first. The arrow keys move, Enter takes one, Esc closes the list, and Tab goes on to what comes after the
field. Where a program is needed, a name typed in full becomes its program, also when the list only arrives after
that. The browser's own `datalist` is no help: whether that shows `Word` beside the `WINWORD.EXE` it fills in is up
to the browser, and there are two of them, WebView2 and WebKitGTK.

#### Pressing the key again

With the app in front already, its key goes on to the program's next window. With only one, it minimises that, and
the next press brings it back.

- **Every window has its turn** (`platform/round.rs`): the order is that of the first press, the last used first,
  as each press changes which was used last. New windows come at the end. It begins anew once the user went to
  another window by themselves, or the key has brought the app back from behind another.
- **What counts as a window:** what the taskbar shows, also when minimised. A dialogue in front stands for the
  window it belongs to.
- **Only for hotkeys.** Macros, automations and `rust-via --do` bring the app to the front and leave it there, as
  nobody looks. On Windows it [may stay behind others](#opening-apps) unless a key was pressed for it.
- **Where:** Windows, X11, KDE Plasma, and wlroots' desktops, which list windows by age and decide themselves
  whether one can be minimised: Sway cannot. On GNOME with Wayland programs may do neither, so there
  `open` starts the app each time, as ever. The core tells for each app of the list whether its key goes on
  (`switches`), and the editor only says so where it does.

### The volume of the app in front

`volume` with `app` before its value, such as `app 40`, `app -5` or `app mute`, changes how loud one app is
and leaves the others alone. The app is the one in front, or the last one while rust-via's own window is.

- **Everything it plays** is changed: on Windows its audio sessions on every output, on Linux its streams
  (`pactl list sink-inputs`). Processes with the same program name count, as browsers have, and so do the
  browsers that other programs have inside (WebView2, WebKit, Qt WebEngine): they count as the program that
  started them.
- **On Linux** a program goes by different names, so the front app's is compared with the file name, the
  name the program gives itself and its Flatpak id, ignoring case, spaces and dashes.
- **An app that plays nothing** has no volume to set, and the action says so. On Linux that is already so a
  little after it pauses.
- **Up to 100%,** and louder also unmutes, as for the whole computer.

### Louder and quieter while the key is held

`volume` with `+5` or `-5`, also with `app` before it, does so again for as long as its key is held. Nothing
else does: a macro, another output or the next window once per press is what a key is for.

- **The pace is the keyboard's own:** each repeat of the key is one step, after the delay and at the rate that
  the user has set in the system.
- **Never faster than the sound follows:** a repeat counts for nothing while the step before it is still
  under way. So nothing is left to do when the key comes up, however slow the sound system is.
- **It ends** when the key comes up, or another key goes down.
- **It also ends with what it was meant for:** when another app comes to the front, the title brings another
  profile, one is chosen, a save changes what is on that key, profiles rest or pause, or an administrator's window
  or the lock screen hides the keys. A call that comes up meanwhile does not get louder. The key has to be pressed
  again.
- **Never beyond 100%,** see [below](#up-to-100).
- **With a tap, a hold or a double-tap** it is the hold and the second press of a double-tap that go on: a tap
  comes when the key is let go.
- **The modifiers of a shortcut** stay as they are, since nothing is typed. `Ctrl+F1` goes on, too.
- **In macros, automations and scripts** it is one step.

#### Up to 100%

Linux lets a volume go far beyond 100%, which distorts and can hurt. So a step upwards, for the computer or an
app, by a hotkey, a macro, an automation or a script, goes to 100% at most.

- **What is louder already** was turned up on purpose, in the settings of the desktop. A step upwards leaves it
  alone, and one down goes on from there: from 150% to 145%.
- **The label tells the truth,** also _Volume 150%_. The lights of the [volume plugin](plugins.md#volume) are
  just full then.
- **Left and right** stay as different as they are, and the louder of them counts.
- **Windows** has no more than 100%.

### Moving a window

`window` with a place moves the window in front. It leaves room for the taskbar and panels, and the invisible
borders that windows have on Windows do not count. A maximised window becomes an ordinary one first, and is
maximised again on the next display.

| Value                                                  | Where the window goes                                                        |
| ------------------------------------------------------ | ---------------------------------------------------------------------------- |
| `left`, `right`, `top`, `bottom`                       | Half of the display                                                          |
| `top-left`, `top-right`, `bottom-left`, `bottom-right` | A quarter                                                                    |
| `left-third`, `middle-third`, `right-third`            | A third, as high as the display                                              |
| `left-two-thirds`, `right-two-thirds`                  | Two thirds                                                                   |
| `left-cycle`, `right-cycle`                            | The half at that side. Pressed again a third, then two thirds, then the half |
| `middle`                                               | The middle of the display, in its own size                                   |
| `next-display`                                         | The same part of the next display                                            |

- **Places that take turns** have values of their own, so `left` pressed twice stays the left half. The
  [label](#labels) says which one it is now. It begins with the half when the user has moved the window
  since, when another window is in front, and after the other side's key. A place that the window has already is
  passed over, so each press changes something.
- **In the lists** of hotkeys, automations and macros the places are in the same groups and the same order.
- **A window with a smallest size** stays on its display: at the edge where it belongs, or in the middle for the middle third.
  When a third looks no different from the half because of that, the next press goes on to two thirds. The
  label says _Left third, as far as this window allows_ where it stays wider. A pixel or a letter more, as many
  windows round up, does not count.
- **A slow window** has a second to begin on Linux, where nobody tells whether it will. After that the app goes
  on, and what it asked for still counts. On Windows a tenth of a second is enough, as the app knows whether the
  window's program is busy.
- **Displays with different scales,** on Windows: a window that comes to one is told its scale
  (`WM_DPICHANGED`) and [by the rules](https://learn.microsoft.com/windows/win32/hidpi/wm-dpichanged) takes the size
  that goes with it, whatever size it was just given. So it is asked twice in a row, and the second time counts.
  The app then looks where the window came to rest, and asks again when it is somewhere else, a few times at
  most. On X11 and in KDE windows keep the size they were given.
- **A busy app** on Windows, such as one that is starting or takes its time to become an ordinary window, is
  waited for. All of it takes three seconds at most, and half a second more when the last answer does not come.
  Other hotkeys that take time wait meanwhile, but remapped keys do not.
- **An app that hangs** holds nothing up. Once Windows calls it that, after five seconds without an answer, the
  action fails at once, and before that after the three seconds. A window that was maximised stays so. Nothing
  waits for the window itself (`SWP_ASYNCWINDOWPOS`).
- **The window of an administrator's app** does not move for a program that is none, and the action says so.
- **On Linux** it takes X11 or KDE Plasma: see [Wayland](#wayland).

How it looks with real displays of different scales has not been tried.

### Keeping a window on top

`window` with `on-top` keeps the window in front above all others, or lets it be covered again. A dialogue
stands for the window it belongs to. The [label](#labels) says which it is now.

| Desktop                  | Through                                                                    |
| ------------------------ | -------------------------------------------------------------------------- |
| Windows                  | `SetWindowPos` with `HWND_TOPMOST`                                         |
| X11                      | `_NET_WM_STATE_ABOVE`, where the window manager supports it. i3 does not   |
| KDE Plasma on Wayland    | `keepAbove`, in a KWin script                                              |
| Sway, Hyprland, GNOME, … | Not at all: neither wlroots' protocol nor GNOME has it. The action says so |

- **It looks afterwards** whether the window is on top, rather than believe that it worked.
- **The window of an administrator's app** on Windows does not take it from a program that is none, and the
  action says that this is why.
- **rust-via's own window** is refused: it would cover what the user wants to try out.
- **It stays so** until it is turned off or the window closes, also when rust-via quits. The window
  remembers it, not the app, so what another program set counts as well.

### The brightness of a display

`brightness` changes the display that the window in front is on. The label names the display where there are
several. It never goes below 1%, as some displays are black at 0 and nobody would see how to undo it.

| System                  | A laptop's own display                               | A monitor on a cable                                 |
| ----------------------- | ---------------------------------------------------- | ---------------------------------------------------- |
| Windows                 | WMI: `WmiMonitorBrightness` and `WmiSetBrightness`   | The monitor configuration API, which speaks DDC/CI   |
| KDE Plasma 6.2 or newer | `org.kde.ScreenBrightness` on the session bus        | The same                                             |
| Other Linux desktops    | logind's `SetBrightness`, for `/sys/class/backlight` | Not at all. The action says that it takes KDE Plasma |

- **Monitors are spared,** as they answer slowly and may keep each value in memory that wears. A thread of its
  own sends the first value at once, then one every 0.3 s at most, and the last one always. A value
  that changes nothing is not sent. The pause comes after a failure, too: a monitor may have taken a value and
  say otherwise.
- **Each display for itself:** the one that the window in front is on as the key is pressed gets what was asked
  for, also right after another. Each has a pause of its own.
- **It counts up from what was asked for:** presses that come fast add to each other, although the monitor is
  still behind.
- **Nothing at the start:** a display is first asked when the action is used, or when the user
  [checks what works](configurator.md#does-everything-work-here), which only reads.
- **It does not go on while the key is held,** unlike the volume.
- **A monitor that does not answer** often has DDC/CI turned off in its own menu, so the action says where to
  look. Some docks and adapters do not pass it on at all.
- **No root on Linux:** reaching a monitor's cable directly takes access to `/dev/i2c-*`, which would let
  every program write to any chip there. KDE has a service for it, so rust-via only uses that.
- **Which display on Linux:** the desktop tells on X11 and on KDE Plasma 6. Where it does not, it is the
  laptop's own. KDE lists its displays under other names, so one is only taken when

  - it is the only one whose name has the model in it, or
  - it is the only one that it could be, and no monitor that is connected is missing from KDE's list.

  A model that two connected monitors share counts for nothing. Then nobody can tell which one in KDE's list
  is meant, so the action says that and changes neither.

### On, off, or the other way

`toggle`, `scene` and `profile` do the opposite when done again, and so do `mute`, `maximize`
and `on-top`. That suits a key, whose user sees how things are. Where nobody looks, the value says which way:

| Value                | Effect                                                                              |
| -------------------- | ----------------------------------------------------------------------------------- |
| `rgb`, `Red`         | The other way: off when it is on, and on when it is off                             |
| `rgb on`, `Red on`   | On, shown or stayed with, also when it was before                                   |
| `rgb off`, `Red off` | Off, or ended if it is this one. Another scene or profile stays                     |
| `none`               | For `scene` and `profile`: no scene, or following the app in front, whatever it was |

A scene or profile may itself be called _Lights off_ or _none_. Its name goes first, so settings from
before there were these forms mean what they did; `Lights off on` then shows it.

### Actions from a script

`rust-via --do <action> [value]` has the running app do what a hotkey can:

```sh
rust-via --do volume +5
rust-via --do play Greeting
rust-via --do profile My games
rust-via --do toggle plugin:timer
rust-via --do scene none
```

- The words after the action are its value, so names with spaces need no quotes.
- Every action works except `remap`, `overlay` and `talk`, which follow a key.
- An unknown action is explained right away. A value that does not work is explained in the Profiles
  tab and in a [label](#labels), because the running app finds out. When the app is not running, the command says so and fails;
  it does not start the app.

### Macro text

This is the same syntax as in the [keyboard macros](configurator.md#keyboard-macros):

| Text                         | Effect                                                       |
| ---------------------------- | ------------------------------------------------------------ |
| `Hello`                      | Types the text                                               |
| `{KC_ENT}`                   | Taps a key                                                   |
| `{KC_LCTL,KC_C}`             | Presses the keys in order, then releases them in reverse     |
| `{+KC_LSFT}`                 | Holds a key down                                             |
| `{-KC_LSFT}`                 | Releases a held key                                          |
| `{250}`                      | Waits 250 ms, from 1 to 60000                                |
| `{date}`, `{time}`           | Types `2026-12-27` or `22:30`, as it is when the macro plays |
| `{year}`, `{month}`, `{day}` | Types that part of the date, for another order               |
| `{clipboard}`                | Types the text in the clipboard, up to 10,000 characters     |
| `{do volume 40}`             | Does what a hotkey can: an [action](#actions) and its value  |
| `\{`, `\\`                   | A literal `{` or `\`                                         |

**Routines:** with `{do …}` a macro does several things in a row, such as
`{do open zoom}{800}{do window left}{do scene Red on}{do volume 40}`. It works wherever macro text
does: in hotkeys, computer macros, text shortcuts, automations and `rust-via --do`.

- Every action works except `remap`, `overlay`, `talk` and `nothing`, which are about a key, and `macro` and
  `play`, so that no macro can play itself.
- `\}` puts a brace into a value. Any other `\` is itself, so paths are written as usual; after a last
  one, a space keeps it from the brace: `{do open C:\Games\ }`.
- Names of scenes and profiles are checked when saving, and follow when one is renamed. Spaces around
  them do not matter.
- `open` and `run` do not wait until a window is there. A wait after them gives it time.

How text is typed depends on the platform:

- **Windows:** text is typed as Unicode characters, with `\n` and `\t` sent as Enter and Tab.
- **Linux:** text is typed as a US layout would, with `\n` and `\t` as Enter and Tab. Where it has characters
  that no key types, such as `é` or an emoji, that part is [pasted](#borrowing-the-clipboard) in one go: from
  the first word with such a character to the last such character. Line breaks in that part are pasted, too, so
  use `{KC_ENT}` where Enter should send something. When pasting is not possible, that part is left out, the
  rest is typed, and the failure says so.

## Changing the selected text

The action `text` does something to what is selected in the app in front, and puts it in its place:

| Value      | Shown as                  | Effect                                                                                                                                   |
| ---------- | ------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `plain`    | Paste without formatting  | Pastes the text in the clipboard as plain text. Nothing has to be selected                                                               |
| `upper`    | UPPER CASE                | All capitals; `ß` becomes `SS`                                                                                                           |
| `lower`    | lower case                | No capitals; a Greek sigma at the end of a word becomes `ς`                                                                              |
| `words`    | Capitalise Words          | Each word begins with a capital, also after a hyphen but not after an apostrophe; the rest is lower case                                 |
| `sentence` | Sentence case             | The text, each line and each sentence begin with a capital; the rest is lower case: names, German nouns and the English `I`, too         |
| `join`     | Trim and join lines       | One line: every line without the spaces around it, empty ones left out. A line break at the very end stays                               |
| `retype`   | Retype in the next layout | [Types the last word again](#typed-in-the-wrong-layout), or else changes what is selected, as if another keyboard layout had been in use |

- **How it works:** the app is told to copy and, once the changed text is in the clipboard, to paste. So it
  works wherever Ctrl+C and Ctrl+V do, and the text loses its formatting. The modifiers of the shortcut are let
  go meanwhile, as [for a macro](#how-keys-are-handled).
- **Nothing selected:** nothing changes, and a [label](#labels) says _No text is selected_. That takes a
  second, since an app may be slow to copy. What one copies even later stays in the clipboard.
- **Editors that copy the whole line** when nothing is selected: VS Code and its relatives say so in the
  clipboard, so nothing changes there either. Some others do not: there the line is changed and put at the
  cursor.
- **Terminals** copy and paste with other shortcuts, and Ctrl+C would stop what runs there. `paste.rs` knows
  the common ones by their program: Ctrl+Shift+C and Ctrl+Shift+V for most, Ctrl+Insert and Shift+Insert for the
  old Windows console, PuTTY and Git Bash. `xterm` and `urxvt` paste something else than the clipboard, so there
  the action fails and says so. Where it is not clear what is in front, copying takes Ctrl+Insert, which most apps
  know and which stops nothing: for programs that run others, as Terminator is a Python script, and where the
  desktop does not tell which app it is (see [Wayland](#wayland)). The terminal inside another program, such as
  an editor, is not recognised and gets Ctrl+C.
- **Not for automations,** neither directly nor in a macro: nobody selects anything for them.
- **Turkish** has rules of its own for `i`, which are not followed.

### Borrowing the clipboard

Whatever is pasted goes through the clipboard, which afterwards holds what it held before:

- **Everything is kept:** formatted text, pictures and files, in each form the program offered. What only points
  to that program is not, such as Word's links between documents. On Linux, a picture is kept as PNG where
  the program offers that.
- **Left alone:** when something in it could not be put back, the clipboard is not touched and the action fails.
  That goes for files inside an archive or a mail on Windows, a single form over 15 MB on Linux, and whatever
  takes the other program longer than two seconds to hand out.
- **When it is put back:** half a second after the app was told to paste. Nothing tells when it has read the
  clipboard, as programs that keep a history of it read it, too. An app that takes longer pastes what was there
  before. The next keys and the next paste only wait for 200 ms, or what the user types on would come first.
- **Until it works:** other programs can keep the clipboard to themselves for a while. Then it is tried again for
  five seconds, and the failure is shown. Quitting waits for it, but not longer than two seconds.
- **Something new wins:** what the user or a program copies in that half second stays.
- **Histories:** the pasted text and what is put back are marked, so that the clipboard history and cloud of
  Windows, and most such programs on Linux, leave the first out and the second is not there twice. What the app
  copies when text is changed is not marked, as the app does that itself.
- **A program that hangs** while it has the clipboard makes the action fail on Windows, instead of closing the
  clipboard to everyone.
- **On Linux** the program that copied something hands it out. After this, that is rust-via, so it is gone when
  rust-via quits, unless the desktop keeps it, as most do. GNOME on Wayland shares its clipboard with programs in
  the background only through X11.
- **The place of keys:** on Linux, C and V are pressed where a US layout has them. On a layout that has them
  elsewhere, such as Dvorak, pasting does not work. Windows finds them on any.

## Keyboard layouts

The action `language` changes the keyboard layout to a certain one of those the user has set up, or to the
`next`. The Hotkeys tab lists them by the names the system shows, on Windows the English ones. When one is gone,
the list shows it as missing, and the hotkey says that it _is not one of your keyboard layouts_.

- **Checked afterwards:** a layout counts as changed once the system says so, for which there are 0.4 s. Then
  the [label](#labels) names the one in use; otherwise the action fails and says that it did not change.
- **Windows** keeps a layout for each window, or one for all, as the user has set it up. The window that has the
  keys is asked to change (`WM_INPUTLANGCHANGEREQUEST`), as the taskbar does, and then the one around it.
  - The page in a browser may belong to another program than its window, and a Store app's is inside one of
    Windows. So the window that has the keys is looked for, not only the one in front.
  - The old console says it belongs to the program that runs in it. The window for its input methods tells its
    layout.
  - An app that runs as administrator takes no messages from others, so there the action says so.
  - Several layouts of one language have the name of their keys as well: _English (United States), US_.
- **KDE Plasma** is asked over the session bus (`org.kde.keyboard`), on X11 and Wayland.
- **X11** changes the XKB group, for all apps. The names come from `evdev.lst`, where the desktops have theirs from.
- **Elsewhere on Wayland,** programs cannot do that, and the action says so.
- **Automations** can choose a layout, as in "when Code comes to the front, English", but not the `next` one:
  nobody looks which that would be.

### Typed in the wrong layout

`text` with `retype` is for what was typed before one noticed: it takes the last word away, changes to the next
layout and presses the same keys again. `ghbdtn` becomes `привет`. Pressed again, it goes on to the next one, so
with two layouts it goes back, and with more it comes round. When the user has changed the layout already, the word
is typed again in that one.

**What the word is:** the keys that write something, alone or with Shift, since anything else. So these end it:

- Space, Enter, Tab, the arrow keys, the keypad and any other key that writes nothing;
- shortcuts, AltGr, and a key that is held until it repeats, as nobody counts how often;
- a hotkey, a macro or a text shortcut, except those that change the layout;
- another app in front, a pause of three seconds, and a click;
- a change of the layout: what is typed after it is a new word.

Backspace takes the last character away again, so a letter goes together with its accent. Keys that a hotkey
swallowed are not in it, and a remapped key is there as what it became. A letter typed with Caps Lock stays a
capital.

**Not followed** is a word that its keys do not write, since nobody could tell how long it is:

- after Ctrl, Alt or Win was tapped by itself, which is Compose for some and makes one letter of the next keys;
- on Windows, once another program types into it, such as those that rewrite Vietnamese or make another key a
  Backspace;
- a word of more than 64 keys.

The next word counts again. Until then the hotkey does what it does without a word.

**What can be known is asked before anything is taken away:** the word stays, and the action says why, when there is only one
layout, when the app does not change to the other, when an input method is on, or when a key writes nothing there. The number of times
Backspace is pressed is that of the letters, not of the keys, as an accent has a key of its own. Where an
accent is not on a letter that usually takes it, the number is uncertain, and the user has to select the word.
When the user types on while the layout changes, nothing is taken away.

**Without a word,** what is selected is changed, in the way the [other changes](#changing-the-selected-text)
are. The layout it was typed in is the one that has keys for most of it, the one in use first. Characters without a
key stay. Afterwards nothing is selected, so pressing it again does not go back. A selection that ends with a line
break is left alone, since many editors copy the whole line when nothing is selected.

**Private:** the keys of a word are as private as the word.

- They are kept in memory only, for one word of at most 64 keys, and only while a hotkey that is on needs them.
- They are forgotten as soon as anything above ends the word, and within a quarter of a second after a pause. Pausing,
  resting and turning the hotkey off forget them, too.
- They are never saved, logged, sent to the UI or part of an error. The types that hold them cannot be printed.
- **Password fields:** neither Windows nor Linux can be asked reliably whether the keys go to one. So the last
  word can be a password, for as long as any other word. The app that gets it has it as well, nothing is
  shown, and pressing the hotkey there types it again into the same field.

**Limits:**

- **Never tried for real:** on Windows it was only compiled, and on KDE Plasma and GNOME not run at all. Changing the
  layout and hearing of clicks were tried on X11 in a container.
- **Apps that change what you type** as you type it, such as `(c)` to ©, an emoji for `:)` or the rest of a word,
  tell nobody. In such a word too much or too little would be taken away; Ctrl+Z in the app brings it back.
- **Linux:** only the keys of the VIA keyboard are known. X11 tells of clicks, wherever they are. When Caps Lock is
  the Compose key, a word with it counts one letter too many.
- **Wayland** does not tell what the keys write, so typing again is not possible there, also on Plasma. The action
  says so.
- **Windows** tells one program only that the mouse was clicked. When another one asks as well, a click can go
  unseen.
- **Input methods,** as for Chinese, Japanese, Korean, Vietnamese and the languages of India: a word can be typed
  again in one, but not taken away from one, as nobody can tell how many characters it became. Windows does not
  tell whether one is on, so there it goes by the language. On Linux, Fcitx and IBus are asked.

## Text shortcuts

A text shortcut turns a few typed characters into something longer, in every app: `,,mail` becomes an
address, `,,now` the date and time. `text` is [macro text](#macro-text).

- **How it works:** the last 32 characters typed are remembered, and compared with the shortcuts after
  each key. The key that completes one is held back, the others are taken away with Backspace, and the
  text is played. Upper and lower case are the same.
- **What is remembered** stays in memory, and only while there are shortcuts. Backspace corrects it.
  Anything that may move the cursor forgets it: other keys, shortcuts, a hotkey, another app in front,
  resting, and a pause of three seconds, since the mouse is not watched.
- **What can be typed:** 2 to 32 letters, digits and symbols, read as on a US keyboard. On another
  layout, use characters that are in the same place: commas and the letters of "mail" are on most, but `;mail` is
  typed as `ömail` on a German keyboard.
- **Refused:** two that are the same, and one that contains another, because the shorter one would
  always come first.
- They rest and pause together with the hotkeys.

## Automations

"When this happens, do that", without a key. An automation has a trigger, and an action with a value
like a hotkey; for several things at once it plays a macro.

| `trigger.on`             | Also                                              | When                                                                |
| ------------------------ | ------------------------------------------------- | ------------------------------------------------------------------- |
| `time`                   | `at`, such as `09:00`, and `days`, `mon` to `sun` | That minute begins. Without `days`, every day                       |
| `appFront`, `appLeft`    | `app`, a program name like those of profiles      | The app comes to the front, or another takes its place              |
| `locked`, `unlocked`     |                                                   | The computer is locked or unlocked                                  |
| `plugged`, `unplugged`   |                                                   | There is a keyboard to use, or none any more                        |
| `callBegan`, `callEnded` |                                                   | A program begins to listen to the microphone, or none does any more |

- **Only changes count.** Whatever is so when the app starts, when profiles are resumed or when an
  automation is saved sets nothing off. Nothing happens while profiles are paused.
- **Missed times are left out:** when the computer slept through 9:00 and wakes up at 9:30, nothing
  happens. When the clock is set back by up to two hours, for winter time or by a time server, no time
  comes twice.
- **Sleep changes nothing:** when nobody looked for more than five seconds by the clock on the wall, the
  computer was asleep, and what is different now sets nothing off. Otherwise "when it is locked, send it
  to sleep" would do so again on waking up. For ten seconds after it, neither does becoming locked nor
  the keyboard coming and going, since waking up does that, too. Unlocking counts.
- **A moment counts as nothing:** an app has to stay in front for 0.4 s, since switching shows others
  on the way, and the keyboard has to be there or gone for 3 s, since it may vanish for a moment when
  the computer wakes up. Whether the computer is locked is read once a second.
- **A call** is when a program listens to the microphone, muted or not, as the
  [microphone light](plugins.md#microphone) sees it. It begins after two seconds, since programs try the
  microphone when they start, and ends after ten without: one that drops for a moment is the same call. A
  program that always listens is one long call. One that was over when the computer woke up ends then.
- **When nobody can tell,** as on Linux without `pactl`, the Hotkeys tab says so.
- **For calls:** _Turn on or off → Stay awake_, a [lighting scene](#lighting-scenes), or a macro such as
  `{KC_MSTP}`, which stops the music.
- **rust-via's own window** does not count as an app in front, as for profiles. Automations go on while
  it is.
- **No endless rounds:** two rules keep automations about apps from setting each other, or themselves,
  off for ever. They hold back only those that can bring another app to the front themselves: that open,
  run or type something, move windows or use the computer's power. The lights and the sound follow
  whatever is in front.
  - For ten seconds after such a step of any automation, an app that comes to the front does so because
    of it, not because of the user.
  - After "when Zoom comes to the front, open OneNote", going back to Zoom does not open OneNote again,
    until the user has been in a third app. The first app that comes after Zoom, and those in the ten
    seconds, belong to the automation and are no third one.
- **One after the other:** automations are carried out in the order they are set off, so that what two of
  them type does not get mixed up. When one waits for more than five seconds, and holds no key down, the
  others go on meanwhile. They never hold up hotkeys, scripts and text shortcuts.
- **No selected text:** the action `text` is refused, as nobody selects anything for an automation.
- **No next layout:** `language next` is refused, as nobody looks [which one that would be](#keyboard-layouts).
- **No places that take turns:** `window left-cycle` is refused for the same reason.
- **Which way:** an automation has to say [on or off](#on-off-or-the-other-way), also in a macro it
  plays. Doing the opposite would be wrong half of the time.
- **Not locked out:** locking the computer and sending it to sleep are refused when the trigger is
  `unlocked`, `plugged` or `appFront`, because it would happen again each time the user comes back.
- **Only what is needed is read:** without an automation about it, nobody asks whether the computer is
  locked, for example, and nobody looks at the microphone.

`Background` tells `rules.rs` how things are, at each look at the app in front; the rules are pure
logic, tested with a clock that only moves when told.

## How keys are handled

The engine decides each key press when it goes down, and remembers the decision until the key
comes up. The key is then:

- **Passed:** no binding matched, so the key reaches the system unchanged;
- **Remapped:** the target key goes down, repeats and comes up with the physical key;
- **Swallowed:** a macro or command ran, or the key is to [do nothing](#do-nothing); its repeats and release are
  swallowed too. So is the second press of a key that [fires twice](configurator.md#key-tester), when the user
  wants that.

**Consistency:**

- Because the decision is remembered, switching apps or saving profiles mid-press never leaves a
  key stuck.
- When the keyboard is taken over or let go on Linux, the remembered keys are cleared.
- On Windows, modifiers whose release the hook never saw, such as one released on the lock screen
  or in an administrator window, are forgotten when Windows reports them up. Without this, later
  shortcuts would not match. When the lock screen or a question for the administrator has gone,
  all keys count as let go. Not when it comes: Windows does not listen to other programs then.
- A held key repeats without a break until another one is pressed. So when it goes down again after more
  than three seconds, its release went unseen, and it is a new press.

**The modifiers of a shortcut:**

- They are let go for the computer before a macro types or a remapped key goes down, so `Ctrl+M` typing
  `hi` types `hi` and not `Ctrl+H Ctrl+I`, and `Ctrl+Shift+F1` acting as Esc does not open the Task
  Manager. They stay away as long as the remapped key is held.
- Then those the user still holds are pressed again, so they count for the next shortcut, ordinary keys
  and the mouse. One that was let go meanwhile stays up.
- While a macro with waits plays on, any other key comes with the modifiers held for it, and the macro
  without them. After such a macro they are pressed again within a fifth of a second. When it brings another
  app to the front, they stay up until the user presses them again: an administrator's window does not tell
  when a key is let go, and a Ctrl that stays down for good is worse.
- When a shortcut with Win or Alt is swallowed, a harmless key is tapped first: virtual key `0xE8`
  on Windows, a Ctrl that is not held on Linux. This stops the system treating the lone Win or Alt
  release as a request to open the Start menu, the overview or a menu bar. On Windows the same goes for Ctrl
  with Shift, which change the keyboard layout for some.

**Timing:**

- Remaps, keys and text are sent immediately from the key handler, so they keep their order with
  other typing.
- On Windows the handler sends up to 16 keys and leaves the rest of a longer text to its thread, which types
  it in parts of that size and listens for keys in between. Keys pressed meanwhile are put behind the text.
  So their order is kept, and Windows never waits long enough to drop the hook.
- Macros that wait, fill something in or do more than type, and everything that is not about keys, go to
  a worker thread, which runs them in order. [Automations](#automations) have another one.

## Overlay

Holding a key with the action `overlay` shows the hotkeys that work right now, over the default
profile's unless those [rest](#only-this-profiles-hotkeys), on a picture of the keyboard. It is a second window of the app, made the first time it is
needed: see-through, always on top, near the bottom of the display the mouse is on. It lets clicks
through and never becomes the window in front, which would change the profile.

- Hotkeys on a single key are drawn on it. Those with modifiers, such as `Ctrl+F1` or `CAPS+T`, or on a
  key the first layer does not have, are listed below; the keys that shortcuts use are tinted.
- The page (`overlay.html`) reads the profiles, the status and the first layer each time it appears.
- For a keyboard without a definition it shows the list alone.

### Layers

The same window can show a layer of the keyboard while the key of that layer is held: what every key
does there, with keys that have nothing there dimmed and showing what the layers below it have. Keys with a
hotkey show what that does. It is turned on in the
[Keymap tab](configurator.md#layers-on-the-screen).

- **How it knows:** about every 40 ms the core asks the keyboard which switches are down, and works out
  the layer from the keymap as the firmware does. `MO`, `LT`, `LM` and `TT` count, also one that is on
  the layer of another.
- **When it asks:** only while this is on, and never while the app's own window is in front.
- **What is kept:** the number of the layer. Which keys are down is looked at and forgotten: it is never
  stored, logged or sent to the UI.
- **The keymap** is read once for a connection, and again after the UI changed it. As VIA or another
  program may change it too, it is also read again after a minute.
- **Together with the hotkeys:** while the key of the `overlay` action is held, the hotkeys show, also
  when that key is on the layer itself. After that the layer shows again, if its key is still held.
- **What it cannot see:** layers that stay on after their key is let go (`TG`, `TO`, `DF`, and `TT` once it is
  tapped often enough) or for one key (`OSL`), the older tri-layer keys (`FN_MO13`, `TL_LOWR` and the
  like), and which base layer a keyboard was switched to. Choose the base layer in the card. When
  several layer keys are held it cannot see which came first either, and takes the highest layer they
  lead to.
- **Without an answer:** after three failures in a row the keyboard is asked every 5 seconds only, so
  layers come back after it slept. For firmware that never tells which switches are down, the card says so.

The settings are in `layers.json`, next to `profiles.json`, for each model of keyboard:

```json
[
  {
    "vendorId": 13357,
    "productId": 58650,
    "rows": 6,
    "cols": 15,
    "enabled": true,
    "delay": 250,
    "base": 0
  }
]
```

`rows` and `cols` are the size of the switch matrix, which the UI takes from the VIA definition. `delay`
is at most 2000 ms and `base` at most 31. Entries that make no sense are ignored.

### Labels

Many actions give no sign: which sound output is the next one, or whether the microphone is muted now. After
those, the overlay's window shows a few words for a second and a half, near the bottom of the display the
mouse is on: _Sound: Headset_, _Keyboard: Russian_, _Volume 40%_, _Firefox 40%_, _Brightness 40%_, _Stays on top_, _Left two thirds_, _Screen off_, _Microphone muted_, _Keyboard lights off_, _Scene: Film night_,
_Profile: Work_, _Staying awake_, _Live lights: Music light on_.

- **It tells what came of it,** not what was asked for: the core looks at the volume, the output in use and
  so on after the action.
- **Nothing for what shows itself,** such as opening an app, moving a window or typing. Only the places of a
  window that [take turns](#moving-a-window) have one. Changing the selected
  text has one only when no text is selected, except that typing in another keyboard layout names it.
- **Failures always show,** in the words of the Profiles tab, and for five seconds, as they are sentences.
  When a macro does several things, a failure is not covered by what comes after it.
- **One at a time:** a later label takes the place of the one before at once, so five steps of the volume
  are one label that counts.
- **On top of everything,** also of an app that fills the screen, but clicks go through it. On Windows it goes
  above the others each time it is shown, as a window that is [kept on top](#keeping-a-window-on-top) comes above
  it otherwise.
- **The window in front stays in front.** On Windows the core shows and hides the overlay's window itself
  (`platform/windows/overlay.rs`), as tao would have it take the keys. It has no button on the taskbar.
- **The hotkeys and layers go first.** A label waits behind them, and is gone when its time is over.
- **Hotkeys, text shortcuts and `rust-via --do`** have labels. Automations have one only when they fail.
- **On to begin with,** because it answers a key the user has just pressed, never takes the keys and
  lets clicks through. The switch is in Settings under _App_, and below the hotkeys in the Hotkeys tab. While it is off, nothing is
  looked at and no window is made. The choice is in `label.json`.
- **Off to begin with on Wayland,** where an app can neither place its window nor keep it from getting the
  keys. The switch says so. How each desktop there treats the window has not been tried.

## Lighting

- **Capturing:** _Use current lighting_ in the Profiles tab captures the keyboard's current
  brightness, effect, effect speed and colour, from the Lighting tab's values.
- **Applying:** when a profile's lighting comes into use, each setting's current value is read
  once with VIA `get`, remembered, and then the profile's value is set with VIA `set`.
- **Restoring:** settings no longer wanted get their remembered value back. That happens on an app
  switch, when resting starts, on pause and when the app quits.
- **Unplugging, and a crash:** remembered values are kept in a file, and
  [sorted out](architecture.md#the-users-own-lighting) once the keyboard is back.
- **Never saved:** nothing is written to the keyboard's EEPROM, not even by an edit
  [saved](architecture.md#saving) while a profile shows.
- **Failures:** a failed lighting change is reported in the Profiles tab. It is tried again after five
  seconds, and at once when the keyboard reconnects or the wanted lighting changes.

### Lighting scenes

A scene is a look with a name, saved from the Lighting tab. The action `scene` shows one over the
lighting of whatever profile is in use, until it is pressed again; `next` goes through all of them.

- While a scene is shown, the keyboard does not follow the screen's colour for a profile. Live lights still come first.
- Like profile lighting, it is never saved on the keyboard, and it ends when the app quits.
- _Use_ in the Lighting tab is different: it makes the scene the keyboard's own lighting, as if set
  there by hand.
- Renaming a scene renames it wherever it is called: in hotkeys, automations and macros.

## Platforms

**Windows**

- **Input:** keys are watched by a low-level keyboard hook (`WH_KEYBOARD_LL`). Keys typed by
  software, including rust-via's own, are ignored, so they are never bound twice.
- **Output:** keys are typed with `SendInput` scan codes, and text as Unicode.
- **Limits:**
  - bindings apply to every keyboard, because the hook cannot tell keyboards apart;
  - apps running as administrator only see changed keys if rust-via also runs as administrator.
- **Problems:** if Windows refuses the hook, the Profiles tab says so.
- **In its own window,** too, the hook hears the keys, for [trying hotkeys](#trying-hotkeys) and the check of
  what works. tao would ask Windows for the keys as raw input, and Windows then leaves out the hooks of that
  same program while its window is in front. So `main.rs` has tao not ask (`DeviceEventFilter::Always`).
- **A hook that was dropped:** Windows drops a hook that took too long to answer, and tells nobody. So the
  hook's thread goes before all others, as AutoHotkey's does, and every minute a new hook takes the place of
  the old, the new one first. After an answer that took 200 ms or more (Windows waits 300 ms) that happens
  within a second or so. Keys are reported only while the thread waits for messages, so none is missed or seen
  twice. It is put off, a second at a time, while a key is down that the engine did not see going down, as its
  repeats would look like a new press.
- **Whether it was dropped** is not for a program to know, says Microsoft. There is a strong sign, though: Windows
  does not know the old hook any more when the app takes it away. Then all keys count as let go, and
  [Does everything work here?](configurator.md#does-everything-work-here) says how often that seems to have
  happened, and when last. The new hook takes its place either way.

**Linux**

- **When the keyboard is taken over:** only while some profile binds a key, there are text shortcuts,
  an automation types something, or double presses are ignored; and only once every key is up, so no key is left repeating.
- **What is grabbed:** the VIA keyboard's input devices, matched by vendor and product id, with
  keys and no pointer axes. This includes its media-key device but not its mouse.
- **The virtual keyboard:** unbound keys pass through `rust-via virtual keyboard`, a uinput device.
  Bound keys are performed through the same device. Only the VIA keyboard is affected.
- **Access:** both the grab and uinput need the udev rule (see
  [packaging.md](packaging.md#linux-access)). Without it the Profiles tab explains what is missing.
- **Limits:**
  - Caps Lock and Num Lock lights may stop updating while the keyboard is taken over. This is not
    yet checked on hardware.

### Wayland

Wayland leaves it to each desktop what programs may know and do. The core tries these in order
(`platform/linux/desktop/`):

| Desktop                          | Through                                                               | App in front, and its title | Focus an app and go through its windows | Move windows                                       | Keep one on top |
| -------------------------------- | --------------------------------------------------------------------- | --------------------------- | --------------------------------------- | -------------------------------------------------- | --------------- |
| Sway, Hyprland, labwc and others | `zwlr_foreign_toplevel_management_v1`, wlroots' protocol for taskbars | Yes                         | Yes                                     | Maximise and minimise, where the desktop allows it | No              |
| KDE Plasma                       | Small KWin scripts, which answer over the session bus                 | Yes                         | Yes                                     | Yes                                                | Yes             |
| GNOME                            | The extension "Focused Window D-Bus"                                  | With it                     | No                                      | No                                                 | No              |

- Wayland names apps like `org.gnome.Nautilus`. The last part counts as the program's name, unless
  the desktop also tells the process.
- When none works, the Profiles tab says what to install, as long as some profile is for certain apps.

## Hotkeys tab

Also only in the desktop app. It shows the same settings from the side of the keys:

- **One line each:** a hotkey is a line that reads like `CAPS+T held Open Word` (`readHotkey`), below a heading
  for its profile when there are several. A click or Enter unfolds the form for it. So do
  automations (`At 09:00, every day: Open Outlook`), computer macros and text shortcuts. The on/off switch is
  on the line.
- **What is the matter** stands on the line: what it lacks, why it is not active, and that an app's
  hotkey stands in for the default profile's. It describes the form below the line, too, for screen readers that
  are led right into it. The cards name the profiles where the default's hotkeys and the text shortcuts rest.
- **Keys that are taken** are said as soon as they are typed, also while the rest is not filled in:
  `Q is already used: Open Firefox`. That stands at the new hotkey alone, as the one that has the keys goes on working.
- **In words people know:** `LCTL` reads `Left Ctrl` and `BSPC` `Backspace` wherever it is said what a hotkey does, here,
  in the overlay and in the question before an import (`keyInWords`). Keys and values stay as they were typed in
  the fields, and so do the keys a line begins with.
- **By the keyboard** (`src/lib/state/folds.svelte.ts`): each list is one line's worth of Tab stops, where the focus was
  last. Up, Down, Home and End go from line to line, across profiles, by the switches or by the lines. The
  focus is never lost: a new entry unfolds and has it on the first field that is empty, or where what was chosen
  is gone, and when one is removed it goes to the next line, or to the button that adds one.
- **On this tab:** links to each card, with how many entries it has. They take the place of the offers below the next time
  the tab is opened.
- **The first hotkeys** (`src/lib/profiles/starters.ts`): when the tab is opened without a hotkey or a text shortcut, it
  offers some ready-made: Caps Lock as Esc when tapped and Ctrl when held, a key for an app, a key for the microphone
  and a text shortcut for one's address. A click adds one, for every app, and unfolds it where something is left to
  fill in. Each goes from the offers once it is there, or once its keys are in use. The text shortcut is one that is
  typed the same on a US keyboard and on the layout in use: `,,mail` on most, `==post` on a French one. Where
  neither is, there is none.
- **Finding:** the search box looks for words, also those on the line, and Enter goes to the first hotkey it
  found. Up to three that are found unfold by themselves, and one the user is at work on stays whatever it says
  by then. _Press its keys_ takes the next key or shortcut instead, as
  recording does, lists what is on it in every profile, also when it is held for another key, and says so
  when it is free. A free one may still be something the system or most apps use, which it says, too. So it
  does when a hotkey for every app rests in some profile.
- **Worth a look:** one list of hotkeys that never work or may surprise, the worst first. Each line leads to
  its hotkey and unfolds it, and without any there is no list. It only advises (`src/lib/profiles/check.ts`). It
  names

  - shortcuts that Windows keeps to itself: `Win+L` and `Ctrl+Alt+Del`. On Linux they can be taken over;
  - hotkeys that [are not active](#unfinished-entries), with what is wrong;
  - keys that are on no layer and in no macro of the connected keyboard. On Windows another keyboard may have
    them. Nothing is said about media keys, as knobs send them, too, nor when the keymap has a tap dance or
    another key that only the firmware knows;
  - hotkeys that are [unfinished](#unfinished-entries), with what they lack. _Do nothing_ is meant;
  - shortcuts most people use, such as `Ctrl+C`, `Alt+F4` and `Win+D`, when pressing them does something
    else than nothing. Held or double-tapped, they leave the shortcut as it is;
  - hotkeys of the default profile that are to end staying with a profile, by being pressed again or by following the
    apps again, but rest there, unless that profile has one that does;
  - hotkeys of an app that take the place of different ones in the default profile, with what those do;
  - hotkeys of an app that do not work in some of its windows, because a profile for their title goes first
    and does not have them. It says so once for each two profiles;
  - hotkeys that are off.

- **Recording** takes the next key with the modifiers held. A second key pressed while the first is still
  down makes a pair, such as `CAPS+T`. Esc cancels and Tab moves on, so `ESC`, `TAB` and pairs that start with
  them are typed.
- **Settings for every hotkey** are folded away below the list:
  - _Held after_, the `tapTime`;
  - _Say on the screen what a hotkey did_, which turns [labels](#labels) on and off, at once. The same
    switch is in Settings.
- **Keys of the keyboard itself:** the [Keymap tab](configurator.md#keymap) makes hotkeys too, on F13 to
  F24, for keys that should do something on the computer. They show up here like any other.
- **Automations:** what happens by itself, each with an on/off box. Actions that could go either way
  only offer _On_ and _Off_ here.
- **Try them here:** a box to [try the hotkeys](#trying-hotkeys) in without leaving the window.
- **Computer macros:** the app plays these on this computer while it runs, as many and as long as needed;
  the [keyboard macros](configurator.md#keyboard-macros) are others, which the keyboard keeps and types by
  itself. _Record_ adds keys as they are typed, and _Add action_ puts an action where the cursor is.
  Renaming a macro renames it in every hotkey and automation that plays it.
- **Text shortcuts:** what is typed and what takes its place, each with an on/off box.
- **Trying a new one:** once a hotkey or text shortcut begins to work, a message says so, such as `F9 works now.`, and
  _Try it_ leads to the box, with the hotkeys of its profile. It comes once for the same keys while the tab is open,
  and not for one that was there before and is back.
- **Saving** and **undoing** are [the same](#saving-and-undoing) as in the Profiles tab.

## Profiles tab

The tab is only in the desktop app.

- **Status line:** shows which profile is in use and for which app, whether only its hotkeys work, or that
  profiles are paused or resting. Below it, every current problem is listed, for example an unusable settings file,
  missing Linux access, a refused Windows hook or a lighting error.
- **Use:** follows the app in front, or always stays with one profile.
- **Pause box:** turns profiles off and on. If pausing fails, the box goes back to the real state.
- **Profile list:** each profile with its apps and the words for the title, or _Every app_. _New profile_
  adds one, and chips for recent apps that have no profile for all their windows create one for that app.
- **Editor:**
  - name;
  - apps, chosen from those [seen lately and installed](#opening-apps) or typed;
  - words for the title of the window, once there is an app. _Add app_ and _Add words_ add what is typed, and so does
    leaving the field. Only what may be half the name of an app, as no app is known by it and it does not end with
    `.exe`, is kept in the field, also on another tab, and the line below says that it is not added yet;
  - how many hotkeys it has. A button opens the Hotkeys tab with only those, unfolded if there are up to three,
    and with the profile chosen for new ones; another button there shows those of every profile again;
  - [_Only this profile's hotkeys_](#only-this-profiles-hotkeys), once there is an app;
  - _Light the keys that have hotkeys_, where the firmware can;
  - lighting, with _Use current lighting_, _Use a scene_, which copies one, _Clear lighting_ and _Match
    the screen's colour_. How the screen is followed is set for all profiles under _Live lights_, in the
    [Screen light](screen-colour.md).

  A profile that [is not active](#unfinished-entries) says so in the list, and here with the reason: a new one until it
  gets an app.

- **Export and import:** _Export…_ writes the profile to a file, _Import a profile…_ adds one. See
  [sharing a profile](#sharing-a-profile).

## Saving and undoing

There is no button to save hotkeys, automations, macros, text shortcuts and profiles.

- **When:** half a command must not run, so what is typed is saved when its entry is left, never letter by letter. That
  is when the focus goes elsewhere in the app or the line is folded, when another tab is opened, when the window is
  closed and when the app quits. An entry is what a line unfolds, or a field by itself, such as the name of a profile.
  A click beside the fields of an entry does not leave it. A switch, a choice from a list, a button and a slider that
  is let go are complete in themselves and saved at once, unless something is typed in the same entry: then both are,
  when it is left. `src/lib/state/occasions.ts` decides that for both tabs and for keyboard macros, `App.svelte` and
  `AppStore` add the window and quitting, and nothing else does.
- **What starts by itself waits** while another window is in front (`ProfilesStore.lookAway`). People go there to try a
  hotkey, so one that is being typed is saved then, and so is a profile: it takes a key to run anything of it. But
  they also go there to copy the rest of a command, and "When Chrome comes to the front, run `del C:\tem`" would
  run just then. So an automation, a text shortcut and a computer macro wait until the entry is left, and so does a
  name that is taken. The line below says so. A window that is minimised is not closed.
- **One after the other** (`ProfilesStore`): saves wait for each other and each sends the latest, without what is being
  typed at that moment. That is kept, and saved when its turn comes. What is saved at once by itself, such as a
  lighting scene, waits its turn, too.
- **When a save fails,** a message says why on any tab, once for the same reason, and the line below for as long as it is
  so. It is tried again the next time there is something to save or the user leaves a field. Only then does quitting ask
  first. [Keyboard macros](configurator.md#keyboard-macros) save themselves in the same way, each keyboard by itself.
- **At logout** on Linux, the window saves what is being typed, as when quitting, and gets a second for that.
  Windows ends the app without that, and what is being typed is lost.
- **The line below** (`SavedLine.svelte`) says _Saved_, that it will be when the entry is left, or why it could not be. It
  counts what is not active and on which tab, which screen readers read out, and _Show_ goes from one to the next. It
  stays at the bottom of the window and is as high whatever it says: it changes while a button is pressed, as that
  leaves a field, and must not cover the button before it is let go. What gets the focus is scrolled to above it, and
  messages show above it. In a window lower than about
  450 pixels it stays at the end of the tab, as it would take too much room.
- **Undo and redo** go through the last 100 steps of both tabs, with the buttons on that line or Ctrl+Z and Ctrl+Y, as in the
  [keymap](configurator.md#keymap) (`src/lib/state/edits.svelte.ts` for both). In a text the keys undo what was
  typed there. A step is what was saved at once: an entry that was typed, or one choice. What is undone is saved,
  too, and when it was on the other tab, a message says so. The steps are there until the app quits or a
  backup is restored. Pausing and lighting scenes are not among them, and a scene that was renamed keeps its new name
  in all of them.
- **Deleting asks nothing.** A message says what was deleted, and how many hotkeys and automations played a macro that
  is gone. _Undo_ on it brings that back into its place and gives it the focus, until something else is done. When it
  is on another tab than the one that is open, the focus goes to the open tab.

## Sharing a profile

A profile can be passed on in a file of its own (`src/lib/profiles/share.ts`). It holds the profile as it is
in the editor, and the macros and scenes that its hotkeys use, also from inside macros:

```json
{
  "kind": "rust-via-profile",
  "version": 1,
  "profile": { "name": "Code", "apps": ["code"], "bindings": [], "…": "…" },
  "macros": [{ "name": "Greeting", "text": "Kind regards{KC_ENT}" }],
  "scenes": []
}
```

Text shortcuts, automations and how the screen is followed belong to no profile and are not in it. Hotkeys
that are [not active](#unfinished-entries) are left out.

**Whoever opens it may not know who made it,** so a file must not be able to run, open or type anything
that the user has not seen and agreed to:

- **Only what is known gets in.** The file is read field by field into a new profile. Other fields, and
  macros and scenes no hotkey uses, are dropped, so they can neither be added nor go unseen. An action this
  version does not know, also in a macro, makes it refuse the file.
- **A key that an older version switched off** with an empty macro does nothing here either, and the dialog says so.
- **Everything is named first.** A dialog lists each hotkey with the commands it runs, the programs and links
  it opens and the text it types, in full, also those inside macros. Characters that are invisible or turn
  text around are shown by their number, as `‹202e›`. Nothing is added until _Add profile_. A macro of more
  than 20,000 characters is refused, as nobody would look through it.
- **Every action has its risk** in one table (`RISKS` in `src/lib/profiles/doings.ts`): it runs, opens or types
  something, listens, or does none of that. The compiler refuses one that is missing, a test compares the table with the
  core's own list of actions, and one that is not in it counts as a command.
- **Commands come in switched off,** unless the user ticks them. Some things count as commands that do not say so
  (`src/lib/profiles/doings.ts`), and rather too many than too few:
  - opening anything but a web page or an app that this computer lists, by its name or its program's. A path can lead
    to another computer, and another name can be any program, such as `logoff`. The list is read before the dialog
    opens; without it no name is known. A page with other letters in its address than plain ones counts as well, as
    it can look like another page;
  - pressing any key in the same macro that opens something, or typing in one that presses keys which do not
    write. `Win+R`, a name and Enter run a command, too;
  - switching a plugin that is a program of its own.
- **The microphone stays off,** too: hotkeys that turn it on, also from inside a macro, are listed apart and come
  in switched off.
- **Their own hotkeys rest** in the app of a profile with [_Only this profile's hotkeys_](#only-this-profiles-hotkeys).
  The dialog has a heading of its own for that, with the tick to take away.
- **What is typed** goes to whatever app is in front, which may be a terminal. The dialog says so; it cannot
  tell which text is harmful there.
- **The core has the last word.** The profile is saved at once, together with its macros and scenes, and
  can be [undone](#saving-and-undoing) but for the scenes. When the core refuses it, nothing is added and the dialog
  says why.

**How it fits in** (`src/lib/profiles/adopt.ts`):

- **Names** that exist already, saved or only typed so far, or that something here still calls although it
  [is gone](#unfinished-entries), get a number, as in `Code (2)`, wherever the file calls them. So do names
  that mean something to the user's own hotkeys, such as `none` or, next to a scene _Red_,
  `Red on`.
- **With words for the title,** a profile goes before the user's own for the whole app, and before those with
  shorter words. The dialog names them.
- **Hotkeys that refer to something** neither in the file nor here, such as another profile, are left out, and
  the dialog says which.
- **Apps** that belong to another profile, with the same words for the title or both without, stay there
  unless the user ticks them, which names every profile that would lose one. They cannot be the last one of
  such a profile. When none is left, or the file is for every app and there is such a profile already, the
  user names an app.

A file that is something else, damaged, from a newer version or larger than 200 kB is refused with a reason.

## Errors

Errors name the place at fault, so they can be shown as they are. They are for files that people edit by hand, for
imports and for scripts. An entry that [is not active](#unfinished-entries) shows the last part of one. What is only
unfinished is none:

| Example                                                                       | Cause                                        |
| ----------------------------------------------------------------------------- | -------------------------------------------- |
| `profile "Code": unknown key "nope" in "Ctrl+nope"`                           | Trigger key not recognised                   |
| `profile "Code": unknown modifier "Hyper" in "Hyper+A"`                       | Modifier not recognised                      |
| `profile "Code": "F1" is bound twice`                                         | Duplicate trigger                            |
| `profile "Code": binding "F1": unknown key "nope"`                            | Remap target or macro key not recognised     |
| `profile "Code": binding "F1": waits must be 1 to 60000 ms`                   | Macro wait out of range                      |
| `profile "Code": binding "F1": the volume can be 0 to 100, +5, -5 or mute`    | A `volume` that means nothing                |
| `profile "Code": binding "F1": the brightness can be 1 to 100, +10 or -10`    | A `brightness` that means nothing            |
| `macro "Hi": there is no lighting scene called "Calm"`                        | `{do scene …}` with an unknown name          |
| `profile "Code": "F1" has to be held for the microphone; …`                   | `talk` on a key that is tapped               |
| `profile "Code": binding "F1": a macro cannot play another one`               | `{do play …}` in a macro                     |
| `automation "at 09:00": only a key can do that`                               | `remap`, `talk` or `nothing` without a key   |
| `profile "Code": binding "F1": cannot change text to "bold"`                  | A `text` that means nothing                  |
| `automation "when code comes to the front": choose a keyboard layout: …`      | `language next` in an automation             |
| `automation "when the computer is locked": say which way to turn it, …`       | A value that does the opposite when repeated |
| `text shortcut ",,mails" cannot be typed, because ",,mail" comes first`       | One text shortcut inside another             |
| `profile "Code": lighting needs a [channel, id] command and 1-29 value bytes` | Malformed lighting entry                     |
| `"A" and "B" both have no apps; add the apps each one is for`                 | Two default profiles                         |
| `"code" is in both "A" and "B"`                                               | An app in two profiles                       |
| `"chrome" with "youtube" in the title is in both "A" and "B"`                 | The same words for an app in two profiles    |
| `profile "Code": words for the title of a window need an app; …`              | Words for the title, but no app              |
