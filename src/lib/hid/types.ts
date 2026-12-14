/**
 * Minimal abstraction over a raw HID device that exchanges fixed-size reports.
 *
 * The real implementation wraps WebHID; the simulated keyboard used for the
 * demo mode and the tests implements the same interface, so everything above
 * this layer is hardware-independent.
 */
export interface RawHidDevice {
  readonly productName: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly opened: boolean;
  open(): Promise<void>;
  close(): Promise<void>;
  /** Sends one output report. `data` is the payload without the report id. */
  sendReport(data: Uint8Array): Promise<void>;
  /** Subscribes to input reports and returns an unsubscribe function. */
  onInputReport(listener: (data: Uint8Array) => void): () => void;
  /** True when `native` refers to this same physical device. */
  matches(native: unknown): boolean;
}
