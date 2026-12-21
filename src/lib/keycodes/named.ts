import { keycode as k, type KeycodeInfo } from './types';

/**
 * Named keycodes whose values depend on the VIA protocol generation.
 * Protocol 12+ uses the QMK 0.19 keycode layout (values verified against
 * QMK's `quantum/keycodes.h`); older firmware uses the legacy layout.
 */

interface MouseBases {
  readonly cursor: number;
  readonly button: number;
  readonly buttons: number;
  readonly wheel: number;
  readonly accel: number;
}

function mouseKeycodes(bases: MouseBases, legacyNames: boolean): KeycodeInfo[] {
  const pick = (modern: string, legacy: string) =>
    legacyNames ? { name: legacy, alias: modern } : { name: modern, alias: legacy };
  const cursor = [
    ['MS_UP', 'KC_MS_U', 'Mouse ↑', 'Move mouse up'],
    ['MS_DOWN', 'KC_MS_D', 'Mouse ↓', 'Move mouse down'],
    ['MS_LEFT', 'KC_MS_L', 'Mouse ←', 'Move mouse left'],
    ['MS_RGHT', 'KC_MS_R', 'Mouse →', 'Move mouse right'],
  ] as const;
  const wheel = [
    ['MS_WHLU', 'KC_WH_U', 'Wheel ↑', 'Scroll up'],
    ['MS_WHLD', 'KC_WH_D', 'Wheel ↓', 'Scroll down'],
    ['MS_WHLL', 'KC_WH_L', 'Wheel ←', 'Scroll left'],
    ['MS_WHLR', 'KC_WH_R', 'Wheel →', 'Scroll right'],
  ] as const;
  const out: KeycodeInfo[] = [];
  cursor.forEach(([modern, legacy, label, title], i) => {
    const { name, alias } = pick(modern, legacy);
    out.push(k(bases.cursor + i, name, label, title, 'mouse', { aliases: [alias] }));
  });
  for (let i = 0; i < bases.buttons; i++) {
    const { name, alias } = pick(`MS_BTN${i + 1}`, `KC_BTN${i + 1}`);
    out.push(
      k(bases.button + i, name, `Click ${i + 1}`, `Mouse button ${i + 1}`, 'mouse', {
        aliases: [alias],
      }),
    );
  }
  wheel.forEach(([modern, legacy, label, title], i) => {
    const { name, alias } = pick(modern, legacy);
    out.push(k(bases.wheel + i, name, label, title, 'mouse', { aliases: [alias] }));
  });
  for (let i = 0; i < 3; i++) {
    const { name, alias } = pick(`MS_ACL${i}`, `KC_ACL${i}`);
    out.push(
      k(bases.accel + i, name, `Accel ${i}`, `Mouse acceleration ${i}`, 'mouse', {
        aliases: [alias],
      }),
    );
  }
  return out;
}

