/** How often each key was pressed (src-tauri/src/typing.rs), by QMK keycode. */
export interface TypingCounts {
  readonly enabled: boolean;
  /** When counting began, in seconds since 1970. */
  readonly since: number;
  readonly presses: Readonly<Record<string, number>>;
  /** How many of them came too soon after the last to be meant. */
  readonly chatter: Readonly<Record<string, number>>;
  /** Keeps those second presses from the apps, whether or not they are counted. */
  readonly fix: boolean;
}

/** Counts key presses while the user wants it. Only the desktop app can. */
export interface TypingBackend {
  typingStats(): Promise<TypingCounts>;
  enableTypingStats(enabled: boolean): Promise<void>;
  fixDoublePresses(fix: boolean): Promise<void>;
  clearTypingStats(): Promise<void>;
}

/** One key that fires twice for one press. */
export interface Chatter {
  readonly code: number;
  readonly count: number;
  readonly presses: number;
}

/** So few may be chance. */
const FEW = 3;

export const total = ({ presses }: TypingCounts): number =>
  Object.values(presses).reduce((sum, count) => sum + count, 0);

/** How much a key is used, from 0 to 1 for the one used most. */
export function heat({ presses }: TypingCounts, code: number): number {
  const most = Math.max(...Object.values(presses), 1);
  // The space bar would leave every other key dark otherwise.
  return Math.sqrt((presses[code] ?? 0) / most);
}

/** Keys that fire twice, the worst first. */
export function chattering({ presses, chatter }: TypingCounts): Chatter[] {
  return Object.entries(chatter)
    .map(([code, count]) => ({ code: Number(code), count, presses: presses[code] ?? count }))
    .filter(({ count }) => count >= FEW)
    .sort((a, b) => b.count / b.presses - a.count / a.presses);
}
