import { afterEach, describe, expect, it, vi } from 'vitest';
import { debounce, errorMessage, LatestValueQueue, sleep } from './async';
import { hexToRgb, hsvToRgb, rgbToHex, rgbToHsv } from './color';
import { backupFilename, downloadJson, readJsonFile } from './files';
import { formatHex, parseHexId } from './hex';
import { visible } from './visible';

afterEach(() => {
  vi.useRealTimers();
});

describe('visible', () => {
  it('shows what would hide, and leaves the rest', () => {
    expect(visible('a  b é 漢')).toBe('a  b é 漢');
    expect(visible('gnp.\u202eexe')).toBe('gnp.‹202e›exe');
    expect(visible('a\u200b\u00a0\u3164\0')).toBe('a‹200b›‹a0›‹3164›‹0›');
    // Some that join the character before them, and that nobody sees either.
    expect(visible('c\u034fa\ufe0fl\u180b\u{e0100}c')).toBe('c‹34f›a‹fe0f›l‹180b›‹e0100›c');
    expect(visible('e\u0301')).toBe('e\u0301');
    expect(visible('one\ntwo')).toBe('one↵\ntwo');
  });
});

describe('hex', () => {
  it('formats and parses ids', () => {
    expect(formatHex(0x342d)).toBe('0x342D');
    expect(formatHex(5, 2)).toBe('0x05');
    expect(parseHexId('0x342d')).toBe(0x342d);
    expect(parseHexId('0Xe51a')).toBe(0xe51a);
    expect(parseHexId(' 0x1 ')).toBe(1);
    expect(parseHexId(12)).toBe(12);
    expect(parseHexId(-1)).toBeNull();
    expect(parseHexId('0x12345')).toBeNull();
    expect(parseHexId('e51a')).toBeNull();
    expect(parseHexId(null)).toBeNull();
  });
});

describe('color', () => {
  it('converts between QMK HSV and RGB', () => {
    expect(hsvToRgb({ h: 0, s: 255, v: 255 })).toEqual({ r: 255, g: 0, b: 0 });
    expect(hsvToRgb({ h: 85, s: 255, v: 255 }).g).toBe(255);
    expect(hsvToRgb({ h: 0, s: 0, v: 255 })).toEqual({ r: 255, g: 255, b: 255 });
    expect(rgbToHsv({ r: 255, g: 0, b: 0 })).toEqual({ h: 0, s: 255, v: 255 });
    expect(rgbToHsv({ r: 0, g: 0, b: 0 })).toEqual({ h: 0, s: 0, v: 0 });
    for (const h of [0, 30, 100, 170, 250]) {
      const back = rgbToHsv(hsvToRgb({ h, s: 255, v: 255 }));
      expect(Math.abs(back.h - h)).toBeLessThanOrEqual(1);
    }
  });

  it('formats and parses hex colours', () => {
    expect(rgbToHex({ r: 255, g: 8, b: 0 })).toBe('#ff0800');
    expect(hexToRgb('#FF0800')).toEqual({ r: 255, g: 8, b: 0 });
    // Only the #rrggbb form produced by <input type=color> is accepted.
    expect(hexToRgb('#f80')).toBeNull();
    expect(hexToRgb('red')).toBeNull();
  });
});

describe('async helpers', () => {
  it('runs only the latest pending value', async () => {
    const seen: number[] = [];
    let release: () => void = () => undefined;
    const queue = new LatestValueQueue<number>(
      async (value) => {
        seen.push(value);
        if (value === 1) await new Promise<void>((resolve) => (release = resolve));
      },
      () => undefined,
    );
    void queue.push(1);
    void queue.push(2);
    void queue.push(3);
    release();
    await queue.idle();
    expect(seen).toEqual([1, 3]);
    await expect(queue.idle()).resolves.toBeUndefined();
  });

  it('reports task errors and keeps going', async () => {
    const errors: unknown[] = [];
    const queue = new LatestValueQueue<number>(
      async (value) => {
        if (value === 1) throw new Error('nope');
      },
      (error) => errors.push(error),
    );
    await queue.push(1);
    await queue.push(2);
    expect(errors).toHaveLength(1);
  });

  it('debounces, flushes and cancels', async () => {
    vi.useFakeTimers();
    const fn = vi.fn();
    const debounced = debounce(fn, 100);
    debounced();
    debounced();
    await vi.advanceTimersByTimeAsync(99);
    expect(fn).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(fn).toHaveBeenCalledTimes(1);

    debounced();
    await debounced.flush();
    expect(fn).toHaveBeenCalledTimes(2);
    await debounced.flush();
    expect(fn).toHaveBeenCalledTimes(2);

    debounced();
    debounced.cancel();
    await vi.advanceTimersByTimeAsync(200);
    expect(fn).toHaveBeenCalledTimes(2);
  });

  it('sleeps and describes errors', async () => {
    vi.useFakeTimers();
    const done = vi.fn();
    void sleep(50).then(done);
    await vi.advanceTimersByTimeAsync(50);
    expect(done).toHaveBeenCalled();
    expect(errorMessage(new Error('boom'))).toBe('boom');
    expect(errorMessage('text')).toBe('text');
    expect(errorMessage(42)).toBe('Something went wrong.');
  });
});

describe('files', () => {
  it('names backups after the keyboard and date', () => {
    expect(backupFilename('NUT65', new Date('2026-12-14T10:00:00Z'))).toBe('nut65-2026-12-14.json');
    expect(backupFilename('  ', new Date('2026-12-14T10:00:00Z'))).toBe('keyboard-2026-12-14.json');
  });

  it('reads JSON files', async () => {
    await expect(readJsonFile(new Blob(['{"a":1}']))).resolves.toEqual({ a: 1 });
    await expect(readJsonFile(new Blob(['nope']))).rejects.toThrow('not valid JSON');
  });

  it('downloads JSON through a temporary link', () => {
    const createObjectURL = vi.fn(() => 'blob:test');
    const revokeObjectURL = vi.fn();
    vi.stubGlobal('URL', Object.assign(URL, { createObjectURL, revokeObjectURL }));
    const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(() => {});
    downloadJson('file.json', { a: 1 });
    expect(createObjectURL).toHaveBeenCalledOnce();
    expect(click).toHaveBeenCalledOnce();
    expect(document.querySelector('a[download]')).toBeNull();
    vi.unstubAllGlobals();
  });
});
