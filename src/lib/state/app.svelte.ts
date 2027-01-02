import type { AppBackend, CheckLine, LabelStatus, Page } from '$lib/app/model';
import type { LegendsStore } from './legends.svelte';
import type { ConfirmStore } from './confirm.svelte';
import type { KeyboardController } from './keyboard-controller.svelte';
import type { ProfilesStore } from './profiles.svelte';
import type { ToastStore } from './toasts.svelte';
import { errorMessage } from '$lib/utils/async';

/** Remembers that the user knows how the app starts and quits. */
const WELCOMED = 'rust-via.welcomed';

interface Deps {
  readonly native: AppBackend;
  readonly profiles: Pick<ProfilesStore, 'dirty' | 'done' | 'problem'>;
  readonly legends: LegendsStore;
  readonly controller: Pick<KeyboardController, 'flushPendingWrites' | 'macroDraft'>;
  readonly toasts: ToastStore;
  readonly confirm: ConfirmStore;
  readonly storage: Storage | null;
}

/** The desktop app itself: how it starts and quits, and what it says about itself. */
export class AppStore {
  version = $state('');
  startsAtLogin = $state(false);
  labels = $state.raw<LabelStatus | null>(null);
  /** Whether to tell how the app starts and quits, which happens once. */
  welcome = $state(false);

  constructor(private readonly deps: Deps) {}

  /** Follows what the tray changes and asks. Resolves to a function that stops it. */
  async load(): Promise<() => void> {
    const { native, storage, profiles } = this.deps;
    const stops = [
      await native.onStartAtLogin((on) => (this.startsAtLogin = on)),
      await native.onQuitAsked(() => {
        void native.quitHeard();
        void this.quit();
      }),
      // Whoever does that is done with what they were typing.
      await native.onWindowClosed(() => void profiles.done()),
    ];
    const about = await native.about();
    this.version = about.version;
    this.startsAtLogin = about.startsAtLogin;
    this.labels = await native.labels();
    this.welcome = !storage?.getItem(WELCOMED);
    return () => stops.forEach((stop) => stop());
  }

  /** What the keys are drawn with. */
  get legends(): LegendsStore {
    return this.deps.legends;
  }

  welcomed(): void {
    this.welcome = false;
    this.deps.storage?.setItem(WELCOMED, 'yes');
  }

  startAtLogin = (on: boolean): Promise<void> =>
    this.attempt('Could not change what starts at login', async () => {
      // It tells what came of it: see `load`.
      await this.deps.native.startAtLogin(on);
    });

  turnLabels = (on: boolean): Promise<void> =>
    this.attempt('Could not change that', async () => {
      await this.deps.native.turnLabels(on);
      this.labels = await this.deps.native.labels();
    });

  open = (page: Page): Promise<void> =>
    this.attempt('Could not open the browser', () => this.deps.native.openPage(page));

  checkEverything(again: boolean): Promise<CheckLine[]> {
    return this.deps.native.checkEverything(again);
  }

  problemReport(): Promise<string> {
    return this.deps.native.problemReport();
  }

  /** Whether `quit` has something to do first. */
  get unsaved(): boolean {
    return this.deps.profiles.dirty || this.deps.controller.macroDraft !== null;
  }

  /** What quitting would lose, as it does not save itself or could not be saved. */
  private get losses(): string[] {
    const { profiles, controller } = this.deps;
    return [
      ...(profiles.problem
        ? [`Your last changes to hotkeys and profiles could not be saved: ${profiles.problem}`]
        : []),
      ...(controller.macroDraft ? ['The Keyboard macros tab has changes you did not save.'] : []),
    ];
  }

  /** Saves what can be saved and quits, but asks first when that would lose edits. */
  async quit(): Promise<void> {
    const { native, controller, confirm, profiles } = this.deps;
    await profiles.done();
    const { losses } = this;
    const sure =
      !losses.length ||
      (await confirm.ask({
        title: 'Quit without saving?',
        message: `${losses.join(' ')} Quitting now loses that.`,
        confirmLabel: 'Quit without saving',
        danger: true,
      }));
    if (!sure) return;
    // Lighting may still be on its way to the keyboard.
    await controller.flushPendingWrites().catch(() => undefined);
    await this.attempt('Could not quit', () => native.quit());
  }

  private async attempt(problem: string, change: () => Promise<void>): Promise<void> {
    try {
      await change();
    } catch (error) {
      this.deps.toasts.push('error', `${problem}: ${errorMessage(error)}`);
    }
  }
}
