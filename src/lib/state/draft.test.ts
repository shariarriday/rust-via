import { describe, expect, it } from 'vitest';
import { Draft } from './draft.svelte';

interface Light {
  keys: boolean;
  rate: number;
}

const settings = (change: Partial<Light> = {}): Light => ({ keys: false, rate: 1, ...change });

describe('Draft', () => {
  it('takes in what something else changed, and builds on that', async () => {
    const sent: Light[] = [];
    const draft = new Draft(settings(), async (edited) => void sent.push(edited));
    expect(draft.follow(settings())).toBe(false);
    expect(draft.follow(settings({ keys: true }))).toBe(true);
    draft.touch();
    await draft.flush();
    expect(sent).toEqual([]);
    draft.settings.rate = 2;
    draft.touch();
    await draft.flush();
    expect(sent).toEqual([settings({ keys: true, rate: 2 })]);
  });

  it('leaves an edit alone that is waiting or was refused', async () => {
    let refuse = true;
    const draft = new Draft(settings(), async () => {
      if (refuse) throw new Error('the rate must be 1');
    });
    draft.settings.rate = 2;
    draft.touch();
    expect(draft.follow(settings({ keys: true }))).toBe(false);
    await draft.flush();
    expect(draft.problem).toBe('the rate must be 1');
    expect(draft.follow(settings({ keys: true }))).toBe(false);
    expect(draft.settings).toEqual(settings({ rate: 2 }));
    refuse = false;
    draft.touch();
    await draft.flush();
    expect(draft.follow(settings({ keys: true, rate: 2 }))).toBe(true);
  });

  it('does not take its own edit for the change of something else', async () => {
    const draft: Draft<Light> = new Draft(settings(), async ({ rate }) => {
      // Tidied up, as the core may do.
      expect(draft.follow(settings({ rate: Math.round(rate) }))).toBe(false);
    });
    draft.settings.rate = 2.1;
    draft.touch();
    await draft.flush();
    expect(draft.follow(settings({ rate: 2 }))).toBe(false);
    expect(draft.settings.rate).toBe(2.1);
  });
});
