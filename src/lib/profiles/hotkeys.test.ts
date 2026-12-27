import { describe, expect, it } from 'vitest';
import { listHotkeys, sameKeys } from './hotkeys';
import type { Profile } from './model';

const profile = (name: string, apps: string[], ...triggers: string[]): Profile => ({
  name,
  apps,
  bindings: triggers.map((trigger) => ({ trigger, action: 'run', value: 'x', enabled: true })),
  lighting: [],
  matchScreen: false,
});

describe('hotkeys', () => {
  it('compares keys however they are written', () => {
    expect(sameKeys('shift+CTRL+KC_A')).toBe(sameKeys('Control + Shift + a'));
    expect(sameKeys('Super+A')).toBe(sameKeys('Win+A'));
    expect(sameKeys('F1')).not.toBe(sameKeys('Ctrl+F1'));
  });

  it('points out keys used twice and keys that stand in for the default ones', () => {
    const general = profile('Default', [], 'F1', 'F2');
    const code = profile('Code', ['code'], 'f1', 'F3', 'F3');
    const notes = () => listHotkeys([general, code]).map(({ note }) => note?.text ?? null);
    expect(notes()).toEqual([
      null,
      null,
      'Replaces the one in Default',
      'Used twice in this profile',
      'Used twice in this profile',
    ]);
    code.bindings[2]!.enabled = false;
    general.bindings[0]!.enabled = false;
    expect(notes()).toEqual([null, null, null, null, null]);
  });
});
