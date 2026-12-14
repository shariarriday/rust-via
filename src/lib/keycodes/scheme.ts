/**
 * Encoding of parameterised keycodes (modifier combos, layer keys, macros...)
 * for the two keycode generations VIA has used.
 */

export type LayerFunction = 'MO' | 'TG' | 'TO' | 'DF' | 'OSL' | 'TT' | 'PDF';

export type KeycodeStructure =
  | { readonly type: 'mods'; readonly mods: number; readonly key: number }
  | { readonly type: 'modTap'; readonly mods: number; readonly key: number }
  | { readonly type: 'layerTap'; readonly layer: number; readonly key: number }
  | { readonly type: 'layerMod'; readonly layer: number; readonly mods: number }
  | { readonly type: 'layer'; readonly fn: LayerFunction; readonly layer: number }
  | { readonly type: 'oneShotMod'; readonly mods: number }
  | { readonly type: 'tapDance'; readonly index: number }
  | { readonly type: 'macro'; readonly index: number }
  | { readonly type: 'custom'; readonly index: number }
  | { readonly type: 'user'; readonly index: number };

export interface KeycodeScheme {
  readonly id: 'v12' | 'legacy';
  /** Layer functions this generation supports, in picker order. */
  readonly layerFunctions: readonly LayerFunction[];
  decode(code: number): KeycodeStructure | null;
  /** @throws {RangeError} when a parameter does not fit. */
  encode(structure: KeycodeStructure): number;
}

function check(value: number, max: number, what: string, min = 0): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new RangeError(`${what} must be between ${min} and ${max}, got ${value}.`);
  }
}

const inRange = (code: number, from: number, to: number) => code >= from && code <= to;

// ---- VIA protocol 12+ (QMK 0.19 keycodes) -----------------------------------

const V12_LAYER_BASE: Readonly<Record<LayerFunction, number>> = {
  TO: 0x5200,
  MO: 0x5220,
  DF: 0x5240,
  TG: 0x5260,
  OSL: 0x5280,
  TT: 0x52c0,
  PDF: 0x52e0,
};

export const V12_SCHEME: KeycodeScheme = {
  id: 'v12',
  layerFunctions: ['MO', 'TG', 'TO', 'DF', 'OSL', 'TT', 'PDF'],
  decode(code) {
    if (inRange(code, 0x0100, 0x1fff)) {
      return { type: 'mods', mods: (code >> 8) & 0x1f, key: code & 0xff };
    }
    if (inRange(code, 0x2000, 0x3fff)) {
      return { type: 'modTap', mods: (code >> 8) & 0x1f, key: code & 0xff };
    }
    if (inRange(code, 0x4000, 0x4fff)) {
      return { type: 'layerTap', layer: (code >> 8) & 0x0f, key: code & 0xff };
    }
    if (inRange(code, 0x5000, 0x51ff)) {
      return { type: 'layerMod', layer: (code >> 5) & 0x0f, mods: code & 0x1f };
    }
    if (inRange(code, 0x52a0, 0x52bf)) return { type: 'oneShotMod', mods: code & 0x1f };
    for (const [fn, base] of Object.entries(V12_LAYER_BASE) as [LayerFunction, number][]) {
      if (inRange(code, base, base + 0x1f)) return { type: 'layer', fn, layer: code - base };
    }
    if (inRange(code, 0x5700, 0x57ff)) return { type: 'tapDance', index: code & 0xff };
    if (inRange(code, 0x7700, 0x777f)) return { type: 'macro', index: code - 0x7700 };
    if (inRange(code, 0x7e00, 0x7e3f)) return { type: 'custom', index: code - 0x7e00 };
    if (inRange(code, 0x7e40, 0x7fff)) return { type: 'user', index: code - 0x7e40 };
    return null;
  },
  encode(s) {
    switch (s.type) {
      case 'mods':
        check(s.mods, 0x1f, 'Modifiers', 1);
        check(s.key, 0xff, 'Key');
        return (s.mods << 8) | s.key;
      case 'modTap':
        check(s.mods, 0x1f, 'Modifiers', 1);
        check(s.key, 0xff, 'Key');
        return 0x2000 | (s.mods << 8) | s.key;
      case 'layerTap':
        check(s.layer, 15, 'Layer');
        check(s.key, 0xff, 'Key');
        return 0x4000 | (s.layer << 8) | s.key;
      case 'layerMod':
        check(s.layer, 15, 'Layer');
        check(s.mods, 0x1f, 'Modifiers', 1);
        return 0x5000 | (s.layer << 5) | s.mods;
      case 'layer':
        check(s.layer, 31, 'Layer');
        return V12_LAYER_BASE[s.fn] + s.layer;
      case 'oneShotMod':
        check(s.mods, 0x1f, 'Modifiers', 1);
        return 0x52a0 | s.mods;
      case 'tapDance':
        check(s.index, 0xff, 'Tap dance');
        return 0x5700 | s.index;
      case 'macro':
        check(s.index, 0x7f, 'Macro');
        return 0x7700 + s.index;
      case 'custom':
        check(s.index, 0x3f, 'Custom keycode');
        return 0x7e00 + s.index;
      case 'user':
        check(s.index, 0x1bf, 'User keycode');
        return 0x7e40 + s.index;
    }
  },
};

