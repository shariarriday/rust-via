import type { RawHidDevice } from './types';

/** Raw HID usage page / usage used by QMK's VIA interface. */
export const VIA_USAGE_PAGE = 0xff60;
export const VIA_USAGE = 0x61;
export const VIA_DEVICE_FILTER: HIDDeviceFilter = { usagePage: VIA_USAGE_PAGE, usage: VIA_USAGE };

/** WebHID is available in Chromium-based desktop browsers (Chrome, Edge, Opera, Brave). */
export function getWebHid(): HID | null {
  return typeof navigator !== 'undefined' && 'hid' in navigator && navigator.hid
    ? navigator.hid
    : null;
}

/** True if the HID device exposes the VIA raw HID collection. */
export function hasViaInterface(device: HIDDevice): boolean {
  return device.collections.some(
    (collection) => collection.usagePage === VIA_USAGE_PAGE && collection.usage === VIA_USAGE,
  );
}

/** {@link RawHidDevice} backed by a WebHID `HIDDevice`. */
export class WebHidDevice implements RawHidDevice {
  constructor(readonly device: HIDDevice) {}

  get productName(): string {
    return this.device.productName || 'Unknown keyboard';
  }

  get vendorId(): number {
    return this.device.vendorId;
  }

  get productId(): number {
    return this.device.productId;
  }

  get opened(): boolean {
    return this.device.opened;
  }

  async open(): Promise<void> {
    if (!this.device.opened) await this.device.open();
  }

  async close(): Promise<void> {
    if (this.device.opened) await this.device.close();
  }

  async sendReport(data: Uint8Array): Promise<void> {
    // VIA's raw HID interface does not use report ids.
    await this.device.sendReport(0, new Uint8Array(data));
  }

  onInputReport(listener: (data: Uint8Array) => void): () => void {
    const handler = (event: HIDInputReportEvent) => {
      const view = event.data;
      listener(
        new Uint8Array(view.buffer.slice(view.byteOffset, view.byteOffset + view.byteLength)),
      );
    };
    this.device.addEventListener('inputreport', handler);
    return () => this.device.removeEventListener('inputreport', handler);
  }

  matches(native: unknown): boolean {
    return native === this.device;
  }
}

/**
 * Opens the browser's device chooser, filtered to keyboards with a VIA
 * interface. Resolves to `null` if the user closes the chooser.
 */
export async function requestViaDevice(hid: HID): Promise<WebHidDevice | null> {
  const devices = await hid.requestDevice({ filters: [VIA_DEVICE_FILTER] });
  const device = devices.find(hasViaInterface) ?? devices[0];
  return device ? new WebHidDevice(device) : null;
}

/** Devices the user has already granted this site access to. */
export async function getAuthorizedViaDevices(hid: HID): Promise<WebHidDevice[]> {
  const devices = await hid.getDevices();
  return devices.filter(hasViaInterface).map((device) => new WebHidDevice(device));
}
