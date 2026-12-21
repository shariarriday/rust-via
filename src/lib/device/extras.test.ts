import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { collectControls } from '$lib/definition/menus';
import { connectClient, smallKeyboard } from '../../test/fixtures';
import { deviceExtras } from './extras';
import { barBackground, readBar } from './light-bar';

describe('deviceExtras', () => {
  it('knows the NUT65 light bar and its keyboard shortcuts', () => {
    const { lightBar } = deviceExtras(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
    expect(lightBar?.shortcuts.map((shortcut) => shortcut.shortName)).toEqual([
      'RL_MOD',
      'MUS_CUT',
      'RL_VAI',
      'RL_VAD',
    ]);
  });

  it('matches the shared effects to the built-in matrix menu', () => {
    const { lightBar } = deviceExtras(0x342d, 0xe51a);
    const effect = collectControls(NUT65_DEFINITION.menus).find(
      (c) => c.id === 'id_qmk_rgb_matrix_effect',
    );
    expect(
      effect?.choices.filter((c) => lightBar?.sharedEffects.includes(c.value)).map((c) => c.label),
    ).toEqual([
      'Typing Heatmap',
      'Solid Reactive Multiwide',
      'Solid Reactive Cross',
      'Solid Reactive Multicross',
      'Solid Reactive Nexus',
      'Solid Reactive Multinexus',
      'Splash',
      'Multisplash',
      'Solid Splash',
      'Solid Multisplash',
    ]);
  });

  it('skips the extension read on other models and legacy VIA', async () => {
    for (const protocolVersion of [10, 12]) {
      const { client, device } = await connectClient(smallKeyboard({ protocolVersion }));
      expect(await readBar(client, device.vendorId, device.productId)).toBeNull();
      if (protocolVersion === 10) expect(await readBar(client, 0x342d, 0xe51a)).toBeNull();
      expect(device.receivedReports).toHaveLength(1);
    }
  });

  it('previews the bar independently of the backlight', () => {
    const blue = { mode: 9, brightness: 4, music: false };
    expect(barBackground(blue)).toContain('#47f');
    expect(barBackground({ ...blue, brightness: 0 })).not.toEqual(barBackground(blue));
    expect(barBackground({ ...blue, mode: 12 })).toBe('transparent');
    expect(barBackground({ ...blue, music: true })).toBe(barBackground(null));
  });

  it('has nothing for other keyboards', () => {
    expect(deviceExtras(0x1234, 0x5678)).toEqual({});
  });
});
