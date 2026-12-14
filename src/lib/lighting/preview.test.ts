import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { collectControls, type MenuControl } from '$lib/definition/menus';
import {
  classifyEffect,
  describeLighting,
  findLightingControls,
  keyNoise,
  previewKeyColor,
  type LightingPreview,
} from './preview';

const controls = findLightingControls(collectControls(NUT65_DEFINITION.menus));

const preview = (overrides: Partial<LightingPreview> = {}): LightingPreview => ({
  effectName: 'Solid Color',
  pattern: 'solid',
  animation: 'none',
  hue: 0,
  saturation: 255,
  intensity: 1,
  period: 6,
  ...overrides,
});

describe('findLightingControls', () => {
  it('finds the RGB matrix controls in the NUT65 menu', () => {
    expect(controls.brightness?.id).toBe('id_qmk_rgb_matrix_brightness');
    expect(controls.effect?.id).toBe('id_qmk_rgb_matrix_effect');
    expect(controls.speed?.id).toBe('id_qmk_rgb_matrix_effect_speed');
    expect(controls.color?.id).toBe('id_qmk_rgb_matrix_color');
  });

  it('ignores unrelated controls and keeps the first of each role', () => {
    const control = (id: string): MenuControl => ({
      kind: 'control',
      id,
      label: id,
      type: 'range',
      command: [0, 1],
      width: 1,
      min: 0,
      max: 255,
      choices: [],
      showIf: null,
    });
    const found = findLightingControls([
      control('id_custom_thing'),
      control('id_qmk_rgblight_brightness'),
      control('id_qmk_rgb_matrix_brightness'),
    ]);
    expect(found.brightness?.id).toBe('id_qmk_rgblight_brightness');
    expect(found.effect).toBeUndefined();
  });
});

describe('classifyEffect', () => {
  it.each([
    ['All Off', 'off', 'none'],
    ['Close All', 'off', 'none'],
    ['Solid Color', 'solid', 'none'],
    ['Alphas Mods', 'solid', 'none'],
    ['Breathing', 'solid', 'breathing'],
    ['Hue Breathing', 'solid', 'breathing'],
    ['Gradient Left Right', 'rainbow', 'none'],
    ['Cycle Left Right', 'rainbow', 'rainbow'],
    ['Rainbow Moving Chevron', 'rainbow', 'rainbow'],
    ['Band Pinwheel Sat', 'rainbow', 'rainbow'],
    ['Raindrops', 'sparkle', 'sparkle'],
    ['Digital Rain', 'sparkle', 'sparkle'],
    ['Pixel Flow', 'sparkle', 'sparkle'],
    ['Solid Reactive Nexus', 'dim', 'none'],
    ['Typing Heatmap', 'dim', 'none'],
    ['Multisplash', 'dim', 'none'],
  ])('%s → %s, %s', (name, pattern, animation) => {
    expect(classifyEffect(name)).toEqual({ pattern, animation });
  });

  it('gives every NUT65 effect a pattern', () => {
    const names = controls.effect?.choices.map((choice) => choice.label) ?? [];
    expect(names).toHaveLength(46);
    for (const name of names) expect(classifyEffect(name).pattern).toBeTruthy();
  });
});

describe('describeLighting', () => {
  const values = {
    id_qmk_rgb_matrix_brightness: [255],
    id_qmk_rgb_matrix_effect: [13],
    id_qmk_rgb_matrix_effect_speed: [255],
    id_qmk_rgb_matrix_color: [170, 200],
  };

  it('describes the current effect, colour and speed', () => {
    expect(describeLighting(controls, values)).toEqual({
      effectName: 'Cycle Left Right',
      pattern: 'rainbow',
      animation: 'rainbow',
      hue: 170,
      saturation: 200,
      intensity: 1,
      period: 1.5,
    });
  });

  it('is off when the effect is 0 or the brightness is 0', () => {
    expect(describeLighting(controls, { ...values, id_qmk_rgb_matrix_effect: [0] })).toMatchObject({
      effectName: 'All Off',
      pattern: 'off',
      animation: 'none',
    });
    expect(
      describeLighting(controls, { ...values, id_qmk_rgb_matrix_brightness: [0] }),
    ).toMatchObject({ pattern: 'off', animation: 'none', intensity: 0 });
  });

  it('uses defaults for missing values and unknown effects', () => {
    expect(describeLighting(controls, { id_qmk_rgb_matrix_effect: [99] })).toMatchObject({
      effectName: 'Effect 99',
      pattern: 'off',
      hue: 0,
      saturation: 0,
      period: 12,
    });
  });

  it('works with only a colour control, and returns null without lighting controls', () => {
    const { color } = controls;
    expect(describeLighting({ color }, { id_qmk_rgb_matrix_color: [10, 20] })).toMatchObject({
      effectName: 'Solid colour',
      pattern: 'solid',
      hue: 10,
      saturation: 20,
      intensity: 1,
    });
    expect(describeLighting({}, {})).toBeNull();
  });
});

describe('previewKeyColor', () => {
  const key = { index: 3, x: 0, w: 1 };

  it('returns null for unlit keys', () => {
    expect(previewKeyColor(preview({ pattern: 'off' }), key, 16)).toBeNull();
  });

  it('colours solid keys in the chosen colour, dimmed by brightness', () => {
    expect(previewKeyColor(preview(), key, 16)).toBe('rgb(255 0 0 / 1.00)');
    expect(previewKeyColor(preview({ intensity: 0.5 }), key, 16)).toBe('rgb(255 0 0 / 0.65)');
    expect(previewKeyColor(preview({ pattern: 'dim' }), key, 16)).toBe('rgb(255 0 0 / 0.35)');
  });

  it('spreads a rainbow across the board', () => {
    const rainbow = preview({ pattern: 'rainbow' });
    const left = previewKeyColor(rainbow, { index: 0, x: 0, w: 1 }, 16);
    const right = previewKeyColor(rainbow, { index: 1, x: 8, w: 1 }, 16);
    expect(left).not.toBe(right);
  });

  it('gives sparkle keys a stable random colour', () => {
    const sparkle = preview({ pattern: 'sparkle' });
    expect(previewKeyColor(sparkle, key, 16)).toBe(previewKeyColor(sparkle, key, 16));
    expect(keyNoise(1)).not.toBe(keyNoise(2));
    expect(keyNoise(5)).toBeGreaterThanOrEqual(0);
    expect(keyNoise(5)).toBeLessThan(1);
  });
});
