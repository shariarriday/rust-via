import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from '$lib/definition/builtin';
import { resolveLayout } from '$lib/definition/layout';
import { collectControls, type MenuControl } from '$lib/definition/menus';
import { modelOf } from '$lib/device/models';
import { barColors, describeLighting, findLightingControls, keyColors, toScreen } from './preview';

const controls = findLightingControls(collectControls(NUT65_DEFINITION.menus));

const model = modelOf(NUT65_DEFINITION.vendorId, NUT65_DEFINITION.productId);
const layout = resolveLayout(NUT65_DEFINITION.keys);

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

describe('describeLighting', () => {
  const values = {
    id_qmk_rgb_matrix_brightness: [255],
    id_qmk_rgb_matrix_effect: [13],
    id_qmk_rgb_matrix_effect_speed: [200],
    id_qmk_rgb_matrix_color: [170, 200],
  };

  it('describes the effect, colour and speed, at the brightness the firmware allows', () => {
    const state = describeLighting(controls, values, model);
    expect(state?.effectName).toBe('Cycle Left Right');
    expect(state?.effect?.kind).toBe('exact');
    expect(state?.settings).toEqual({ h: 170, s: 200, v: 160, speed: 200 });
    expect(describeLighting(controls, values)?.settings.v).toBe(255);
  });

  it('is off when the effect is 0 or the brightness is 0', () => {
    const off = describeLighting(controls, { ...values, id_qmk_rgb_matrix_effect: [0] });
    expect(off).toMatchObject({ effectName: 'All Off', effect: null });
    const dark = describeLighting(controls, { ...values, id_qmk_rgb_matrix_brightness: [0] });
    expect(dark?.effect).toBeNull();
  });

  it('works with unknown effects, only a colour, or nothing at all', () => {
    const unknown = describeLighting(controls, { ...values, id_qmk_rgb_matrix_effect: [99] });
    expect(unknown?.effectName).toBe('Effect 99');
    const { color } = controls;
    expect(describeLighting({ color }, { id_qmk_rgb_matrix_color: [10, 20] })).toMatchObject({
      effectName: 'Solid Color',
      settings: { h: 10, s: 20, v: 255 },
    });
    expect(describeLighting({}, {})).toBeNull();
  });

  it('colours each key and the bar as the LEDs show them', () => {
    const solid = describeLighting(
      controls,
      { ...values, id_qmk_rgb_matrix_effect: [1], id_qmk_rgb_matrix_color: [0, 255] },
      model,
    )!;
    const red = toScreen({ r: 160, g: 0, b: 0 });
    expect(new Set(keyColors(solid, layout, model, 0))).toEqual(new Set([red]));

    const rainbow = describeLighting(controls, values, model)!;
    const keys = keyColors(rainbow, layout, model, 0);
    expect(new Set(keys).size).toBeGreaterThan(10);
    expect(keyColors(rainbow, layout, model, 2000)).not.toEqual(keys);

    const blue = { mode: 9, brightness: 4, music: false };
    const lightBar = model.lightBar!;
    const show = (state = solid, bar: typeof blue | null = blue, shared = false) =>
      barColors(state, lightBar, { bar, shared, ms: 0 });
    expect(show()).toEqual(Array(80).fill(toScreen({ r: 0, g: 0, b: 55 })));
    expect(show(solid, blue, true)).toEqual(Array(80).fill(red));
    // The bar goes out with the backlight, and is unknown on other firmware or in music mode.
    expect(show({ ...solid, effect: null })).toEqual(Array(80).fill(null));
    expect(show(solid, null)).toBeNull();
    expect(show(solid, { ...blue, music: true })).toBeNull();
  });
});

describe('toScreen', () => {
  it('allows for LEDs looking brighter than the same value on a screen', () => {
    expect(toScreen({ r: 255, g: 55, b: 0 })).toBe('rgb(255 127 0)');
    expect(toScreen({ r: 0, g: 0, b: 0 })).toBeNull();
  });
});
