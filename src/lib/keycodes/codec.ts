import type { CustomKeycodeDef } from '$lib/definition/types';
import { formatHex } from '$lib/utils/hex';
import { ProtocolVersion } from '$lib/via/constants';
import { BASIC_KEYCODES } from './basic';
import { differs, inLayout, type Legends } from './legends';
import {
  combineMods,
  formatModMask,
  MOD_FUNCTIONS,
  modifierLabel,
  modifierNames,
  type ModifierError,
  parseModMask,
} from './modifiers';
import { LEGACY_NAMED_KEYCODES, V12_NAMED_KEYCODES } from './named';
import {
  LEGACY_SCHEME,
  V12_SCHEME,
  type KeycodeScheme,
  type KeycodeStructure,
  type LayerFunction,
} from './scheme';
import type { KeycodeGroup, KeycodeInfo } from './types';

/** A key that does what the layer below has there. */
export const TRANSPARENT = 0x0001;

export class KeycodeParseError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'KeycodeParseError';
  }
}

export type KeyKind =
  | 'empty'
  | 'transparent'
  | 'basic'
  | 'modifier'
  | 'media'
  | 'mouse'
  | 'layer'
  | 'macro'
  | 'custom'
  | 'lighting'
  | 'special'
  | 'unknown';

/** How to draw a keycode on a keycap. */
export interface KeyLegend {
  /** Main legend. */
  readonly main: string;
  /** Small legend above the main one (shifted symbol, hold action, ...). */
  readonly top: string;
  /** Full description for tooltips and screen readers. */
  readonly title: string;
  readonly kind: KeyKind;
}

export interface PickerItem {
  readonly code: number;
  readonly name: string;
  readonly label: string;
  readonly sublabel: string;
  readonly title: string;
  /** What is on the key of a US keyboard, which may be something else. */
  readonly us: string;
}

export interface PickerCategory {
  readonly id: string;
  readonly label: string;
  readonly items: readonly PickerItem[];
}

export interface KeycodeCodecOptions {
  readonly protocolVersion: number;
  readonly customKeycodes?: readonly CustomKeycodeDef[];
  readonly layerCount?: number;
  readonly macroCount?: number;
  /** Offer lighting keycodes (definition `keycodes` contains `qmk_lighting`). */
  readonly lighting?: boolean;
  /** Label for the keyboard-specific keycode category. */
  readonly keyboardName?: string;
  /** What the keys write now, if that is not to be as on a US keyboard. Only shown. */
  readonly legends?: () => Legends | null;
}

const LAYER_TITLES: Readonly<Record<LayerFunction, string>> = {
  MO: 'Momentarily turns on layer {n} while held',
  TG: 'Toggles layer {n} on or off',
  TO: 'Turns on layer {n} and turns off all others',
  DF: 'Sets layer {n} as the default layer (until unplugged)',
  OSL: 'Turns on layer {n} for the next key press only',
  TT: 'Layer {n} while held; toggles it after repeated taps',
  PDF: 'Sets and saves layer {n} as the default layer',
};

const GROUP_KIND: Readonly<Record<KeycodeGroup, KeyKind>> = {
  basic: 'basic',
  extended: 'basic',
  media: 'media',
  mouse: 'mouse',
  special: 'special',
  lighting: 'lighting',
  layers: 'layer',
};

const INDEXED_NAME = /^(?:(MC_|QK_MACRO_|MACRO)(\d+)|(QK_KB_|USER)(\d+)|(QK_USER_)(\d+))$/;

/** Splits `a,b(c,d),e` at top-level commas. */
function splitArgs(text: string): string[] {
  const args: string[] = [];
  let depth = 0;
  let current = '';
  for (const ch of text) {
    if (ch === '(') depth++;
    if (ch === ')') depth--;
    if (ch === ',' && depth === 0) {
      args.push(current.trim());
      current = '';
    } else {
      current += ch;
    }
  }
  if (current.trim() || args.length > 0) args.push(current.trim());
  return args;
}

function parseIndex(text: string | undefined, what: string): number {
  if (text === undefined || !/^\d+$/.test(text.trim())) {
    throw new KeycodeParseError(`${what} must be a number.`);
  }
  return Number(text.trim());
}

/**
 * Converts between 16-bit QMK keycodes, their QMK names (`LT(1,KC_SPC)`) and
 * keycap legends, for the keycode generation used by the connected firmware.
 */
export class KeycodeCodec {
  readonly scheme: KeycodeScheme;
  readonly protocolVersion: number;
  private readonly named: readonly KeycodeInfo[];
  private readonly byCode = new Map<number, KeycodeInfo>();
  private readonly byName = new Map<string, number>();
  private readonly customKeycodes: readonly CustomKeycodeDef[];
  private readonly customByName = new Map<string, number>();
  private readonly options: KeycodeCodecOptions;

