import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { deviceExtras } from './extras';

describe('deviceExtras', () => {
  it('knows the NUT65 light bar and its keyboard shortcuts', () => {
    const { lightBar } = deviceExtras(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
    expect(lightBar?.shortcuts.map((shortcut) => shortcut.keys.join('+'))).toEqual([
      'Fn+Backspace',
      'Fn+Delete',
    ]);
  });

  it('names light bar keycodes that exist in the NUT65 definition', () => {
    const { lightBar } = deviceExtras(0x342d, 0xe51a);
    const custom = NUT65_DEFINITION.customKeycodes.map((keycode) => keycode.name);
    for (const name of lightBar?.keycodes ?? []) expect(custom).toContain(name);
  });

  it('has nothing for other keyboards', () => {
    expect(deviceExtras(0x1234, 0x5678)).toEqual({});
  });
});
