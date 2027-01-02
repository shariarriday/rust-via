import type { RawHidDevice } from '$lib/hid/types';
import { isSameKeyboard, type Native, type NativeKeyboardInfo } from './index';

/**
 * A keyboard reached through the desktop app's Rust core. Each report sent is
 * answered by Rust with the keyboard's reply, which is delivered as an input
 * report so the usual command channel can match it.
 */
export class NativeKeyboard implements RawHidDevice {
  readonly productName: string;
  readonly vendorId: number;
  readonly productId: number;
  opened = false;
  private readonly listeners = new Set<(data: Uint8Array) => void>();

  constructor(
    private readonly native: Native,
    readonly info: NativeKeyboardInfo,
  ) {
    this.productName = info.name;
    this.vendorId = info.vendorId;
    this.productId = info.productId;
  }

  async open(): Promise<void> {
    this.opened = true;
  }

  async close(): Promise<void> {
    this.opened = false;
  }

  async sendReport(data: Uint8Array): Promise<void> {
    const reply = await this.native.viaRequest(data, this.info);
    for (const listener of this.listeners) listener(reply);
  }

  onInputReport(listener: (data: Uint8Array) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  matches(other: unknown): boolean {
    return isSameKeyboard(other as NativeKeyboardInfo | null, this.info);
  }
}
