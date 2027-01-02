import type { CommandChannel } from '$lib/hid/command-channel';
import { UnsupportedCommandError } from '$lib/hid/errors';
import { BUSY } from '$lib/macros/memory';
import { changedChunks, chunkRanges, readU16, readU32, u16, u32 } from './bytes';
import {
  BUFFER_CHUNK_SIZE,
  Command,
  KeyboardValue,
  LEGACY_LIGHTING_IDS,
  ProtocolVersion,
} from './constants';
import { bufferToKeymap, createKeymap, keymapOffset, keymapToBuffer, type Keymap } from './keymap';
import { bytesPerMatrixRow, decodeSwitchMatrix } from './matrix';

const NOT_KEPT = 'The keyboard did not keep the macros it was sent.';

/**
 * Typed client for the VIA raw HID protocol.
 *
 * Each method maps to one protocol feature. Protocol-version differences
 * (legacy lighting ids, matrix offsets) are handled here so callers never need
 * to know which firmware generation they are talking to.
 */
export class ViaClient {
  private constructor(
    private readonly channel: CommandChannel,
    readonly protocolVersion: number,
  ) {}

  /** Reads the protocol version and returns a client bound to it. */
  static async connect(channel: CommandChannel): Promise<ViaClient> {
    const response = await channel.send([Command.GetProtocolVersion]);
    return new ViaClient(channel, readU16(response, 1));
  }

  // ---- keyboard values ------------------------------------------------------

  async getKeyboardValue(id: number, params: readonly number[], length: number): Promise<number[]> {
    const request = [Command.GetKeyboardValue, id, ...params];
    const response = await this.channel.send(request, { echo: request.length });
    return Array.from(response.subarray(request.length, request.length + length));
  }

  async setKeyboardValue(id: number, value: readonly number[]): Promise<void> {
    await this.channel.send([Command.SetKeyboardValue, id, ...value], { echo: 2 });
  }

  /** Milliseconds since the keyboard booted. */
  async getUptime(): Promise<number> {
    return readU32(await this.getKeyboardValue(KeyboardValue.Uptime, [], 4), 0);
  }

  /** `VIA_FIRMWARE_VERSION` set by the keyboard maker (0 when unset). */
  async getFirmwareVersion(): Promise<number> {
    return readU32(await this.getKeyboardValue(KeyboardValue.FirmwareVersion, [], 4), 0);
  }

  /** Packed layout options bitfield. */
  async getLayoutOptions(): Promise<number> {
    return readU32(await this.getKeyboardValue(KeyboardValue.LayoutOptions, [], 4), 0);
  }

  async setLayoutOptions(value: number): Promise<void> {
    await this.setKeyboardValue(KeyboardValue.LayoutOptions, u32(value));
  }

  /** Toggles the keyboard's lighting once; used to identify the device. */
  async setDeviceIndication(value: number): Promise<void> {
    await this.setKeyboardValue(KeyboardValue.DeviceIndication, [value & 0xff]);
  }

  /**
   * Reads which switches are currently pressed as `state[row][col]`.
   * Protocol 12+ firmware accepts a row offset so large matrices can be read
   * in several requests; older firmware returns the whole matrix at once.
   */
  async getSwitchMatrixState(rows: number, cols: number): Promise<boolean[][]> {
    const perRow = bytesPerMatrixRow(cols);
    const rowsPerQuery = Math.floor(BUFFER_CHUNK_SIZE / perRow);
    const bytes: number[] = [];
    if (this.protocolVersion >= ProtocolVersion.MatrixOffset) {
      for (let offset = 0; offset < rows; offset += rowsPerQuery) {
        const count = Math.min(rowsPerQuery, rows - offset);
        bytes.push(
          ...(await this.getKeyboardValue(
            KeyboardValue.SwitchMatrixState,
            [offset],
            count * perRow,
          )),
        );
      }
    } else {
      if (rows > rowsPerQuery) {
        throw new UnsupportedCommandError(Command.GetKeyboardValue, 'matrix too large');
      }
      bytes.push(
        ...(await this.getKeyboardValue(KeyboardValue.SwitchMatrixState, [], rows * perRow)),
      );
    }
    return decodeSwitchMatrix(bytes, rows, cols);
  }

  // ---- dynamic keymap -------------------------------------------------------

  async getLayerCount(): Promise<number> {
    const response = await this.channel.send([Command.DynamicKeymapGetLayerCount]);
    return response[1] ?? 0;
  }

  async getKeycode(layer: number, row: number, col: number): Promise<number> {
    const response = await this.channel.send([Command.DynamicKeymapGetKeycode, layer, row, col], {
      echo: 4,
    });
    return readU16(response, 4);
  }

  async setKeycode(layer: number, row: number, col: number, keycode: number): Promise<void> {
    await this.channel.send([Command.DynamicKeymapSetKeycode, layer, row, col, ...u16(keycode)], {
      echo: 4,
    });
  }

  /**
   * Reads layers of the keymap, from the `first` on. Uses the bulk buffer command
   * and falls back to one request per key on firmware that lacks it.
   */
  async readKeymap(layers: number, rows: number, cols: number, first = 0): Promise<Keymap> {
    try {
      const bytes = await this.readBuffer(
        Command.DynamicKeymapGetBuffer,
        keymapOffset(first, 0, 0, rows, cols),
        layers * rows * cols * 2,
      );
      return bufferToKeymap(bytes, layers, rows, cols);
    } catch (error) {
      if (!(error instanceof UnsupportedCommandError)) throw error;
      const keymap = createKeymap(layers, rows, cols);
      for (let layer = 0; layer < layers; layer++) {
        for (let row = 0; row < rows; row++) {
          for (let col = 0; col < cols; col++) {
            keymap[layer]![row]![col] = await this.getKeycode(first + layer, row, col);
          }
        }
      }
      return keymap;
    }
  }