// ---- VIA protocol 9-11 (QMK before 0.19) -------------------------------------

const LEGACY_LAYER_BASE: Readonly<Partial<Record<LayerFunction, number>>> = {
  MO: 0x5100,
  DF: 0x5200,
  TG: 0x5300,
  OSL: 0x5400,
  TT: 0x5800,
};
const LEGACY_MACRO_BASE = 0x5f12;
const LEGACY_MACRO_COUNT = 16;
const LEGACY_CUSTOM_BASE = 0x5f80;
const LEGACY_CUSTOM_COUNT = 64;

export const LEGACY_SCHEME: KeycodeScheme = {
  id: 'legacy',
  layerFunctions: ['MO', 'TG', 'TO', 'DF', 'OSL', 'TT'],
  decode(code) {
    if (inRange(code, 0x0100, 0x1fff)) {
      return { type: 'mods', mods: (code >> 8) & 0x1f, key: code & 0xff };
    }
    if (inRange(code, 0x4000, 0x4fff)) {
      return { type: 'layerTap', layer: (code >> 8) & 0x0f, key: code & 0xff };
    }
    // TO(layer) was encoded as QK_TO | (ON_PRESS << 4) | layer.
    if (inRange(code, 0x5000, 0x50ff)) return { type: 'layer', fn: 'TO', layer: code & 0x0f };
    for (const [fn, base] of Object.entries(LEGACY_LAYER_BASE) as [LayerFunction, number][]) {
      if (inRange(code, base, base + 0xff)) return { type: 'layer', fn, layer: code & 0xff };
    }
    if (inRange(code, 0x5500, 0x55ff)) return { type: 'oneShotMod', mods: code & 0x1f };
    if (inRange(code, 0x5700, 0x57ff)) return { type: 'tapDance', index: code & 0xff };
    if (inRange(code, 0x5900, 0x59ff)) {
      return { type: 'layerMod', layer: (code >> 4) & 0x0f, mods: code & 0x0f };
    }
    if (inRange(code, LEGACY_MACRO_BASE, LEGACY_MACRO_BASE + LEGACY_MACRO_COUNT - 1)) {
      return { type: 'macro', index: code - LEGACY_MACRO_BASE };
    }
    if (inRange(code, LEGACY_CUSTOM_BASE, LEGACY_CUSTOM_BASE + LEGACY_CUSTOM_COUNT - 1)) {
      return { type: 'custom', index: code - LEGACY_CUSTOM_BASE };
    }
    if (inRange(code, 0x6000, 0x7fff)) {
      return { type: 'modTap', mods: (code >> 8) & 0x1f, key: code & 0xff };
    }
    return null;
  },
  encode(s) {
    switch (s.type) {
      case 'mods':
        check(s.mods, 0x1f, 'Modifiers', 1);
        check(s.key, 0xff, 'Key');
        return (s.mods << 8) | s.key;
      case 'modTap':
        check(s.mods, 0x1f, 'Modifiers', 1);
        check(s.key, 0xff, 'Key');
        return 0x6000 | (s.mods << 8) | s.key;
      case 'layerTap':
        check(s.layer, 15, 'Layer');
        check(s.key, 0xff, 'Key');
        return 0x4000 | (s.layer << 8) | s.key;
      case 'layerMod':
        check(s.layer, 15, 'Layer');
        check(s.mods, 0x0f, 'Modifiers (left hand only on this firmware)', 1);
        return 0x5900 | (s.layer << 4) | s.mods;
      case 'layer': {
        check(s.layer, 15, 'Layer');
        if (s.fn === 'TO') return 0x5010 | s.layer;
        const base = LEGACY_LAYER_BASE[s.fn];
        if (base === undefined) throw new RangeError(`${s.fn} needs newer firmware.`);
        return base | s.layer;
      }
      case 'oneShotMod':
        check(s.mods, 0x1f, 'Modifiers', 1);
        return 0x5500 | s.mods;
      case 'tapDance':
        check(s.index, 0xff, 'Tap dance');
        return 0x5700 | s.index;
      case 'macro':
        check(s.index, LEGACY_MACRO_COUNT - 1, 'Macro');
        return LEGACY_MACRO_BASE + s.index;
      case 'custom':
        check(s.index, LEGACY_CUSTOM_COUNT - 1, 'Custom keycode');
        return LEGACY_CUSTOM_BASE + s.index;
      case 'user':
        throw new RangeError('QK_USER keycodes need newer firmware.');
    }
  },
};
