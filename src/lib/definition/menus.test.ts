import { describe, expect, it } from 'vitest';
import { NUT65_DEFINITION } from './builtin';
import { DefinitionError } from './errors';
import { controlBytes, controlNumber, menuLookup } from './menu-values';
import { collectControls, isNodeVisible, parseMenus, type MenuControl } from './menus';
import { compileShowIf, evaluateShowIf, ShowIfError } from './show-if';

describe('show-if expressions', () => {
  const values: Record<string, number> = { effect: 3, speed: 0 };
  const lookup = (id: string) => values[id] ?? 0;

  it.each([
    ['{effect} == 3', true],
    ['{effect} === 3', true],
    ['{effect} != 0 && {speed} == 0', true],
    ['{effect} !== 3', false],
    ['{effect} < 3 || {effect} >= 3', true],
    ['{effect} > 3', false],
    ['{effect} <= 2', false],
    ['!({effect} == 3)', false],
    ['{missing} == 0', true],
    ['{effect} == 0x03', true],
    ['({effect} == 1 || {effect} == 3) && !{speed}', true],
  ])('%s → %s', (expression, expected) => {
    expect(evaluateShowIf(expression, lookup)).toBe(expected);
  });

  it.each(['{effect} ==', '{effect', '({effect} == 1', '{effect} = 1', '1 2', '{} == 1', '#'])(
    'rejects "%s"',
    (expression) => {
      expect(() => compileShowIf(expression)).toThrow(ShowIfError);
    },
  );
});

describe('parseMenus', () => {
  it('parses the NUT65 lighting menu', () => {
    const controls = collectControls(NUT65_DEFINITION.menus);
    expect(controls.map((c) => [c.id, c.type, c.command])).toEqual([
      ['id_qmk_rgb_matrix_brightness', 'range', [3, 1]],
      ['id_qmk_rgb_matrix_effect', 'dropdown', [3, 2]],
      ['id_qmk_rgb_matrix_effect_speed', 'range', [3, 3]],
      ['id_qmk_rgb_matrix_color', 'color', [3, 4]],
    ]);
    const effect = controls[1]!;
    expect(effect.choices).toHaveLength(46);
    expect(effect.width).toBe(1);
    expect(controls[3]!.width).toBe(2);
  });

  it('normalises all control types', () => {
    const warnings: string[] = [];
    const [group] = parseMenus(
      [
        {
          label: 'Page',
          content: [
            { label: 'Wide', type: 'range', options: [0, 1000], content: ['wide', 0, 1] },
            { label: 'Pick', type: 'dropdown', options: ['A', 'B'], content: ['pick', 0, 2] },
            { label: 'Flag', type: 'toggle', content: ['flag', 0, 3] },
            { label: 'Go', type: 'button', options: [7], content: ['go', 0, 4] },
            { label: 'Key', type: 'keycode', content: ['key', 0, 5] },
            { label: 'Odd', type: 'slider', content: ['odd', 0, 6] },
          ],
        },
        { label: 'Loose', type: 'toggle', content: ['loose', 0, 7] },
      ],
      warnings,
    );
    const controls = collectControls(group ? [group] : []);
    expect(controls.map((c) => [c.id, c.width, c.min, c.max])).toEqual([
      ['wide', 2, 0, 1000],
      ['pick', 1, 0, 1],
      ['flag', 1, 0, 1],
      ['go', 1, 0, 7],
      ['key', 2, 0, 0xffff],
    ]);
    expect(warnings).toEqual(['Unsupported control type "slider" in "Odd".']);
  });

  it('wraps top-level controls in a group and warns about built-in menus', () => {
    const warnings: string[] = [];
    const groups = parseMenus(
      ['qmk_backlight', { label: 'Solo', type: 'toggle', content: ['solo', 0, 1] }],
      warnings,
    );
    expect(groups).toHaveLength(1);
    expect(groups[0]?.items).toHaveLength(1);
    expect(warnings[0]).toMatch(/qmk_backlight/);
    expect(parseMenus(undefined, warnings)).toEqual([]);
  });

  it.each([
    [[{ label: 'x', type: 'range', content: ['id'] }], 'content'],
    [[{ label: 'x', type: 'range', options: [5, 1], content: ['id', 0, 1] }], '[min, max]'],
    [[{ label: 'x', type: 'dropdown', options: [], content: ['id', 0, 1] }], 'non-empty'],
    [[{ label: 'x', type: 'dropdown', options: [[1, 2]], content: ['id', 0, 1] }], 'label'],
    [[{ label: 'x', type: 'toggle', options: [1], content: ['id', 0, 1] }], 'offValue'],
    [[{ label: 'x', type: 'toggle', showIf: 5, content: ['id', 0, 1] }], 'showIf'],
    [[{ label: 'x', type: 'toggle', showIf: '{a} ==', content: ['id', 0, 1] }], 'showIf'],
    [[{ label: 'x' }], 'content'],
    [[42], 'object'],
  ])('rejects invalid menus (%#)', (raw, message) => {
    expect(() => parseMenus(raw, [])).toThrow(DefinitionError);
    expect(() => parseMenus(raw, [])).toThrow(message);
  });
});

describe('menu values', () => {
  const controls = collectControls(NUT65_DEFINITION.menus);
  const [brightness, effect, , color] = controls as [
    MenuControl,
    MenuControl,
    MenuControl,
    MenuControl,
  ];

  it('converts between bytes and numbers', () => {
    expect(controlNumber(brightness, [200])).toBe(200);
    expect(controlNumber(brightness, undefined)).toBe(0);
    expect(controlNumber(color, [42, 255])).toBe(42);
    expect(controlBytes(brightness, 300)).toEqual([255]);
    expect(controlBytes(brightness, -4)).toEqual([0]);
    const wide = { ...brightness, width: 2, max: 1000 };
    expect(controlNumber(wide, [0x03, 0xe8])).toBe(1000);
    expect(controlBytes(wide, 1000)).toEqual([0x03, 0xe8]);
  });

  it('drives showIf visibility from current values', () => {
    const speedOrColor = NUT65_DEFINITION.menus[0]!;
    const group = speedOrColor.items[0]!;
    if (group.kind !== 'group') throw new Error('expected a group');
    const [, , speed, colorNode] = group.items;
    const off = menuLookup(controls, { [effect.id]: [0] });
    expect(isNodeVisible(speed!, off)).toBe(false);
    const on = menuLookup(controls, { [effect.id]: [13] });
    expect(isNodeVisible(speed!, on)).toBe(true);
    expect(isNodeVisible(colorNode!, on)).toBe(true);
    const rain = menuLookup(controls, { [effect.id]: [24] });
    expect(isNodeVisible(colorNode!, rain)).toBe(false);
    expect(menuLookup(controls, { other: [9] })('other')).toBe(9);
  });
});
