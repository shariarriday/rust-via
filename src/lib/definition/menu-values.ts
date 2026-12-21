import { bytesToNumber, numberToBytes } from '$lib/via/bytes';
import type { MenuControl } from './menus';
import type { ValueLookup } from './show-if';

/**
 * The number a control's bytes represent, as used by `showIf` expressions
 * and number inputs. Colours compare by hue (their first byte), like VIA.
 */
export function controlNumber(control: MenuControl, bytes: readonly number[] | undefined): number {
  if (!bytes || bytes.length === 0) return 0;
  if (control.type === 'color') return bytes[0] ?? 0;
  return bytesToNumber(bytes.slice(0, control.width));
}

/** Encodes a number for a control, clamped to the control's range. */
export function controlBytes(control: MenuControl, value: number): number[] {
  const clamped = Math.min(Math.max(Math.round(value), control.min), control.max);
  return numberToBytes(clamped, control.width);
}

/** Looks up `{id}` values in `showIf` expressions. Unknown ids are 0. */
export function menuLookup(
  controls: readonly MenuControl[],
  values: Readonly<Record<string, readonly number[]>>,
): ValueLookup {
  const byId = new Map(controls.map((control) => [control.id, control]));
  return (id) => {
    const control = byId.get(id);
    const bytes = values[id];
    if (!bytes) return 0;
    return control ? controlNumber(control, bytes) : (bytes[0] ?? 0);
  };
}
