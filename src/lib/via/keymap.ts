/** A keymap indexed as `keymap[layer][row][col]` holding 16-bit keycodes. */
export type Keymap = number[][][];

/** Creates a keymap filled with `fill`. */
export function createKeymap(layers: number, rows: number, cols: number, fill = 0): Keymap {
  return Array.from({ length: layers }, () =>
    Array.from({ length: rows }, () => Array.from({ length: cols }, () => fill)),
  );
}

/**
 * Converts the firmware's dynamic keymap buffer (big-endian 16-bit keycodes,
 * layer-major, then row, then column) into a nested keymap.
 */
export function bufferToKeymap(
  bytes: ArrayLike<number>,
  layers: number,
  rows: number,
  cols: number,
): Keymap {
  const expected = layers * rows * cols * 2;
  if (bytes.length < expected) {
    throw new RangeError(`Keymap buffer is ${bytes.length} bytes, expected ${expected}.`);
  }
  const keymap = createKeymap(layers, rows, cols);
  let offset = 0;
  for (const layer of keymap) {
    for (const row of layer) {
      for (let col = 0; col < cols; col++) {
        row[col] = ((bytes[offset] ?? 0) << 8) | (bytes[offset + 1] ?? 0);
        offset += 2;
      }
    }
  }
  return keymap;
}

/** Inverse of {@link bufferToKeymap}. */
export function keymapToBuffer(keymap: Keymap): number[] {
  const bytes: number[] = [];
  for (const layer of keymap) {
    for (const row of layer) {
      for (const keycode of row) bytes.push((keycode >> 8) & 0xff, keycode & 0xff);
    }
  }
  return bytes;
}

/** Byte offset of a key inside the dynamic keymap buffer. */
export function keymapOffset(
  layer: number,
  row: number,
  col: number,
  rows: number,
  cols: number,
): number {
  return ((layer * rows + row) * cols + col) * 2;
}

/** Deep copy. */
export function cloneKeymap(keymap: Keymap): Keymap {
  return keymap.map((layer) => layer.map((row) => row.slice()));
}
