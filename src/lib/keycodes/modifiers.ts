/**
 * QMK packs modifiers into 5 bits: Ctrl, Shift, Alt, GUI and a "right hand"
 * flag that applies to all of them (left and right cannot be mixed).
 */
export const MOD_CTRL = 0x01;
export const MOD_SHIFT = 0x02;
export const MOD_ALT = 0x04;
export const MOD_GUI = 0x08;
export const MOD_RIGHT = 0x10;
export const MOD_MASK = 0x1f;

const PARTS = [
  [MOD_CTRL, 'CTL', 'Ctrl'],
  [MOD_SHIFT, 'SFT', 'Shift'],
  [MOD_ALT, 'ALT', 'Alt'],
  [MOD_GUI, 'GUI', 'GUI'],
] as const;

export class ModifierError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'ModifierError';
  }
}

/** Mod function names accepted around a key, e.g. `LCTL(KC_C)`. */
export const MOD_FUNCTIONS: Readonly<Record<string, number>> = {
  LCTL: MOD_CTRL,
  LSFT: MOD_SHIFT,
  LALT: MOD_ALT,
  LGUI: MOD_GUI,
  LCMD: MOD_GUI,
  LWIN: MOD_GUI,
  LOPT: MOD_ALT,
  RCTL: MOD_RIGHT | MOD_CTRL,
  RSFT: MOD_RIGHT | MOD_SHIFT,
  RALT: MOD_RIGHT | MOD_ALT,
  RGUI: MOD_RIGHT | MOD_GUI,
  RCMD: MOD_RIGHT | MOD_GUI,
  RWIN: MOD_RIGHT | MOD_GUI,
  ROPT: MOD_RIGHT | MOD_ALT,
  ALGR: MOD_RIGHT | MOD_ALT,
  MEH: MOD_CTRL | MOD_SHIFT | MOD_ALT,
  HYPR: MOD_CTRL | MOD_SHIFT | MOD_ALT | MOD_GUI,
  ALL: MOD_CTRL | MOD_SHIFT | MOD_ALT | MOD_GUI,
};

/** `0x03` → `['LCTL', 'LSFT']`. */
export function modifierNames(mods: number): string[] {
  const side = mods & MOD_RIGHT ? 'R' : 'L';
  return PARTS.filter(([bit]) => mods & bit).map(([, short]) => `${side}${short}`);
}

/** `0x03` → `Ctrl+Shift`, `0x12` → `RShift`. */
export function modifierLabel(mods: number): string {
  const prefix = mods & MOD_RIGHT ? 'R' : '';
  return PARTS.filter(([bit]) => mods & bit)
    .map(([, , label]) => prefix + label)
    .join('+');
}

/** `0x03` → `MOD_LCTL|MOD_LSFT`. */
export function formatModMask(mods: number): string {
  return modifierNames(mods)
    .map((name) => `MOD_${name}`)
    .join('|');
}

/** Combines two masks, refusing to mix left- and right-hand modifiers. */
export function combineMods(a: number, b: number): number {
  if ((a & MOD_RIGHT) !== (b & MOD_RIGHT)) {
    throw new ModifierError('Left and right modifiers cannot be combined in one keycode.');
  }
  return a | b;
}

/** Parses `MOD_LCTL|MOD_LSFT`, `MOD_MEH`, `LCTL`, `0x03` or `3`. */
export function parseModMask(text: string): number {
  const tokens = text.split('|').map((token) => token.trim().toUpperCase());
  let mask: number | null = null;
  for (const token of tokens) {
    let value: number | undefined;
    if (/^0X[0-9A-F]+$/.test(token)) value = Number.parseInt(token.slice(2), 16);
    else if (/^\d+$/.test(token)) value = Number(token);
    else value = MOD_FUNCTIONS[token.replace(/^MOD_/, '')];
    if (value === undefined) throw new ModifierError(`Unknown modifier "${token}".`);
    mask = mask === null ? value : combineMods(mask, value);
  }
  if (mask === null || mask < 1 || mask > MOD_MASK) {
    throw new ModifierError(`"${text}" is not a valid modifier combination.`);
  }
  return mask;
}
