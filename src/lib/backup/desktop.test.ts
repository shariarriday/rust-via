import { describe, expect, it } from 'vitest';
import { FakeNative } from '../../test/fake-native';
import { collectDesktop, programsIn, readDesktop, restoreDesktop } from './desktop';

/** A computer with a few settings of its own. */
async function used() {
  const native = new FakeNative();
  const bindings = native.profiles.profiles[0]!.bindings;
  const base = { when: 'press', enabled: true } as const;
  bindings.push({ ...base, trigger: 'F1', action: 'run', value: 'calc' });
  bindings.push({ ...base, trigger: 'F2', action: 'remap', value: 'ESC' });
  native.profiles.snippets = [{ typed: ';mail', text: 'me@example.com', enabled: true }];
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
    expect((await other.plugins()).slice(0, 2).map(({ id }) => id)).toEqual(['music', 'timer']);
  });

  it('names what hotkeys would start', async () => {
    expect(programsIn(await collectDesktop(await used()))).toEqual(['calc']);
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
