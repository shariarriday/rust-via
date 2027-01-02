import { describe, expect, it } from 'vitest';
import type { Matter, ProfilesConfig } from '$lib/profiles/model';
import { FakeNative, newProfile } from '../../test/fake-native';
import { Matters } from './matters.svelte';

const snippet = (typed: string) => ({ typed, text: 'x', enabled: true });
const begun = (at: number, text: string): Matter => {
  return { list: 'snippets', at, unfinished: true, text };
};

/** A core whose answers wait until they are given. */
function setup() {
  const answers: ((matters: Matter[] | null) => void)[] = [];
  const checkProfiles = () =>
    new Promise<Matter[]>((resolve, reject) =>
      answers.push((matters) => (matters ? resolve(matters) : reject(new Error('gone')))),
    );
  const [first, second] = [snippet('a'), snippet('b')];
  const config: ProfilesConfig = { ...new FakeNative().profiles, snippets: [first, second] };
  return { matters: new Matters({ checkProfiles }), answers, config, first, second };
}

describe('Matters', () => {
  it('knows an entry again when it has moved by the time of the answer', async () => {
    const { matters, answers, config, first, second } = setup();
    const asked = matters.look(config);
    config.snippets.shift();
    answers[0]!([begun(1, 'later'), { ...begun(0, 'wrong'), unfinished: false }]);
    expect(await asked).toBe(true);
    expect(matters.of(second)).toEqual(begun(1, 'later'));
    expect(matters.of(first)).toMatchObject({ text: 'wrong', unfinished: false });
  });

  it('tells of profiles and of what is in them', async () => {
    const { matters, answers, config } = setup();
    const binding = {
      trigger: '',
      action: 'open',
      value: '',
      when: 'press',
      enabled: true,
    } as const;
    config.profiles = ['A', 'B'].map((name) => newProfile(name, { bindings: [{ ...binding }] }));
    const asked = matters.look(config);
    answers[0]!([
      { list: 'bindings', profile: 1, at: 0, unfinished: true, text: 'no keys' },
      { list: 'profiles', at: 1, unfinished: true, text: 'no apps' },
    ]);
    await asked;
    const [a, b] = config.profiles;
    expect([a!, b!].map((one) => matters.of(one)?.text)).toEqual([undefined, 'no apps']);
    expect(matters.of(a!.bindings[0]!)).toBeNull();
    expect(matters.of(b!.bindings[0]!)?.text).toBe('no keys');
  });

  it('goes by the last question, and keeps what it knows without an answer', async () => {
    const { matters, answers, config, first } = setup();
    const both = [matters.look(config), matters.look(config)];
    answers[1]!([begun(0, 'new')]);
    answers[0]!([begun(0, 'old')]);
    expect(await Promise.all(both)).toEqual([false, true]);
    expect(matters.of(first)?.text).toBe('new');
    const failed = matters.look(config);
    answers[2]!(null);
    expect(await failed).toBe(false);
    expect(matters.of(first)?.text).toBe('new');
  });
});
