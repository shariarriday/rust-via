import type { KeyboardDefinition } from '$lib/definition/types';
import { vendorProductId } from '$lib/definition/types';
import type { KeycodeCodec } from '$lib/keycodes/codec';
import { formatMacroText, parseMacroText } from '$lib/macros/text';
import type { MacroAction } from '$lib/macros/types';
import type { Keymap } from '$lib/via/keymap';

export const BACKUP_APP_NAME = 'nut65-configurator';
export const BACKUP_VERSION = 1;

/**
 * Saved keyboard configuration. The core fields (`name`, `vendorProductId`,
 * `layers`, `macros`) follow the layout files saved by VIA; keycodes are
 * stored as QMK names so the file stays readable and portable between
 * firmware versions.
 */
export interface LayoutBackupFile {
  name: string;
  vendorProductId: number;
  /** One array per layer, `rows * cols` keycode names in row-major order. */
  layers: string[][];
  macros?: string[];
  layoutOptions?: number;
  /** Lighting and other custom-menu values, keyed by value id. */
  customValues?: Record<string, number[]>;
  app?: {
    name: string;
    version: number;
    protocolVersion: number;
    exportedAt: string;
  };
}

export interface BackupContents {
  /** Layers from the file, in order (may be fewer than the keyboard has). */
  layers: Keymap;
  macros: MacroAction[][] | null;
  layoutOptions: number | null;
  customValues: Record<string, number[]>;
}

export class BackupError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'BackupError';
  }
}

export interface CreateBackupInput {
  definition: KeyboardDefinition;
  codec: KeycodeCodec;
  keymap: Keymap;
  /** Null when nobody knows them for sure, which leaves them out. */
  macros: readonly (readonly MacroAction[])[] | null;
  layoutOptions: number | null;
  customValues: Readonly<Record<string, readonly number[]>>;
  now?: Date;
}

export function createBackup(input: CreateBackupInput): LayoutBackupFile {
  const { definition, codec } = input;
  const file: LayoutBackupFile = {
    name: definition.name,
    vendorProductId: vendorProductId(definition.vendorId, definition.productId),
    layers: input.keymap.map((layer) =>
      layer.flatMap((row) => row.map((code) => codec.format(code))),
    ),
    ...(input.macros && {
      macros: input.macros.map((macro) => formatMacroText(macro, (code) => codec.format(code))),
    }),
    customValues: Object.fromEntries(
      Object.entries(input.customValues).map(([id, bytes]) => [id, [...bytes]]),
    ),
    app: {
      name: BACKUP_APP_NAME,
      version: BACKUP_VERSION,
      protocolVersion: codec.protocolVersion,
      exportedAt: (input.now ?? new Date()).toISOString(),
    },
  };
  if (input.layoutOptions !== null && definition.layoutOptions.length > 0) {
    file.layoutOptions = input.layoutOptions;
  }
  return file;
}

export function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

export interface ParseBackupContext {
  definition: KeyboardDefinition;
  codec: KeycodeCodec;
  layerCount: number;
  macroCount: number;
}

/**
 * Validates a backup file against the connected keyboard.
 * @throws {BackupError} when the file does not fit the keyboard.
 */
export function parseBackup(
  json: unknown,
  context: ParseBackupContext,
): { contents: BackupContents; warnings: string[] } {
  const { definition, codec } = context;
  const { rows, cols } = definition.matrix;
  const warnings: string[] = [];

  if (!isRecord(json)) throw new BackupError('This is not a keyboard backup file.');
  const expectedId = vendorProductId(definition.vendorId, definition.productId);
  if (json.vendorProductId !== expectedId) {
    const name = typeof json.name === 'string' ? ` "${json.name}"` : '';
    throw new BackupError(`This backup is for a different keyboard${name}.`);
  }
  if (!Array.isArray(json.layers) || json.layers.length === 0) {
    throw new BackupError('The backup does not contain any layers.');
  }

  let rawLayers = json.layers as unknown[];
  if (rawLayers.length > context.layerCount) {
    warnings.push(
      `The backup has ${rawLayers.length} layers but the keyboard has ${context.layerCount}; extra layers were skipped.`,
    );
    rawLayers = rawLayers.slice(0, context.layerCount);
  }

  const problems: string[] = [];
  const layers: Keymap = rawLayers.map((layer, layerIndex) => {
    if (!Array.isArray(layer) || layer.length !== rows * cols) {
      throw new BackupError(
        `Layer ${layerIndex} must contain ${rows * cols} keys (${rows} rows x ${cols} columns).`,
      );
    }
    return Array.from({ length: rows }, (_, row) =>
      Array.from({ length: cols }, (_, col) => {
        const value: unknown = layer[row * cols + col];
        if (typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 0xffff) {
          return value;
        }
        try {
          return codec.parse(String(value));
        } catch (error) {
          problems.push(`layer ${layerIndex}, key ${row},${col}: ${(error as Error).message}`);
          return 0;
        }
      }),
    );
  });

  let macros: MacroAction[][] | null = null;
  if (json.macros !== undefined) {
    if (!Array.isArray(json.macros) || !json.macros.every((m) => typeof m === 'string')) {
      throw new BackupError('"macros" must be a list of macro texts.');
    }
    const texts = json.macros as string[];
    if (texts.length > context.macroCount && texts.slice(context.macroCount).some(Boolean)) {
      warnings.push(
        `The keyboard has room for ${context.macroCount} macros; those after M${context.macroCount - 1} were skipped.`,
      );
    }
    macros = texts.slice(0, context.macroCount).map((text, index) => {
      try {
        return parseMacroText(text, (name) => codec.parse(name));
      } catch (error) {
        problems.push(`macro M${index}: ${(error as Error).message}`);
        return [];
      }
    });
  }

  if (problems.length > 0) {
    const shown = problems.slice(0, 5).join('; ');
    const more = problems.length > 5 ? ` (and ${problems.length - 5} more)` : '';
    throw new BackupError(`The backup contains invalid entries: ${shown}${more}.`);
  }

  const customValues: Record<string, number[]> = {};
  if (isRecord(json.customValues)) {
    for (const [id, bytes] of Object.entries(json.customValues)) {
      if (
        Array.isArray(bytes) &&
        bytes.every((b) => Number.isInteger(b) && (b as number) >= 0 && (b as number) <= 255)
      ) {
        customValues[id] = bytes as number[];
      } else {
        warnings.push(`Ignored invalid value for "${id}".`);
      }
    }
  }

  const layoutOptions =
    typeof json.layoutOptions === 'number' && Number.isInteger(json.layoutOptions)
      ? json.layoutOptions >>> 0
      : null;

  return { contents: { layers, macros, layoutOptions, customValues }, warnings };
}
