/** One step of a dynamic (VIA) macro. */
export type MacroAction =
  | { readonly type: 'text'; readonly text: string }
  | { readonly type: 'tap' | 'down' | 'up'; readonly keycode: number }
  | { readonly type: 'delay'; readonly ms: number };

export class MacroError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'MacroError';
  }
}

/** The firmware reads at most four delay digits. */
export const MAX_MACRO_DELAY_MS = 9999;

/** Macros are typed with QMK's send_string, which only knows ASCII. */
export function isMacroCharacter(char: string): boolean {
  const code = char.charCodeAt(0);
  return char.length === 1 && ((code >= 0x20 && code <= 0x7e) || char === '\n' || char === '\t');
}

/** Keycodes a macro can press: basic HID keys, excluding the reserved 0x00-0x03. */
export function isMacroKeycode(code: number): boolean {
  return Number.isInteger(code) && code >= 0x04 && code <= 0xff;
}
