/**
 * Maps `KeyboardEvent.code` (the physical key, independent of the OS layout)
 * to a QMK basic keycode name. Used for "press a key to assign it" and for
 * simulating key presses in demo mode.
 */
const SPECIAL: Readonly<Record<string, string>> = {
  Escape: 'KC_ESC',
  Enter: 'KC_ENT',
  Backspace: 'KC_BSPC',
  Tab: 'KC_TAB',
  Space: 'KC_SPC',
  Minus: 'KC_MINS',
  Equal: 'KC_EQL',
  BracketLeft: 'KC_LBRC',
  BracketRight: 'KC_RBRC',
  Backslash: 'KC_BSLS',
  IntlBackslash: 'KC_NUBS',
  Semicolon: 'KC_SCLN',
  Quote: 'KC_QUOT',
  Backquote: 'KC_GRV',
  Comma: 'KC_COMM',
  Period: 'KC_DOT',
  Slash: 'KC_SLSH',
  CapsLock: 'KC_CAPS',
  PrintScreen: 'KC_PSCR',
  ScrollLock: 'KC_SCRL',
  Pause: 'KC_PAUS',
  Insert: 'KC_INS',
  Home: 'KC_HOME',
  PageUp: 'KC_PGUP',
  Delete: 'KC_DEL',
  End: 'KC_END',
  PageDown: 'KC_PGDN',
  ArrowRight: 'KC_RGHT',
  ArrowLeft: 'KC_LEFT',
  ArrowDown: 'KC_DOWN',
  ArrowUp: 'KC_UP',
  NumLock: 'KC_NUM',
  NumpadDivide: 'KC_PSLS',
  NumpadMultiply: 'KC_PAST',
  NumpadSubtract: 'KC_PMNS',
  NumpadAdd: 'KC_PPLS',
  NumpadEnter: 'KC_PENT',
  NumpadDecimal: 'KC_PDOT',
  NumpadEqual: 'KC_PEQL',
  NumpadComma: 'KC_PCMM',
  ContextMenu: 'KC_APP',
  ControlLeft: 'KC_LCTL',
  ShiftLeft: 'KC_LSFT',
  AltLeft: 'KC_LALT',
  MetaLeft: 'KC_LGUI',
  OSLeft: 'KC_LGUI',
  ControlRight: 'KC_RCTL',
  ShiftRight: 'KC_RSFT',
  AltRight: 'KC_RALT',
  MetaRight: 'KC_RGUI',
  OSRight: 'KC_RGUI',
  IntlRo: 'KC_INT1',
  KanaMode: 'KC_INT2',
  IntlYen: 'KC_INT3',
  Convert: 'KC_INT4',
  NonConvert: 'KC_INT5',
  Lang1: 'KC_LNG1',
  Lang2: 'KC_LNG2',
  AudioVolumeMute: 'KC_MUTE',
  AudioVolumeUp: 'KC_VOLU',
  AudioVolumeDown: 'KC_VOLD',
  MediaTrackNext: 'KC_MNXT',
  MediaTrackPrevious: 'KC_MPRV',
  MediaStop: 'KC_MSTP',
  MediaPlayPause: 'KC_MPLY',
};

export function keycodeNameForCode(code: string): string | null {
  const letter = /^Key([A-Z])$/.exec(code);
  if (letter) return `KC_${letter[1]}`;
  const digit = /^Digit([0-9])$/.exec(code);
  if (digit) return `KC_${digit[1]}`;
  const numpad = /^Numpad([0-9])$/.exec(code);
  if (numpad) return `KC_P${numpad[1]}`;
  const fn = /^F([1-9]|1[0-9]|2[0-4])$/.exec(code);
  if (fn) return `KC_F${fn[1]}`;
  return SPECIAL[code] ?? null;
}
