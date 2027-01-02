import {
  isMacroCharacter,
  isMacroKeycode,
  MacroError,
  MAX_MACRO_DELAY_MS,
  type MacroAction,
} from './types';

/*
 * Macro text syntax (compatible with VIA's macro editor):
 *   Hello world      types the text
 *   {KC_ENT}         taps a key
 *   {KC_LCTL,KC_C}   chord: presses all keys in order, releases in reverse
 *   {+KC_LSFT}       presses and holds a key
 *   {-KC_LSFT}       releases a key
 *   {250}            waits 250 ms
 *   \{  \\           a literal "{" or "\"
 */

type ResolveKeycode = (name: string) => number;

function resolveMacroKey(name: string, resolve: ResolveKeycode): number {
  const trimmed = name.trim();
  if (!trimmed) throw new MacroError('Missing key name inside {}.');
  let code: number;
  try {
    code = resolve(trimmed);
  } catch {
    throw new MacroError(`Unknown key "${trimmed}".`);
  }
  if (!isMacroKeycode(code)) {
    throw new MacroError(
      `"${trimmed}" cannot be used in a macro. Only basic keys work (letters, numbers, modifiers, F-keys, media keys...).`,
    );
  }
  return code;
}

function parseToken(token: string, resolve: ResolveKeycode): MacroAction[] {
  const body = token.trim();
  if (!body) throw new MacroError('Empty {} in macro.');
  if (/^\d+$/.test(body)) {
    const ms = Number(body);
    if (ms < 1 || ms > MAX_MACRO_DELAY_MS) {
      throw new MacroError(`Delays must be between 1 and ${MAX_MACRO_DELAY_MS} ms.`);
    }
    return [{ type: 'delay', ms }];
  }
  if (body.startsWith('+') || body.startsWith('-')) {
    return [
      {
        type: body.startsWith('+') ? 'down' : 'up',
        keycode: resolveMacroKey(body.slice(1), resolve),
      },
    ];
  }
  const keys = body.split(',').map((name) => resolveMacroKey(name, resolve));
  if (keys.length === 1) return [{ type: 'tap', keycode: keys[0]! }];
  return [
    ...keys.map((keycode) => ({ type: 'down' as const, keycode })),
    ...[...keys].reverse().map((keycode) => ({ type: 'up' as const, keycode })),
  ];
}

/** Parses macro text into actions. @throws {MacroError} */
export function parseMacroText(text: string, resolve: ResolveKeycode): MacroAction[] {
  const actions: MacroAction[] = [];
  let buffer = '';
  const flush = () => {
    if (buffer) actions.push({ type: 'text', text: buffer });
    buffer = '';
  };

  for (let i = 0; i < text.length; i++) {
    const char = text[i]!;
    const next = text[i + 1];
    if (char === '\\' && (next === '{' || next === '\\')) {
      buffer += next;
      i++;
      continue;
    }
    if (char === '{') {
      const end = text.indexOf('}', i);
      if (end < 0) throw new MacroError('A "{" is never closed. Type \\{ for a literal brace.');
      flush();
      actions.push(...parseToken(text.slice(i + 1, end), resolve));
      i = end;
      continue;
    }
    if (char === '\r') continue;
    if (!isMacroCharacter(char)) {
      throw new MacroError(`"${char}" cannot be typed by a macro (ASCII text only).`);
    }
    buffer += char;
  }
  flush();
  return actions;
}

function escapeText(text: string): string {
  return text.replace(/[\\{]/g, (char) => `\\${char}`);
}

/** Finds `down a, down b, ..., up b, up a` starting at `start` (2+ keys). */
export function chordAt(actions: readonly MacroAction[], start: number): number[] | null {
  const keys: number[] = [];
  let i = start;
  for (let action = actions[i]; action?.type === 'down'; action = actions[++i]) {
    keys.push(action.keycode);
  }
  if (keys.length < 2) return null;
  for (let j = keys.length - 1; j >= 0; j--, i++) {
    const action = actions[i];
    if (action?.type !== 'up' || action.keycode !== keys[j]) return null;
  }
  return keys;
}

/** Formats actions as macro text; the inverse of {@link parseMacroText}. */
export function formatMacroText(
  actions: readonly MacroAction[],
  nameOf: (keycode: number) => string,
): string {
  let out = '';
  for (let i = 0; i < actions.length; i++) {
    const action = actions[i]!;
    switch (action.type) {
      case 'text':
        out += escapeText(action.text);
        break;
      case 'delay':
        out += `{${action.ms}}`;
        break;
      case 'tap':
        out += `{${nameOf(action.keycode)}}`;
        break;
      case 'down': {
        const chord = chordAt(actions, i);
        if (chord) {
          out += `{${chord.map(nameOf).join(',')}}`;
          i += chord.length * 2 - 1;
        } else {
          out += `{+${nameOf(action.keycode)}}`;
        }
        break;
      }
      case 'up':
        out += `{-${nameOf(action.keycode)}}`;
        break;
    }
  }
  return out;
}
