import { describe, expect, it } from 'vitest';
import { bytesToNumber, chunkRanges, numberToBytes, readU16, readU32, u16, u32 } from './bytes';
import { bufferToKeymap, cloneKeymap, createKeymap, keymapOffset, keymapToBuffer } from './keymap';
import { bytesPerMatrixRow, decodeSwitchMatrix, encodeSwitchMatrix } from './matrix';

describe('byte helpers', () => {
  it('splits and reads big-endian values', () => {
    expect(u16(0x1234)).toEqual([0x12, 0x34]);
    expect(u32(0xdeadbeef)).toEqual([0xde, 0xad, 0xbe, 0xef]);
    expect(readU16([0, 0x12, 0x34], 1)).toBe(0x1234);
    expect(readU32([0xde, 0xad, 0xbe, 0xef], 0)).toBe(0xdeadbeef);
    expect(readU16([0x12], 0)).toBe(0x1200);
  });

  it('converts between numbers and byte arrays', () => {
    expect(bytesToNumber([0x01, 0x00])).toBe(256);
    expect(numberToBytes(256, 2)).toEqual([0x01, 0x00]);
    expect(numberToBytes(5, 1)).toEqual([5]);
  });

  it('splits a length into chunks', () => {
    expect(chunkRanges(60, 28)).toEqual([
      { offset: 0, length: 28 },
      { offset: 28, length: 28 },
      { offset: 56, length: 4 },
    ]);
    expect(chunkRanges(0, 28)).toEqual([]);
    expect(() => chunkRanges(10, 0)).toThrow(RangeError);
  });
});

describe('keymap buffer', () => {
  it('round-trips a keymap', () => {
    const keymap = createKeymap(2, 2, 2);
    keymap[1]![0]![1] = 0xabcd;
    const buffer = keymapToBuffer(keymap);
    expect(buffer).toHaveLength(16);
    expect(buffer.slice(keymapOffset(1, 0, 1, 2, 2), keymapOffset(1, 0, 1, 2, 2) + 2)).toEqual([
      0xab, 0xcd,
    ]);
    expect(bufferToKeymap(buffer, 2, 2, 2)).toEqual(keymap);
  });

  it('rejects short buffers and clones deeply', () => {
    expect(() => bufferToKeymap([0, 1], 1, 1, 2)).toThrow(RangeError);
    const keymap = createKeymap(1, 1, 1, 4);
    const copy = cloneKeymap(keymap);
    copy[0]![0]![0] = 5;
    expect(keymap[0]![0]![0]).toBe(4);
  });
});

describe('switch matrix', () => {
  it('encodes and decodes rows wider than one byte', () => {
    expect(bytesPerMatrixRow(15)).toBe(2);
    const state = [
      Array.from({ length: 15 }, (_, c) => c === 0 || c === 14),
      Array.from({ length: 15 }, (_, c) => c === 8),
    ];
    const bytes = encodeSwitchMatrix(state, 15);
    expect(bytes).toEqual([0x40, 0x01, 0x01, 0x00]);
    expect(decodeSwitchMatrix(bytes, 2, 15)).toEqual(state);
  });
});