  constructor(options: KeycodeCodecOptions) {
    this.options = options;
    this.protocolVersion = options.protocolVersion;
    this.scheme =
      options.protocolVersion >= ProtocolVersion.Keycodes12 ? V12_SCHEME : LEGACY_SCHEME;
    this.named = [
      ...BASIC_KEYCODES,
      ...(this.scheme.id === 'v12' ? V12_NAMED_KEYCODES : LEGACY_NAMED_KEYCODES),
    ];
    for (const info of this.named) {
      if (!this.byCode.has(info.code)) this.byCode.set(info.code, info);
      for (const name of [info.name, ...info.aliases])
        this.byName.set(name.toUpperCase(), info.code);
    }
    this.customKeycodes = options.customKeycodes ?? [];
    this.customKeycodes.forEach((custom, index) => {
      try {
        const code = this.scheme.encode({ type: 'custom', index });
        for (const name of [custom.name, custom.shortName]) {
          this.customByName.set(name.toUpperCase(), code);
        }
      } catch {
        // More custom keycodes than the firmware generation can address.
      }
    });
  }

  /** The named keycode for `code`, if any. */
  info(code: number): KeycodeInfo | undefined {
    return this.byCode.get(code);
  }

  /** The same with what the key writes in the layout in use. */
  shown(code: number, combined = false): KeycodeInfo | undefined {
    const info = this.byCode.get(code);
    return info && inLayout(info, this.options.legends?.() ?? null, combined);
  }

  /** Whether keys are drawn with something else than on a US keyboard, which names them. */
  get isForeign(): boolean {
    return differs(this.byCode.values(), this.options.legends?.() ?? null);
  }

  decode(code: number): KeycodeStructure | null {
    return this.byCode.has(code) ? null : this.scheme.decode(code);
  }

  /** @throws {KeycodeParseError} when a parameter is out of range. */
  encode(structure: KeycodeStructure): number {
    try {
      return this.scheme.encode(structure);
    } catch (error) {
      throw new KeycodeParseError(error instanceof Error ? error.message : String(error));
    }
  }

  /** Canonical QMK name, e.g. `KC_A`, `LCTL(KC_C)`, `MO(1)` or `0x7E80`. */
  format(code: number): string {
    const info = this.byCode.get(code);
    if (info) return info.name;
    const s = this.scheme.decode(code);
    if (!s) return formatHex(code);
    switch (s.type) {
      case 'mods':
        return modifierNames(s.mods).reduceRight(
          (inner, name) => `${name}(${inner})`,
          this.format(s.key),
        );
      case 'modTap': {
        const names = modifierNames(s.mods);
        return names.length === 1
          ? `${names[0]}_T(${this.format(s.key)})`
          : `MT(${formatModMask(s.mods)},${this.format(s.key)})`;
      }
      case 'layerTap':
        return `LT(${s.layer},${this.format(s.key)})`;
      case 'layerMod':
        return `LM(${s.layer},${formatModMask(s.mods)})`;
      case 'layer':
        return `${s.fn}(${s.layer})`;
      case 'oneShotMod':
        return `OSM(${formatModMask(s.mods)})`;
      case 'tapDance':
        return `TD(${s.index})`;
      case 'macro':
        return `MC_${s.index}`;
      case 'custom':
        return this.scheme.id === 'v12'
          ? `QK_KB_${s.index}`
          : `USER${String(s.index).padStart(2, '0')}`;
      case 'user':
        return `QK_USER_${s.index}`;
    }
  }

