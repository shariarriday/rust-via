import { keycode as k, type KeycodeInfo } from './types';

/**
 * HID keyboard keycodes (0x00-0xFF) that are identical in every VIA protocol
 * version. Names follow QMK; long names are accepted as aliases.
 */

const letters = Array.from({ length: 26 }, (_, i) => {
  const letter = String.fromCharCode(65 + i);
  return k(0x04 + i, `KC_${letter}`, letter, letter, 'basic');
});

const DIGIT_SHIFTED = ['!', '@', '#', '$', '%', '^', '&', '*', '(', ')'];
const digits = Array.from({ length: 10 }, (_, i) => {
  const digit = String((i + 1) % 10);
  return k(0x1e + i, `KC_${digit}`, digit, digit, 'basic', { shifted: DIGIT_SHIFTED[i] });
});

const fKeys = (from: number, base: number, count: number) =>
  Array.from({ length: count }, (_, i) => {
    const n = from + i;
    return k(base + i, `KC_F${n}`, `F${n}`, `F${n}`, n <= 12 ? 'basic' : 'extended');
  });

const numpadDigits = Array.from({ length: 10 }, (_, i) => {
  const digit = (i + 1) % 10;
  return k(0x59 + i, `KC_P${digit}`, `Num ${digit}`, `Keypad ${digit}`, 'extended', {
    aliases: [`KC_KP_${digit}`],
  });
});

const international = Array.from({ length: 9 }, (_, i) => {
  const labels = ['Ro', 'Kana', 'Yen', 'Henkan', 'Muhenkan', 'Int 6', 'Int 7', 'Int 8', 'Int 9'];
  const extraAliases = [['KC_RO'], ['KC_KANA'], ['KC_JYEN'], ['KC_HENK'], ['KC_MHEN']];
  return k(0x87 + i, `KC_INT${i + 1}`, labels[i] ?? '', `International ${i + 1}`, 'extended', {
    aliases: [`KC_INTERNATIONAL_${i + 1}`, ...(extraAliases[i] ?? [])],
  });
});

const languages = Array.from({ length: 9 }, (_, i) => {
  const labels = ['Han/Yeong', 'Hanja', 'Katakana', 'Hiragana', 'Zen/Han'];
  return k(
    0x90 + i,
    `KC_LNG${i + 1}`,
    labels[i] ?? `Lang ${i + 1}`,
    `Language ${i + 1}`,
    'extended',
    {
      aliases: [`KC_LANGUAGE_${i + 1}`],
    },
  );
});

