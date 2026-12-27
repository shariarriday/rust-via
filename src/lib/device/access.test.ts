import { describe, expect, it } from 'vitest';
import shipped from '../../../udev/70-rust-via.rules?raw';
import { rulesFile, udevRules } from './access';

describe('udev rules', () => {
  it('are the ones the packages install', () => {
    const rules = shipped.split('\n').filter((line) => line && !line.startsWith('#'));
    expect(udevRules({ vendorId: 0x342d, productId: 0xe51a }).split('\n')).toEqual(rules);
  });

  it('name any other model, in a file of its own', () => {
    const model = { vendorId: 0x1, productId: 0xabcd };
    const lines = udevRules(model).split('\n');
    for (const line of lines.slice(0, 2)) {
      expect(line).toContain('ATTRS{idVendor}=="0001", ATTRS{idProduct}=="abcd"');
    }
    expect(rulesFile(model)).toBe('/etc/udev/rules.d/70-rust-via-0001-abcd.rules');
  });
});
