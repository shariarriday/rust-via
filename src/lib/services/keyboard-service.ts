import { collectControls, type MenuControl } from '$lib/definition/menus';
import type { KeyboardDefinition } from '$lib/definition/types';
import { readBar, readLeds, type LightBar } from '$lib/device/light-bar';
import { modelOf } from '$lib/device/models';
import { UnsupportedCommandError } from '$lib/hid/errors';
import { decodeMacroBuffer, encodeMacroBuffer } from '$lib/macros/buffer';
import { MacroError, type MacroAction } from '$lib/macros/types';
import { sleep } from '$lib/utils/async';
import type { Rgb } from '$lib/utils/color';
import type { ViaClient } from '$lib/via/client';
import type { Keymap } from '$lib/via/keymap';

/** Static facts about the connected keyboard, read once on connect. */
export interface DeviceInfo {
  readonly protocolVersion: number;
  readonly layerCount: number;
  readonly macroCount: number;
  readonly macroBufferSize: number;
  readonly firmwareVersion: number | null;
  readonly layoutOptions: number | null;
}

export interface MenuValues {
  readonly values: Record<string, number[]>;
  readonly lightBar: LightBar | null;
  /** Value ids the firmware refused (not built into this firmware). */
  readonly unsupported: readonly string[];
}

/** Calls `fn`, returning `fallback` if the firmware does not support it. */
async function optional<T>(fn: () => Promise<T>, fallback: T): Promise<T> {
  try {
    return await fn();
  } catch (error) {
    if (error instanceof UnsupportedCommandError) return fallback;
    throw error;
  }
}

/**
 * Keyboard operations expressed in terms of the definition (matrix size,
 * menus) on top of the raw protocol client. Holds no UI state.
 */
export class KeyboardService {
  constructor(
    readonly client: ViaClient,
    readonly definition: KeyboardDefinition,
  ) {}

  get rows(): number {
    return this.definition.matrix.rows;
  }

  get cols(): number {
    return this.definition.matrix.cols;
  }

  async readInfo(): Promise<DeviceInfo> {
    const layerCount = await this.client.getLayerCount();
    const macroCount = await optional(() => this.client.getMacroCount(), 0);
    const macroBufferSize =
      macroCount > 0 ? await optional(() => this.client.getMacroBufferSize(), 0) : 0;
    const firmwareVersion = await optional(() => this.client.getFirmwareVersion(), null);
    const layoutOptions =
      this.definition.layoutOptions.length > 0
        ? await optional(() => this.client.getLayoutOptions(), null)
        : null;
    return {
      protocolVersion: this.client.protocolVersion,
      layerCount,
      macroCount,
      macroBufferSize,
      firmwareVersion,
      layoutOptions,
    };
  }

  readKeymap(layerCount: number): Promise<Keymap> {
    return this.client.readKeymap(layerCount, this.rows, this.cols);
  }

  async readLayer(layer: number): Promise<number[][]> {
    const [keys] = await this.client.readKeymap(1, this.rows, this.cols, layer);
    return keys ?? [];
  }

  /** Writes whole layers (used when restoring a backup). */
  writeLayers(layers: Keymap, current: Keymap): Promise<void> {
    const merged = current.map((layer, index) => layers[index] ?? layer);
    return this.client.writeKeymap(merged);
  }

  async readMacros(info: DeviceInfo): Promise<MacroAction[][]> {
    if (info.macroCount === 0 || info.macroBufferSize === 0) return [];
    const bytes = await this.client.readMacroBuffer(info.macroBufferSize);
    return decodeMacroBuffer(bytes, info.macroCount, info.protocolVersion);
  }

  /** Bytes the macros need in the firmware buffer. */
  macroSize(macros: readonly (readonly MacroAction[])[]): number {
    return encodeMacroBuffer(macros, this.client.protocolVersion).length;
  }

  /** @throws {MacroError} when the keyboard has no room for them. */
  encodeMacros(macros: readonly (readonly MacroAction[])[], info: DeviceInfo): number[] {
    const padded = Array.from({ length: info.macroCount }, (_, i) => macros[i] ?? []);
    const bytes = encodeMacroBuffer(padded, info.protocolVersion);
    if (bytes.length > info.macroBufferSize) {
      throw new MacroError(
        `The macros need ${bytes.length} bytes but the keyboard only has room for ${info.macroBufferSize}.`,
      );
    }
    return bytes;
  }

  async writeMacros(macros: readonly (readonly MacroAction[])[], info: DeviceInfo): Promise<void> {
    await this.client.writeMacroBuffer(this.encodeMacros(macros, info), info.macroBufferSize);
  }

  controls(): MenuControl[] {
    return collectControls(this.definition.menus);
  }

  /** Reads every menu value. Leaves out what the firmware refused `before`. */
  async readMenuValues(before?: Omit<MenuValues, 'values'>): Promise<MenuValues> {
    const values: Record<string, number[]> = {};
    const unsupported: string[] = [...(before?.unsupported ?? [])];
    for (const control of this.controls()) {
      if (unsupported.includes(control.id)) continue;
      try {
        values[control.id] = await this.client.getCustomValue(control.command, control.width);
      } catch (error) {
        if (!(error instanceof UnsupportedCommandError)) throw error;
        unsupported.push(control.id);
      }
    }
    const { vendorId, productId } = this.definition;
    const lightBar =
      before?.lightBar === null ? null : await readBar(this.client, vendorId, productId);
    return { values, unsupported, lightBar };
  }

  /** What every LED shows; null when the firmware does not tell. */
  async readLeds(): Promise<Rgb[] | null> {
    const { ledCount } = modelOf(this.definition.vendorId, this.definition.productId);
    return ledCount ? optional(() => readLeds(this.client, ledCount), null) : null;
  }

  setMenuValue(control: Pick<MenuControl, 'command'>, value: readonly number[]): Promise<void> {
    return this.client.setCustomValue(control.command, value);
  }

  saveMenuValues(control: Pick<MenuControl, 'command'>): Promise<void> {
    return this.client.saveCustomValues(control.command);
  }

  readMatrix(): Promise<boolean[][]> {
    return this.client.getSwitchMatrixState(this.rows, this.cols);
  }

  /**
   * Blinks the keyboard: QMK toggles the lighting on every indication, so six
   * calls 200 ms apart flash it three times and leave it as it was.
   */
  async identify(intervalMs = 200): Promise<void> {
    for (let i = 0; i < 6; i++) {
      await this.client.setDeviceIndication(i);
      if (i < 5) await sleep(intervalMs);
    }
  }
}
