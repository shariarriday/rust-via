import { describe, expect, it } from 'vitest';
import type { Matter, ProfilesConfig } from '$lib/profiles/model';
import { FakeNative } from '../../test/fake-native';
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
    await asked;
    expect(matters.lacks(second)).toBe('later');
    expect(matters.isUnfinished(second)).toBe(true);
    // One that is wrong lacks nothing.
    expect(matters.of(first)?.text).toBe('wrong');
    expect(matters.isUnfinished(first)).toBe(false);
    expect(matters.lacks(first)).toBeNull();
  });

  it('goes by the last question, and keeps what it knows without an answer', async () => {
    const { matters, answers, config, first } = setup();
    const both = [matters.look(config), matters.look(config)];
    answers[1]!([begun(0, 'new')]);
    answers[0]!([begun(0, 'old')]);
    await Promise.all(both);
    expect(matters.lacks(first)).toBe('new');
    const failed = matters.look(config);
    answers[2]!(null);
    await failed;
    expect(matters.lacks(first)).toBe('new');
  });
});
