import type { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { VIA_USAGE, VIA_USAGE_PAGE } from '$lib/hid/webhid';

/**
 * A WebHID `HIDDevice` stand-in that forwards reports to a simulated keyboard,
 * so the real WebHID adapter can be tested end to end.
 */
export class FakeHidDevice extends EventTarget {
  opened = false;
  readonly productName: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly collections: { usagePage: number; usage: number }[];
  readonly sentReportIds: number[] = [];

  constructor(
    readonly keyboard: SimulatedKeyboard,
    options: { via?: boolean; productName?: string } = {},
  ) {
    super();
    this.productName = options.productName ?? keyboard.productName;
    this.vendorId = keyboard.vendorId;
    this.productId = keyboard.productId;
    this.collections =
      options.via === false
        ? [{ usagePage: 0x01, usage: 0x06 }]
        : [{ usagePage: VIA_USAGE_PAGE, usage: VIA_USAGE }];
    keyboard.onInputReport((data) => {
      const event = new Event('inputreport') as Event & { data: DataView };
      // Offset view into a larger buffer, like browsers may deliver.
      const buffer = new Uint8Array(data.length + 4);
      buffer.set(data, 2);
      event.data = new DataView(buffer.buffer, 2, data.length);
      this.dispatchEvent(event);
    });
  }

  async open(): Promise<void> {
    this.opened = true;
    await this.keyboard.open();
  }

  async close(): Promise<void> {
    this.opened = false;
    await this.keyboard.close();
  }

  async sendReport(reportId: number, data: BufferSource): Promise<void> {
    this.sentReportIds.push(reportId);
    const bytes =
      data instanceof ArrayBuffer
        ? new Uint8Array(data)
        : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    await this.keyboard.sendReport(bytes);
  }

  asHidDevice(): HIDDevice {
    return this as unknown as HIDDevice;
  }
}

/** A `navigator.hid` stand-in. */
export class FakeHid extends EventTarget {
  granted: FakeHidDevice[] = [];
  chooserResult: FakeHidDevice[] = [];
  readonly requests: HIDDeviceRequestOptions[] = [];

  async getDevices(): Promise<HIDDevice[]> {
    return this.granted.map((device) => device.asHidDevice());
  }

  async requestDevice(options: HIDDeviceRequestOptions): Promise<HIDDevice[]> {
    this.requests.push(options);
    return this.chooserResult.map((device) => device.asHidDevice());
  }

  emit(type: 'connect' | 'disconnect', device: FakeHidDevice): void {
    const event = new Event(type) as Event & { device: HIDDevice };
    event.device = device.asHidDevice();
    this.dispatchEvent(event);
  }

  asHid(): HID {
    return this as unknown as HID;
  }
}
