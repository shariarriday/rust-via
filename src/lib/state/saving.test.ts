import { describe, expect, it, vi } from 'vitest';
import { FakeNative, newProfile } from '../../test/fake-native';
import type { Binding } from '$lib/profiles/model';
import { ProfilesStore } from './profiles.svelte';

const hotkey = (trigger: string, value = 'calc'): Binding => {
  return { trigger, action: 'run', value, when: 'press', enabled: true };
};

async function setup() {
  const native = new FakeNative();
  native.profiles.profiles = [
    newProfile('Default', { bindings: [hotkey('F1'), hotkey('F2')] }),
    newProfile('Code', { apps: ['code'], bindings: [hotkey('F3')] }),
  ];
  const store = new ProfilesStore(native);
  await store.load();
  const saved = () => native.profiles.profiles.map(({ bindings }) => bindings.map((b) => b.value));
  return { native, store, saved };
}

/** Has the next save wait until the returned function is called. */
function holdUp(native: FakeNative) {
  let letGo = () => {};
  native.slowSave = new Promise((resolve) => (letGo = resolve));
  return () => {
    native.slowSave = null;
    letGo();
  };
}

describe('edits of profiles', () => {
  it('are saved by themselves, and what is typed once that is done', async () => {
    const { native, store, saved } = await setup();
    store.bindings[0]!.enabled = false;
    await vi.waitFor(() => expect(native.profiles.profiles[0]?.bindings[0]?.enabled).toBe(false));
    expect(native.saves).toBe(1);

    for (const value of ['f', 'format c:', 'format c: /?']) {
      store.hold();
      store.bindings[0]!.value = value;
      await new Promise((resolve) => setTimeout(resolve, 5));
    }
    expect(store.waits).toBe(true);
    expect(native.saves).toBe(1);
    await store.done();
    expect(saved()[0]).toEqual(['format c: /?', 'calc']);
    expect([store.waits, store.dirty, native.saves]).toEqual([false, false, 2]);
    // Nothing is new.
    await store.done();
    expect(native.saves).toBe(2);
  });

  it('never overtake each other, and what is typed meanwhile is kept', async () => {
    const { native, store, saved } = await setup();
    const save = vi.spyOn(native, 'saveProfiles');
    const letGo = holdUp(native);
    store.bindings[0]!.value = 'one';
    const first = store.done();
    store.bindings[0]!.value = 'two';
    const second = store.done();
    await vi.waitFor(() => expect(save).toHaveBeenCalledOnce());
    store.hold();
    store.bindings[1]!.value = 'hal';
    letGo();
    await Promise.all([first, second]);
    const sent = save.mock.calls.map(([{ profiles }]) => profiles[0]!.bindings[0]!.value);
    expect(sent.at(-1)).toBe('two');
    expect(saved()[0]).toEqual(['two', 'calc']);
    expect(store.bindings[1]!.value).toBe('hal');
    store.bindings[1]!.value = 'half';
    await store.done();
    expect(saved()[0]).toEqual(['two', 'half']);
  });

  it('say that they could not be saved, and are tried again the next time', async () => {
    const { native, store, saved } = await setup();
    native.rejectSave = 'the disk is full';
    store.bindings[0]!.value = 'one';
    await store.done();
    expect([store.problem, store.dirty]).toEqual(['the disk is full', true]);
    expect(saved()[0]).toEqual(['calc', 'calc']);
    await store.done();
    expect([store.problem, store.dirty]).toEqual(['', false]);
    expect(saved()[0]).toEqual(['one', 'calc']);
    // Going back to what is saved is as good.
    native.rejectSave = 'the disk is full';
    store.bindings[0]!.value = 'two';
    await store.done();
    store.undo();
    await store.done();
    expect([store.problem, store.dirty]).toEqual(['', false]);
  });

  it('stay when something else is saved at once in the meantime', async () => {
    const { native, store, saved } = await setup();
    const letGo = holdUp(native);
    store.bindings[0]!.value = 'one';
    const all = [store.done(), store.saveScene('Calm', []), store.saveScene('Red', [])];
    letGo();
    await Promise.all(all);
    expect(saved()[0]).toEqual(['one', 'calc']);
    expect(native.profiles.scenes.map(({ name }) => name)).toEqual(['Calm', 'Red']);
  });

  it('can be undone and done again, one thing at a time', async () => {
    const { native, store, saved } = await setup();
    expect([store.canUndo, store.canRedo]).toEqual([false, false]);
    expect(store.undo()).toBeNull();
    const [one, two] = store.bindings;
    for (const value of ['n', 'notepad']) {
      store.hold();
      one!.value = value;
    }
    await store.done();
    store.setLighting([{ command: [1, 1], value: [1] }]);
    await store.done();

    expect(store.undo()).toEqual({ hotkeys: false, profiles: true });
    expect(store.current?.lighting).toEqual([]);
    expect(store.undo()).toEqual({ hotkeys: true, profiles: false });
    await store.done();
    expect(saved()[0]).toEqual(['calc', 'calc']);
    expect(store.canUndo).toBe(false);
    store.redo();
    await store.done();
    expect(saved()[0]).toEqual(['notepad', 'calc']);
    // They are still the same ones for the list on the screen.
    expect(store.bindings[0]).toBe(one);
    expect(store.bindings[1]).toBe(two);
    // What is done after going back takes the place of what was there.
    two!.enabled = false;
    await store.done();
    expect(store.canRedo).toBe(false);
    expect(native.profiles.profiles[0]?.lighting).toEqual([]);
  });

  it('can be undone while they are typed', async () => {
    const { store } = await setup();
    store.hold();
    store.bindings[0]!.value = 'note';
    expect(store.canUndo).toBe(true);
    store.undo();
    expect(store.bindings[0]!.value).toBe('calc');
    store.redo();
    expect(store.bindings[0]!.value).toBe('note');
  });

  it('bring back a profile that was deleted, in its place, and show it', async () => {
    const { store, saved } = await setup();
    store.addProfile('vim');
    await store.done();
    store.selected = 1;
    const passed = vi.fn();
    store.hold();
    store.bindings[0]!.value = 'typed';
    store.step(() => store.removeProfile(1));
    store.onNextStep(passed);
    await store.done();
    expect(saved()).toEqual([['typed', 'calc'], []]);
    expect(passed).not.toHaveBeenCalled();

    store.undo();
    expect(passed).toHaveBeenCalledOnce();
    expect(store.current?.name).toBe('Code');
    await store.done();
    expect(saved()).toEqual([['typed', 'calc'], ['calc'], []]);
    store.redo();
    expect(store.profiles.map(({ name }) => name)).toEqual(['Default', 'vim']);
  });

  it('do not bring back the name of a scene that has another by now', async () => {
    const { native, store } = await setup();
    await store.saveScene('Red', []);
    Object.assign(store.bindings[0]!, { action: 'scene', value: 'Red' });
    await store.done();
    store.bindings[0]!.enabled = false;
    await store.done();
    await store.renameScene(store.scenes[0]!, 'Blue');
    store.undo();
    await store.done();
    expect(native.profiles.profiles[0]?.bindings[0]).toMatchObject({
      value: 'Blue',
      enabled: true,
    });
  });

  it('count the program an app turns out to be as the same step', async () => {
    const { native, store } = await setup();
    store.selected = 1;
    store.addApp('Word');
    await vi.waitFor(() => expect(store.current?.apps).toEqual(['code', 'WINWORD.EXE']));
    await vi.waitFor(() => expect(native.profiles.profiles[1]?.apps).toContain('WINWORD.EXE'));
    store.undo();
    expect(store.current?.apps).toEqual(['code']);
    expect(store.canUndo).toBe(false);
  });

  it('wait behind another window when they would start by themselves', async () => {
    const { native, store, saved } = await setup();
    store.hold();
    store.bindings[0]!.value = 'notepad';
    store.lookAway();
    await vi.waitFor(() => expect(saved()[0]).toEqual(['notepad', 'calc']));

    const rule = store.addRule();
    await store.done();
    store.hold(true);
    Object.assign(rule, { action: 'run', value: 'del C:\\tem' });
    store.lookAway();
    await new Promise((resolve) => setTimeout(resolve, 5));
    expect(store.waits).toBe(true);
    expect(native.profiles.rules[0]?.value).not.toBe('del C:\\tem');
    await store.done();
    expect(native.profiles.rules[0]?.value).toBe('del C:\\tem');
  });

  it('are forgotten when everything is read anew', async () => {
    const { native, store } = await setup();
    store.bindings[0]!.value = 'one';
    await store.done();
    native.profiles.profiles = [newProfile('Restored')];
    await store.reload();
    expect(store.profiles.map(({ name }) => name)).toEqual(['Restored']);
    expect([store.canUndo, store.dirty]).toEqual([false, false]);
  });
});

