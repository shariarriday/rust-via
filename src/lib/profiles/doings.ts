import { actsIn, typedIn } from '$lib/macros/routine';
import { describeBinding, splitTurn, type References } from './actions';
import { isListed } from './apps';
import type { Action, Binding, Macro } from './model';

/*
 * What a hotkey does to the computer, for somebody who has not made it and has to agree.
 * It takes rather more than less for something that could run a command.
 */

type Asked = Pick<Binding, 'action' | 'value'>;

/** Something a hotkey does, such as `Runs` and the command. */
export interface Doing {
  readonly verb: 'Runs' | 'Opens' | 'Types' | '';
  readonly what: string;
}

/** The text of the macro a hotkey plays; null when it plays none. */
function macroText({ action, value }: Asked, macros: readonly Macro[]): string | null {
  if (action === 'macro') return value;
  if (action !== 'play') return null;
  return macros.find(({ name }) => name === value)?.text ?? '';
}

/**
 * What a hotkey does besides typing: its own action, or those in the macro it plays. The
 * desktop app does not count blanks around a value either.
 */
export function actsOf(asked: Asked, macros: readonly Macro[]): Asked[] {
  const text = macroText(asked, macros);
  const acts = text === null ? [asked] : actsIn(text);
  return acts.map(({ action, value }) => ({ action: action as Action, value: value.trim() }));
}

/** Names everything in full: nothing is shortened, as the rest could matter. */
export function doingsOf(binding: Binding, to: References): Doing[] {
  const doings = actsOf(binding, to.macros).map(({ action, value }): Doing => {
    if (action === 'run') return { verb: 'Runs', what: value };
    if (action === 'open') return { verb: 'Opens', what: value };
    if (action === 'nothing') return { verb: '', what: 'Does nothing, and no app gets the key' };
    const what = describeBinding({ ...binding, action, value }, to);
    return { verb: '', what: action === 'remap' ? `Acts as ${what}` : what };
  });
  const typed = typedIn(macroText(binding, to.macros) ?? '');
  if (typed.replace(/\{\s*\d+\s*\}/g, '')) doings.push({ verb: 'Types', what: typed });
  return doings.length ? doings : [{ verb: '', what: 'Nothing' }];
}

/** One whose address has other letters than these can be another page than it seems. */
const WEB_PAGE = /^https?:\/\/[\x21-\x7e]+$/i;
const TOKEN = /\\[\\{]|\{([^{}]*)\}/g;
const WAIT = /^\d+$/;
/** What only writes, or moves the cursor. */
const WRITES =
  /^((KC_)?(ENT|ENTER|TAB|SPC|SPACE|BSPC|BACKSPACE|DEL|DELETE|LEFT|RGHT|RIGHT|UP|DOWN|HOME|END)|date|time|year|month|day|clipboard)$/i;

/** Tells keys that only write from others, such as Win or Ctrl+Esc. */
function keysIn(typed: string): { presses: number; writes: boolean } {
  let presses = 0;
  const written = typed.replace(TOKEN, (token, body?: string) => {
    const name = body?.trim();
    if (name === undefined || WRITES.test(name)) return token;
    if (!WAIT.test(name)) presses += 1;
    return '';
  });
  return { presses, writes: written !== '' };
}

/** Whether it turns on a plugin that is a program of its own, which starts then. */
const startsPlugin = ({ action, value }: Asked, { plugins }: Pick<References, 'plugins'>) =>
  action === 'toggle' &&
  plugins.some(({ id, program }) => program && splitTurn(value, [])[0] === `plugin:${id}`);

/** Whether a hotkey turns the microphone on, so that others may hear the user. */
export function listens(binding: Binding, { macros }: Pick<References, 'macros'>): boolean {
  return actsOf(binding, macros).some(
    ({ action, value }) =>
      (action === 'talk' && value === 'push') ||
      (action === 'toggle' && ['microphone', 'microphone on'].includes(value)),
  );
}

/**
 * Whether a hotkey could run a command: it says so, opens what is neither an app in the list
 * nor a web page, or presses keys in what it has opened. A name that is not in the list can be
 * any program, such as `logoff`. Shortcuts open things too: Win+R, a name and Enter are a command.
 */
export function canRun(
  binding: Binding,
  to: Pick<References, 'macros' | 'plugins' | 'apps'>,
): boolean {
  const { macros } = to;
  const isKnown = (place: string) => WEB_PAGE.test(place) || isListed(to.apps?.all ?? [], place);
  const acts = actsOf(binding, macros);
  const opened = acts.filter(({ action }) => action === 'open');
  if (acts.some((act) => act.action === 'run' || startsPlugin(act, to))) return true;
  if (opened.some(({ value }) => !isKnown(value))) return true;
  const typed = keysIn(typedIn(macroText(binding, macros) ?? ''));
  const { presses } = typed;
  // Changing text pastes it, or what was on the clipboard.
  const writes = typed.writes || acts.some(({ action }) => action === 'text');
  // One press can be many keys, `{C,A,L,C,ENT}`.
  return presses > 1 || (presses > 0 && writes) || (opened.length > 0 && (presses > 0 || writes));
}
