import { describe, expect, it } from 'vitest';
import { FakeNative, newProfile } from '../../test/fake-native';
import { collectDesktop, programsIn, readDesktop, restoreDesktop } from './desktop';

/** A computer with a few settings of its own. */
async function used() {
  const native = new FakeNative();
  const bindings = native.profiles.profiles[0]!.bindings;
  const base = { when: 'press', enabled: true } as const;
  bindings.push({ ...base, trigger: 'F1', action: 'run', value: 'calc' });
  bindings.push({ ...base, trigger: 'F2', action: 'remap', value: 'ESC' });
  native.profiles.snippets = [{ typed: ';mail', text: 'me@example.com', enabled: true }];
  native.profiles.rules = [
    { trigger: { on: 'locked' }, action: 'volume', value: 'mute on', enabled: true },
  ];
  native.profiles.profiles.push(newProfile('Game', { apps: ['game'], onlyOwnHotkeys: true }));
  native.profiles.scenes = [{ name: 'Calm', lighting: [{ command: [3, 1], value: [40] }] }];
  await native.enablePlugin('music', true);
  await native.orderPlugins(['music', 'timer']);
  await native.configureQuietLights({ ...(await native.quietLights()), idle: 5 });
  return native;
}

describe('desktop backups', () => {
  it('moves profiles, plugins and lights-out settings to another computer', async () => {
    const backup = await collectDesktop(await used());
    const json: unknown = JSON.parse(JSON.stringify({ desktop: backup }));
    const other = new FakeNative();
    other.profiles.paused = true;
    expect(await restoreDesktop(other, readDesktop(json)!)).toEqual([]);
    expect(await collectDesktop(other)).toEqual(backup);
    expect(other.profiles.paused).toBe(true);
    expect(other.profiles.snippets[0]?.typed).toBe(';mail');
    expect(other.profiles.scenes[0]?.name).toBe('Calm');
    expect(other.profiles.profiles[1]?.onlyOwnHotkeys).toBe(true);
    expect(other.profiles.rules[0]?.trigger).toEqual({ on: 'locked' });
    expect((await other.plugins()).slice(0, 2).map(({ id }) => id)).toEqual(['music', 'timer']);
  });

  it('names what hotkeys would start', async () => {
    expect(programsIn(await collectDesktop(await used()))).toEqual(['calc']);
  });

  it('names every program, wherever it hides', async () => {
    const native = await used();
    const { profiles } = native;
    const base = { trigger: 'F3', when: 'press', enabled: false } as const;
    profiles.profiles.push(
      newProfile('Other', {
        apps: ['x'],
        bindings: [
          { ...base, action: 'macro', value: 'Hi{do run in-hotkey {1\\}}{do volume 40}' },
          { ...base, action: 'open', value: 'opened-by-hotkey' },
          // Not filled in yet.
          { ...base, action: 'open', value: ' ' },
        ],
      }),
    );
    // Whether something plays it or not: that may change with one click.
    profiles.macros = [{ name: 'Unused', text: '{50}{do  open in-library}{do run calc}' }];
    profiles.snippets = [{ typed: ';x', text: 'a{do run in-shortcut}', enabled: false }];
    const rule = { trigger: { on: 'locked' }, enabled: false } as const;
    profiles.rules = [
      { ...rule, action: 'run', value: 'in-automation' },
      { ...rule, action: 'open', value: 'opened-by-automation' },
      { ...rule, action: 'macro', value: '{KC_ENT}{do run in-automation-macro}' },
      { ...rule, action: 'system', value: 'lock' },
    ];
    expect(programsIn(await collectDesktop(native))).toEqual([
      'calc',
      'in-hotkey {1}',
      'opened-by-hotkey',
      'in-automation',
      'opened-by-automation',
      'in-automation-macro',
      'in-library',
      'in-shortcut',
    ]);
  });

  it('takes a backup from before there were automations and text shortcuts', async () => {
    const backup = await collectDesktop(await used());
    const { profiles, scenes, screen, tapTime } = backup.profiles;
    const old = { ...backup, profiles: { profiles, scenes, screen, tapTime } };
    const desktop = readDesktop(JSON.parse(JSON.stringify({ desktop: old })))!;
    expect(programsIn(desktop)).toEqual(['calc']);
    const other = await used();
    await restoreDesktop(other, desktop);
    expect(other.profiles.rules).toEqual([]);
  });

  it('has keys do nothing that an older backup has switched off', async () => {
    const native = await used();
    const base = { when: 'press', enabled: true } as const;
    native.profiles.macros = ['', 'a'].map((text) => ({ name: text || 'Empty', text }));
    native.profiles.profiles[0]!.bindings = [
      { ...base, trigger: 'F1', action: 'macro', value: '' },
      { ...base, trigger: 'F2', action: 'play', value: 'Empty' },
      { ...base, trigger: 'F3', action: 'play', value: 'a' },
      { ...base, trigger: 'F4', action: 'play', value: 'Gone' },
    ];
    const backup = await collectDesktop(native);
    const acts = (desktop: object) => {
      const read = readDesktop(JSON.parse(JSON.stringify({ desktop })))!;
      const [first] = read.profiles.profiles;
      return first!.bindings.map(({ action, value }) => `${action} ${value}`);
    };
    const left = ['play a', 'play Gone'];
    expect(acts({ ...backup, version: undefined })).toEqual(['nothing ', 'nothing ', ...left]);
    // By now it is one that the user has not filled in yet.
    expect(acts(backup)).toEqual(['macro ', 'play Empty', ...left]);
  });

  it('goes on when a plugin is missing or refuses its settings', async () => {
    const backup = await collectDesktop(await used());
    const other = new FakeNative();
    const clock = { id: 'clock', enabled: true, settings: {} };
    const { configurePlugin } = other;
    other.configurePlugin = async (id, settings) => {
      if (id === 'usage') throw new Error('no such colour');
      await configurePlugin.call(other, id, settings);
    };
    expect(await restoreDesktop(other, { ...backup, plugins: [clock, ...backup.plugins] })).toEqual(
      ['Plugin "usage": no such colour', 'These plugins are not installed: clock.'],
    );
    expect((await other.plugins())[0]).toMatchObject({ id: 'music', enabled: true });
  });

  it('tells files without a desktop part from damaged ones', () => {
    expect(readDesktop({ layers: [] })).toBeNull();
    expect(() => readDesktop({ desktop: { profiles: [] } })).toThrow('damaged');
  });
});