describe('who is active', () => {
  /** Two hotkeys on F1, of which the later one works, and two profiles for one app. */
  async function rivals() {
    const native = new FakeNative();
    const [late, first] = [hotkey('F1', 'late'), hotkey('F1', 'first')];
    const own = { apps: ['code'], bindings: [hotkey('F3', 'own')] };
    native.profiles.profiles = [
      newProfile('Default', { bindings: [first] }),
      newProfile('Code', own),
    ];
    const store = new ProfilesStore(native);
    await store.load();
    store.profiles[0]!.bindings.unshift(late);
    store.profiles.splice(1, 0, newProfile('Late', { ...own, bindings: [hotkey('F3', 'late')] }));
    await store.done();
    /** As the core has it, and as the list says. */
    const active = async () => {
      await store.done();
      const { profiles, inactive = [] } = await native.getProfiles();
      const isActive = (list: string, at: number, profile?: number) =>
        !inactive.some((one) => one.list === list && one.at === at && one.profile === profile);
      const all = profiles.flatMap(({ name, bindings }, profile) =>
        isActive('profiles', profile)
          ? [
              name,
              ...bindings
                .filter((_, at) => isActive('bindings', at, profile))
                .map(({ value }) => value),
            ]
          : [],
      );
      const shown = () =>
        store.working.flatMap(({ name, bindings }) => [name, ...bindings.map((b) => b.value)]);
      await vi.waitFor(() => expect(shown()).toEqual(all));
      return all.join(' ');
    };
    return { native, store, active };
  }

  it('is the same as it was after undoing and redoing', async () => {
    const { store, active } = await rivals();
    expect(await active()).toBe('Default first Code own');
    store.step(() => store.profiles[0]!.bindings.splice(1, 1));
    expect(await active()).toBe('Default late Code own');
    store.undo();
    expect(await active()).toBe('Default first Code own');
    store.redo();
    expect(await active()).toBe('Default late Code own');
    store.undo();

    store.step(() => (store.profiles[0]!.bindings[1]!.enabled = false));
    store.step(() => (store.profiles[0]!.bindings[1]!.trigger = 'F2'));
    expect(await active()).toBe('Default late first Code own');
    store.undo();
    store.undo();
    expect(await active()).toBe('Default first Code own');

    store.step(() => store.removeProfile(2));
    expect(await active()).toBe('Default first Late late');
    store.undo();
    expect(await active()).toBe('Default first Code own');
  });

  it('is the same also when something was saved at once since', async () => {
    const { native, store, active } = await rivals();
    store.step(() => store.profiles[0]!.bindings.splice(1, 1));
    await store.saveScene('Calm', []);
    await store.renameScene(store.scenes[0]!, 'Quiet');
    store.undo();
    expect(await active()).toBe('Default first Code own');
    // And when the whole setup is put back where nobody has ever seen it.
    const { paused, ...backup } = await native.getProfiles();
    const other = new FakeNative();
    await other.saveProfiles({ ...backup, paused });
    expect((await other.getProfiles()).inactive).toEqual(backup.inactive);
    expect(backup.inactive).toHaveLength(2);
  });
});

