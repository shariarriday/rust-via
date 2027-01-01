import { tick } from 'svelte';
import type { Attachment } from 'svelte/attachments';
import { SvelteMap } from 'svelte/reactivity';

const FIELDS = '[data-form] :is(input:not([type="checkbox"]), select, textarea)';

/**
 * A list of which each entry is a line until it is unfolded. The list has one Tab stop, the
 * line where the focus was last, and the arrow keys go from line to line.
 */
export class Folds<T extends object> {
  /** Those the user has folded or unfolded. */
  private readonly chosen = new SvelteMap<T, boolean>();
  private readonly lines = new SvelteMap<T, HTMLElement>();
  private last = $state.raw<T | null>(null);
  private home: HTMLElement | null = null;

  /** `unfolds` tells of an entry nobody has touched whether it is unfolded. */
  constructor(
    private readonly shown: () => readonly T[],
    private readonly unfolds: () => boolean = () => false,
  ) {}

  /** The entry whose line Tab stops at. */
  readonly stop = $derived.by((): T | null => {
    const shown = this.shown();
    return this.last && shown.includes(this.last) ? this.last : (shown[0] ?? null);
  });

  isOpen = (entry: T): boolean => this.chosen.get(entry) ?? this.unfolds();

  fold = (entry: T, open: boolean): void => void this.chosen.set(entry, open);

  /** The focus is on an entry now. */
  visit = (entry: T): void => void (this.last = entry);

  /** Has the focus go here once the list is empty. */
  endAt: Attachment<HTMLElement> = (element) => void (this.home = element);

  line =
    (entry: T): Attachment<HTMLElement> =>
    (element) => {
      this.lines.set(entry, element);
      return () => this.lines.delete(entry);
    };

  /** Unfolds an entry, for somebody who wants to fill it in: at the first field that lacks something. */
  async enter(entry: T): Promise<void> {
    this.fold(entry, true);
    await tick();
    const fields = [...(this.lines.get(entry)?.querySelectorAll<HTMLInputElement>(FIELDS) ?? [])];
    // A list says itself when what was chosen is gone, as "nothing" can be a choice.
    const isOpen = (field: HTMLInputElement) =>
      field.tagName === 'SELECT' ? field.getAttribute('aria-invalid') === 'true' : !field.value;
    (fields.find(isOpen) ?? fields[0])?.focus();
  }

  /** Goes to an entry's line, as it is. */
  async goTo(entry: T | undefined): Promise<void> {
    await tick();
    const line = entry && this.lines.get(entry)?.querySelector<HTMLElement>('[data-line="fold"]');
    (line ?? this.home)?.focus();
  }

  /** Has an entry removed, and goes on to the one that takes its place. */
  async remove(entry: T, splice: () => void): Promise<void> {
    const at = this.shown().indexOf(entry);
    splice();
    const left = this.shown();
    await this.goTo(left[Math.min(at, left.length - 1)]);
  }
}

/** Has the arrow keys, Home and End go from line to line, each to the same part of it. */
export function goThroughLines(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const from = event.target as HTMLElement;
  const part = from.dataset.line;
  if (!part || event.ctrlKey || event.shiftKey || event.altKey || event.metaKey) return;
  const all = [...event.currentTarget.querySelectorAll<HTMLElement>(`[data-line="${part}"]`)];
  const at = all.indexOf(from);
  const last = all.length - 1;
  const steps: Readonly<Record<string, number>> = {
    ArrowUp: Math.max(at - 1, 0),
    ArrowDown: Math.min(at + 1, last),
    Home: 0,
    End: last,
  };
  const to = steps[event.key];
  if (to === undefined) return;
  event.preventDefault();
  all[to]?.focus();
}
