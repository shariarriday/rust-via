import type { LayoutKey, LayoutOptionRef } from './types';
import { DefinitionError } from './errors';

/**
 * KLE stores up to 12 legends per key in an order that depends on the
 * alignment flags (`a`). This table (from kle-serial) maps the serialised
 * position to the canonical one: 0 = top-left, 8 = bottom-right.
 */
const LABEL_MAP: readonly (readonly number[])[] = [
  [0, 6, 2, 8, 9, 11, 3, 5, 1, 4, 7, 10],
  [1, 7, -1, -1, 9, 11, 4, -1, -1, -1, -1, 10],
  [3, -1, 5, -1, 9, 11, -1, -1, 4, -1, -1, 10],
  [4, -1, -1, -1, 9, 11, -1, -1, -1, -1, -1, 10],
  [0, 6, 2, 8, 10, -1, 3, 5, 1, 4, 7, -1],
  [1, 7, -1, -1, 10, -1, 4, -1, -1, -1, -1, -1],
  [3, -1, 5, -1, 10, -1, -1, -1, 4, -1, -1, -1],
  [4, -1, -1, -1, 10, -1, -1, -1, -1, -1, -1, -1],
];

/** Reorders serialised KLE legends into canonical positions. */
export function alignLabels(labels: readonly string[], align: number): string[] {
  const map = LABEL_MAP[align] ?? LABEL_MAP[4]!;
  const out: string[] = [];
  labels.forEach((label, i) => {
    const target = map[i];
    if (label && target !== undefined && target >= 0) out[target] = label;
  });
  return out;
}

const PAIR = /^\s*(\d+)\s*,\s*(\d+)\s*$/;

interface CursorState {
  x: number;
  y: number;
  w: number;
  h: number;
  x2: number;
  y2: number;
  w2: number;
  h2: number;
  r: number;
  rx: number;
  ry: number;
  a: number;
  decal: boolean;
}

export interface KleParseResult {
  readonly keys: LayoutKey[];
  readonly warnings: string[];
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function num(value: unknown): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) ? value : undefined;
}

/**
 * Parses VIA's `layouts.keymap` (Keyboard Layout Editor raw data).
 *
 * In a VIA layout the top-left legend of each key is `"row,col"` and the
 * bottom-right legend, when present, is the layout option `"group,choice"`.
 */
export function parseKle(rows: readonly unknown[]): KleParseResult {
  const keys: LayoutKey[] = [];
  const warnings: string[] = [];
  const cur: CursorState = {
    x: 0,
    y: 0,
    w: 1,
    h: 1,
    x2: 0,
    y2: 0,
    w2: 0,
    h2: 0,
    r: 0,
    rx: 0,
    ry: 0,
    a: 4,
    decal: false,
  };
  let clusterX = 0;
  let clusterY = 0;

  rows.forEach((row, rowIndex) => {
    if (!Array.isArray(row)) {
      // The first entry of a KLE file may be keyboard metadata.
      if (rowIndex === 0 && isRecord(row)) return;
      throw new DefinitionError(`layouts.keymap[${rowIndex}] must be an array.`);
    }
    row.forEach((item: unknown, itemIndex) => {
      if (typeof item === 'string') {
        if (!cur.decal) {
          const key = createKey(item, cur, keys.length);
          if (key) keys.push(key);
          else {
            warnings.push(
              `Skipped key ${rowIndex + 1}:${itemIndex + 1} ("${item.split('\n')[0] ?? ''}") without a "row,col" legend.`,
            );
          }
        }
        cur.x += cur.w;
        cur.w = 1;
        cur.h = 1;
        cur.x2 = 0;
        cur.y2 = 0;
        cur.w2 = 0;
        cur.h2 = 0;
        cur.decal = false;
        return;
      }
      if (!isRecord(item)) {
        throw new DefinitionError(
          `layouts.keymap[${rowIndex}][${itemIndex}] is not a key or object.`,
        );
      }
      const r = num(item.r);
      const rx = num(item.rx);
      const ry = num(item.ry);
      if (itemIndex !== 0 && (r !== undefined || rx !== undefined || ry !== undefined)) {
        throw new DefinitionError(
          `Rotation can only be set on the first key of a row (row ${rowIndex + 1}).`,
        );
      }
      if (r !== undefined) cur.r = r;
      if (rx !== undefined) cur.rx = clusterX = rx;
      if (ry !== undefined) cur.ry = clusterY = ry;
      if (rx !== undefined || ry !== undefined) {
        cur.x = clusterX;
        cur.y = clusterY;
      }
      const a = num(item.a);
      if (a !== undefined) cur.a = a;
      cur.x += num(item.x) ?? 0;
      cur.y += num(item.y) ?? 0;
      const w = num(item.w);
      if (w !== undefined) cur.w = w;
      const h = num(item.h);
      if (h !== undefined) cur.h = h;
      cur.x2 = num(item.x2) ?? cur.x2;
      cur.y2 = num(item.y2) ?? cur.y2;
      cur.w2 = num(item.w2) ?? cur.w2;
      cur.h2 = num(item.h2) ?? cur.h2;
      if (item.d === true) cur.decal = true;
    });
    cur.y += 1;
    cur.x = cur.rx;
  });

  return { keys, warnings };
}

function createKey(text: string, cur: CursorState, index: number): LayoutKey | null {
  const labels = alignLabels(text.split('\n'), cur.a);
  const matrix = PAIR.exec(labels[0] ?? '');
  if (!matrix) return null;
  const optionMatch = PAIR.exec(labels[8] ?? '');
  const option: LayoutOptionRef | null = optionMatch
    ? { group: Number(optionMatch[1]), choice: Number(optionMatch[2]) }
    : null;
  return {
    index,
    row: Number(matrix[1]),
    col: Number(matrix[2]),
    x: cur.x,
    y: cur.y,
    w: cur.w,
    h: cur.h,
    x2: cur.x2,
    y2: cur.y2,
    w2: cur.w2 || cur.w,
    h2: cur.h2 || cur.h,
    r: cur.r,
    rx: cur.rx,
    ry: cur.ry,
    option,
  };
}
