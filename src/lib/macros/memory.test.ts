import { describe, expect, it, vi } from 'vitest';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { createKeymap } from '$lib/via/keymap';
import { MemoryStorage } from '../../test/fixtures';
import { finished, Journal, type Job } from './journal';
import { isCutOff, joinMacros, splitMacros } from './memory';
import { macroOn, playersOf } from './players';
import { parseMacroText } from './text';
import { tellMacro } from './words';

const codec = new KeycodeCodec({ protocolVersion: 12, macroCount: 4 });

describe('the macro memory', () => {
  it('splits into macros and joins again', () => {
    const macros = [[1, 2], [], [3], []];
    expect(joinMacros(macros, 10)).toEqual([1, 2, 0, 0, 3, 0, 0, 0, 0, 0]);
    expect(splitMacros(joinMacros(macros, 10), 4)).toEqual(macros);
    // Full to the last byte, and with one that was cut off.
    expect(joinMacros([[1, 2], [3]], 5)).toEqual([1, 2, 0, 3, 0]);
    expect(splitMacros([1, 2, 0, 3, 0], 2)).toEqual([[1, 2], [3]]);
    expect(splitMacros([1, 2, 0, 3, 0xff], 3)).toEqual([[1, 2], [], []]);
    // The empty ones at the end need no room.
    expect(joinMacros(macros, 6)).toEqual([1, 2, 0, 0, 3, 0]);
    expect(() => joinMacros(macros, 5)).toThrow(
      'need 6 bytes but the keyboard only has room for 5',
    );
    expect([isCutOff([1, 0xff]), isCutOff([1, 0]), isCutOff([])]).toEqual([true, false, false]);
  });
});

