import { sleep } from '$lib/utils/async';
import type { Rgb } from '$lib/utils/color';
import type { KeyboardController } from './keyboard-controller.svelte';

const FRAME_MS = 33;
/** Between two looks at the settings, or at the LEDs when the firmware shows them. */
const SETTINGS_MS = 1000;
const LEDS_MS = 60;
/** The two clocks drift apart slowly. */
const CLOCK_MS = 30_000;

/** Follows what the keyboard shows, for as long as something draws it. */
export class LiveLighting {
  /** Milliseconds on the keyboard's clock; moves on while watching. */
  now = $state(0);
  /** What every LED shows; null when the firmware does not tell. */
  leds = $state.raw<Rgb[] | null>(null);
  private offset = 0;

  constructor(private readonly controller: KeyboardController) {}

  /** Starts following. Returns a function that stops it. */
  watch(): () => void {
    let stopped = false;
    let frame = 0;
    const still = globalThis.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false;
    const draw = () => {
      const now = Math.max(0, performance.now() + this.offset);
      if (Math.abs(now - this.now) >= FRAME_MS) this.now = now;
      frame = requestAnimationFrame(draw);
    };
    if (!still) frame = requestAnimationFrame(draw);
    void this.follow(() => stopped);
    return () => {
      stopped = true;
      cancelAnimationFrame(frame);
    };
  }

  private async follow(stopped: () => boolean): Promise<void> {
    let settingsAt = -Infinity;
    let clockAt = -Infinity;
    while (!stopped() && this.controller.ready) {
      if (document.hidden) {
        await sleep(SETTINGS_MS);
        continue;
      }
      const now = performance.now();
      try {
        if (now - clockAt >= CLOCK_MS) {
          clockAt = now;
          const clock = await this.controller.readClock();
          // The keyboard read its clock halfway through the exchange.
          this.offset = clock - (now + performance.now()) / 2;
        }
        if (now - settingsAt >= SETTINGS_MS) {
          settingsAt = now;
          await this.controller.followMenuValues();
        }
        this.leds = await this.controller.readLeds();
      } catch {
        // Unplugged or busy: the controller reports it, and the next round tries again.
        this.leds = null;
      }
      await sleep(this.leds ? LEDS_MS : SETTINGS_MS);
    }
  }
}