const magic: [number, string, string, string][] = [
  [0x7000, 'CL_SWAP', 'Swap Ctrl/Caps', 'Swap Caps Lock and Left Control'],
  [0x7001, 'CL_NORM', 'Unswap Ctrl/Caps', 'Unswap Caps Lock and Left Control'],
  [0x7002, 'CL_TOGG', 'Toggle Ctrl/Caps', 'Toggle the Caps Lock / Left Control swap'],
  [0x7003, 'CL_CAPS', 'Caps as Caps', 'Stop treating Caps Lock as Control'],
  [0x7004, 'CL_CTRL', 'Caps as Ctrl', 'Treat Caps Lock as Control'],
  [0x7005, 'AG_LSWP', 'Swap LAlt/LGui', 'Swap Left Alt and Left GUI'],
  [0x7006, 'AG_LNRM', 'Unswap LAlt/LGui', 'Unswap Left Alt and Left GUI'],
  [0x7007, 'AG_RSWP', 'Swap RAlt/RGui', 'Swap Right Alt and Right GUI'],
  [0x7008, 'AG_RNRM', 'Unswap RAlt/RGui', 'Unswap Right Alt and Right GUI'],
  [0x7009, 'GU_ON', 'GUI On', 'Enable the GUI keys'],
  [0x700a, 'GU_OFF', 'GUI Off', 'Disable the GUI keys (gaming)'],
  [0x700b, 'GU_TOGG', 'GUI Toggle', 'Toggle the GUI keys'],
  [0x700c, 'GE_SWAP', 'Swap `/Esc', 'Swap Grave and Escape'],
  [0x700d, 'GE_NORM', 'Unswap `/Esc', 'Unswap Grave and Escape'],
  [0x700e, 'BS_SWAP', 'Swap \\/Bksp', 'Swap Backslash and Backspace'],
  [0x700f, 'BS_NORM', 'Unswap \\/Bksp', 'Unswap Backslash and Backspace'],
  [0x7010, 'BS_TOGG', 'Toggle \\/Bksp', 'Toggle the Backslash / Backspace swap'],
  [0x7011, 'NK_ON', 'NKRO On', 'Enable N-key rollover'],
  [0x7012, 'NK_OFF', 'NKRO Off', 'Disable N-key rollover'],
  [0x7013, 'NK_TOGG', 'NKRO Toggle', 'Toggle N-key rollover'],
  [0x7014, 'AG_SWAP', 'Swap Alt/Gui', 'Swap Alt and GUI on both sides'],
  [0x7015, 'AG_NORM', 'Unswap Alt/Gui', 'Unswap Alt and GUI on both sides'],
  [0x7016, 'AG_TOGG', 'Toggle Alt/Gui', 'Toggle the Alt / GUI swap'],
  [0x7017, 'CG_LSWP', 'Swap LCtl/LGui', 'Swap Left Control and Left GUI'],
  [0x7018, 'CG_LNRM', 'Unswap LCtl/LGui', 'Unswap Left Control and Left GUI'],
  [0x7019, 'CG_RSWP', 'Swap RCtl/RGui', 'Swap Right Control and Right GUI'],
  [0x701a, 'CG_RNRM', 'Unswap RCtl/RGui', 'Unswap Right Control and Right GUI'],
  [0x701b, 'CG_SWAP', 'Swap Ctl/Gui', 'Swap Control and GUI on both sides'],
  [0x701c, 'CG_NORM', 'Unswap Ctl/Gui', 'Unswap Control and GUI on both sides'],
  [0x701d, 'CG_TOGG', 'Toggle Ctl/Gui', 'Toggle the Control / GUI swap'],
  [0x701e, 'EH_LEFT', 'EE Hands L', 'Set this half as the left hand (split keyboards)'],
  [0x701f, 'EH_RGHT', 'EE Hands R', 'Set this half as the right hand (split keyboards)'],
  [0x7020, 'EC_SWAP', 'Swap Esc/Caps', 'Swap Escape and Caps Lock'],
  [0x7021, 'EC_NORM', 'Unswap Esc/Caps', 'Unswap Escape and Caps Lock'],
  [0x7022, 'EC_TOGG', 'Toggle Esc/Caps', 'Toggle the Escape / Caps Lock swap'],
];

