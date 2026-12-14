import type { LayoutKey } from './types';

/** The keys to draw for the selected layout options, positioned from (0, 0). */
export interface ResolvedLayout {
  readonly keys: readonly LayoutKey[];
  /**
   * Keys that sit exactly on top of each other. Some vendors stack extra
   * matrix positions this way, which hides all but one of them in VIA; they
   * are returned separately so every position stays editable.
   */
  readonly stackedKeys: readonly LayoutKey[];
  /** Size of `keys` in key units. */
  readonly width: number;
  readonly height: number;
}

interface Bounds {
  readonly minX: number;
  readonly minY: number;
  readonly maxX: number;
  readonly maxY: number;
}

const round = (value: number) => Math.round(value * 1e6) / 1e6;

function keyCorners(key: LayoutKey): { x: number; y: number }[] {
  const rects: [number, number, number, number][] = [
    [key.x, key.y, key.w, key.h],
    [key.x + key.x2, key.y + key.y2, key.w2, key.h2],
  ];
  const points = rects.flatMap(([x, y, w, h]) => [
    { x, y },
    { x: x + w, y },
    { x, y: y + h },
    { x: x + w, y: y + h },
  ]);
  if (!key.r) return points;
  const radians = (key.r * Math.PI) / 180;
  const cos = Math.cos(radians);
  const sin = Math.sin(radians);
  return points.map(({ x, y }) => {
    const dx = x - key.rx;
    const dy = y - key.ry;
    return { x: key.rx + dx * cos - dy * sin, y: key.ry + dx * sin + dy * cos };
  });
}

/** Bounding box of the keys (including rotation and secondary rectangles). */
export function layoutBounds(keys: readonly LayoutKey[]): Bounds {
  if (keys.length === 0) return { minX: 0, minY: 0, maxX: 0, maxY: 0 };
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const key of keys) {
    for (const { x, y } of keyCorners(key)) {
      minX = Math.min(minX, x);
      minY = Math.min(minY, y);
      maxX = Math.max(maxX, x);
      maxY = Math.max(maxY, y);
    }
  }
  return { minX: round(minX), minY: round(minY), maxX: round(maxX), maxY: round(maxY) };
}

function translate(key: LayoutKey, dx: number, dy: number): LayoutKey {
  if (dx === 0 && dy === 0) return key;
  return { ...key, x: key.x + dx, y: key.y + dy, rx: key.rx + dx, ry: key.ry + dy };
}

/**
 * VIA draws a non-default layout choice where the default choice (0) of the
 * same option group would be, so the keyboard keeps its shape.
 */
function alignOptionChoices(visible: readonly LayoutKey[], all: readonly LayoutKey[]): LayoutKey[] {
  const offsets = new Map<string, { dx: number; dy: number }>();
  const offsetFor = (group: number, choice: number) => {
    const id = `${group},${choice}`;
    let offset = offsets.get(id);
    if (!offset) {
      const defaults = all.filter((k) => k.option?.group === group && k.option.choice === 0);
      const chosen = all.filter((k) => k.option?.group === group && k.option.choice === choice);
      offset =
        defaults.length === 0
          ? { dx: 0, dy: 0 }
          : {
              dx: Math.min(...defaults.map((k) => k.x)) - Math.min(...chosen.map((k) => k.x)),
              dy: Math.min(...defaults.map((k) => k.y)) - Math.min(...chosen.map((k) => k.y)),
            };
      offsets.set(id, offset);
    }
    return offset;
  };
  return visible.map((key) => {
    if (!key.option || key.option.choice === 0) return key;
    const { dx, dy } = offsetFor(key.option.group, key.option.choice);
    return translate(key, dx, dy);
  });
}

function splitStacked(keys: readonly LayoutKey[]): {
  primary: LayoutKey[];
  stacked: LayoutKey[];
} {
  const signature = (k: LayoutKey) => [k.x, k.y, k.w, k.h, k.r, k.rx, k.ry].join('|');
  const counts = new Map<string, number>();
  for (const key of keys) counts.set(signature(key), (counts.get(signature(key)) ?? 0) + 1);
  const primary: LayoutKey[] = [];
  const stacked: LayoutKey[] = [];
  for (const key of keys) ((counts.get(signature(key)) ?? 0) > 1 ? stacked : primary).push(key);
  return { primary, stacked };
}

/**
 * Picks the keys for the selected layout options, aligns option choices,
 * separates stacked keys and moves the layout to the origin.
 */
export function resolveLayout(
  keys: readonly LayoutKey[],
  selectedOptions: readonly number[] = [],
): ResolvedLayout {
  const visible = keys.filter(
    (key) => !key.option || (selectedOptions[key.option.group] ?? 0) === key.option.choice,
  );
  const { primary, stacked } = splitStacked(alignOptionChoices(visible, keys));
  const bounds = layoutBounds(primary);
  return {
    keys: primary.map((key) => translate(key, -bounds.minX, -bounds.minY)),
    stackedKeys: stacked,
    width: round(bounds.maxX - bounds.minX),
    height: round(bounds.maxY - bounds.minY),
  };
}

/** Lays keys out as a simple grid of 1u keys, `perRow` per row. */
export function gridLayout(keys: readonly LayoutKey[], perRow: number): ResolvedLayout {
  const columns = Math.max(1, perRow);
  return {
    keys: keys.map((key, i) => ({
      ...key,
      x: i % columns,
      y: Math.floor(i / columns),
      w: 1,
      h: 1,
      x2: 0,
      y2: 0,
      w2: 1,
      h2: 1,
      r: 0,
      rx: 0,
      ry: 0,
    })),
    stackedKeys: [],
    width: Math.min(columns, keys.length),
    height: Math.ceil(keys.length / columns),
  };
}
