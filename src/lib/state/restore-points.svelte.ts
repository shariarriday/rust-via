import { dayOf, isDue, type Cause, type RestorePoint } from '$lib/backup/history';
import { collectSetup, showsOwnLighting, type Setup } from '$lib/backup/setup';
import { collectDesktop } from '$lib/backup/desktop';
import type { Native } from '$lib/native';
import { errorMessage, sleep } from '$lib/utils/async';
import type { ConfirmStore } from './confirm.svelte';
import type { KeyboardController } from './keyboard-controller.svelte';

/** Often, because the keyboard shows its own lighting only now and then. */
const CHECK_MS = 15_000;
/** How long to wait for that. Some desktops never tell when this window is in front. */
const PATIENCE_MS = 30 * 60_000;

/** Who has to know about resets, and may still put a copy back. */
interface Watcher {
  readonly needed: readonly number[];
  around(cause: Cause, change: () => Promise<void>): Promise<void>;
}

/** Dated copies of the whole setup, and when they are made. */
export class RestorePointsStore {
  points = $state.raw<readonly RestorePoint[]>([]);
  /** Why there is no list, or no copy of today. */
  problem = $state('');
  /** The day that was last seen to, and which keyboard was there. */
  private seenTo = '';
  /** Since when a copy waits for the user's own lighting. */
  private waiting: number | null = null;
  private turn: Promise<unknown> = Promise.resolve();

  constructor(
    private readonly places: { controller: KeyboardController; native: Native },
    private readonly ask: ConfirmStore['ask'],
    private readonly watcher: () => Watcher | null = () => null,
  ) {}

  refresh(): Promise<void> {
    return this.explain(async () => {
      this.points = await this.places.native.restorePoints();
    });
  }

  read(point: RestorePoint): Promise<unknown> {
    return this.places.native.readRestorePoint(point.id);
  }

  /**
   * Makes a change that cannot be undone, after keeping a copy of how it was. `spare` is a
   * copy that the change still needs.
   */
  before(cause: Cause, change: () => Promise<void>, spare?: number): Promise<void> {
    return this.inTurn(async () => {
      if ((await this.kept(cause, spare)) || (await this.askWithout())) {
        await (this.watcher()?.around(cause, change) ?? change());
      }
    });
  }

  /** Keeps today's copy, if it is still missing and there is something new in it. */
  daily(now = Date.now()): Promise<void> {
    return this.inTurn(() => this.explain(() => this.seeTo(now)));
  }

  /** Sees to the daily copies. Returns a function that stops it. */
  watch(): () => void {
    let stopped = false;
    const follow = async () => {
      while (!stopped) {
        await sleep(CHECK_MS);
        if (!stopped) await this.daily();
      }
    };
    void follow();
    return () => (stopped = true);
  }

  private async seeTo(now: number): Promise<void> {
    if (this.places.controller.connection.status === 'connecting') return;
    const { keyboard } = this;
    const day = `${dayOf(now)} ${keyboard}`;
    if (this.seenTo === day) return;
    // The user's lighting shows again when this window is in front.
    const own = keyboard === null || (await showsOwnLighting(this.places));
    if (!own && now - (this.waiting ??= now) < PATIENCE_MS) return;
    this.points = await this.places.native.restorePoints();
    if (isDue(this.points, now, keyboard)) await this.keep('daily', await this.collect());
    this.seenTo = day;
    this.waiting = null;
  }

  private async kept(cause: Cause, spare?: number): Promise<boolean> {
    // Nothing on the demo's keyboard is worth keeping.
    if (this.places.controller.isDemo && cause !== 'restore') return true;
    try {
      await this.keep(cause, await this.collect(), spare);
      return true;
    } catch (error) {
      this.problem = errorMessage(error);
      return false;
    }
  }

  private askWithout(): Promise<boolean> {
    return this.ask({
      title: 'Go on without a restore point?',
      message: `No copy of your setup could be kept, so there is no way back: ${this.problem}`,
      confirmLabel: 'Go on',
      danger: true,
    });
  }

  private async keep(cause: Cause, setup: Setup, spare?: number): Promise<void> {
    const needed = this.watcher()?.needed ?? [];
    await this.places.native.keepRestorePoint(cause, setup, spare ? [spare, ...needed] : needed);
    this.points = await this.places.native.restorePoints();
  }

  /** The user's keyboard, if it is there. The demo's is nobody's. */
  private get keyboard(): string | null {
    const { ready, isDemo, definition } = this.places.controller;
    return ready && !isDemo && definition ? definition.name : null;
  }

  private async collect(): Promise<Setup> {
    if (this.keyboard === null) return { desktop: await collectDesktop(this.places.native) };
    const { app, ...setup } = await collectSetup(this.places);
    // Its time would make every copy a new one. The copy has its own.
    return { ...setup, app: app && { ...app, exportedAt: undefined } };
  }

  /** Tells the user what went wrong, until it works again. */
  private async explain(task: () => Promise<void>): Promise<void> {
    try {
      await task();
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }

  /** One after the other: a copy made during a change would be half old and half new. */
  private inTurn(task: () => Promise<void>): Promise<void> {
    const result = this.turn.then(task);
    this.turn = result.catch(() => undefined);
    return result;
  }
}
