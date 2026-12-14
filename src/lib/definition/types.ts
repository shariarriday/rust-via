import type { LayoutOptionDef } from './layout-options';
import type { MenuGroup } from './menus';

/** A keyboard-specific keycode declared in the definition's `customKeycodes`. */
export interface CustomKeycodeDef {
  readonly name: string;
  readonly title: string;
  readonly shortName: string;
}

/** Which layout option (`group`) and choice a key belongs to. */
export interface LayoutOptionRef {
  readonly group: number;
  readonly choice: number;
}

/** One physical key from the KLE layout, in key units (1u = one standard key). */
export interface LayoutKey {
  /** Position in the definition; unique and stable, used as an identifier. */
  readonly index: number;
  readonly row: number;
  readonly col: number;
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
  /** Optional secondary rectangle (ISO enter, stepped keys), relative to x/y. */
  readonly x2: number;
  readonly y2: number;
  readonly w2: number;
  readonly h2: number;
  /** Rotation in degrees around (rx, ry). */
  readonly r: number;
  readonly rx: number;
  readonly ry: number;
  readonly option: LayoutOptionRef | null;
}

/** A validated, normalised VIA (v3) keyboard definition. */
export interface KeyboardDefinition {
  readonly name: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly matrix: { readonly rows: number; readonly cols: number };
  readonly keys: readonly LayoutKey[];
  readonly layoutOptions: readonly LayoutOptionDef[];
  readonly menus: readonly MenuGroup[];
  /** Built-in keycode groups to offer, e.g. `qmk_lighting`. */
  readonly keycodeGroups: readonly string[];
  readonly customKeycodes: readonly CustomKeycodeDef[];
  /** Non-fatal problems found while parsing. */
  readonly warnings: readonly string[];
}

/** VIA identifies keyboards by `(vendorId << 16) | productId`. */
export function vendorProductId(vendorId: number, productId: number): number {
  return ((vendorId << 16) | productId) >>> 0;
}
