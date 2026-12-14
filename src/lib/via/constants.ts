/** VIA raw HID command ids (QMK `quantum/via.h`). */
export const Command = {
  GetProtocolVersion: 0x01,
  GetKeyboardValue: 0x02,
  SetKeyboardValue: 0x03,
  DynamicKeymapGetKeycode: 0x04,
  DynamicKeymapSetKeycode: 0x05,
  DynamicKeymapReset: 0x06,
  CustomSetValue: 0x07,
  CustomGetValue: 0x08,
  CustomSave: 0x09,
  EepromReset: 0x0a,
  BootloaderJump: 0x0b,
  MacroGetCount: 0x0c,
  MacroGetBufferSize: 0x0d,
  MacroGetBuffer: 0x0e,
  MacroSetBuffer: 0x0f,
  MacroReset: 0x10,
  DynamicKeymapGetLayerCount: 0x11,
  DynamicKeymapGetBuffer: 0x12,
  DynamicKeymapSetBuffer: 0x13,
  Unhandled: 0xff,
} as const;

/** Sub-ids for `GetKeyboardValue` / `SetKeyboardValue`. */
export const KeyboardValue = {
  Uptime: 0x01,
  LayoutOptions: 0x02,
  SwitchMatrixState: 0x03,
  FirmwareVersion: 0x04,
  DeviceIndication: 0x05,
} as const;

/** Custom-menu channels (VIA protocol 11+). */
export const Channel = {
  Custom: 0,
  Backlight: 1,
  Rgblight: 2,
  RgbMatrix: 3,
  Audio: 4,
  LedMatrix: 5,
} as const;

/**
 * Protocol versions at which behaviour changes.
 * - 11: custom menu channels and macro "v2" encoding (with delays).
 * - 12: QMK 0.19 keycode layout, switch-matrix reads take a row offset.
 */
export const ProtocolVersion = {
  CustomChannels: 11,
  MacroV2: 11,
  Keycodes12: 12,
  MatrixOffset: 12,
} as const;

/** Bytes of payload in one buffer read/write: 32-byte report minus a 4-byte header. */
export const BUFFER_CHUNK_SIZE = 28;

/**
 * Before protocol 11 lighting was addressed by fixed value ids instead of
 * channels. Maps `[channel][valueId]` to the legacy id.
 */
export const LEGACY_LIGHTING_IDS: Readonly<Record<number, Readonly<Record<number, number>>>> = {
  [Channel.Backlight]: { 1: 0x09, 2: 0x0a },
  [Channel.Rgblight]: { 1: 0x80, 2: 0x81, 3: 0x82, 4: 0x83 },
  [Channel.RgbMatrix]: { 1: 0x80, 2: 0x81, 3: 0x82, 4: 0x83 },
};
