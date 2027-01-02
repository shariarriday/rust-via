import type { RawHidDevice } from '$lib/hid/types';
import type { Rgb } from '$lib/utils/color';
import { readU16, readU32, u16, u32 } from '$lib/via/bytes';
import { Command, KeyboardValue, ProtocolVersion } from '$lib/via/constants';
import { bufferToKeymap, keymapToBuffer, type Keymap } from '$lib/via/keymap';
import { bytesPerMatrixRow, encodeSwitchMatrix } from '$lib/via/matrix';
import { LEDS_COMMAND, LEDS_PER_REPORT } from './light-bar';

const isLedsRequest = (request: Uint8Array) =>
  LEDS_COMMAND.every((byte, i) => request[i + 1] === byte);

export interface SimulatedKeyboardOptions {
  readonly productName?: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly rows: number;
  readonly cols: number;
  readonly layers?: number;
  readonly protocolVersion?: number;
  readonly firmwareVersion?: number;
  readonly macroCount?: number;
  readonly macroBufferSize?: number;
  /** Initial contents of the macro buffer. */
  readonly macroData?: readonly number[];
  /** Keymap restored by "reset keymap"; defaults to all KC_NO. */
  readonly defaultKeymap?: Keymap;
  /**
   * Initial custom-menu values keyed by command bytes, e.g. `"3,1"` for RGB
   * matrix brightness (or the legacy id, e.g. `"128"`, before protocol 11).
   * Channels without an entry answer as unsupported, like real firmware.
   */
  readonly customValues?: Readonly<Record<string, readonly number[]>>;
  /** Command ids answered with `id_unhandled`. */
  readonly unsupportedCommands?: readonly number[];
  /** What the LEDs show, for firmware that can tell (see light-bar.ts). */
  readonly leds?: readonly Rgb[];
  /** Whether `id_eeprom_reset` is enabled (`VIA_EEPROM_ALLOW_RESET`). */
  readonly allowEepromReset?: boolean;
}

/**
 * An in-memory keyboard that speaks the VIA protocol like QMK firmware does.
 * It powers the demo mode and serves as a protocol-accurate test double.
 */
export class SimulatedKeyboard implements RawHidDevice {
  readonly productName: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly rows: number;
  readonly cols: number;
  readonly layers: number;
  readonly protocolVersion: number;

  /** Requests received, for assertions in tests. */
  readonly receivedReports: Uint8Array[] = [];
  /** Values passed to device indication ("identify"). */
  readonly indications: number[] = [];
  /** Channels saved with `id_custom_save`. */
  readonly savedChannels: number[] = [];
  layoutOptions = 0;
  /** How many bytes of the macro memory were written: as in QMK, only those that change. */
  macroWear = 0;

  private isOpen = false;
  private keymapBytes: Uint8Array;
  private readonly defaultKeymapBytes: Uint8Array;
  private readonly macroBuffer: Uint8Array;
  private readonly macroCount: number;
  private readonly customValues = new Map<string, number[]>();
  private readonly supportedChannels = new Set<number>();
  private readonly unsupported: Set<number>;
  private readonly switches: boolean[][];
  /** Presses not yet seen by a matrix read, so short taps are never missed. */
  private readonly unreadPresses: boolean[][];
  private readonly listeners = new Set<(data: Uint8Array) => void>();
  private readonly startedAt = Date.now();
  private readonly options: SimulatedKeyboardOptions;

  constructor(options: SimulatedKeyboardOptions) {
    this.options = options;
    this.productName = options.productName ?? 'Simulated keyboard';
    this.vendorId = options.vendorId;
    this.productId = options.productId;
    this.rows = options.rows;
    this.cols = options.cols;
    this.layers = options.layers ?? 4;
    this.protocolVersion = options.protocolVersion ?? 12;
    this.macroCount = options.macroCount ?? 16;
    this.macroBuffer = new Uint8Array(options.macroBufferSize ?? 1024);
    this.macroBuffer.set((options.macroData ?? []).slice(0, this.macroBuffer.length));
    const size = this.layers * this.rows * this.cols * 2;
    this.defaultKeymapBytes = new Uint8Array(size);
    if (options.defaultKeymap) {
      this.defaultKeymapBytes.set(keymapToBuffer(options.defaultKeymap).slice(0, size));
    }
    this.keymapBytes = this.defaultKeymapBytes.slice();
    for (const [key, value] of Object.entries(options.customValues ?? {})) {
      this.customValues.set(key, [...value]);
      this.supportedChannels.add(Number(key.split(',')[0]));
    }
    this.unsupported = new Set(options.unsupportedCommands ?? []);
    this.switches = Array.from({ length: this.rows }, () =>
      new Array<boolean>(this.cols).fill(false),
    );
    this.unreadPresses = this.switches.map((row) => row.slice());
  }