describe('the journal', () => {
  const before = [1, 1, 0, 0, 7, 0];
  const after = [1, 2, 3, 0, 7, 0];
  const half = [1, 2, 0, 0, 7, 0xff];
  const PLACE = 'rust-via.macros';
  const stored = (storage: MemoryStorage) => JSON.parse(storage.data.get(PLACE)!) as Job[];

  it('knows a memory that is half of both, also after a restart', () => {
    const storage = new MemoryStorage();
    const job = new Journal(storage).begin(7, before, after);
    const journal = new Journal(storage);
    expect(journal.find(7, half)).toEqual(job);
    expect(finished(job, half)).toEqual(after);
    expect(journal.find(8, half), 'another model').toBeNull();
    expect(journal.find(7, before), 'nothing was begun').toBeNull();
    expect(journal.find(7, [1, 9, 0, 0, 7, 0xff]), 'another macro').toBeNull();
    expect(journal.find(7, [1, 2, 0, 0, 8, 0xff]), 'another one beside it').toBeNull();
    expect(journal.find(7, [1, 2, 0, 0, 0xff]), 'of another size').toBeNull();
    journal.end(7, after);
    expect(storage.data.get(PLACE), 'there may be passwords in it').toBe('[]');
  });

  it('has nothing in the storage but what changes', () => {
    const storage = new MemoryStorage();
    const [job] = (new Journal(storage).begin(7, before, after), stored(storage));
    expect(job?.changes).toEqual([{ at: 1, before: [1, 0], after: [2, 3] }]);
    expect(Object.keys(job!).sort()).toEqual(['changes', 'keyboard', 'rest', 'since', 'size']);
  });

  it('forgets what came to its end without an answer, or in another way', () => {
    const storage = new MemoryStorage();
    const journal = new Journal(storage);
    journal.begin(7, before, after);
    expect(journal.find(7, after)).toBeNull();
    expect(stored(storage)).toEqual([]);
    // Tried twice, and another one that leads to the same.
    journal.begin(7, before, after);
    journal.begin(7, before, after);
    journal.begin(7, before.with(0, 5), after);
    journal.end(7, after);
    expect(stored(storage)).toEqual([]);
    const failed = journal.begin(7, before, after);
    journal.drop(failed);
    expect(stored(storage)).toEqual([]);
  });

  it('forgets the half that another write goes on from, and the oldest', () => {
    const journal = new Journal(null);
    journal.begin(7, before, after);
    const next = journal.begin(7, half, [1, 5, 5, 0, 7, 0]);
    expect(journal.find(7, half)).toBe(next);
    for (let key = 1; key <= 4; key++) journal.begin(key, before, after);
    expect(journal.find(7, half)).toBeNull();
    expect(journal.find(1, half)).not.toBeNull();
  });

  it('keeps nothing for more than a few days, also when the app only starts', () => {
    vi.useFakeTimers({ toFake: ['Date'] });
    try {
      const storage = new MemoryStorage();
      const journal = new Journal(storage);
      journal.begin(7, before, after);
      const day = 24 * 60 * 60 * 1000;
      vi.setSystemTime(Date.now() + 2 * day);
      expect(new Journal(storage).find(7, half)).not.toBeNull();
      vi.setSystemTime(Date.now() + 2 * day);
      new Journal(storage);
      expect(stored(storage)).toEqual([]);
      expect(journal.find(7, half), 'it has run all the time').toBeNull();
      // The clock was wrong.
      journal.begin(7, before, after);
      vi.setSystemTime(Date.now() - 9 * day);
      expect(new Journal(storage).find(7, half)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it('does without a storage that is broken or full', () => {
    const broken = {
      getItem: () => '{"a',
      setItem: () => {
        throw new Error('full');
      },
    };
    const journal = new Journal(broken);
    journal.begin(7, before, after);
    expect(journal.find(7, half)).not.toBeNull();
    for (const odd of [
      '[1,null,{"before":1}]',
      '[{"since":1,"changes":[3]}]',
      JSON.stringify([{ keyboard: 7, before, after }]),
    ]) {
      const storage = new MemoryStorage();
      storage.setItem(PLACE, odd);
      expect(new Journal(storage).find(7, half)).toBeNull();
      expect(stored(storage), 'nobody can read it').toEqual([]);
    }
  });
});

it.each([
  ['', ''],
  ['Hi{KC_ENT}', 'Type “Hi”, press Enter'],
  ['{KC_LCTL,KC_C}a\nb', 'Press KC_LCTL + KC_C, type “a↵b”'],
  ['{+KC_LSFT}{250}{-KC_LSFT}', 'Hold KC_LSFT, wait 250 ms, let go of KC_LSFT'],
])('tells in words what %j does', (text, words) => {
  const actions = parseMacroText(text, (name) => codec.parse(name));
  const nameOf = (code: number) => (code === 0x28 ? 'Enter' : codec.format(code));
  expect(tellMacro(actions, nameOf)).toBe(words);
});

describe('the keys that play a macro', () => {
  it('are named by what they are without a layer, or came with', () => {
    const keymap = createKeymap(2, 1, 4);
    keymap[0]![0] = ['KC_F5', 'MC_0', 'MC_1', 'KC_A'].map((name) => codec.parse(name));
    keymap[1]![0] = ['MC_0', 'KC_NO', 'KC_NO', 'MC_0'].map((name) => codec.parse(name));
    // The last one is not in the layout.
    const keys = [0, 1, 2].map((col) => ({ row: 0, col }));
    const players = playersOf({ keymap, codec, keys, printed: ['KC_A', 'KC_HOME', '-', '-'] });
    expect(players.get(0)?.map(({ name }) => name)).toEqual(['Home on layer 0', 'F5 on layer 1']);
    expect(players.get(1)).toEqual([
      { layer: 0, row: 0, col: 2, name: 'Row 0, column 2 on layer 0' },
    ]);
    expect(players.has(2)).toBe(false);
    expect([macroOn(codec.parse('MC_3'), codec), macroOn(4, codec), macroOn(null, codec)]).toEqual([
      3,
      null,
      null,
    ]);
  });
});