const quantum: [number, string, string, string, string[]?][] = [
  [
    0x7c00,
    'QK_BOOT',
    'Boot',
    'Enter bootloader (for flashing firmware)',
    ['QK_BOOTLOADER', 'RESET'],
  ],
  [0x7c01, 'QK_RBT', 'Reboot', 'Reboot the keyboard', ['QK_REBOOT']],
  [0x7c02, 'DB_TOGG', 'Debug', 'Toggle debug mode', ['QK_DEBUG_TOGGLE', 'DEBUG']],
  [
    0x7c03,
    'EE_CLR',
    'Clear EEPROM',
    'Reset all settings stored in EEPROM',
    ['QK_CLEAR_EEPROM', 'EEP_RST'],
  ],
  [
    0x7c16,
    'QK_GESC',
    'Esc `',
    'Escape, or ` with Shift/GUI',
    ['QK_GRAVE_ESCAPE', 'KC_GESC', 'GRAVE_ESC'],
  ],
  [0x7c73, 'CW_TOGG', 'Caps Word', 'Toggle Caps Word', ['QK_CAPS_WORD_TOGGLE']],
  [0x7c79, 'QK_REP', 'Repeat', 'Repeat the last key', ['QK_REPEAT_KEY']],
  [0x7c7a, 'QK_AREP', 'Alt Repeat', 'Alternate repeat of the last key', ['QK_ALT_REPEAT_KEY']],
  [0x7c7b, 'QK_LLCK', 'Layer Lock', 'Lock the current layer', ['QK_LAYER_LOCK']],
  [0x7c58, 'QK_LEAD', 'Leader', 'Leader key', ['QK_LEADER']],
  [0x7c59, 'QK_LOCK', 'Key Lock', 'Hold down the next key until it is pressed again'],
  [0x7c18, 'SC_LCPO', 'LCtrl (', 'Left Control when held, ( when tapped', ['KC_LCPO']],
  [0x7c19, 'SC_RCPC', 'RCtrl )', 'Right Control when held, ) when tapped', ['KC_RCPC']],
  [0x7c1a, 'SC_LSPO', 'LShift (', 'Left Shift when held, ( when tapped', ['KC_LSPO']],
  [0x7c1b, 'SC_RSPC', 'RShift )', 'Right Shift when held, ) when tapped', ['KC_RSPC']],
  [0x7c1c, 'SC_LAPO', 'LAlt (', 'Left Alt when held, ( when tapped', ['KC_LAPO']],
  [0x7c1d, 'SC_RAPC', 'RAlt )', 'Right Alt when held, ) when tapped', ['KC_RAPC']],
  [0x7c1e, 'SC_SENT', 'RShift Enter', 'Right Shift when held, Enter when tapped', ['KC_SFTENT']],
  [0x7c10, 'AS_DOWN', 'AS Down', 'Auto Shift: decrease timeout', ['QK_AUTO_SHIFT_DOWN']],
  [0x7c11, 'AS_UP', 'AS Up', 'Auto Shift: increase timeout', ['QK_AUTO_SHIFT_UP']],
  [0x7c12, 'AS_RPT', 'AS Report', 'Auto Shift: report timeout', ['QK_AUTO_SHIFT_REPORT']],
  [0x7c13, 'AS_ON', 'AS On', 'Auto Shift on', ['QK_AUTO_SHIFT_ON']],
  [0x7c14, 'AS_OFF', 'AS Off', 'Auto Shift off', ['QK_AUTO_SHIFT_OFF']],
  [0x7c15, 'AS_TOGG', 'AS Toggle', 'Toggle Auto Shift', ['QK_AUTO_SHIFT_TOGGLE']],
  [0x7c50, 'CM_ON', 'Combo On', 'Enable combos', ['QK_COMBO_ON']],
  [0x7c51, 'CM_OFF', 'Combo Off', 'Disable combos', ['QK_COMBO_OFF']],
  [0x7c52, 'CM_TOGG', 'Combo Toggle', 'Toggle combos', ['QK_COMBO_TOGGLE']],
  [0x7c5a, 'OS_ON', 'OS On', 'Enable one-shot keys', ['QK_ONE_SHOT_ON']],
  [0x7c5b, 'OS_OFF', 'OS Off', 'Disable one-shot keys', ['QK_ONE_SHOT_OFF']],
  [0x7c5c, 'OS_TOGG', 'OS Toggle', 'Toggle one-shot keys', ['QK_ONE_SHOT_TOGGLE']],
  [0x7c53, 'DM_REC1', 'Rec 1', 'Start recording dynamic macro 1'],
  [0x7c54, 'DM_REC2', 'Rec 2', 'Start recording dynamic macro 2'],
  [0x7c55, 'DM_RSTP', 'Rec Stop', 'Stop recording a dynamic macro'],
  [0x7c56, 'DM_PLY1', 'Play 1', 'Play dynamic macro 1'],
  [0x7c57, 'DM_PLY2', 'Play 2', 'Play dynamic macro 2'],
  [0x7c77, 'TL_LOWR', 'Tri Lower', 'Tri-layer: lower', ['QK_TRI_LAYER_LOWER']],
  [0x7c78, 'TL_UPPR', 'Tri Upper', 'Tri-layer: upper', ['QK_TRI_LAYER_UPPER']],
];