  /** Writes a complete keymap using the bulk buffer command. */
  async writeKeymap(keymap: Keymap): Promise<void> {
    await this.writeBuffer(Command.DynamicKeymapSetBuffer, 0, keymapToBuffer(keymap));
  }

  /** Restores the keymap compiled into the firmware. */
  async resetKeymap(): Promise<void> {
    await this.channel.send([Command.DynamicKeymapReset]);
  }

  // ---- macros ---------------------------------------------------------------

  async getMacroCount(): Promise<number> {
    const response = await this.channel.send([Command.MacroGetCount]);
    return response[1] ?? 0;
  }

  async getMacroBufferSize(): Promise<number> {
    const response = await this.channel.send([Command.MacroGetBufferSize]);
    return readU16(response, 1);
  }

  async readMacroBuffer(size: number): Promise<Uint8Array> {
    return this.readBuffer(Command.MacroGetBuffer, 0, size);
  }

  /**
   * Makes the macro memory, which is as `now`, as `wanted`. Writing wears it, so only what
   * differs is written. As VIA does, it marks the last byte meanwhile: the firmware plays no
   * macro then, and one that is half written never types garbage. When this is cut off the mark
   * stays, and doing the same again finishes it.
   * @throws when the keyboard does not keep what it is sent.
   */
  async writeMacroBuffer(now: ArrayLike<number>, wanted: readonly number[]): Promise<void> {
    const last = wanted.length - 1;
    const data = wanted.slice(0, last);
    const write = (offset: number, bytes: readonly number[]) =>
      this.writeBuffer(Command.MacroSetBuffer, offset, bytes);

    let left = changedChunks(now, data, BUFFER_CHUNK_SIZE);
    if (!left.length && !now[last]) return;
    if (!now[last]) await write(last, [BUSY]);
    for (let tries = 3; left.length; tries--) {
      if (!tries) throw new Error(NOT_KEPT);
      for (const { offset, length } of left) {
        await write(offset, data.slice(offset, offset + length));
      }
      left = changedChunks(await this.readMacroBuffer(wanted.length), data, BUFFER_CHUNK_SIZE);
    }
    await write(last, [0x00]);
    const [mark] = await this.readBuffer(Command.MacroGetBuffer, last, 1);
    if (mark) throw new Error(NOT_KEPT);
  }

  // ---- custom menus (lighting etc.) ------------------------------------------

  /**
   * Reads a custom-menu value. `command` is the definition's value reference
   * without the id string, e.g. `[3, 1]` for RGB-matrix brightness.
   */
  async getCustomValue(command: readonly number[], length: number): Promise<number[]> {
    const ids = this.customIds(command);
    const header = 1 + ids.length;
    const response = await this.channel.send([Command.CustomGetValue, ...ids], { echo: header });
    return Array.from(response.subarray(header, header + length));
  }

  async setCustomValue(command: readonly number[], value: readonly number[]): Promise<void> {
    const ids = this.customIds(command);
    await this.channel.send([Command.CustomSetValue, ...ids, ...value], { echo: 1 + ids.length });
  }

  /** Persists the channel's values to EEPROM. */
  async saveCustomValues(command: readonly number[]): Promise<void> {
    if (this.protocolVersion >= ProtocolVersion.CustomChannels) {
      await this.channel.send([Command.CustomSave, command[0] ?? 0], { echo: 2 });
    } else {
      await this.channel.send([Command.CustomSave]);
    }
  }

  // ---- maintenance ----------------------------------------------------------

  /**
   * Resets all VIA settings in EEPROM. Only available when the firmware is
   * built with `VIA_EEPROM_ALLOW_RESET`; otherwise this throws
   * {@link UnsupportedCommandError}.
   */
  async resetEeprom(): Promise<void> {
    await this.channel.send([Command.EepromReset]);
  }

  // ---- helpers --------------------------------------------------------------

  private customIds(command: readonly number[]): number[] {
    if (this.protocolVersion >= ProtocolVersion.CustomChannels) return [...command];
    const [channel = -1, valueId = -1] = command;
    const legacy = LEGACY_LIGHTING_IDS[channel]?.[valueId];
    if (legacy === undefined) {
      throw new UnsupportedCommandError(Command.CustomGetValue, 'needs VIA protocol 11 or newer');
    }
    return [legacy];
  }

  private async readBuffer(command: number, offset: number, length: number): Promise<Uint8Array> {
    const out = new Uint8Array(length);
    for (const chunk of chunkRanges(length, BUFFER_CHUNK_SIZE)) {
      const response = await this.channel.send(
        [command, ...u16(offset + chunk.offset), chunk.length],
        { echo: 4 },
      );
      out.set(response.subarray(4, 4 + chunk.length), chunk.offset);
    }
    return out;
  }

  private async writeBuffer(command: number, offset: number, data: readonly number[]) {
    for (const chunk of chunkRanges(data.length, BUFFER_CHUNK_SIZE)) {
      await this.channel.send(
        [
          command,
          ...u16(offset + chunk.offset),
          chunk.length,
          ...data.slice(chunk.offset, chunk.offset + chunk.length),
        ],
        { echo: 4 },
      );
    }
  }
}
