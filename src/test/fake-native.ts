import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import type { Native, NativeKeyboardInfo } from '$lib/native';

/** The desktop app's Rust core, with a simulated keyboard that can be plugged in and out. */
export class FakeNative implements Native {
  private current: { info: NativeKeyboardInfo; keyboard: SimulatedKeyboard } | null = null;
  private readonly listeners = new Set<(info: NativeKeyboardInfo | null) => void>();

  plug(keyboard: SimulatedKeyboard, name = keyboard.productName): NativeKeyboardInfo {
    const info = {
      path: `fake:${keyboard.vendorId}:${keyboard.productId}`,
      vendorId: keyboard.vendorId,
      productId: keyboard.productId,
      name,
    };
    this.current = { info, keyboard };
    void keyboard.open();
    for (const listener of this.listeners) listener(info);
    return info;
  }

  unplug(): void {
    this.current = null;
    for (const listener of this.listeners) listener(null);
  }

  async keyboard(): Promise<NativeKeyboardInfo | null> {
    return this.current?.info ?? null;
  }

  async onKeyboardChanged(listener: (info: NativeKeyboardInfo | null) => void) {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async viaRequest(command: Uint8Array): Promise<Uint8Array> {
    const keyboard = this.current?.keyboard;
    if (!keyboard) throw new Error('no keyboard is connected');
    return new Promise((resolve) => {
      const stop = keyboard.onInputReport((reply) => {
        stop();
        resolve(reply);
      });
      void keyboard.sendReport(command);
    });
  }
}
