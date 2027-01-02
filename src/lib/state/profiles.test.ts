import { describe, expect, it, vi } from 'vitest';
import { DEFAULT_SCREEN, type Binding } from '$lib/profiles/model';
import { startersFor } from '$lib/profiles/starters';
import { FakeNative, newProfile } from '../../test/fake-native';
import { ProfilesStore } from './profiles.svelte';

async function setup() {
  const native = new FakeNative();
  native.profiles.scenes = [{ name: 'Red', lighting: [] }];
  native.profiles.macros = [{ name: 'Film', text: '{do scene Red on}' }];
  native.profiles.snippets = [{ typed: ';red', text: '{do scene Red}', enabled: true }];
  const store = new ProfilesStore(native);
  await store.load();
  return { native, store };
}

describe('ProfilesStore', () => {
  it('renames a scene in macros at once, and leaves alone what is being typed', async () => {
    const { native, store } = await setup();
    store.hold();
    store.macros[0]!.text = 'Hi {do scene Red on}';
    store.addRule();
    Object.assign(store.rules[0]!, { action: 'scene', value: 'Red off' });
    await store.renameScene(store.scenes[0]!, 'Blue');

    expect(native.profiles.macros[0]?.text).toBe('{do scene Blue on}');
    expect(native.profiles.snippets[0]?.text).toBe('{do scene Blue}');
    expect(native.profiles.rules).toEqual([]);
    expect(store.macros[0]?.text).toBe('Hi {do scene Blue on}');
    expect(store.rules[0]?.value).toBe('Blue off');
    expect(store.dirty).toBe(true);
    await store.done();
    expect(native.profiles.rules).toHaveLength(1);
    expect(store.dirty).toBe(false);
  });

  it('saves what is unfinished along with the rest, and says what it lacks', async () => {
    const { native, store } = await setup();
    expect(store.isNew).toBe(false);
    const begun = store.addBinding();
    const done = store.addBinding();
    Object.assign(done, { trigger: 'F1', value: 'Word' });
    await vi.waitFor(() => expect(store.matters.of(begun)?.text).toBe('it has no keys yet'));
    expect(store.matters.of(done)).toBeNull();
    expect(store.working[0]?.bindings).toEqual([done]);
    expect(store.atWork).toEqual([done, store.snippets[0]]);
    await store.done();
    expect(native.profiles.profiles[0]?.bindings).toHaveLength(2);
    expect(store.dirty).toBe(false);
    // It is there again after a start, with what it lacks.
    const next = new ProfilesStore(native);
    await next.load();
    expect(next.amiss).toEqual({ hotkeys: [next.bindings[0]], profiles: [] });
  });

  it('saves the rest also when something is wrong or clashes', async () => {
    const { native, store } = await setup();
    const add = (trigger: string) => {
      const binding = store.addBinding();
      Object.assign(binding, { trigger, value: 'x' });
      return binding;
    };
    const [wrong, two, one, other] = ['Ctrl+nope', 'F2', 'F1', 'f1'].map(add);
    const begun = add('');
    store.addProfile();
    await vi.waitFor(() => expect(store.amiss.hotkeys).toEqual([wrong, other, begun]));
    expect(store.amiss.profiles).toEqual([store.profiles[1]]);
    expect(store.working.map(({ bindings }) => bindings)).toEqual([[two, one]]);
    expect(store.problem).toBe('');
    expect(native.profiles.profiles.map(({ bindings }) => bindings.length)).toEqual([5, 0]);
  });

  it('keeps out what somebody else has not finished', async () => {
    const { native, store } = await setup();
    const begun = {
      trigger: 'F1',
      action: 'open',
      value: '',
      when: 'press',
      enabled: true,
    } as const;
    await expect(store.saveHotkey(begun)).rejects.toBe('say what it does');
    const profile = newProfile('Theirs', { apps: ['code'], bindings: [begun] });
    await expect(store.addShared({ profile, macros: [], scenes: [] })).rejects.toBe(
      'say what it does',
    );
    expect(native.profiles.profiles).toHaveLength(1);
    expect(store.dirty).toBe(false);
  });

  it('removes a scene only while nothing shows it, and renames it in any case', async () => {
    const { native, store } = await setup();
    const save = vi.spyOn(native, 'saveProfiles');
    await store.renameScene(store.scenes[0]!, 'Blue');
    expect(save.mock.lastCall?.[1]).toBeFalsy();
    await store.removeScene(store.scenes[0]!);
    expect(save.mock.lastCall?.[1]).toBe(true);
    expect(native.profiles.scenes).toEqual([]);
  });

  it('asks again what is the matter when the scenes change', async () => {
    const { native, store } = await setup();
    const check = vi.spyOn(native, 'checkProfiles');
    const scenes = () => check.mock.lastCall?.[0].scenes.map(({ name }) => name);
    await store.saveScene('Calm', []);
    await vi.waitFor(() => expect(scenes()).toEqual(['Red', 'Calm']));
    await store.removeScene(store.scenes[1]!);
    await vi.waitFor(() => expect(scenes()).toEqual(['Red']));
  });

  describe('with a hotkey that calls what is gone', () => {
    const calls = (action: Binding['action'], value: string): Binding => {
      return { trigger: 'F9', action, value, when: 'press', enabled: true };
    };
    async function withCalls(...bindings: Binding[]) {
      const { native, store } = await setup();
      store.profiles[0]!.bindings.push(...bindings);
      const said = () => store.bindings.map(({ value }) => value);
      return { native, store, said };
    }

    it('gives nothing new its name', async () => {
      const { store } = await withCalls(
        calls('play', 'Macro 1'),
        calls('profile', 'New profile on'),
        calls('macro', '{do profile game}'),
      );
      expect(store.addMacro().name).toBe('Macro 2');
      store.addProfile();
      store.addProfile('Game.exe');
      store.addProfile('game.exe');
      const names = store.profiles.slice(1).map(({ name }) => name);
      expect(names).toEqual(['New profile (2)', 'Game', 'game (2)']);
      // What is being typed may be taken back.
      await store.done();
      store.hold();
      store.profiles[0]!.bindings = [];
      expect(store.known.called.play).toEqual(['Macro 1']);
      expect(store.known.called.profile).toEqual(['New profile on', 'game']);
    });

    it('has it join no macro that is only on the way to its name', async () => {
      const { store, said } = await withCalls(
        calls('play', ''),
        calls('play', 'Greet'),
        calls('play', 'Film'),
      );
      const [film] = store.macros;
      const type = (...names: string[]) => {
        void store.done();
        for (const name of names) store.renameMacro(film!, name);
      };
      type('Fil', '', 'G', 'Gree', 'Greet', 'Greets');
      expect(said()).toEqual(['', 'Greet', 'Greets']);
      // Left without a name, nothing plays it, and nothing comes back to it by itself.
      type('');
      expect(said()).toEqual(['', 'Greet', 'Greets']);
      expect(store.playing(film!).hotkeys).toEqual([]);
      type('H', 'Hi');
      expect(said()).toEqual(['', 'Greet', 'Greets']);
      // Who gives it just the name that is called means it.
      type('Greet');
      expect(store.playing(film!).hotkeys).toEqual([store.bindings[1]]);
      type('Hello');
      expect(said()).toEqual(['', 'Hello', 'Greets']);
    });

    it('has it join no profile that is only on the way to its name', async () => {
      const { store, said } = await withCalls(
        calls('profile', ''),
        calls('profile', 'Work on'),
        calls('macro', '{do profile Default off}{do profile Work}'),
      );
      void store.done();
      for (const name of ['', 'W', 'Work', 'Workshop'])
        store.renameProfile(store.profiles[0]!, name);
      const text = '{do profile Workshop off}{do profile Work}';
      expect(said()).toEqual(['', 'Work on', text]);
    });
  });

  it('adds ready-made hotkeys for every app', async () => {
    const native = new FakeNative();
    native.profiles.profiles.unshift(newProfile('Code', { apps: ['code'] }));
    const store = new ProfilesStore(native);
    expect(store.isNew).toBe(false);
    await store.load();
    expect(store.isNew).toBe(true);
    const [caps, , , address] = startersFor(null);
    const added = store.addStarter(caps!);
    expect(store.isNew).toBe(false);
    expect(added).toEqual(caps!.bindings);
    expect(store.profiles.map(({ bindings }) => bindings.length)).toEqual([0, 2]);
    expect(added[0]).toBe(store.profiles[1]!.bindings[0]);
    expect(store.addStarter(address!)).toEqual([store.snippets[0]]);
    // The list to choose from stays as it was.
    store.snippets[0]!.text = 'me@example.com';
    expect(address!.snippet!.text).toBe('');
  });

  it('gives up the own way of profiles to follow the screen, also for undoing', async () => {
    const { native, store } = await setup();
    const own = {
      display: 1,
      mode: 'average',
      rate: 5,
      smoothing: 60,
      saturation: 150,
      followBrightness: false,
    } as const;
    native.profiles.screen = { ...native.profiles.screen, ...own, color: [2, 4] };
    await store.reload();
    expect(store.ownWay).toMatchObject(own);
    expect(store.matching).toEqual([]);
    store.setMatchScreen(true, null);
    expect(store.matching).toEqual(['Default']);
    await store.done();

    await store.shareScreenLight();
    expect(native.shared).toEqual([true]);
    expect(store.ownWay).toBeNull();
    expect(store.dirty).toBe(false);
    store.undo();
    await store.done();
    expect(native.profiles.profiles[0]?.matchScreen).toBe(false);
    expect(store.ownWay).toBeNull();
    // What it was stays in the file, for an older version of the app.
    const screen = { ...DEFAULT_SCREEN, ...own, color: [2, 4], shared: true };
    expect(native.profiles.screen).toEqual(screen);
  });

  it('does not take saving for having seen what happened to the profiles', async () => {
    const { native, store } = await setup();
    native.setStatus({ notice: 'set aside' });
    await store.saveScene('Calm', []);
    store.addMacro();
    await store.done();
    expect(native.status.notice).toBe('set aside');
    await store.dismissNotice();
    expect(native.status.notice).toBeNull();
  });
});