const lighting: [number, string, string, string, string[]][] = [
  [0x7820, 'RGB_TOG', 'RGB Toggle', 'Toggle lighting on/off', ['UG_TOGG']],
  [0x7821, 'RGB_MOD', 'RGB Mode +', 'Next lighting effect', ['UG_NEXT', 'RGB_MODE_FORWARD']],
  [0x7822, 'RGB_RMOD', 'RGB Mode -', 'Previous lighting effect', ['UG_PREV', 'RGB_MODE_REVERSE']],
  [0x7823, 'RGB_HUI', 'Hue +', 'Increase hue', ['UG_HUEU']],
  [0x7824, 'RGB_HUD', 'Hue -', 'Decrease hue', ['UG_HUED']],
  [0x7825, 'RGB_SAI', 'Sat +', 'Increase saturation', ['UG_SATU']],
  [0x7826, 'RGB_SAD', 'Sat -', 'Decrease saturation', ['UG_SATD']],
  [0x7827, 'RGB_VAI', 'Bright +', 'Increase lighting brightness', ['UG_VALU']],
  [0x7828, 'RGB_VAD', 'Bright -', 'Decrease lighting brightness', ['UG_VALD']],
  [0x7829, 'RGB_SPI', 'Speed +', 'Increase effect speed', ['UG_SPDU']],
  [0x782a, 'RGB_SPD', 'Speed -', 'Decrease effect speed', ['UG_SPDD']],
  [0x782b, 'RGB_M_P', 'Plain', 'Effect: solid colour', ['RGB_MODE_PLAIN']],
  [0x782c, 'RGB_M_B', 'Breathe', 'Effect: breathing', ['RGB_MODE_BREATHE']],
  [0x782d, 'RGB_M_R', 'Rainbow', 'Effect: rainbow', ['RGB_MODE_RAINBOW']],
  [0x782e, 'RGB_M_SW', 'Swirl', 'Effect: swirl', ['RGB_MODE_SWIRL']],
  [0x782f, 'RGB_M_SN', 'Snake', 'Effect: snake', ['RGB_MODE_SNAKE']],
  [0x7830, 'RGB_M_K', 'Knight', 'Effect: knight rider', ['RGB_MODE_KNIGHT']],
  [0x7831, 'RGB_M_X', 'Xmas', 'Effect: christmas', ['RGB_MODE_XMAS']],
  [0x7832, 'RGB_M_G', 'Gradient', 'Effect: static gradient', ['RGB_MODE_GRADIENT']],
  [0x7833, 'RGB_M_T', 'RGB Test', 'Effect: RGB test', ['RGB_MODE_RGBTEST']],
  [0x7834, 'RGB_M_TW', 'Twinkle', 'Effect: twinkle', ['RGB_MODE_TWINKLE']],
  [0x7840, 'RM_ON', 'RM On', 'RGB Matrix on (QMK 0.27+)', ['QK_RGB_MATRIX_ON']],
  [0x7841, 'RM_OFF', 'RM Off', 'RGB Matrix off (QMK 0.27+)', ['QK_RGB_MATRIX_OFF']],
  [0x7842, 'RM_TOGG', 'RM Toggle', 'Toggle RGB Matrix (QMK 0.27+)', ['QK_RGB_MATRIX_TOGGLE']],
  [0x7843, 'RM_NEXT', 'RM Mode +', 'Next RGB Matrix effect (QMK 0.27+)', []],
  [0x7844, 'RM_PREV', 'RM Mode -', 'Previous RGB Matrix effect (QMK 0.27+)', []],
  [0x7845, 'RM_HUEU', 'RM Hue +', 'RGB Matrix hue up (QMK 0.27+)', []],
  [0x7846, 'RM_HUED', 'RM Hue -', 'RGB Matrix hue down (QMK 0.27+)', []],
  [0x7847, 'RM_SATU', 'RM Sat +', 'RGB Matrix saturation up (QMK 0.27+)', []],
  [0x7848, 'RM_SATD', 'RM Sat -', 'RGB Matrix saturation down (QMK 0.27+)', []],
  [0x7849, 'RM_VALU', 'RM Bright +', 'RGB Matrix brightness up (QMK 0.27+)', []],
  [0x784a, 'RM_VALD', 'RM Bright -', 'RGB Matrix brightness down (QMK 0.27+)', []],
  [0x784b, 'RM_SPDU', 'RM Speed +', 'RGB Matrix speed up (QMK 0.27+)', []],
  [0x784c, 'RM_SPDD', 'RM Speed -', 'RGB Matrix speed down (QMK 0.27+)', []],
  [0x784d, 'RM_FLGN', 'RM Flags +', 'Next RGB Matrix LED flags (QMK 0.27+)', []],
  [0x784e, 'RM_FLGP', 'RM Flags -', 'Previous RGB Matrix LED flags (QMK 0.27+)', []],
  [0x7800, 'BL_ON', 'BL On', 'Backlight on', ['QK_BACKLIGHT_ON']],
  [0x7801, 'BL_OFF', 'BL Off', 'Backlight off', ['QK_BACKLIGHT_OFF']],
  [0x7802, 'BL_TOGG', 'BL Toggle', 'Toggle backlight', ['QK_BACKLIGHT_TOGGLE']],
  [0x7803, 'BL_DOWN', 'BL -', 'Backlight down', ['BL_DEC']],
  [0x7804, 'BL_UP', 'BL +', 'Backlight up', ['BL_INC']],
  [0x7805, 'BL_STEP', 'BL Cycle', 'Cycle backlight levels', ['QK_BACKLIGHT_STEP']],
  [0x7806, 'BL_BRTG', 'BL Breathe', 'Toggle backlight breathing', []],
];

