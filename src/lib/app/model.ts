import type { Legends } from '$lib/keycodes/legends';

/*
 * The desktop app itself: how it starts and quits, and what it says about itself
 * (src-tauri/src/commands.rs, label.rs and report.rs).
 */

export interface About {
  readonly version: string;
  readonly startsAtLogin: boolean;
}

/** Whether a label on the screen says for a moment what a hotkey did. */
export interface LabelStatus {
  readonly on: boolean;
  /** The desktop may give the label's window the keys. */
  readonly takesFocus: boolean;
}

/** Pages the core can open in the browser: where VIA keeps the definitions it knows. */
export type Page = 'definitions';

export interface AppBackend {
  about(): Promise<About>;
  startAtLogin(on: boolean): Promise<void>;
  /** Called whenever that changes, such as in the tray. */
  onStartAtLogin(listener: (on: boolean) => void): Promise<() => void>;
  labels(): Promise<LabelStatus>;
  turnLabels(on: boolean): Promise<void>;
  /** What the keys write with the layout in use; null where the system does not tell. */
  keyLegends(): Promise<Legends | null>;
  /** Plain text to pass on when something is wrong, without anything private. */
  problemReport(): Promise<string>;
  openPage(page: Page): Promise<void>;
  /** Tells whether there are edits to lose, so that Quit in the tray asks first. */
  noteUnsaved(unsaved: boolean): Promise<void>;
  /** Quit was chosen in the tray, and there are edits to lose. */
  onQuitAsked(listener: () => void): Promise<() => void>;
  /** Says that the user is being asked now. */
  quitHeard(): Promise<void>;
  /** Quits, whatever is not saved. */
  quit(): Promise<void>;
}
