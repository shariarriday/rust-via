import { keycodeNameForCode } from '$lib/keycodes/browser';

type KeyPress = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'shiftKey' | 'altKey' | 'metaKey'>;

const MODIFIER = /^(Control|Shift|Alt|AltGraph|Meta|OS)$/;

/** Writes one key press down as macro text; empty for a lone modifier or an unknown key. */
export function macroText(press: KeyPress): string {
  const { key, code, ctrlKey, shiftKey, altKey, metaKey } = press;
  if (MODIFIER.test(key)) return '';
  if (/^[ -~]$/.test(key) && !ctrlKey && !altKey && !metaKey) return key.replace(/[{\\]/, '\\$&');
  const name = keycodeNameForCode(code);
  if (!name) return '';
  const held = [
    ctrlKey && 'KC_LCTL',
    shiftKey && 'KC_LSFT',
    altKey && 'KC_LALT',
    metaKey && 'KC_LGUI',
  ].filter(Boolean);
  return `{${[...held, name].join(',')}}`;
}
