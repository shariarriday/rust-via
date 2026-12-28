import { appId } from './model';

/** An app of this computer, as the desktop app lists them (src-tauri/src/platform/apps.rs). */
export interface InstalledApp {
  /** What the user knows it by, such as `Word`. The action `open` takes it. */
  readonly name: string;
  /** Its program, such as `WINWORD.EXE`, which tells its windows; null where that is unknown. */
  readonly program: string | null;
  /** Whether its key can go through its windows, which not every desktop lets it. */
  readonly switches: boolean;
}

/** What a field for an app takes: its name, to open it, or its program, to tell its windows. */
export type Fills = 'name' | 'program';

/** The apps there are, read when somebody is about to choose one. */
export interface AppList {
  readonly all: readonly InstalledApp[];
  /** Done once they are there, also when somebody else has asked for them. */
  refresh(): Promise<void>;
}

/** An app to choose from a list. */
export interface Suggestion {
  /** What it fills in. */
  readonly value: string;
  readonly name: string;
  readonly hint: string;
}

/** Without accents and capitals. */
const plain = (text: string) => text.trim().normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();

/**
 * The apps that fit what was typed, those that begin with it first. They fill in their name
 * or their program, and then programs seen lately go before the others.
 */
export function suggestApps(
  apps: readonly InstalledApp[],
  typed: string,
  fills: Fills,
  recent: readonly string[] = [],
): Suggestion[] {
  const known = (program: string) =>
    apps.find((app) => app.program && appId(app.program) === appId(program));
  const seen = recent.map((program) => {
    const name = known(program)?.name;
    return { value: program, name: name ?? program, hint: name ? program : '' };
  });
  const others = apps.flatMap((app) => {
    const value = app[fills];
    const isSeen = seen.some(({ name }) => name === app.name);
    return value && !isSeen ? [{ value, name: app.name, hint: app.program ?? '' }] : [];
  });

  const wanted = plain(typed);
  const rank = ({ name, hint }: Suggestion) => {
    if (plain(name).startsWith(wanted)) return 0;
    if (plain(name).includes(` ${wanted}`)) return 1;
    return plain(name).includes(wanted) || plain(hint).includes(wanted) ? 2 : 3;
  };
  const all = [...seen, ...others];
  return [0, 1, 2].flatMap((place) => all.filter((one) => rank(one) === place));
}

/** The program that was meant: somebody who types `Word` does not know what its file is called. */
export function programOf(apps: readonly InstalledApp[], typed: string): string {
  const isProgram = apps.some(({ program }) => program && appId(program) === appId(typed));
  const named = apps.find(({ name }) => plain(name) === plain(typed));
  return (!isProgram && named?.program) || typed;
}

/** The app that opens under this name. The desktop app is as strict about accents. */
const opened = (apps: readonly InstalledApp[], wanted: string) =>
  apps.find(({ name }) => name.toLowerCase() === wanted.trim().toLowerCase());

/** Whether this opens an app of the list, by its name or its program. */
export const isListed = (apps: readonly InstalledApp[], wanted: string): boolean =>
  opened(apps, wanted) !== undefined ||
  apps.some(({ program }) => program !== null && appId(program) === appId(wanted));

/**
 * Whether a key that opens this goes on to the next window when it is pressed again. For what
 * is not in the list it depends on the desktop only, which lets it for all apps or for none.
 */
export function goesOn(apps: readonly InstalledApp[], wanted: string): boolean {
  if (wanted.includes('://')) return false;
  return opened(apps, wanted)?.switches ?? apps.some(({ switches }) => switches);
}
