import { debounce, errorMessage } from '$lib/utils/async';

const APPLY_DELAY_MS = 300;

/** Settings while they are edited. Each change applies by itself a moment later. */
export class Draft<T extends object = object> {
  settings = $state<T>({} as T);
  /** Why the settings were refused. */
  problem = $state('');
  private applied: string;
  private readonly later = debounce(() => this.send(), APPLY_DELAY_MS);

  constructor(
    settings: T,
    private readonly apply: (settings: T) => Promise<void>,
  ) {
    this.settings = structuredClone(settings);
    this.applied = JSON.stringify(settings);
  }

  /** Call when the settings may have changed. */
  touch(): void {
    if (JSON.stringify(this.settings) !== this.applied) this.later();
  }

  /** Applies a change that is still waiting, before the editor goes away. */
  flush(): Promise<void> {
    return this.later.flush();
  }

  private async send(): Promise<void> {
    const settings = $state.snapshot(this.settings) as T;
    try {
      await this.apply(settings);
      this.applied = JSON.stringify(settings);
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }
}
