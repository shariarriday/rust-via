import { describe, expect, it } from 'vitest';
import { Edits } from './edits.svelte';

/** A text that is edited, and its steps. */
function setup() {
  const edits = new Edits<string>();
  let now = '';
  const go = (step: string) => {
    const before = now;
    now = step;
    return before;
  };
  return {
    edits,
    write: (text: string) => edits.note(go(text)),
    undo: () => {
      edits.undo(go);
      return now;
    },
    redo: () => {
      edits.redo(go);
      return now;
    },
  };
}

describe('Edits', () => {
  it('go back and forth, until something else is done', () => {
    const { edits, write, undo, redo } = setup();
    expect([undo(), redo()]).toEqual(['', '']);
    write('a');
    write('b');
    expect([undo(), undo(), undo()]).toEqual(['a', '', '']);
    expect([edits.canUndo, edits.canRedo]).toEqual([false, true]);
    expect([redo(), redo(), redo()]).toEqual(['a', 'b', 'b']);
    undo();
    write('c');
    expect(edits.canRedo).toBe(false);
    expect([undo(), undo()]).toEqual(['a', '']);
    edits.forget();
    expect([edits.canUndo, edits.canRedo]).toEqual([false, false]);
  });

  it('remember a hundred steps', () => {
    const { edits, write, undo } = setup();
    for (let step = 1; step <= 120; step++) write(String(step));
    while (edits.canUndo) undo();
    expect(undo()).toBe('20');
  });

  it('tell whoever offers to undo the last one that there is another', () => {
    const { edits, write, undo, redo } = setup();
    let passed = 0;
    for (const change of [() => write('a'), undo, redo, () => edits.forget()]) {
      edits.onNext(() => (passed += 1));
      change();
    }
    expect(passed).toBe(4);
    write('b');
    expect(passed, 'only once each').toBe(4);
  });

  it('follow what is no step, and leave out those that lead nowhere then', () => {
    const { edits, write, undo } = setup();
    write('red');
    write('red!');
    edits.adapt(
      (step) => step.replace('!', ''),
      (step) => step === 'red',
    );
    expect(undo()).toBe('');
    expect(edits.canUndo).toBe(false);
  });
});
