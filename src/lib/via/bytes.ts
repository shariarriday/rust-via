/** Splits a 16-bit value into big-endian bytes. */
export function u16(value: number): [number, number] {
  return [(value >> 8) & 0xff, value & 0xff];
}

/** Splits a 32-bit value into big-endian bytes. */
export function u32(value: number): [number, number, number, number] {
  return [(value >>> 24) & 0xff, (value >>> 16) & 0xff, (value >>> 8) & 0xff, value & 0xff];
}

/** Reads a big-endian 16-bit value. Missing bytes count as 0. */
export function readU16(bytes: ArrayLike<number>, offset: number): number {
  return ((bytes[offset] ?? 0) << 8) | (bytes[offset + 1] ?? 0);
}

/** Reads a big-endian unsigned 32-bit value. Missing bytes count as 0. */
export function readU32(bytes: ArrayLike<number>, offset: number): number {
  return (
    (((bytes[offset] ?? 0) << 24) |
      ((bytes[offset + 1] ?? 0) << 16) |
      ((bytes[offset + 2] ?? 0) << 8) |
      (bytes[offset + 3] ?? 0)) >>>
    0
  );
}

/** Interprets bytes as a big-endian unsigned integer. */
export function bytesToNumber(bytes: readonly number[]): number {
  return bytes.reduce((acc, byte) => acc * 256 + (byte & 0xff), 0);
}

/** Encodes a non-negative integer as `width` big-endian bytes. */
export function numberToBytes(value: number, width: number): number[] {
  const out: number[] = [];
  for (let i = width - 1; i >= 0; i--) out.push(Math.floor(value / 256 ** i) & 0xff);
  return out;
}

export interface Chunk {
  readonly offset: number;
  readonly length: number;
}

/** The chunks of `to` in which anything differs from `from`. */
export function changedChunks(from: ArrayLike<number>, to: readonly number[], size: number) {
  return chunkRanges(to.length, size).filter(({ offset, length }) =>
    to.slice(offset, offset + length).some((byte, i) => byte !== from[offset + i]),
  );
}

/** Splits `total` bytes into consecutive chunks of at most `size` bytes. */
export function chunkRanges(total: number, size: number): Chunk[] {
  if (size <= 0) throw new RangeError('Chunk size must be positive.');
  const chunks: Chunk[] = [];
  for (let offset = 0; offset < total; offset += size) {
    chunks.push({ offset, length: Math.min(size, total - offset) });
  }
  return chunks;
}
