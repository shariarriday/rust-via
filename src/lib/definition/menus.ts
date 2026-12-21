import { DefinitionError } from './errors';
import { compileShowIf, ShowIfError, type ValueLookup } from './show-if';

export type MenuControlType = 'range' | 'dropdown' | 'toggle' | 'color' | 'keycode' | 'button';

export interface MenuChoice {
  readonly label: string;
  readonly value: number;
}

/** One editable value (slider, dropdown, ...) of a VIA custom menu. */
export interface MenuControl {
  readonly kind: 'control';
  /** Value identifier, e.g. `id_qmk_rgb_matrix_brightness`. */
  readonly id: string;
  readonly label: string;
  readonly type: MenuControlType;
  /** Channel and value id bytes sent with get/set/save, e.g. `[3, 1]`. */
  readonly command: readonly number[];
  /** Size of the value in bytes. */
  readonly width: number;
  readonly min: number;
  readonly max: number;
  /** Dropdown entries, toggle `[off, on]`, or the button's value. */
  readonly choices: readonly MenuChoice[];
  readonly showIf: string | null;
}

/** A titled group of controls; top-level groups are the menu pages. */
export interface MenuGroup {
  readonly kind: 'group';
  readonly label: string;
  readonly showIf: string | null;
  readonly items: readonly MenuNode[];
}

export type MenuNode = MenuControl | MenuGroup;

const CONTROL_TYPES: readonly MenuControlType[] = [
  'range',
  'dropdown',
  'toggle',
  'color',
  'keycode',
  'button',
];

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === 'object' && value !== null && !Array.isArray(value);
}

function isByte(value: unknown): value is number {
  return typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 0xff;
}

function parseShowIf(raw: unknown, path: string): string | null {
  if (raw === undefined) return null;
  if (typeof raw !== 'string') throw new DefinitionError(`${path}.showIf must be a string.`);
  try {
    compileShowIf(raw);
  } catch (error) {
    if (error instanceof ShowIfError) throw new DefinitionError(`${path}.showIf: ${error.message}`);
    throw error;
  }
  return raw;
}

function parseChoices(raw: unknown, path: string): MenuChoice[] {
  if (!Array.isArray(raw) || raw.length === 0) {
    throw new DefinitionError(`${path}.options must be a non-empty array.`);
  }
  return raw.map((option: unknown, index) => {
    if (typeof option === 'string') return { label: option, value: index };
    if (
      Array.isArray(option) &&
      typeof option[0] === 'string' &&
      typeof option[1] === 'number' &&
      Number.isInteger(option[1])
    ) {
      return { label: option[0], value: option[1] };
    }
    throw new DefinitionError(`${path}.options[${index}] must be a label or [label, value].`);
  });
}

const widthFor = (max: number) => (max > 0xff ? 2 : 1);

function parseControl(raw: Record<string, unknown>, path: string): MenuControl | null {
  const type = raw.type;
  const label = typeof raw.label === 'string' ? raw.label : '';
  if (typeof type !== 'string' || !CONTROL_TYPES.includes(type as MenuControlType)) return null;

  const content = raw.content;
  if (
    !Array.isArray(content) ||
    content.length < 2 ||
    typeof content[0] !== 'string' ||
    !content.slice(1).every(isByte)
  ) {
    throw new DefinitionError(`${path}.content must be ["value_id", channel, value...].`);
  }
  const base = {
    kind: 'control' as const,
    id: content[0],
    label,
    type: type as MenuControlType,
    command: content.slice(1) as number[],
    showIf: parseShowIf(raw.showIf, path),
  };

  switch (base.type) {
    case 'range': {
      const options = raw.options ?? [0, 255];
      if (
        !Array.isArray(options) ||
        options.length !== 2 ||
        !options.every((value) => Number.isInteger(value)) ||
        (options[0] as number) > (options[1] as number)
      ) {
        throw new DefinitionError(`${path}.options must be [min, max].`);
      }
      const [min, max] = options as [number, number];
      return { ...base, width: widthFor(max), min, max, choices: [] };
    }
    case 'dropdown': {
      const choices = parseChoices(raw.options, path);
      const max = Math.max(...choices.map((choice) => choice.value));
      return { ...base, width: widthFor(max), min: 0, max, choices };
    }
    case 'toggle': {
      const options = raw.options ?? [0, 1];
      if (!Array.isArray(options) || options.length !== 2 || !options.every(Number.isInteger)) {
        throw new DefinitionError(`${path}.options must be [offValue, onValue].`);
      }
      const [off, on] = options as [number, number];
      const max = Math.max(off, on);
      return {
        ...base,
        width: widthFor(max),
        min: Math.min(off, on),
        max,
        choices: [
          { label: 'Off', value: off },
          { label: 'On', value: on },
        ],
      };
    }
    case 'button': {
      const options = raw.options ?? [1];
      const value = Array.isArray(options) && Number.isInteger(options[0]) ? Number(options[0]) : 1;
      return { ...base, width: widthFor(value), min: 0, max: value, choices: [{ label, value }] };
    }
    case 'color':
      return { ...base, width: 2, min: 0, max: 255, choices: [] };
    case 'keycode':
      return { ...base, width: 2, min: 0, max: 0xffff, choices: [] };
  }
}

function parseNode(raw: unknown, path: string, warnings: string[]): MenuNode | null {
  if (!isRecord(raw)) throw new DefinitionError(`${path} must be an object.`);
  const label = typeof raw.label === 'string' ? raw.label : '';
  if ('type' in raw) {
    const control = parseControl(raw, path);
    if (!control) warnings.push(`Unsupported control type "${String(raw.type)}" in "${label}".`);
    return control;
  }
  if (!Array.isArray(raw.content)) {
    throw new DefinitionError(`${path} needs either a "type" or a "content" array.`);
  }
  const items = raw.content
    .map((child: unknown, index) => parseNode(child, `${path}.content[${index}]`, warnings))
    .filter((node): node is MenuNode => node !== null);
  return { kind: 'group', label, showIf: parseShowIf(raw.showIf, path), items };
}

/** Normalises a VIA v3 `menus` array into menu groups. */
export function parseMenus(raw: unknown, warnings: string[]): MenuGroup[] {
  if (raw === undefined) return [];
  if (!Array.isArray(raw)) throw new DefinitionError('menus must be an array.');
  const groups: MenuGroup[] = [];
  raw.forEach((entry: unknown, index) => {
    if (typeof entry === 'string') {
      warnings.push(
        `Built-in menu "${entry}" is not supported; describe it with an explicit menu instead.`,
      );
      return;
    }
    const node = parseNode(entry, `menus[${index}]`, warnings);
    if (node?.kind === 'group') groups.push(node);
    else if (node) groups.push({ kind: 'group', label: node.label, showIf: null, items: [node] });
  });
  return groups;
}

/** All controls in menu order, without duplicate ids. */
export function collectControls(nodes: readonly MenuNode[]): MenuControl[] {
  const seen = new Set<string>();
  const out: MenuControl[] = [];
  const visit = (node: MenuNode) => {
    if (node.kind === 'group') node.items.forEach(visit);
    else if (!seen.has(node.id)) {
      seen.add(node.id);
      out.push(node);
    }
  };
  nodes.forEach(visit);
  return out;
}

/** Whether a node's `showIf` passes for the given values. */
export function isNodeVisible(node: MenuNode, lookup: ValueLookup): boolean {
  return node.showIf === null || compileShowIf(node.showIf)(lookup);
}
