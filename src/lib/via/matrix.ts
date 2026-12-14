/** Bytes used by one matrix row in a switch-matrix report. */
export function bytesPerMatrixRow(cols: number): number {
  return Math.ceil(cols / 8);
}

/**
 * Decodes switch-matrix bytes into `state[row][col]`.
 * Each row is `bytesPerMatrixRow(cols)` bytes, big-endian, bit n = column n.
 */
export function decodeSwitchMatrix(
  bytes: ArrayLike<number>,
  rows: number,
  cols: number,
): boolean[][] {
  const perRow = bytesPerMatrixRow(cols);
  return Array.from({ length: rows }, (_, row) => {
    let value = 0;
    for (let i = 0; i < perRow; i++) value = value * 256 + (bytes[row * perRow + i] ?? 0);
    return Array.from({ length: cols }, (_, col) => Math.floor(value / 2 ** col) % 2 === 1);
  });
}

/** Inverse of {@link decodeSwitchMatrix} (used by the simulated keyboard). */
export function encodeSwitchMatrix(state: readonly (readonly boolean[])[], cols: number): number[] {
  const perRow = bytesPerMatrixRow(cols);
  const bytes: number[] = [];
  for (const row of state) {
    let value = 0;
    row.forEach((pressed, col) => {
      if (pressed) value += 2 ** col;
    });
    for (let i = perRow - 1; i >= 0; i--) bytes.push(Math.floor(value / 256 ** i) & 0xff);
  }
  return bytes;
}