  /** Keycap legend and description for a keycode. */
  describe(code: number): KeyLegend {
    const name = this.format(code);
    const info = this.shown(code);
    if (info) {
      if (code === 0x00)
        return { main: '', top: '', title: `${name}: ${info.title}`, kind: 'empty' };
      if (code === TRANSPARENT) {
        return { main: '▽', top: '', title: `${name}: ${info.title}`, kind: 'transparent' };
      }
      const kind = code >= 0xe0 && code <= 0xe7 ? 'modifier' : GROUP_KIND[info.group];
      return { main: info.label, top: info.shifted ?? '', title: `${name}: ${info.title}`, kind };
    }

    const s = this.scheme.decode(code);
    const keyLabel = (key: number) => this.shown(key)?.label || formatHex(key, 2);
    const keyTitle = (key: number) => this.shown(key, true)?.title ?? formatHex(key, 2);
    if (!s)
      return { main: formatHex(code), top: '', title: `Unknown keycode ${name}`, kind: 'unknown' };

    switch (s.type) {
      case 'mods':
        return {
          main: keyLabel(s.key),
          top: modifierLabel(s.mods),
          title: `${name}: ${modifierLabel(s.mods)} + ${keyTitle(s.key)}`,
          kind: 'modifier',
        };
      case 'modTap':
        return {
          main: keyLabel(s.key),
          top: `${modifierLabel(s.mods)} hold`,
          title: `${name}: hold for ${modifierLabel(s.mods)}, tap for ${keyTitle(s.key)}`,
          kind: 'modifier',
        };
      case 'layerTap':
        return {
          main: keyLabel(s.key),
          top: `Layer ${s.layer} hold`,
          title: `${name}: hold for layer ${s.layer}, tap for ${keyTitle(s.key)}`,
          kind: 'layer',
        };
      case 'layerMod':
        return {
          main: `LM ${s.layer}`,
          top: modifierLabel(s.mods),
          title: `${name}: layer ${s.layer} with ${modifierLabel(s.mods)} while held`,
          kind: 'layer',
        };
      case 'layer':
        return {
          main: `${s.fn} ${s.layer}`,
          top: '',
          title: `${name}: ${LAYER_TITLES[s.fn].replace('{n}', String(s.layer))}`,
          kind: 'layer',
        };
      case 'oneShotMod':
        return {
          main: 'OSM',
          top: modifierLabel(s.mods),
          title: `${name}: ${modifierLabel(s.mods)} for the next key press`,
          kind: 'modifier',
        };
      case 'tapDance':
        return {
          main: `TD ${s.index}`,
          top: '',
          title: `${name}: tap dance (defined in firmware)`,
          kind: 'special',
        };
      case 'macro':
        return {
          main: `M${s.index}`,
          top: 'Macro',
          title: `${name}: plays macro ${s.index}`,
          kind: 'macro',
        };
      case 'custom': {
        const custom = this.customKeycodes[s.index];
        return custom
          ? { main: custom.shortName, top: '', title: `${custom.title} (${name})`, kind: 'custom' }
          : {
              main: `KB ${s.index}`,
              top: '',
              title: `${name}: keyboard-specific keycode`,
              kind: 'custom',
            };
      }
      case 'user':
        return {
          main: `USER ${s.index}`,
          top: '',
          title: `${name}: user keycode (defined in firmware)`,
          kind: 'special',
        };
    }
  }

  /**
   * Parses a QMK keycode expression: names (`KC_A`, `KC_ESCAPE`), hex
   * (`0x7E00`), keyboard keycode names (`BT1`) and functions such as
   * `LCTL(LSFT(KC_C))`, `LSFT_T(KC_A)`, `MT(MOD_LCTL|MOD_LALT,KC_DEL)`,
   * `LT(1,KC_SPC)`, `LM(2,MOD_LSFT)`, `MO(1)`, `OSM(MOD_LSFT)`, `TD(0)`,
   * `MC_3`, `QK_KB_0`.
   *
   * @throws {KeycodeParseError}
   */
  parse(input: string): number {
    const text = input.trim();
    if (!text) throw new KeycodeParseError('Enter a keycode.');

    const hex = /^0x([0-9a-f]{1,4})$/i.exec(text);
    if (hex?.[1]) return Number.parseInt(hex[1], 16);

    const upper = text.toUpperCase();
    const named = this.byName.get(upper) ?? this.customByName.get(upper);
    if (named !== undefined) return named;

    const call = /^([A-Z0-9_]+)\s*\(([\s\S]*)\)$/.exec(upper);
    if (call?.[1] !== undefined && call[2] !== undefined) {
      return this.parseCall(call[1], splitArgs(call[2]));
    }

    const indexed = INDEXED_NAME.exec(upper);
    if (indexed) {
      if (indexed[2]) return this.encode({ type: 'macro', index: Number(indexed[2]) });
      if (indexed[4]) return this.encode({ type: 'custom', index: Number(indexed[4]) });
      if (indexed[6]) return this.encode({ type: 'user', index: Number(indexed[6]) });
    }
    throw new KeycodeParseError(`Unknown keycode "${text}".`);
  }

