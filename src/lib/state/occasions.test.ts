import { fireEvent } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { occasions } from './occasions';

const stops: (() => void)[] = [];
afterEach(() => {
  stops.splice(0).forEach((stop) => stop());
  document.body.innerHTML = '';
});

/** A tab with an entry, a field by itself and a slider. Notes when something is meant. */
function setup() {
  document.body.innerHTML = `
    <div id="tab">
      <button id="line">F1</button>
      <div data-form id="entry">
        <input id="keys" /><select id="what"></select><input id="value" />
      </div>
      <section data-starts-itself><div data-form><input id="command" /></div></section>
      <form id="form"><input id="name" /><button>Add</button></form>
      <input id="slider" type="range" /><input id="switch" type="checkbox" />
    </div>
    <button id="elsewhere"></button>`;
  const at = (id: string) => document.getElementById(id)!;
  const heard: string[] = [];
  const keeper = {
    hold: (startsItself: boolean) => void heard.push(startsItself ? 'hold back' : 'hold'),
    done: async () => void heard.push('done'),
  };
  const stop = occasions(keeper)(at('tab')) as () => void;
  stops.push(stop);
  const said = () => heard.splice(0).join(' ');
  const move = (from: string, to: string | null) =>
    fireEvent.focusOut(at(from), { relatedTarget: to && at(to) });
  return { at, said, move, stop };
}

describe('what is typed', () => {
  it('is meant once its entry is left, and not before', async () => {
    const { at, said, move } = setup();
    await fireEvent.input(at('keys'));
    expect(said()).toBe('hold');
    await move('keys', 'what');
    await fireEvent.click(at('what'));
    await move('what', 'value');
    expect(said()).toBe('');
    await move('value', 'line');
    expect(said()).toBe('done');
    await move('line', 'elsewhere');
    expect(said()).toBe('');
  });

  it('is also meant when the focus goes nowhere, or a click does not move it', async () => {
    const { at, said, move } = setup();
    // As when keys are recorded: there is no input.
    await fireEvent.keyDown(at('keys'), { key: 'F9' });
    await move('keys', null);
    expect(said()).toBe('hold done');
    await fireEvent.input(at('value'));
    await fireEvent.click(at('line'));
    expect(said()).toBe('hold done');
    await fireEvent.keyDown(at('keys'), { key: 'Tab' });
    expect(said()).toBe('');
  });

  it('goes on while the user looks at another window', async () => {
    const { at, said, move } = setup();
    await fireEvent.input(at('value'));
    const inFront = vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    await move('value', null);
    expect(said()).toBe('hold');
    inFront.mockRestore();
    await fireEvent.focusIn(at('value'));
    expect(said()).toBe('');
    // Whoever comes back by a click somewhere else has left it.
    await fireEvent.focusIn(at('elsewhere'));
    expect(said()).toBe('done');
  });

  it('goes on after a click beside the fields of its entry', async () => {
    const { at, said, move } = setup();
    await fireEvent.input(at('value'));
    await fireEvent.pointerDown(at('entry'));
    await move('value', null);
    await fireEvent.click(at('entry'));
    expect(said()).toBe('hold');
    // By now nothing has the focus that could lose it.
    await fireEvent.click(at('elsewhere'));
    expect(said()).toBe('done');

    await fireEvent.input(at('value'));
    await fireEvent.pointerDown(at('tab'));
    await move('value', null);
    expect(said()).toBe('hold done');
  });

  it('says what would start by itself', async () => {
    const { at, said } = setup();
    await fireEvent.input(at('value'));
    await fireEvent.input(at('command'));
    expect(said()).toBe('hold done hold back');
  });

  it('is by itself in a field that belongs to no entry', async () => {
    const { at, said, move } = setup();
    await fireEvent.input(at('name'));
    await move('name', 'keys');
    expect(said()).toBe('hold done');
    await fireEvent.input(at('name'));
    await fireEvent.submit(at('form'));
    expect(said()).toBe('hold done');
  });

  it('does not wait for a switch, and waits for a slider to be let go', async () => {
    const { at, said } = setup();
    await fireEvent.input(at('switch'));
    await fireEvent.change(at('switch'));
    expect(said()).toBe('');
    await fireEvent.input(at('slider'));
    await fireEvent.input(at('slider'));
    expect(said()).toBe('hold hold');
    await fireEvent.change(at('slider'));
    expect(said()).toBe('done');
  });

  it('is meant when the tab goes away', async () => {
    const { at, said, stop } = setup();
    await fireEvent.input(at('value'));
    stop();
    expect(said()).toBe('hold done');
    await fireEvent.input(at('value'));
    expect(said()).toBe('');
  });
});
