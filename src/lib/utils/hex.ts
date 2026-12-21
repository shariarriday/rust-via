/** Formats a number as `0xABCD`, zero-padded to `digits` hex digits. */
export function formatHex(value: number, digits = 4): string {
  return `0x${value.toString(16).toUpperCase().padStart(digits, '0')}`;
}

/**
 * Parses an identifier such as a VIA `vendorId` (`"0x342d"`, `"0X342D"`) or a
 * plain number. Returns `null` when the value is not a valid 16-bit id.
 */
export function parseHexId(value: unknown): number | null {
  if (typeof value === 'number') {
    return Number.isInteger(value) && value >= 0 && value <= 0xffff ? value : null;
  }
  if (typeof value !== 'string') return null;
  const match = /^\s*0x([0-9a-f]{1,4})\s*$/i.exec(value);
  return match?.[1] ? Number.parseInt(match[1], 16) : null;
}
