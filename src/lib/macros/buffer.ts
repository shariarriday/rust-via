import { ProtocolVersion } from '$lib/via/constants';
import {
  isMacroCharacter,
  isMacroKeycode,
  MacroError,
  MAX_MACRO_DELAY_MS,
  type MacroAction,
} from './types';

/*
 * Firmware macro encoding (QMK dynamic_keymap.c / send_string):
 *   protocol 11+:  text bytes, 0x01 0x01 kc (tap), 0x01 0x02 kc (down),
 *                  0x01 0x03 kc (up), 0x01 0x04 <ascii digits> '|' (delay)
 *   older:         text bytes, 0x01 kc (tap), 0x02 kc (down), 0x03 kc (up)
 * Each macro ends with 0x00; macros are stored back to back.
 */
const PREFIX = 0x01;
const TAP = 0x01;
const DOWN = 0x02;
const UP = 0x03;
const DELAY = 0x04;
const DELAY_END = 0x7c; // '|'

const KEY_ACTION_CODE = { tap: TAP, down: DOWN, up: UP } as const;
const KEY_ACTION_TYPE: Readonly<Record<number, 'tap' | 'down' | 'up'>> = {
  [TAP]: 'tap',
  [DOWN]: 'down',
  [UP]: 'up',
};

const usesV2 = (protocolVersion: number) => protocolVersion >= ProtocolVersion.MacroV2;

/** Whether the firmware generation supports delays in macros. */
export function supportsMacroDelays(protocolVersion: number): boolean {
  return usesV2(protocolVersion);
}

/** Encodes one macro (without its 0x00 terminator). */
export function encodeMacro(actions: readonly MacroAction[], protocolVersion: number): number[] {
  const v2 = usesV2(protocolVersion);
  const bytes: number[] = [];
  for (const action of actions) {
    switch (action.type) {
      case 'text':
        for (const char of action.text) {
          if (!isMacroCharacter(char)) {
            throw new MacroError(`"${char}" cannot be typed by a macro (ASCII text only).`);
          }
          bytes.push(char.charCodeAt(0));
        }
        break;
      case 'tap':
      case 'down':
      case 'up':
        if (!isMacroKeycode(action.keycode)) {
          throw new MacroError('Macros can only press basic keys.');
        }
        if (v2) bytes.push(PREFIX);
        bytes.push(KEY_ACTION_CODE[action.type], action.keycode);
        break;
      case 'delay': {
        if (!v2) throw new MacroError('This firmware does not support delays in macros.');
        if (!Number.isInteger(action.ms) || action.ms < 1 || action.ms > MAX_MACRO_DELAY_MS) {
          throw new MacroError(`Delays must be between 1 and ${MAX_MACRO_DELAY_MS} ms.`);
        }
        bytes.push(PREFIX, DELAY, ...[...String(action.ms)].map((d) => d.charCodeAt(0)), DELAY_END);
        break;
      }
    }
  }
  return bytes;
}

/** Encodes all macros into the firmware buffer layout. */
export function encodeMacroBuffer(
  macros: readonly (readonly MacroAction[])[],
  protocolVersion: number,
): number[] {
  return macros.flatMap((macro) => [...encodeMacro(macro, protocolVersion), 0x00]);
}

/** Decodes one macro, without its 0x00 terminator. */
export function decodeMacro(bytes: readonly number[], protocolVersion: number): MacroAction[] {
  return decodeMacroBuffer([...bytes, 0x00], 1, protocolVersion)[0] ?? [];
}

/**
 * Decodes `count` macros from the firmware buffer. Tolerates truncated or
 * uninitialised buffers: missing macros come back empty and bytes that are not
 * printable ASCII are skipped.
 */
export function decodeMacroBuffer(
  bytes: ArrayLike<number>,
  count: number,
  protocolVersion: number,
): MacroAction[][] {
  const v2 = usesV2(protocolVersion);
  const macros: MacroAction[][] = [];
  let i = 0;
  const at = (index: number) => bytes[index] ?? 0;

  for (let m = 0; m < count; m++) {
    const actions: MacroAction[] = [];
    let text = '';
    const flush = () => {
      if (text) actions.push({ type: 'text', text });
      text = '';
    };

    while (i < bytes.length) {
      const byte = at(i);
      if (byte === 0x00) {
        i++;
        break;
      }
      if (v2 && byte === PREFIX) {
        const action = at(i + 1);
        if (KEY_ACTION_TYPE[action] && at(i + 2) !== 0x00) {
          flush();
          actions.push({ type: KEY_ACTION_TYPE[action], keycode: at(i + 2) });
          i += 3;
          continue;
        }
        if (action === DELAY) {
          let j = i + 2;
          let digits = '';
          while (j < bytes.length && at(j) !== DELAY_END && at(j) !== 0x00) {
            digits += String.fromCharCode(at(j));
            j++;
          }
          if (at(j) === DELAY_END) j++;
          const ms = Number.parseInt(digits, 10);
          if (Number.isFinite(ms) && ms > 0) {
            flush();
            actions.push({ type: 'delay', ms });
          }
          i = j;
          continue;
        }
        // Malformed prefix: skip it.
        i += action === 0x00 ? 1 : 2;
        continue;
      }
      if (!v2 && KEY_ACTION_TYPE[byte] && at(i + 1) !== 0x00) {
        flush();
        actions.push({ type: KEY_ACTION_TYPE[byte], keycode: at(i + 1) });
        i += 2;
        continue;
      }
      const char = String.fromCharCode(byte);
      if (isMacroCharacter(char)) text += char;
      i++;
    }
    flush();
    macros.push(actions);
  }
  return macros;
}
