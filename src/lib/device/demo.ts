import { NUT65_DEFINITION } from '$lib/definition/builtin';
import type { KeyboardDefinition } from '$lib/definition/types';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { encodeMacroBuffer } from '$lib/macros/buffer';
import { parseMacroText } from '$lib/macros/text';
import type { Keymap } from '$lib/via/keymap';
import { BAR_COMMAND, encodeBar } from './light-bar';
import { SimulatedKeyboard } from './simulated-keyboard';

const PROTOCOL_VERSION = 12;
const LAYERS = 4;

// A typical 65% layout with an Fn layer. Matrix positions follow the NUT65
// VIA definition; row 5 holds the vendor's hidden extra positions.
const BASE = [
  'KC_ESC KC_1 KC_2 KC_3 KC_4 KC_5 KC_6 KC_7 KC_8 KC_9 KC_0 KC_MINS KC_EQL KC_BSPC KC_DEL',
  'KC_TAB KC_Q KC_W KC_E KC_R KC_T KC_Y KC_U KC_I KC_O KC_P KC_LBRC KC_RBRC KC_BSLS KC_PGUP',
  'KC_CAPS KC_A KC_S KC_D KC_F KC_G KC_H KC_J KC_K KC_L KC_SCLN KC_QUOT KC_NO KC_ENT KC_PGDN',
  'KC_LSFT KC_NO KC_Z KC_X KC_C KC_V KC_B KC_N KC_M KC_COMM KC_DOT KC_SLSH KC_RSFT KC_UP KC_END',
  'KC_LCTL KC_LGUI KC_LALT KC_NO KC_NO KC_SPC KC_NO KC_NO KC_NO KC_NO KC_RALT MO(1) KC_LEFT KC_DOWN KC_RGHT',
];

const FN = [
  'KC_GRV KC_F1 KC_F2 KC_F3 KC_F4 KC_F5 KC_F6 KC_F7 KC_F8 KC_F9 KC_F10 KC_F11 KC_F12 QK_KB_11 QK_KB_12',
  'KC_TRNS QK_KB_0 QK_KB_1 QK_KB_2 QK_KB_3 QK_KB_4 KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_PSCR KC_SCRL KC_PAUS QK_KB_5 KC_HOME',
  'KC_TRNS RGB_TOG RGB_MOD RGB_HUI RGB_SAI RGB_VAI RGB_SPI KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_TRNS KC_NO KC_TRNS KC_END',
  'KC_TRNS KC_NO QK_KB_10 KC_TRNS KC_MPRV KC_MPLY KC_MNXT KC_MUTE KC_VOLD KC_VOLU KC_TRNS KC_TRNS KC_TRNS RGB_VAI KC_TRNS',
  'KC_TRNS GU_TOGG KC_TRNS KC_NO KC_NO KC_TRNS KC_NO KC_NO KC_NO KC_NO KC_TRNS KC_TRNS RGB_SPD RGB_VAD RGB_SPI',
];

const MACROS = ['Hello from my NUT65!{KC_ENT}', '{KC_LCTL,KC_LSFT,KC_ESC}'];

function buildKeymap(definition: KeyboardDefinition, codec: KeycodeCodec): Keymap {
  const { rows, cols } = definition.matrix;
  const layer = (source: readonly string[] | null, fill: string) =>
    Array.from({ length: rows }, (_, row) => {
      const names = source?.[row]?.split(' ') ?? [];
      return Array.from({ length: cols }, (_, col) => codec.parse(names[col] ?? fill));
    });
  return Array.from({ length: LAYERS }, (_, index) =>
    index === 0 ? layer(BASE, 'KC_NO') : index === 1 ? layer(FN, 'KC_NO') : layer(null, 'KC_TRNS'),
  );
}

/** A simulated NUT65 for trying the app without the keyboard. */
export function createDemoKeyboard(definition: KeyboardDefinition = NUT65_DEFINITION) {
  const codec = new KeycodeCodec({
    protocolVersion: PROTOCOL_VERSION,
    customKeycodes: definition.customKeycodes,
  });
  const macros = MACROS.map((text) => parseMacroText(text, (name) => codec.parse(name)));
  return new SimulatedKeyboard({
    productName: `${definition.name} (demo)`,
    vendorId: definition.vendorId,
    productId: definition.productId,
    rows: definition.matrix.rows,
    cols: definition.matrix.cols,
    layers: LAYERS,
    protocolVersion: PROTOCOL_VERSION,
    firmwareVersion: 1,
    macroCount: 16,
    macroBufferSize: 896,
    macroData: encodeMacroBuffer(macros, PROTOCOL_VERSION),
    defaultKeymap: buildKeymap(definition, codec),
    customValues: {
      '3,1': [200],
      '3,2': [13],
      '3,3': [128],
      '3,4': [170, 255],
      [BAR_COMMAND.join(',')]: encodeBar({ mode: 0, brightness: 4, music: false }),
    },
    allowEepromReset: true,
    responseDelayMs: 1,
  });
}
