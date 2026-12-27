import { sameKeys } from './hotkeys';

/* What shortcuts do that most people use, whatever app is in front. */

const byKeys = (all: Readonly<Record<string, string>>) =>
  new Map(Object.entries(all).map(([trigger, does]) => [sameKeys(trigger), does]));

const USUAL = byKeys({
  'Ctrl+A': 'selects everything',
  'Ctrl+C': 'copies',
  'Ctrl+F': 'finds something',
  'Ctrl+N': 'opens a new window',
  'Ctrl+P': 'prints',
  'Ctrl+S': 'saves',
  'Ctrl+T': 'opens a new tab',
  'Ctrl+V': 'pastes',
  'Ctrl+W': 'closes a tab',
  'Ctrl+X': 'cuts',
  'Ctrl+Y': 'does something again',
  'Ctrl+Z': 'undoes something',
  'Alt+F4': 'closes the window',
  'Alt+TAB': 'switches windows',
  'Win+D': 'shows the desktop',
  'Win+L': 'locks the computer',
});

const ON_WINDOWS = byKeys({
  'Ctrl+Shift+ESC': 'opens the Task Manager',
  'Win+E': 'opens the Explorer',
  'Win+I': 'opens the settings',
  'Win+R': 'runs something',
  'Win+S': 'searches',
  'Win+Shift+S': 'takes a screenshot',
  'Win+TAB': 'shows all windows',
  'Win+V': 'shows the clipboard history',
});

/** Windows acts on these itself, whatever a program makes of them. */
const KEPT = ['Win+L', 'Ctrl+Alt+DEL'].map(sameKeys);

/** What a shortcut usually does, such as `copies`; null for one that few would miss. */
export const usualUse = (trigger: string, windows: boolean): string | null =>
  USUAL.get(sameKeys(trigger)) ?? (windows ? ON_WINDOWS.get(sameKeys(trigger)) : null) ?? null;

/** Whether a hotkey on these keys cannot work. On Linux every key can be taken over. */
export const isKept = (trigger: string, windows: boolean): boolean =>
  windows && KEPT.includes(sameKeys(trigger));