describe('a name that is taken', () => {
  async function named() {
    const native = new FakeNative();
    const plays = { ...hotkey('F1', 'Macro 2'), action: 'play' } as const;
    native.profiles.profiles = [
      newProfile('Default', { bindings: [plays] }),
      newProfile('Code', { apps: ['code'] }),
    ];
    native.profiles.macros = [
      { name: 'greet', text: 'Hello' },
      { name: 'Macro 2', text: 'Bye' },
    ];
    const tell = vi.fn();
    const store = new ProfilesStore(native, tell);
    await store.load();
    const type = (change: (name: string) => void, ...names: string[]) => {
      for (const name of names) {
        store.hold(true);
        change(name);
      }
    };
    return { native, store, tell, type };
  }

  it('is not accepted, and what played the macro still plays it', async () => {
    const { native, store, tell, type } = await named();
    const [greet, two] = store.macros;
    const rename = (name: string) => store.renameMacro(two!, name);
    type(rename, 'gree', 'greet');
    store.lookAway();
    expect(two!.name).toBe('greet');
    await store.done();
    expect([two!.name, store.bindings[0]!.value]).toEqual(['Macro 2', 'Macro 2']);
    expect(tell.mock.calls).toEqual([
      ['error', 'There is a macro called “greet” already, so this one is “Macro 2” again.'],
    ]);
    expect(native.profiles.macros.map(({ name }) => name)).toEqual(['greet', 'Macro 2']);

    // On the way to a longer name it may be there for a moment.
    type(rename, 'greet', 'greet me');
    await store.done();
    expect([two!.name, store.bindings[0]!.value]).toEqual(['greet me', 'greet me']);
    expect(store.playing(greet!).hotkeys).toEqual([]);
    expect(tell).toHaveBeenCalledOnce();
  });

  it('is not accepted for profiles and scenes either', async () => {
    const { native, store, tell, type } = await named();
    type((name) => store.renameProfile(store.profiles[1]!, name), 'Default');
    // Nobody is there to read why, and it may not be finished.
    store.lookAway();
    expect(store.waits).toBe(true);
    await store.done();
    expect(native.profiles.profiles.map(({ name }) => name)).toEqual(['Default', 'Code']);
    expect(tell.mock.lastCall?.[1]).toMatch(/^There is a profile called “Default” already/);

    await store.saveScene('Red', []);
    await store.saveScene('Blue', []);
    Object.assign(store.bindings[0]!, { action: 'scene', value: 'Blue' });
    await store.done();
    await expect(store.renameScene(store.scenes[1]!, 'Red')).rejects.toThrow(
      'There is a lighting scene called “Red” already, so this one is “Blue” again.',
    );
    expect(store.bindings[0]!.value).toBe('Blue');
    expect(store.scenes.map(({ name }) => name)).toEqual(['Red', 'Blue']);
  });
});