  get opened(): boolean {
    return this.isOpen;
  }

  /** Current keymap as stored in "EEPROM". */
  get keymap(): Keymap {
    return bufferToKeymap(this.keymapBytes, this.layers, this.rows, this.cols);
  }

  /** Current macro buffer contents. */
  get macroBytes(): Uint8Array {
    return this.macroBuffer.slice();
  }

  customValue(key: string): number[] | undefined {
    return this.customValues.get(key)?.slice();
  }

  /** Changes a value from the keyboard's side, as its own lighting keys do. */
  setCustomValue(key: string, value: readonly number[]): void {
    this.customValues.set(key, [...value]);
  }

  /** Presses or releases a switch, as seen by the matrix tester. */
  setSwitch(row: number, col: number, pressed: boolean): void {
    const line = this.switches[row];
    if (!line || col < 0 || col >= this.cols) return;
    line[col] = pressed;
    if (pressed) this.unreadPresses[row]![col] = true;
  }

  async open(): Promise<void> {
    this.isOpen = true;
  }

  async close(): Promise<void> {
    this.isOpen = false;
  }

  matches(native: unknown): boolean {
    return native === this;
  }

  onInputReport(listener: (data: Uint8Array) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  async sendReport(data: Uint8Array): Promise<void> {
    if (!this.isOpen) throw new Error('The device is not open.');
    if (data.length !== 32) throw new RangeError(`Reports must be 32 bytes, got ${data.length}.`);
    const request = Uint8Array.from(data);
    this.receivedReports.push(request);
    const response = this.handle(request);
    // Without a timer: a test that searches the page over and over would let only one go off after
    // each search, and connecting takes many answers.
    queueMicrotask(() => this.listeners.forEach((listener) => listener(response.slice())));
  }

  private handle(request: Uint8Array): Uint8Array {
    const res = request.slice();
    const command = request[0] ?? 0;
    if (this.unsupported.has(command)) return this.unhandled(res);

    switch (command) {
      case Command.GetProtocolVersion:
        res.set(u16(this.protocolVersion), 1);
        return res;
      case Command.GetKeyboardValue:
        return this.getKeyboardValue(res);
      case Command.SetKeyboardValue:
        return this.setKeyboardValue(res);
      case Command.DynamicKeymapGetKeycode: {
        const offset = this.keyOffset(res[1] ?? 0, res[2] ?? 0, res[3] ?? 0);
        if (offset < 0) return this.unhandled(res);
        res[4] = this.keymapBytes[offset] ?? 0;
        res[5] = this.keymapBytes[offset + 1] ?? 0;
        return res;
      }
      case Command.DynamicKeymapSetKeycode: {
        const offset = this.keyOffset(res[1] ?? 0, res[2] ?? 0, res[3] ?? 0);
        if (offset >= 0) this.keymapBytes.set([res[4] ?? 0, res[5] ?? 0], offset);
        return res;
      }
      case Command.DynamicKeymapReset:
        this.keymapBytes = this.defaultKeymapBytes.slice();
        return res;
      case Command.DynamicKeymapGetLayerCount:
        res[1] = this.layers;
        return res;
      case Command.DynamicKeymapGetBuffer:
        return this.readBuffer(res, this.keymapBytes);
      case Command.DynamicKeymapSetBuffer:
        return this.writeBuffer(res, this.keymapBytes);
      case Command.MacroGetCount:
        res[1] = this.macroCount;
        return res;
      case Command.MacroGetBufferSize:
        res.set(u16(this.macroBuffer.length), 1);
        return res;
      case Command.MacroGetBuffer:
        return this.readBuffer(res, this.macroBuffer);
      case Command.MacroSetBuffer:
        return this.wear(() => this.writeBuffer(res, this.macroBuffer));
      case Command.MacroReset:
        this.wear(() => this.macroBuffer.fill(0));
        return res;
      case Command.CustomGetValue:
      case Command.CustomSetValue:
      case Command.CustomSave:
        return this.customValueCommand(res);
      case Command.EepromReset:
        if (!this.options.allowEepromReset) return this.unhandled(res);
        this.keymapBytes = this.defaultKeymapBytes.slice();
        this.macroBuffer.fill(0);
        return res;
      default:
        return this.unhandled(res);
    }
  }

  private wear<T>(write: () => T): T {
    const before = this.macroBuffer.slice();
    const result = write();
    this.macroWear += before.filter((byte, i) => byte !== this.macroBuffer[i]).length;
    return result;
  }

  private unhandled(res: Uint8Array): Uint8Array {
    res[0] = Command.Unhandled;
    return res;
  }

  private keyOffset(layer: number, row: number, col: number): number {
    if (layer >= this.layers || row >= this.rows || col >= this.cols) return -1;
    return ((layer * this.rows + row) * this.cols + col) * 2;
  }

  private getKeyboardValue(res: Uint8Array): Uint8Array {
    switch (res[1]) {
      case KeyboardValue.Uptime:
        res.set(u32(Date.now() - this.startedAt), 2);
        return res;
      case KeyboardValue.LayoutOptions:
        res.set(u32(this.layoutOptions), 2);
        return res;
      case KeyboardValue.FirmwareVersion:
        res.set(u32(this.options.firmwareVersion ?? 0), 2);
        return res;
      case KeyboardValue.SwitchMatrixState: {
        const perRow = bytesPerMatrixRow(this.cols);
        if (this.protocolVersion >= ProtocolVersion.MatrixOffset) {
          const offset = res[2] ?? 0;
          const rowsPerReply = Math.floor(28 / perRow);
          const rows = this.readSwitches(offset, rowsPerReply);
          res.set(encodeSwitchMatrix(rows, this.cols), 3);
        } else {
          res.set(encodeSwitchMatrix(this.readSwitches(0, this.rows), this.cols).slice(0, 30), 2);
        }
        return res;
      }
      default:
        return this.unhandled(res);
    }
  }

  /** Current switch state, including presses released since the last read. */
  private readSwitches(offset: number, count: number): boolean[][] {
    return this.switches.slice(offset, offset + count).map((row, i) => {
      const unread = this.unreadPresses[offset + i]!;
      const state = row.map((pressed, col) => pressed || unread[col] === true);
      unread.fill(false);
      return state;
    });
  }

  private setKeyboardValue(res: Uint8Array): Uint8Array {
    switch (res[1]) {
      case KeyboardValue.LayoutOptions:
        this.layoutOptions = readU32(res, 2);
        return res;
      case KeyboardValue.DeviceIndication:
        this.indications.push(res[2] ?? 0);
        return res;
      default:
        return this.unhandled(res);
    }
  }

  private readBuffer(res: Uint8Array, source: Uint8Array): Uint8Array {
    const offset = readU16(res, 1);
    const size = Math.min(res[3] ?? 0, 28);
    for (let i = 0; i < size; i++) res[4 + i] = source[offset + i] ?? 0;
    return res;
  }

  private writeBuffer(res: Uint8Array, target: Uint8Array): Uint8Array {
    const offset = readU16(res, 1);
    const size = Math.min(res[3] ?? 0, 28);
    for (let i = 0; i < size && offset + i < target.length; i++)
      target[offset + i] = res[4 + i] ?? 0;
    return res;
  }

  private readLeds(res: Uint8Array, leds: readonly Rgb[]): Uint8Array {
    const found = leds.slice(res[3] ?? 0).slice(0, LEDS_PER_REPORT);
    if (!found.length) return this.unhandled(res);
    res.set([0x52, 0x56, 1, found.length, ...found.flatMap(({ r, g, b }) => [r, g, b])], 4);
    return res;
  }

  /** QMK confirms brightness and colour while its lighting is off, but ignores them. */
  private isIgnored(key: string): boolean {
    const [channel, id] = key.split(',');
    const needsLight = (channel === '2' || channel === '3') && (id === '1' || id === '4');
    return needsLight && this.customValues.get(`${channel},2`)?.[0] === 0;
  }

  private customValueCommand(res: Uint8Array): Uint8Array {
    const command = res[0];
    const legacy = this.protocolVersion < ProtocolVersion.CustomChannels;
    if (command === Command.CustomSave) {
      if (!legacy) {
        const channel = res[1] ?? 0;
        if (!this.supportedChannels.has(channel)) return this.unhandled(res);
        this.savedChannels.push(channel);
      } else {
        this.savedChannels.push(-1);
      }
      return res;
    }
    if (command === Command.CustomGetValue && this.options.leds && isLedsRequest(res)) {
      return this.readLeds(res, this.options.leds);
    }
    const key = legacy ? String(res[1]) : `${res[1]},${res[2]}`;
    const dataStart = legacy ? 2 : 3;
    const stored = this.customValues.get(key);
    if (!stored) return this.unhandled(res);
    if (command === Command.CustomGetValue) {
      res.set(stored.slice(0, 32 - dataStart), dataStart);
    } else if (!this.isIgnored(key)) {
      this.customValues.set(key, Array.from(res.subarray(dataStart, dataStart + stored.length)));
    }
    return res;
  }
}
