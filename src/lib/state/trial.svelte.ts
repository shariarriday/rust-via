import type { ProfilesBackend } from '$lib/native';
import { errorMessage } from '$lib/utils/async';

/** The core lends the hotkeys for a second each time (src-tauri/src/trial.rs). */
const AGAIN_MS = 300;

/**
 * Has the hotkeys work in this window while a box has the focus. It asks for them again and
 * again, so they rest by themselves when this page is gone.
 */
export class HotkeyTrial {
  /** The core has the hotkeys work now. */
  works = $state(false);
  problem = $state('');
  /** The profile to try; null once the box has lost the focus. */
  private profile: string | null = null;
  private asking = false;
  private wake: () => void = () => undefined;

  constructor(private readonly tryHotkeys: ProfilesBackend['tryHotkeys']) {}

  start(profile: string): void {
    this.profile = profile;
    if (!this.asking) void this.ask();
  }

  stop = (): void => {
    this.profile = null;
    this.works = false;
    this.wake();
  };

  /** Asks one question at a time, so that the last one is the last for the core, too. */
  private async ask(): Promise<void> {
    this.asking = true;
    let asked: string | null;
    do {
      asked = this.profile;
      let works = false;
      let problem = '';
      try {
        works = await this.tryHotkeys(asked);
      } catch (error) {
        problem = errorMessage(error);
      }
      this.works = works && this.profile !== null;
      this.problem = problem;
      if (asked !== null && asked === this.profile) await this.pause();
    } while (asked !== null || this.profile !== null);
    this.asking = false;
  }

  /** Waits a moment, or until the box loses the focus. */
  private pause(): Promise<void> {
    return new Promise((resolve) => {
      const timer = setTimeout(resolve, AGAIN_MS);
      this.wake = () => {
        clearTimeout(timer);
        resolve();
      };
    });
  }
}