/** Named keycodes for VIA protocol 12+ (QMK 0.19 and newer). */
export const V12_NAMED_KEYCODES: readonly KeycodeInfo[] = [
  k(0xbf, 'KC_CPNL', 'Ctrl Panel', 'Open control panel', 'media', {
    aliases: ['KC_CONTROL_PANEL'],
  }),
  k(0xc0, 'KC_ASST', 'Assistant', 'Launch assistant', 'media', { aliases: ['KC_ASSISTANT'] }),
  k(0xc1, 'KC_MCTL', 'Mission Ctl', 'macOS Mission Control', 'media', {
    aliases: ['KC_MISSION_CONTROL'],
  }),
  k(0xc2, 'KC_LPAD', 'Launchpad', 'macOS Launchpad', 'media', { aliases: ['KC_LAUNCHPAD'] }),
  ...mouseKeycodes({ cursor: 0xcd, button: 0xd1, buttons: 8, wheel: 0xd9, accel: 0xdd }, false),
  ...quantum.map(([code, name, label, title, aliases]) =>
    k(code, name, label, title, 'special', { aliases: aliases ?? [] }),
  ),
  ...magic.map(([code, name, label, title]) => k(code, name, label, title, 'special')),
  ...lighting.map(([code, name, label, title, aliases]) =>
    k(code, name, label, title, 'lighting', { aliases }),
  ),
];

/** Named keycodes for firmware older than VIA protocol 12. */
export const LEGACY_NAMED_KEYCODES: readonly KeycodeInfo[] = [
  ...mouseKeycodes({ cursor: 0xf0, button: 0xf4, buttons: 5, wheel: 0xf9, accel: 0xfd }, true),
  k(0x5c00, 'QK_BOOT', 'Boot', 'Enter bootloader (for flashing firmware)', 'special', {
    aliases: ['RESET', 'QK_BOOTLOADER'],
  }),
  k(0x5c01, 'DB_TOGG', 'Debug', 'Toggle debug mode', 'special', { aliases: ['DEBUG'] }),
  k(0x5c16, 'QK_GESC', 'Esc `', 'Escape, or ` with Shift/GUI', 'special', {
    aliases: ['KC_GESC', 'GRAVE_ESC'],
  }),
  k(0x5f10, 'FN_MO13', 'Fn1 (3)', 'Layer 1, or layer 3 together with Fn2', 'layers'),
  k(0x5f11, 'FN_MO23', 'Fn2 (3)', 'Layer 2, or layer 3 together with Fn1', 'layers'),
];
