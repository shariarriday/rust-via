import { DefinitionError } from './errors';

/**
 * A layout option from `layouts.labels`. A plain string is an on/off toggle;
 * `[label, ...choices]` is a select.
 */
export interface LayoutOptionDef {
  readonly label: string;
  readonly toggle: boolean;
  readonly choices: readonly string[];
}

export function parseLayoutLabels(raw: unknown): LayoutOptionDef[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new DefinitionError('layouts.labels must be an array.');
  return raw.map((entry: unknown, index) => {
    if (typeof entry === 'string') return { label: entry, toggle: true, choices: ['Off', 'On'] };
    if (
      Array.isArray(entry) &&
      entry.length >= 2 &&
      entry.every((part) => typeof part === 'string')
    ) {
      const [label, ...choices] = entry as string[];
      return { label: label ?? '', toggle: false, choices };
    }
    throw new DefinitionError(`layouts.labels[${index}] must be a string or [label, ...choices].`);
  });
}

/** Bits used by each option in the packed 32-bit value (same as VIA). */
export function layoutOptionBitWidths(options: readonly LayoutOptionDef[]): number[] {
  return options.map((option) =>
    option.toggle ? 1 : Math.ceil(Math.log2(Math.max(option.choices.length, 1))),
  );
}

/** Unpacks the firmware value. The last option lives in the lowest bits. */
export function unpackLayoutOptions(value: number, options: readonly LayoutOptionDef[]): number[] {
  const widths = layoutOptionBitWidths(options);
  const selected = new Array<number>(options.length).fill(0);
  let shift = 0;
  for (let i = options.length - 1; i >= 0; i--) {
    const width = widths[i] ?? 0;
    selected[i] = Math.floor(value / 2 ** shift) % 2 ** width;
    shift += width;
  }
  return selected;
}

/** Inverse of {@link unpackLayoutOptions}. */
export function packLayoutOptions(
  selected: readonly number[],
  options: readonly LayoutOptionDef[],
): number {
  const widths = layoutOptionBitWidths(options);
  let value = 0;
  let shift = 0;
  for (let i = options.length - 1; i >= 0; i--) {
    const width = widths[i] ?? 0;
    const choice = Math.min(Math.max(selected[i] ?? 0, 0), 2 ** width - 1);
    value += choice * 2 ** shift;
    shift += width;
  }
  return value;
}
