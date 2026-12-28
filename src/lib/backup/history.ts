/** Why a copy of the setup was made (src-tauri/src/history.rs). */
export type Cause = 'daily' | 'keymap-reset' | 'factory-reset' | 'restore';

/** A dated copy of the whole setup, to go back to after a mistake. */
export interface RestorePoint {
  /** When it was made, in milliseconds since 1970. Tells copies apart, too. */
  readonly id: number;
  readonly cause: Cause;
  /** The keyboard in it; null when it holds only what is on this computer. */
  readonly keyboard: string | null;
}

/** Keeps copies of the setup. Only the desktop app can. */
export interface HistoryBackend {
  /**
   * Keeps a copy, unless nothing changed since the last one. The oldest ones go, but not
   * those to `spare`, which are about to be restored, or may be.
   */
  keepRestorePoint(cause: Cause, setup: object, spare: readonly number[]): Promise<void>;
  /** The latest first. */
  restorePoints(): Promise<RestorePoint[]>;
  /** What a copy holds: the same as a backup file. */
  readRestorePoint(id: number): Promise<unknown>;
}

export const CAUSES: Readonly<Record<Cause, string>> = {
  daily: 'Daily copy',
  'keymap-reset': 'Before the keymap was reset',
  'factory-reset': 'Before the factory reset',
  restore: 'Before a backup was restored',
};

export const madeAt = ({ id }: RestorePoint): string =>
  new Date(id).toLocaleString(undefined, { dateStyle: 'long', timeStyle: 'short' });

/** The day of a time in milliseconds, where the user is. */
export const dayOf = (time: number): string => new Date(time).toDateString();

/** Whether today still needs its copy: one with this `keyboard` in it, if there is one. */
export function isDue(
  points: readonly RestorePoint[],
  now: number,
  keyboard: string | null,
): boolean {
  return !points.some(
    (point) =>
      point.cause === 'daily' &&
      dayOf(point.id) === dayOf(now) &&
      (point.keyboard === keyboard || keyboard === null),
  );
}
