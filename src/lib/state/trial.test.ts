import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { HotkeyTrial } from './trial.svelte';

describe('HotkeyTrial', () => {
  beforeEach(() => void vi.useFakeTimers());
  afterEach(() => void vi.useRealTimers());

  it('asks again and again, and tells the core at once when it is over', async () => {
    const ask = vi.fn(async (profile: string | null) => profile !== null);
    const trial = new HotkeyTrial(ask);
    trial.start('Code');
    await vi.advanceTimersByTimeAsync(0);
    expect(trial.works).toBe(true);
    // Well within the second that each question lasts.
    await vi.advanceTimersByTimeAsync(900);
    expect(ask.mock.calls).toEqual([['Code'], ['Code'], ['Code'], ['Code']]);

    trial.stop();
    expect(trial.works).toBe(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(ask).toHaveBeenLastCalledWith(null);
    await vi.advanceTimersByTimeAsync(5000);
    expect(ask).toHaveBeenCalledTimes(5);
  });

  it('has the last word when the core is slow', async () => {
    const answers: ((works: boolean) => void)[] = [];
    const ask = vi.fn((_: string | null) => new Promise<boolean>((done) => answers.push(done)));
    const trial = new HotkeyTrial(ask);
    trial.start('Code');
    trial.stop();
    expect(ask).toHaveBeenCalledTimes(1);
    answers[0]!(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(trial.works).toBe(false);
    expect(ask.mock.calls).toEqual([['Code'], [null]]);

    // Back in the box before the core has answered.
    trial.start('Mail');
    answers[1]!(false);
    await vi.advanceTimersByTimeAsync(0);
    expect(ask).toHaveBeenLastCalledWith('Mail');
    answers[2]!(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(trial.works).toBe(true);
    trial.stop();
  });

  it('says why they do not work, and goes on asking', async () => {
    const ask = vi.fn(async () => true).mockRejectedValueOnce(new Error('"Code" is not saved yet'));
    const trial = new HotkeyTrial(ask);
    trial.start('Code');
    await vi.advanceTimersByTimeAsync(0);
    expect([trial.works, trial.problem]).toEqual([false, '"Code" is not saved yet']);
    await vi.advanceTimersByTimeAsync(300);
    expect([trial.works, trial.problem]).toEqual([true, '']);
    trial.stop();
  });
});