export const BASIC_KEYCODES: readonly KeycodeInfo[] = [
  ...letters,
  ...digits,
  k(0x29, 'KC_ESC', 'Esc', 'Escape', 'basic', { aliases: ['KC_ESCAPE'] }),
  k(0x28, 'KC_ENT', 'Enter', 'Enter', 'basic', { aliases: ['KC_ENTER'] }),
  k(0x2a, 'KC_BSPC', 'Bksp', 'Backspace', 'basic', { aliases: ['KC_BACKSPACE'] }),
  k(0x2b, 'KC_TAB', 'Tab', 'Tab', 'basic'),
  k(0x2c, 'KC_SPC', 'Space', 'Space', 'basic', { aliases: ['KC_SPACE'] }),
  k(0x2d, 'KC_MINS', '-', 'Minus', 'basic', { aliases: ['KC_MINUS'], shifted: '_' }),
  k(0x2e, 'KC_EQL', '=', 'Equal', 'basic', { aliases: ['KC_EQUAL'], shifted: '+' }),
  k(0x2f, 'KC_LBRC', '[', 'Left bracket', 'basic', {
    aliases: ['KC_LEFT_BRACKET'],
    shifted: '{',
  }),
  k(0x30, 'KC_RBRC', ']', 'Right bracket', 'basic', {
    aliases: ['KC_RIGHT_BRACKET'],
    shifted: '}',
  }),
  k(0x31, 'KC_BSLS', '\\', 'Backslash', 'basic', { aliases: ['KC_BACKSLASH'], shifted: '|' }),
  k(0x33, 'KC_SCLN', ';', 'Semicolon', 'basic', { aliases: ['KC_SEMICOLON'], shifted: ':' }),
  k(0x34, 'KC_QUOT', "'", 'Quote', 'basic', { aliases: ['KC_QUOTE'], shifted: '"' }),
  k(0x35, 'KC_GRV', '`', 'Grave accent', 'basic', { aliases: ['KC_GRAVE'], shifted: '~' }),
  k(0x36, 'KC_COMM', ',', 'Comma', 'basic', { aliases: ['KC_COMMA'], shifted: '<' }),
  k(0x37, 'KC_DOT', '.', 'Period', 'basic', { shifted: '>' }),
  k(0x38, 'KC_SLSH', '/', 'Slash', 'basic', { aliases: ['KC_SLASH'], shifted: '?' }),
  k(0x39, 'KC_CAPS', 'Caps', 'Caps Lock', 'basic', { aliases: ['KC_CAPS_LOCK'] }),
  ...fKeys(1, 0x3a, 12),
  k(0x46, 'KC_PSCR', 'PrtSc', 'Print Screen', 'basic', { aliases: ['KC_PRINT_SCREEN'] }),
  k(0x47, 'KC_SCRL', 'ScrLk', 'Scroll Lock', 'basic', {
    aliases: ['KC_SCROLL_LOCK', 'KC_SLCK'],
  }),
  k(0x48, 'KC_PAUS', 'Pause', 'Pause / Break', 'basic', { aliases: ['KC_PAUSE', 'KC_BRK'] }),
  k(0x49, 'KC_INS', 'Ins', 'Insert', 'basic', { aliases: ['KC_INSERT'] }),
  k(0x4a, 'KC_HOME', 'Home', 'Home', 'basic'),
  k(0x4b, 'KC_PGUP', 'PgUp', 'Page Up', 'basic', { aliases: ['KC_PAGE_UP'] }),
  k(0x4c, 'KC_DEL', 'Del', 'Delete', 'basic', { aliases: ['KC_DELETE'] }),
  k(0x4d, 'KC_END', 'End', 'End', 'basic'),
  k(0x4e, 'KC_PGDN', 'PgDn', 'Page Down', 'basic', { aliases: ['KC_PAGE_DOWN'] }),
  k(0x4f, 'KC_RGHT', '→', 'Right arrow', 'basic', { aliases: ['KC_RIGHT'] }),
  k(0x50, 'KC_LEFT', '←', 'Left arrow', 'basic'),
  k(0x51, 'KC_DOWN', '↓', 'Down arrow', 'basic'),
  k(0x52, 'KC_UP', '↑', 'Up arrow', 'basic'),
  k(0xe0, 'KC_LCTL', 'LCtrl', 'Left Control', 'basic', { aliases: ['KC_LEFT_CTRL'] }),
  k(0xe1, 'KC_LSFT', 'LShift', 'Left Shift', 'basic', { aliases: ['KC_LEFT_SHIFT'] }),
  k(0xe2, 'KC_LALT', 'LAlt', 'Left Alt / Option', 'basic', {
    aliases: ['KC_LEFT_ALT', 'KC_LOPT'],
  }),
  k(0xe3, 'KC_LGUI', 'LWin', 'Left GUI (Windows / Command)', 'basic', {
    aliases: ['KC_LEFT_GUI', 'KC_LCMD', 'KC_LWIN'],
  }),
  k(0xe4, 'KC_RCTL', 'RCtrl', 'Right Control', 'basic', { aliases: ['KC_RIGHT_CTRL'] }),
  k(0xe5, 'KC_RSFT', 'RShift', 'Right Shift', 'basic', { aliases: ['KC_RIGHT_SHIFT'] }),
  k(0xe6, 'KC_RALT', 'RAlt', 'Right Alt / AltGr', 'basic', {
    aliases: ['KC_RIGHT_ALT', 'KC_ROPT', 'KC_ALGR'],
  }),
  k(0xe7, 'KC_RGUI', 'RWin', 'Right GUI (Windows / Command)', 'basic', {
    aliases: ['KC_RIGHT_GUI', 'KC_RCMD', 'KC_RWIN'],
  }),
  k(0x65, 'KC_APP', 'Menu', 'Application (context menu)', 'basic', {
    aliases: ['KC_APPLICATION'],
  }),
  k(0x00, 'KC_NO', '', 'None (does nothing)', 'basic', { aliases: ['XXXXXXX'] }),
  k(0x01, 'KC_TRNS', '▽', 'Transparent (uses the key from the layer below)', 'basic', {
    aliases: ['KC_TRANSPARENT', '_______'],
  }),

  // Extended: numpad, F13-F24, ISO/JIS and rarely used HID keys.
  k(0x53, 'KC_NUM', 'NumLk', 'Num Lock', 'extended', { aliases: ['KC_NUM_LOCK', 'KC_NLCK'] }),
  k(0x54, 'KC_PSLS', 'Num /', 'Keypad /', 'extended', { aliases: ['KC_KP_SLASH'] }),
  k(0x55, 'KC_PAST', 'Num *', 'Keypad *', 'extended', { aliases: ['KC_KP_ASTERISK'] }),
  k(0x56, 'KC_PMNS', 'Num -', 'Keypad -', 'extended', { aliases: ['KC_KP_MINUS'] }),
  k(0x57, 'KC_PPLS', 'Num +', 'Keypad +', 'extended', { aliases: ['KC_KP_PLUS'] }),
  k(0x58, 'KC_PENT', 'Num Enter', 'Keypad Enter', 'extended', { aliases: ['KC_KP_ENTER'] }),
  ...numpadDigits,
  k(0x63, 'KC_PDOT', 'Num .', 'Keypad .', 'extended', { aliases: ['KC_KP_DOT'] }),
  k(0x67, 'KC_PEQL', 'Num =', 'Keypad =', 'extended', { aliases: ['KC_KP_EQUAL'] }),
  k(0x85, 'KC_PCMM', 'Num ,', 'Keypad ,', 'extended', { aliases: ['KC_KP_COMMA'] }),
  k(0x86, 'KC_KP_EQUAL_AS400', 'Num = AS400', 'Keypad = (AS/400)', 'extended'),
  ...fKeys(13, 0x68, 12),
  k(0x32, 'KC_NUHS', 'ISO #', 'Non-US # and ~ (ISO)', 'extended', {
    aliases: ['KC_NONUS_HASH'],
    shifted: '~',
  }),
  k(0x64, 'KC_NUBS', 'ISO \\', 'Non-US \\ and | (ISO)', 'extended', {
    aliases: ['KC_NONUS_BACKSLASH'],
    shifted: '|',
  }),
  ...international,
  ...languages,
  k(0x66, 'KC_KB_POWER', 'Power', 'Keyboard power (HID)', 'extended'),
  k(0x74, 'KC_EXEC', 'Exec', 'Execute', 'extended', { aliases: ['KC_EXECUTE'] }),
  k(0x75, 'KC_HELP', 'Help', 'Help', 'extended'),
  k(0x76, 'KC_MENU', 'HID Menu', 'Menu (HID)', 'extended'),
  k(0x77, 'KC_SLCT', 'Select', 'Select', 'extended', { aliases: ['KC_SELECT'] }),
  k(0x78, 'KC_STOP', 'Stop', 'Stop', 'extended'),
  k(0x79, 'KC_AGIN', 'Again', 'Again', 'extended', { aliases: ['KC_AGAIN'] }),
  k(0x7a, 'KC_UNDO', 'Undo', 'Undo', 'extended'),
  k(0x7b, 'KC_CUT', 'Cut', 'Cut', 'extended'),
  k(0x7c, 'KC_COPY', 'Copy', 'Copy', 'extended'),
  k(0x7d, 'KC_PSTE', 'Paste', 'Paste', 'extended', { aliases: ['KC_PASTE'] }),
  k(0x7e, 'KC_FIND', 'Find', 'Find', 'extended'),
  k(0x7f, 'KC_KB_MUTE', 'HID Mute', 'Keyboard mute (HID)', 'extended'),
  k(0x80, 'KC_KB_VOLUME_UP', 'HID Vol+', 'Keyboard volume up (HID)', 'extended'),
  k(0x81, 'KC_KB_VOLUME_DOWN', 'HID Vol-', 'Keyboard volume down (HID)', 'extended'),
  k(0x82, 'KC_LCAP', 'Lock Caps', 'Locking Caps Lock', 'extended', {
    aliases: ['KC_LOCKING_CAPS_LOCK'],
  }),
  k(0x83, 'KC_LNUM', 'Lock Num', 'Locking Num Lock', 'extended', {
    aliases: ['KC_LOCKING_NUM_LOCK'],
  }),
  k(0x84, 'KC_LSCR', 'Lock Scroll', 'Locking Scroll Lock', 'extended', {
    aliases: ['KC_LOCKING_SCROLL_LOCK'],
  }),
  k(0x99, 'KC_ERAS', 'Erase', 'Alternate erase', 'extended', { aliases: ['KC_ALTERNATE_ERASE'] }),
  k(0x9a, 'KC_SYRQ', 'SysRq', 'System request', 'extended', { aliases: ['KC_SYSTEM_REQUEST'] }),
  k(0x9b, 'KC_CNCL', 'Cancel', 'Cancel', 'extended', { aliases: ['KC_CANCEL'] }),
  k(0x9c, 'KC_CLR', 'Clear', 'Clear', 'extended', { aliases: ['KC_CLEAR'] }),
  k(0x9d, 'KC_PRIR', 'Prior', 'Prior', 'extended', { aliases: ['KC_PRIOR'] }),
  k(0x9e, 'KC_RETN', 'Return', 'Return', 'extended', { aliases: ['KC_RETURN'] }),
  k(0x9f, 'KC_SEPR', 'Separator', 'Separator', 'extended', { aliases: ['KC_SEPARATOR'] }),
  k(0xa0, 'KC_OUT', 'Out', 'Out', 'extended'),
  k(0xa1, 'KC_OPER', 'Oper', 'Oper', 'extended'),
  k(0xa2, 'KC_CLAG', 'Clear Again', 'Clear / Again', 'extended', { aliases: ['KC_CLEAR_AGAIN'] }),
  k(0xa3, 'KC_CRSL', 'CrSel', 'CrSel / Props', 'extended', { aliases: ['KC_CRSEL'] }),
  k(0xa4, 'KC_EXSL', 'ExSel', 'ExSel', 'extended', { aliases: ['KC_EXSEL'] }),

  // System and consumer (media) keys.
  k(0xa8, 'KC_MUTE', 'Mute', 'Mute audio', 'media', { aliases: ['KC_AUDIO_MUTE'] }),
  k(0xa9, 'KC_VOLU', 'Vol +', 'Volume up', 'media', { aliases: ['KC_AUDIO_VOL_UP'] }),
  k(0xaa, 'KC_VOLD', 'Vol -', 'Volume down', 'media', { aliases: ['KC_AUDIO_VOL_DOWN'] }),
  k(0xae, 'KC_MPLY', 'Play', 'Play / pause', 'media', { aliases: ['KC_MEDIA_PLAY_PAUSE'] }),
  k(0xad, 'KC_MSTP', 'Stop', 'Stop playback', 'media', { aliases: ['KC_MEDIA_STOP'] }),
  k(0xab, 'KC_MNXT', 'Next', 'Next track', 'media', { aliases: ['KC_MEDIA_NEXT_TRACK'] }),
  k(0xac, 'KC_MPRV', 'Prev', 'Previous track', 'media', { aliases: ['KC_MEDIA_PREV_TRACK'] }),
  k(0xbb, 'KC_MFFD', 'FFwd', 'Fast forward', 'media', { aliases: ['KC_MEDIA_FAST_FORWARD'] }),
  k(0xbc, 'KC_MRWD', 'Rewind', 'Rewind', 'media', { aliases: ['KC_MEDIA_REWIND'] }),
  k(0xaf, 'KC_MSEL', 'Player', 'Launch media player', 'media', { aliases: ['KC_MEDIA_SELECT'] }),
  k(0xb0, 'KC_EJCT', 'Eject', 'Eject', 'media', { aliases: ['KC_MEDIA_EJECT'] }),
  k(0xbd, 'KC_BRIU', 'Bright +', 'Screen brightness up', 'media', {
    aliases: ['KC_BRIGHTNESS_UP'],
  }),
  k(0xbe, 'KC_BRID', 'Bright -', 'Screen brightness down', 'media', {
    aliases: ['KC_BRIGHTNESS_DOWN'],
  }),
  k(0xb1, 'KC_MAIL', 'Mail', 'Launch mail', 'media'),
  k(0xb2, 'KC_CALC', 'Calc', 'Launch calculator', 'media', { aliases: ['KC_CALCULATOR'] }),
  k(0xb3, 'KC_MYCM', 'My PC', 'Open file browser', 'media', { aliases: ['KC_MY_COMPUTER'] }),
  k(0xb4, 'KC_WSCH', 'Search', 'Browser search', 'media', { aliases: ['KC_WWW_SEARCH'] }),
  k(0xb5, 'KC_WHOM', 'Web Home', 'Browser home', 'media', { aliases: ['KC_WWW_HOME'] }),
  k(0xb6, 'KC_WBAK', 'Back', 'Browser back', 'media', { aliases: ['KC_WWW_BACK'] }),
  k(0xb7, 'KC_WFWD', 'Forward', 'Browser forward', 'media', { aliases: ['KC_WWW_FORWARD'] }),
  k(0xb8, 'KC_WSTP', 'Web Stop', 'Browser stop', 'media', { aliases: ['KC_WWW_STOP'] }),
  k(0xb9, 'KC_WREF', 'Refresh', 'Browser refresh', 'media', { aliases: ['KC_WWW_REFRESH'] }),
  k(0xba, 'KC_WFAV', 'Favs', 'Browser favourites', 'media', { aliases: ['KC_WWW_FAVORITES'] }),
  k(0xa5, 'KC_PWR', 'Power', 'System power down', 'media', { aliases: ['KC_SYSTEM_POWER'] }),
  k(0xa6, 'KC_SLEP', 'Sleep', 'System sleep', 'media', { aliases: ['KC_SYSTEM_SLEEP'] }),
  k(0xa7, 'KC_WAKE', 'Wake', 'System wake', 'media', { aliases: ['KC_SYSTEM_WAKE'] }),
];