describe('an app that another profile has', () => {
  async function two() {
    const native = new FakeNative();
    native.profiles.profiles = [
      newProfile('Default', { bindings: [hotkey('F1')] }),
      newProfile('Code', { apps: ['Code.exe'] }),
      newProfile('Vim', { apps: ['vim'], bindings: [hotkey('F2')] }),
    ];
    const tell = vi.fn();
    const store = new ProfilesStore(native, tell);
    await store.load();
    store.selected = 2;
    return { native, store, tell };
  }
  const why = (what: string) =>
    `${what} is in the profile “Code” already. Two can only share an app when they have different words for the title.`;

  it('is refused, as the whole profile would stop', async () => {
    const { store, tell } = await two();
    expect(store.addApp('code')).toBe(why('“code”'));
    expect(store.current!.apps).toEqual(['vim']);
    expect(store.canUndo).toBe(false);
    expect(store.addApp('gvim')).toBeNull();
    // The one for every app would stop as well.
    store.selected = 0;
    expect(store.addApp('code')).toBe(why('“code”'));

    // By the program behind a name, as soon as that is known.
    store.selected = 1;
    expect(store.addApp('winword')).toBeNull();
    await store.apps.refresh();
    store.selected = 2;
    const { apps } = store.current!;
    expect(store.addApp('Word')).toBe(why('“WINWORD.EXE”'));
    expect(apps).toEqual(['vim', 'gvim']);
    expect(tell).not.toHaveBeenCalled();
  });

  it('is taken out again when its program turns out to be one', async () => {
    const { native, store, tell } = await two();
    native.profiles.profiles[1]!.apps = ['winword'];
    await store.reload();
    expect(store.addApp('Word')).toBeNull();
    await vi.waitFor(() => expect(tell).toHaveBeenCalledWith('error', why('“WINWORD.EXE”')));
    expect(store.current!.apps).toEqual(['vim']);
  });

  it('can be had with words for the title, unless those are taken, too', async () => {
    const { store } = await two();
    store.addProfile();
    expect(store.addApp('code.exe')).toBeNull();
    expect(store.addTitleWords('rust-via')).toBeNull();
    await vi.waitFor(() => expect(store.working.map(({ name }) => name)).toContain('New profile'));
    store.profiles[1]!.titleWords = ['Notes'];
    expect(store.addTitleWords('notes')).toBe(why('code.exe with “notes” in the title'));
    expect(store.current!.titleWords).toEqual(['rust-via']);
  });
});
