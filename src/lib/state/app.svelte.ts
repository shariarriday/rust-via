import type { AppBackend, CheckLine, LabelStatus, Page } from '$lib/app/model';
import type { LegendsStore } from './legends.svelte';
import type { ConfirmStore } from './confirm.svelte';
import type { KeyboardController } from './keyboard-controller.svelte';
import type { ProfilesStore } from './profiles.svelte';
import type { ToastStore } from './toasts.svelte';
import { nextSize, sizeFrom, USUAL_SIZE, type ZoomKey } from '$lib/app/zoom';
import { errorMessage } from '$lib/utils/async';

/** Remembers that the user knows how the app starts and quits. */
const WELCOMED = 'rust-via.welcomed';
const SIZE = 'rust-via.size';

interface Deps {
  readonly native: AppBackend;
  readonly profiles: Pick<ProfilesStore, 'dirty' | 'done' | 'problem'>;
  readonly legends: LegendsStore;
  readonly controller: Pick<KeyboardController, 'flushPendingWrites' | 'macroMemory'>;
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
  /** The window is open. While it is not, nothing is drawn or read that is only to be looked at. */
  shown = $state(false);
  /** How large everything in the window is drawn, in percent. */
  size = $state(USUAL_SIZE);

  constructor(private readonly deps: Deps) {}

  /** Follows what the tray changes and asks. Resolves to a function that stops it. */
  async load(): Promise<() => void> {
    const { native, storage } = this.deps;
    const size = sizeFrom(storage?.getItem(SIZE));
    // First, so that nobody sees it change.
    if (size !== this.size) await this.draw(size);
    const stops = [
      await this.followWindow(),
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

  private async followWindow(): Promise<() => void> {
    const { native } = this.deps;
    let told = false;
    try {
      const stop = await native.onWindowShown((shown) => {
        told = true;
        if (!shown) this.leave();
        this.shown = shown;
      });
      const shown = await native.windowShown();
      // That may be older than what was told meanwhile.
      if (!told) this.shown = shown;
      return stop;
    } catch (error) {
      // Rather work for nobody than show nothing.
      this.shown = true;
      throw error;
    }
  }

  /** Whoever closes the window is done with what they were typing. */
  private leave(): void {
    // Some fields tell what is in them only when they are left, and this one is about to go. A
    // question stays, and has the focus when the window is back.
    const field = document.activeElement;
    if (field instanceof HTMLElement && !field.closest('dialog')) field.blur();
    void this.settle();
  }

  zoom(key: ZoomKey): void {
    void this.draw(nextSize(this.size, key));
    this.deps.storage?.setItem(SIZE, String(this.size));
  }

  private draw(size: number): Promise<void> {
    this.size = size;
    return this.attempt('Could not change the size', () => this.deps.native.zoom(size / 100));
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
    return this.deps.profiles.dirty || this.deps.controller.macroMemory.unsaved;
  }

  /** What was typed is meant. Resolves once it is saved, or cannot be. */
  private async settle(): Promise<void> {
    const { profiles, controller } = this.deps;
    await Promise.all([profiles.done(), controller.macroMemory.done()]);
  }

  /** What quitting would lose, as it could not be saved. */
  private get losses(): string[] {
    const { profiles, controller } = this.deps;
    return [
      ...(profiles.problem
        ? [`Your last changes to hotkeys and profiles could not be saved: ${profiles.problem}`]
        : []),
      ...(controller.macroMemory.loss ? [controller.macroMemory.loss] : []),
    ];
  }

  /** Saves what can be saved and quits, but asks first when that would lose edits. */
  async quit(): Promise<void> {
    const { native, controller, confirm } = this.deps;
    await this.settle();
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
    // Something may still be on its way to the keyboard.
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
