# Optional NUT65 light bar extension

The app works with stock firmware for shared effects and shortcut assignment. This source add-on
enables independent control over USB for developers building the
[LEKU NUT65 firmware](https://github.com/hangshengkeji/qmk_firmware/tree/3164abd395cd9396c54d6a7df4a03af3db45b8e2/keyboards/leku/nut65).
It exposes the keyboard's existing four animations, eight solid colours, off, five brightness
levels and music input through [VIA custom reports](../../spec/via-protocol.md#optional-direct-control).
It also draws the [usage monitor](../../spec/usage-monitor.md) on the 80 bottom LEDs.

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

The [patch](integrate.patch) routes the dedicated custom channel, calls the overlay after
the stock indicators and expires it in the housekeeping loop. The default keymap enables
VIA. No change to the VIA JSON is required. The earlier single-colour extension alone cannot
display usage. Use the updated header and all three integration points together.

## Checking behaviour

Run `docker compose run --rm dev npm run test:bar` in rust-via to exercise the handler with
stubbed GPIO and storage. The normal `check` service also runs this test.

On a compatible board, open **Lighting → Light bar**, choose **Separate lighting** and try
**Blue**. Check that the keys retain their original effect. Adjust brightness, toggle music
mode on and off, then reconnect after the save delay and check that the settings persist.

For the overlay, save **Split** and **Task progress** in the usage monitor. Run
`rust-via --usage claude 50` and `rust-via --usage codex 100` with another app in front.
Expect 20 lit LEDs on the left and 40 on the right. Verify the physical direction on your
PCB. Send `done` for both providers and confirm the previous lighting returns.
