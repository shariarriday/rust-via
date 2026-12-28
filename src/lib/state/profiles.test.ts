import { describe, expect, it } from 'vitest';
import { FakeNative } from '../../test/fake-native';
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
  it('renames a scene in macros at once, and keeps unsaved edits unsaved', async () => {
    const { native, store } = await setup();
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
    await store.save();
    expect(native.profiles.rules).toHaveLength(1);
    expect(store.dirty).toBe(false);
  });

  it('knows which tab shows what is not saved', async () => {
    const { store } = await setup();
    expect(store.unsaved).toEqual({ hotkeys: false, profiles: false });
    store.snippets[0]!.text = 'red';
    expect(store.unsaved).toEqual({ hotkeys: true, profiles: false });
    store.revert();
    store.addProfile('firefox');
    expect(store.unsaved).toEqual({ hotkeys: false, profiles: true });
    store.addBinding();
    expect(store.unsaved).toEqual({ hotkeys: true, profiles: true });
    expect(store.savedProfiles.map(({ name }) => name)).toEqual(['Default']);
    await store.save();
    expect(store.savedProfiles.map(({ name }) => name)).toEqual(['Default', 'firefox']);
    // The Profiles tab does not show hotkeys.
    store.addBinding();
    expect(store.unsaved).toEqual({ hotkeys: true, profiles: false });
    store.revert();
    expect(store.unsaved).toEqual({ hotkeys: false, profiles: false });
  });

  it('does not take saving a scene for having seen what happened to the profiles', async () => {
    const { native, store } = await setup();
    native.setStatus({ notice: 'set aside' });
    await store.saveScene('Calm', []);
    expect(native.status.notice).toBe('set aside');
    await store.save();
    expect(native.status.notice).toBeNull();
  });
});
