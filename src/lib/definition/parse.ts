import { parseHexId } from '$lib/utils/hex';
import { DefinitionError } from './errors';
import { parseKle } from './kle';
import { parseLayoutLabels } from './layout-options';
import { parseMenus } from './menus';
import type { CustomKeycodeDef, KeyboardDefinition } from './types';

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function matrixSize(value: unknown, field: string): number {
  if (typeof value !== 'number' || !Number.isInteger(value) || value < 1 || value > 255) {
    throw new DefinitionError(`matrix.${field} must be an integer between 1 and 255.`);
  }
  return value;
}

function parseCustomKeycodes(raw: unknown): CustomKeycodeDef[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new DefinitionError('customKeycodes must be an array.');
  return raw.map((entry: unknown, index) => {
    if (!isRecord(entry) || typeof entry.name !== 'string' || entry.name.trim() === '') {
      throw new DefinitionError(`customKeycodes[${index}] needs a "name".`);
    }
    const name = entry.name.trim();
    return {
      name,
      title: typeof entry.title === 'string' && entry.title ? entry.title : name,
      shortName: typeof entry.shortName === 'string' && entry.shortName ? entry.shortName : name,
    };
  });
}

/**
 * Validates and normalises a VIA v3 keyboard definition (the JSON file that
 * keyboard makers publish for VIA).
 *
 * @throws {DefinitionError} with a human-readable message when invalid.
 */
export function parseDefinition(json: unknown): KeyboardDefinition {
  if (!isRecord(json)) throw new DefinitionError('A VIA definition must be a JSON object.');

  const name = typeof json.name === 'string' ? json.name.trim() : '';
  if (!name) throw new DefinitionError('The definition needs a "name".');

  const vendorId = parseHexId(json.vendorId);
  const productId = parseHexId(json.productId);
  if (vendorId === null) throw new DefinitionError('vendorId must be a hex string like "0x342D".');
  if (productId === null) {
    throw new DefinitionError('productId must be a hex string like "0xE51A".');
  }

  if (!isRecord(json.matrix)) throw new DefinitionError('The definition needs a "matrix".');
  const rows = matrixSize(json.matrix.rows, 'rows');
  const cols = matrixSize(json.matrix.cols, 'cols');

  if (!isRecord(json.layouts) || !Array.isArray(json.layouts.keymap)) {
    throw new DefinitionError('The definition needs "layouts.keymap" (KLE layout data).');
  }
  if ('lighting' in json && !('menus' in json)) {
    throw new DefinitionError(
      'This looks like a VIA v2 definition. Please use the v3 definition (with "menus").',
    );
  }

  const warnings: string[] = [];
  const kle = parseKle(json.layouts.keymap);
  warnings.push(...kle.warnings);
  if (kle.keys.length === 0) throw new DefinitionError('The layout does not contain any keys.');

  const layoutOptions = parseLayoutLabels(json.layouts.labels);
  for (const key of kle.keys) {
    if (key.row >= rows || key.col >= cols) {
      throw new DefinitionError(
        `Key "${key.row},${key.col}" is outside the ${rows}x${cols} matrix.`,
      );
    }
    if (key.option && key.option.group >= layoutOptions.length) {
      throw new DefinitionError(
        `Key "${key.row},${key.col}" uses layout option ${key.option.group}, which is not declared in layouts.labels.`,
      );
    }
  }

  return {
    name,
    vendorId,
    productId,
    matrix: { rows, cols },
    keys: kle.keys,
    layoutOptions,
    menus: parseMenus(json.menus, warnings),
    keycodeGroups: Array.isArray(json.keycodes)
      ? json.keycodes.filter((group): group is string => typeof group === 'string')
      : [],
    customKeycodes: parseCustomKeycodes(json.customKeycodes),
    warnings,
  };
}
