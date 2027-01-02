import type { Legends } from '$lib/keycodes/legends';
import type { KeyboardRefusal, NativeKeyboardInfo } from '$lib/native';

/*
 * The desktop app itself: how it starts and quits, and what it says about itself
 * (src-tauri/src/commands.rs, label.rs, check.rs and report.rs).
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

/** Whether a part of the app works here. */
export type CheckState = 'works' | 'fails' | 'unchecked' | 'unused' | 'checking';

export interface CheckLine {
  /** The part, such as `Clipboard`. */
  readonly name: string;
  readonly state: CheckState;
  /** What was found, and what to do about it. */
  readonly text: string;
  /** What the longer help is about: a keyboard that cannot be opened, or one that needs a rule. */
  readonly help: { readonly access?: KeyboardRefusal; readonly rule?: NativeKeyboardInfo } | null;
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
  /**
   * How each part of the app does, as far as that is known by now. `again` looks at all of them
   * anew.
   */
  checkEverything(again: boolean): Promise<CheckLine[]>;
  /** Plain text to pass on when something is wrong, without anything private. */
  problemReport(): Promise<string>;
  openPage(page: Page): Promise<void>;
  /** Tells whether there are edits to lose, so that Quit in the tray leaves it to the window. */
  noteUnsaved(unsaved: boolean): Promise<void>;
  /** Quit was chosen in the tray, and there are edits to save, or to ask about. */
  onQuitAsked(listener: () => void): Promise<() => void>;
  /** Says that the window sees to that now. */
  quitHeard(): Promise<void>;
  /** Quits, whatever is not saved. */
  quit(): Promise<void>;
  /** Whether the window is open. While it is not, the app goes on in the tray. */
  windowShown(): Promise<boolean>;
  onWindowShown(listener: (shown: boolean) => void): Promise<() => void>;
  /** Draws everything in the window larger or smaller: with 2, twice as large. */
  zoom(factor: number): Promise<void>;
}
