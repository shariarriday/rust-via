import { describe, expect, it } from 'vitest';
import type { Binding } from '$lib/profiles/model';
import { FakeNative, newProfile } from '../../test/fake-native';
import { ProfilesStore } from './profiles.svelte';

const hotkey = (trigger: string, value: string): Binding => ({
  trigger,
  action: 'open',
  value,
  when: 'press',
  enabled: true,
});

async function setup(profiles = [newProfile('Default', { bindings: [hotkey('F1', 'help')] })]) {
  const native = new FakeNative();
  native.profiles.profiles = profiles;
  const store = new ProfilesStore(native);
  await store.load();
  const saved = () => native.profiles.profiles.map(({ bindings }) => bindings);
  return { native, store, saved };
}

describe('saving one hotkey', () => {
  it('happens at once and leaves other edits unsaved', async () => {
    const { native, store, saved } = await setup();
    store.profiles[0]!.name = 'Mine';
    store.addMacro();
    await store.saveHotkey(hotkey('F13', 'calc'));
    expect(saved()).toEqual([[hotkey('F1', 'help'), hotkey('F13', 'calc')]]);
    expect(native.profiles.profiles[0]?.name).toBe('Default');
    expect(native.profiles.macros).toEqual([]);
    expect(store.profiles[0]).toMatchObject({ name: 'Mine', bindings: saved()[0] });
    expect(store.dirty).toBe(true);
    store.revert();
    expect(store.bindings).toEqual(saved()[0]);
  });

  it('replaces the one with the same keys', async () => {
    const { store, saved } = await setup();
    await store.saveHotkey(hotkey('KC_F1', 'other'));
    expect(saved()).toEqual([[hotkey('KC_F1', 'other')]]);
    expect(store.dirty).toBe(false);
    await store.saveHotkey({ ...hotkey('F1', 'held'), when: 'hold' });
    expect(saved()[0]).toHaveLength(2);
    await store.removeHotkey(hotkey('F1', ''));
    expect(saved()).toEqual([[{ ...hotkey('F1', 'held'), when: 'hold' }]]);
  });

  it('changes nothing when it is refused', async () => {
    const { native, store, saved } = await setup();
    native.rejectSave = 'choose the program to open';
    await expect(store.saveHotkey(hotkey('F13', ''))).rejects.toBe('choose the program to open');
    expect(saved()).toEqual([[hotkey('F1', 'help')]]);
    expect(store.bindings).toEqual([hotkey('F1', 'help')]);
    expect(store.dirty).toBe(false);
  });

  it('makes a profile for every app when there is none', async () => {
    const { native, store } = await setup([newProfile('Default', { apps: ['code'] })]);
    await store.saveHotkey(hotkey('F13', 'calc'));
    expect(native.profiles.profiles.map(({ name, apps }) => [name, apps])).toEqual([
      ['Default', ['code']],
      ['Every app', []],
    ]);
    expect(store.profiles[1]?.bindings).toEqual([hotkey('F13', 'calc')]);
    expect(store.dirty).toBe(false);
  });

  it('happens for a whole profile, too, which takes its apps along', async () => {
    const { native, store } = await setup([
      newProfile('Default'),
      newProfile('Code', { apps: ['Code.exe', 'codium'] }),
    ]);
    store.profiles[1]!.name = 'Mine';
    const shared = {
      profile: newProfile('Theirs', { apps: ['code'], bindings: [hotkey('F1', 'zoom')] }),
      macros: [{ name: 'Hi', text: 'Hello' }],
      scenes: [{ name: 'Red', lighting: [] }],
    };
    native.rejectSave = 'unknown key "F1"';
    await expect(store.addShared(shared)).rejects.toBe('unknown key "F1"');
    expect(store.known.macros.length + store.scenes.length).toBe(0);

    await store.addShared(shared);
    const { profiles, macros, scenes } = native.profiles;
    expect(profiles.map(({ name, apps }) => [name, apps])).toEqual([
      ['Default', []],
      ['Code', ['codium']],
      ['Theirs', ['code']],
    ]);
    expect({ profile: profiles[2], macros, scenes }).toEqual(shared);
    expect(store.current?.name).toBe('Theirs');
    expect(store.profiles[1]).toMatchObject({ name: 'Mine', apps: ['codium'] });
    // Names that are only edited are taken, and so are those only saved.
    expect(store.known.profiles.map(({ name }) => name)).toEqual(
      expect.arrayContaining(['Mine', 'Code']),
    );
    store.revert();
    expect(store.profiles).toEqual(profiles);
  });

  it('knows the keys of saved and of edited hotkeys', async () => {
    const { store } = await setup();
    store.profiles[0]!.bindings[0]!.trigger = 'F2';
    expect(store.triggers).toEqual(['F1', 'F2']);
  });
});
