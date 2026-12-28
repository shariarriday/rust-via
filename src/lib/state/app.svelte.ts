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
  readonly profiles: Pick<ProfilesStore, 'dirty'>;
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
    const { native, storage } = this.deps;
    const stops = [
      await native.onStartAtLogin((on) => (this.startsAtLogin = on)),
      await native.onQuitAsked(() => {
        void native.quitHeard();
        void this.quit();
      }),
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

  /** Whether quitting would lose edits. */
  get unsaved(): boolean {
    return this.deps.profiles.dirty || this.deps.controller.macroDraft !== null;
  }

  /** Quits, but asks first when that would lose edits. */
  async quit(): Promise<void> {
    const { native, controller, confirm } = this.deps;
    const sure =
      !this.unsaved ||
      (await confirm.ask({
        title: 'Quit without saving?',
        message:
          'What you changed in the tabs with a dot is not saved yet. Quitting now loses those changes.',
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
