import { afterEach, describe, expect, it } from 'vitest';
import { Folds, goThroughLines } from './folds.svelte';

const LINE = `
  <input type="checkbox" data-line="switch" /><button data-line="fold"></button>
  <div data-form><input type="checkbox" /><select><option></option></select><input value="F1" /><input class="empty" /></div>`;

function setup(unfolds?: () => boolean) {
  const entries = ['a', 'b', 'c'].map((name) => ({ name }));
  const shown = [...entries];
  const folds = new Folds(() => shown, unfolds);
  const list = document.createElement('ul');
  const home = document.createElement('button');
  document.body.append(list, home);
  folds.endAt(home);
  const lines = entries.map((entry) => {
    const line = document.createElement('li');
    line.innerHTML = LINE;
    list.append(line);
    folds.line(entry)(line);
    return line;
  });
  return { entries, shown, folds, list, lines, home };
}

const part = (line: HTMLElement | undefined, name: string) =>
  line!.querySelector<HTMLElement>(`[data-line="${name}"]`)!;

describe('Folds', () => {
  afterEach(() => document.body.replaceChildren());

  it('unfolds what the user chose, and otherwise what it is told to', () => {
    let few = false;
    const { entries, folds } = setup(() => few);
    const [a, b] = entries;
    expect(folds.isOpen(a!)).toBe(false);
    folds.fold(a!, true);
    folds.fold(b!, false);
    few = true;
    expect(entries.map(folds.isOpen)).toEqual([true, false, true]);
    few = false;
    expect(entries.map(folds.isOpen)).toEqual([true, false, false]);
  });

  it('has one Tab stop, where the focus was last', () => {
    const { entries, folds } = setup();
    expect(folds.stop).toBe(entries[0]);
    folds.visit(entries[2]!);
    expect(folds.stop).toBe(entries[2]);
    // One that is not shown cannot be it.
    folds.visit({ name: 'gone' });
    expect(folds.stop).toBe(entries[0]);
  });

  it('goes to the first field that is empty, or else to the first one', async () => {
    const { entries, folds, lines } = setup();
    await folds.enter(entries[1]!);
    expect(folds.isOpen(entries[1]!)).toBe(true);
    const empty = lines[1]!.querySelector<HTMLInputElement>('.empty')!;
    expect(empty).toHaveFocus();
    empty.value = 'x';
    await folds.enter(entries[1]!);
    expect(lines[1]!.querySelector('select')).toHaveFocus();
  });

  it('goes on to the next one when one is removed, and never loses the focus', async () => {
    const { entries, shown, folds, lines, home } = setup();
    const remove = (at: number) => folds.remove(shown[at]!, () => shown.splice(at, 1));
    await remove(1);
    expect(shown).toEqual([entries[0], entries[2]]);
    expect(part(lines[2], 'fold')).toHaveFocus();
    await remove(1);
    expect(part(lines[0], 'fold')).toHaveFocus();
    await remove(0);
    expect(home).toHaveFocus();
  });

  it('goes from line to line with the arrow keys, in the same column', () => {
    const { list, lines } = setup();
    list.addEventListener('keydown', (event) =>
      goThroughLines(event as KeyboardEvent & { currentTarget: HTMLElement }),
    );
    const press = (key: string, more: KeyboardEventInit = {}) => {
      const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...more });
      document.activeElement!.dispatchEvent(event);
      return event.defaultPrevented;
    };
    part(lines[0], 'switch').focus();
    expect(press('ArrowDown')).toBe(true);
    expect(part(lines[1], 'switch')).toHaveFocus();
    part(lines[1], 'fold').focus();
    press('End');
    press('ArrowDown');
    expect(part(lines[2], 'fold')).toHaveFocus();
    press('ArrowUp');
    expect(part(lines[1], 'fold')).toHaveFocus();
    expect(press('ArrowDown', { ctrlKey: true })).toBe(false);
    expect(press('Enter')).toBe(false);
    // In the form below it the arrow keys belong to the fields.
    lines[1]!.querySelector('select')!.focus();
    expect(press('Home')).toBe(false);
  });
});
