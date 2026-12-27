# Optional NUT65 light bar extension

The app works with stock firmware for shared effects and shortcut assignment. This source add-on
enables independent control over USB for developers building the
[LEKU NUT65 firmware](https://github.com/hangshengkeji/qmk_firmware/tree/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65).
It exposes the keyboard's existing four animations, eight solid colours, off, five brightness
levels and music input through [VIA custom reports](../../spec/via-protocol.md#optional-direct-control).
It also lets the app [draw on the 80 bottom LEDs](../../spec/via-protocol.md#drawing-on-the-bar), which
the [plugins](../../spec/plugins.md) for usage limits, music and ambient light need, and
[light single keys](../../spec/via-protocol.md#lighting-single-keys), for hotkeys and the number row, and
[read what every LED shows](../../spec/via-protocol.md#reading-the-leds) for the live preview.

**Experimental.** The handler has a standalone test and the app has simulator tests. This is
source code only. No firmware image has been verified on hardware. Check the PCB revision,
back up the layout and have a known recovery method before considering a firmware change.
The desktop app never flashes a keyboard.

## Integrating with the OEM source

Start with an unmodified checkout of the linked OEM revision, including its submodules.
In a QMK build container, mount this repository at `/app` and run these commands from
the root of the OEM checkout.

```sh
git apply --check /app/firmware/nut65/integrate.patch
git apply /app/firmware/nut65/integrate.patch
cp /app/firmware/nut65/light_bar.h keyboards/leku/nut65/
make leku/nut65:default
```

The [patch](integrate.patch) routes the dedicated custom channel, calls the drawing code after
the stock indicators and lets go of old drawings in the housekeeping loop. The default keymap enables
VIA. No change to the VIA JSON is required. With an earlier version of this
extension the app uses what that version can do: the header changed since, the patch did not.

## Checking behaviour

Run `docker compose run --rm dev npm run test:bar` in rust-via to exercise the handler with
stubbed GPIO and storage. The normal `check` service also runs this test.

On a compatible board, open **Lighting → Light bar**, choose **Separate lighting** and try
**Blue**. Check that the keys retain their original effect. Adjust brightness, toggle music
mode on and off, then reconnect after the save delay and check that the settings persist.

For the meters, turn on **Claude and Codex limits** in the Plugins tab and choose **Claude and Codex
side by side** and **Task progress**. Run
`rust-via --usage claude 50` and `rust-via --usage codex 100`.
Expect 20 lit LEDs on the left and 40 on the right. Verify the physical direction on your
PCB. Send `done` for both providers and confirm the previous lighting returns.

For single keys, tick **Light the keys that have hotkeys** in the Profiles tab and switch to another
window: only those keys should light up. With **Focus timer** on, tick **Show it on the keys 1 to 0
too** and check that the number row fills from the left.

For colours, turn on **Ambient screen light** and move a colourful window along the bottom of the
screen. For the LEDs, open the Lighting tab: the preview should say **Live from the keyboard** and
match the keys.
