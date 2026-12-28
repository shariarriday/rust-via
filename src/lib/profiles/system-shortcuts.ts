import { sameKeys } from './hotkeys';
import type { Binding } from './model';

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

/** What to know about having a key do nothing; null when there is nothing special about it. */
export function aboutNothing({ trigger, when }: Binding, windows: boolean): string | null {
  const keys = sameKeys(trigger);
  if (!keys) return 'For the Windows key, type LGUI, the left one, or RGUI, the right one.';
  const [key, kind] = /^[lr](gui|alt|ctl|sft)$/.exec(keys) ?? [];
  if (!key || when === 'double') return null;
  const itself = `a hotkey that has it act as ${key.toUpperCase()} when held`;
  if (when === 'tap') return `Its shortcuts only work with ${itself}.`;
  const kept = kind === 'gui' ? 'Win+L still locks the computer' : 'Ctrl+Alt+Del still works';
  return [
    'Shortcuts with it do not work then: apps get their other keys alone.',
    windows && kind !== 'sft' && `But ${kept}, as Windows keeps that to itself.`,
    `To keep them all, choose “Tapped” here and add ${itself}.`,
  ]
    .filter(Boolean)
    .join(' ');
}

/** Whether a hotkey on these keys cannot work. On Linux every key can be taken over. */
export const isKept = (trigger: string, windows: boolean): boolean =>
  windows && KEPT.includes(sameKeys(trigger));
