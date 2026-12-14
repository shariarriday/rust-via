export type KeycodeGroup =
  'basic' | 'extended' | 'media' | 'mouse' | 'special' | 'lighting' | 'layers';

/** A keycode with a fixed value and a QMK name. */
export interface KeycodeInfo {
  readonly code: number;
  /** Name used when exporting, e.g. `KC_ESC`. */
  readonly name: string;
  /** Other accepted spellings, e.g. `KC_ESCAPE`. */
  readonly aliases: readonly string[];
  /** Short keycap legend. */
  readonly label: string;
  /** Legend shown above `label` (the shifted symbol). */
  readonly shifted?: string;
  /** Human-readable description. */
  readonly title: string;
  readonly group: KeycodeGroup;
}

export function keycode(
  code: number,
  name: string,
  label: string,
  title: string,
  group: KeycodeGroup,
  extra: { aliases?: readonly string[]; shifted?: string } = {},
): KeycodeInfo {
  return { code, name, label, title, group, aliases: extra.aliases ?? [], shifted: extra.shifted };
}
