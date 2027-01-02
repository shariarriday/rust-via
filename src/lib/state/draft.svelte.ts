import { tick } from 'svelte';
import { debounce, errorMessage } from '$lib/utils/async';

const APPLY_DELAY_MS = 300;

/** Settings while they are edited. Each change applies by itself a moment later. */
export class Draft<T extends object = object> {
  settings = $state<T>({} as T);
  /** Why the settings were refused. */
  problem = $state('');
  private applied: string;
  /** What was said last of what applies. */
  private told: string;
  private sending = false;
  private sent = Promise.resolve();
  private readonly later = debounce(() => (this.sent = this.send()), APPLY_DELAY_MS);

  constructor(
    settings: T,
    private readonly apply: (settings: T) => Promise<void>,
  ) {
    this.settings = structuredClone(settings);
    this.applied = JSON.stringify(settings);
    this.told = this.applied;
  }

  /** Call when the settings may have changed. */
  touch(): void {
    if (JSON.stringify(this.settings) !== this.applied) this.later();
    // What was refused is no longer there.
    else this.problem = '';
  }

  /**
   * Takes in the settings that apply when something else changed them, such as a hotkey, unless
   * an edit is waiting. Returns whether it did.
   */
  follow(settings: T): boolean {
    const told = JSON.stringify(settings);
    if (told === this.told) return false;
    if (!this.sending && JSON.stringify(this.settings) !== this.applied) return false;
    this.told = told;
    // What comes back of an edit, which may look a little different.
    if (this.sending) return false;
    this.settings = structuredClone(settings);
    this.applied = told;
    return true;
  }

  /** Applies a change that is still waiting or on its way, before the editor goes away. */
  flush(): Promise<void> {
    return this.later.pending ? this.later.flush() : this.sent;
  }

  private async send(): Promise<void> {
    const settings = $state.snapshot(this.settings) as T;
    this.sending = true;
    try {
      await this.apply(settings);
      // So that `follow` has heard of it.
      await tick();
      this.applied = JSON.stringify(settings);
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    } finally {
      this.sending = false;
    }
  }
}