  /** Picker categories for the connected keyboard. */
  categories(): PickerCategory[] {
    const item = (code: number): PickerItem => {
      const legend = this.describe(code);
      const { label = '', shifted = '' } = this.byCode.get(code) ?? {};
      return {
        code,
        us: `${label} ${shifted}`,
        name: this.format(code),
        label: legend.main || 'None',
        sublabel: legend.top,
        title: legend.title,
      };
    };
    const group = (...groups: KeycodeGroup[]) =>
      this.named.filter((info) => groups.includes(info.group)).map((info) => item(info.code));

    const layerItems: PickerItem[] = [];
    for (const fn of this.scheme.layerFunctions) {
      for (let layer = 0; layer < (this.options.layerCount ?? 4); layer++) {
        try {
          layerItems.push(item(this.scheme.encode({ type: 'layer', fn, layer })));
        } catch {
          // Layer not addressable by this function.
        }
      }
    }
    layerItems.push(...group('layers'));

    const macroItems: PickerItem[] = [];
    for (let index = 0; index < (this.options.macroCount ?? 0); index++) {
      try {
        macroItems.push(item(this.scheme.encode({ type: 'macro', index })));
      } catch {
        break;
      }
    }

    const customItems = [...this.customByName.values()]
      .filter((code, i, all) => all.indexOf(code) === i)
      .map(item);

    const categories: PickerCategory[] = [
      { id: 'basic', label: 'Basic', items: group('basic') },
      { id: 'media', label: 'Media & Mouse', items: group('media', 'mouse') },
      { id: 'layers', label: 'Layers', items: layerItems },
      {
        id: 'custom',
        label: this.options.keyboardName ? `${this.options.keyboardName}` : 'Keyboard',
        items: customItems,
      },
      { id: 'lighting', label: 'Lighting', items: this.options.lighting ? group('lighting') : [] },
      { id: 'macros', label: 'Keyboard macros', items: macroItems },
      { id: 'special', label: 'Special', items: group('special') },
      { id: 'extended', label: 'Extended', items: group('extended') },
    ];
    return categories.filter((category) => category.items.length > 0);
  }

  private parseCall(fn: string, args: string[]): number {
    const arity = (count: number) => {
      if (args.length !== count) {
        throw new KeycodeParseError(`${fn}() takes ${count} argument${count === 1 ? '' : 's'}.`);
      }
    };
    const basicKey = (arg: string | undefined) => {
      const code = this.parse(arg ?? '');
      if (code > 0xff) throw new KeycodeParseError(`"${arg}" is not a basic key.`);
      return code;
    };
    const mask = (arg: string | undefined) => {
      try {
        return parseModMask(arg ?? '');
      } catch (error) {
        throw new KeycodeParseError((error as ModifierError).message);
      }
    };

    const modFunction = MOD_FUNCTIONS[fn];
    if (modFunction !== undefined && fn !== 'ALL') {
      arity(1);
      const inner = this.parse(args[0] ?? '');
      if (inner <= 0xff) return this.encode({ type: 'mods', mods: modFunction, key: inner });
      const structure = this.scheme.decode(inner);
      if (structure?.type !== 'mods') {
        throw new KeycodeParseError(`${fn}() can only wrap a basic key or another modifier.`);
      }
      try {
        return this.encode({
          type: 'mods',
          mods: combineMods(modFunction, structure.mods),
          key: structure.key,
        });
      } catch (error) {
        throw new KeycodeParseError((error as Error).message);
      }
    }

    if (fn.endsWith('_T')) {
      const mods = MOD_FUNCTIONS[fn.slice(0, -2)];
      if (mods !== undefined) {
        arity(1);
        return this.encode({ type: 'modTap', mods, key: basicKey(args[0]) });
      }
    }

    switch (fn) {
      case 'MT':
        arity(2);
        return this.encode({ type: 'modTap', mods: mask(args[0]), key: basicKey(args[1]) });
      case 'LT':
        arity(2);
        return this.encode({
          type: 'layerTap',
          layer: parseIndex(args[0], 'Layer'),
          key: basicKey(args[1]),
        });
      case 'LM':
        arity(2);
        return this.encode({
          type: 'layerMod',
          layer: parseIndex(args[0], 'Layer'),
          mods: mask(args[1]),
        });
      case 'MO':
      case 'TG':
      case 'TO':
      case 'DF':
      case 'OSL':
      case 'TT':
      case 'PDF':
        arity(1);
        return this.encode({ type: 'layer', fn, layer: parseIndex(args[0], 'Layer') });
      case 'OSM':
        arity(1);
        return this.encode({ type: 'oneShotMod', mods: mask(args[0]) });
      case 'TD':
        arity(1);
        return this.encode({ type: 'tapDance', index: parseIndex(args[0], 'Tap dance') });
      case 'MACRO':
        arity(1);
        return this.encode({ type: 'macro', index: parseIndex(args[0], 'Macro') });
      case 'CUSTOM':
        arity(1);
        return this.encode({ type: 'custom', index: parseIndex(args[0], 'Custom keycode') });
      default:
        throw new KeycodeParseError(`Unknown function "${fn}()".`);
    }
  }
}
