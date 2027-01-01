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

/** The worst that can come of an action somebody else has chosen. */
type Risk =
  /** It runs a command, or may do so. */
  | 'runs'
  /** Others may hear the user. */
  | 'listens'
  /** Something comes to the front that could take what is typed next for a command. */
  | 'opens'
  /** It types, which is a command in some places. */
  | 'writes'
  | 'none';

type Known = Pick<References, 'macros' | 'plugins' | 'apps'>;

function riskOfOpening(place: string, { apps }: Known): Risk {
  return WEB_PAGE.test(place) || isListed(apps?.all ?? [], place) ? 'opens' : 'runs';
}

function riskOfTurning(value: string, { plugins }: Known): Risk {
  const [what, turn] = splitTurn(value, []);
  // One that is a program of its own starts then.
  if (plugins.some(({ id, program }) => program && what === `plugin:${id}`)) return 'runs';
  return what === 'microphone' && turn !== ' off' ? 'listens' : 'none';
}

/**
 * What can come of each action. Every one has to be here, or it would come in switched on
 * with somebody else's profile before anybody has thought about it.
 */
export const RISKS: Readonly<Record<Action, Risk | ((value: string, to: Known) => Risk)>> = {
  remap: 'none',
  // What a macro does and types is looked at by itself.
  macro: 'none',
  play: 'none',
  open: riskOfOpening,
  run: 'runs',
  volume: 'none',
  // The core never makes a display black.
  brightness: 'none',
  output: 'none',
  language: 'none',
  window: 'none',
  system: 'none',
  // It pastes, also what was on the clipboard.
  text: 'writes',
  toggle: riskOfTurning,
  talk: (value) => (value === 'push' ? 'listens' : 'none'),
  profile: 'none',
  scene: 'none',
  overlay: 'none',
  nothing: 'none',
};

function risksOf(binding: Binding, to: Known): Risk[] {
  return actsOf(binding, to.macros).map(({ action, value }) => {
    // A macro may name one that is not known here.
    const risk = Object.hasOwn(RISKS, action) ? RISKS[action] : 'runs';
    return typeof risk === 'string' ? risk : risk(value, to);
  });
}

/** Whether a hotkey turns the microphone on, so that others may hear the user. */
export const listens = (binding: Binding, to: Known): boolean =>
  risksOf(binding, to).includes('listens');

/**
 * Whether a hotkey could run a command: it says so, opens what is neither an app in the list
 * nor a web page, or presses keys in what it has opened. A name that is not in the list can be
 * any program, such as `logoff`. Shortcuts open things too: Win+R, a name and Enter are a command.
 */
export function canRun(binding: Binding, to: Known): boolean {
  const risks = risksOf(binding, to);
  if (risks.includes('runs')) return true;
  const typed = keysIn(typedIn(macroText(binding, to.macros) ?? ''));
  const { presses } = typed;
  const writes = typed.writes || risks.includes('writes');
  // One press can be many keys, `{C,A,L,C,ENT}`.
  return (
    presses > 1 || (presses > 0 && writes) || (risks.includes('opens') && (presses > 0 || writes))
  );
}
