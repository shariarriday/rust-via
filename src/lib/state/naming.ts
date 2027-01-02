import { callersOf, type Texts } from '$lib/profiles/rename';
import type { Macro, Profile } from '$lib/profiles/model';

/** Says that a name is taken, and what the one that wanted it is called now. */
export const tellTaken = (what: string, name: string, former: string) =>
  `There is a ${what} called “${name}” already, so this one ${former ? `is “${former}” again` : 'has no name again'}.`;

/**
 * A name while it is typed, letter by letter. What called it at first follows, and comes back
 * when it cannot stay: hotkeys find a macro or a profile by its name, and would get another one.
 */
export class Naming {
  private now: {
    readonly one: Profile | Macro;
    readonly what: 'profile' | 'macro';
    readonly former: string;
    readonly follow: (to: string) => void;
  } | null = null;

  constructor(private readonly texts: Texts) {}

  private all(what: 'profile' | 'macro'): readonly (Profile | Macro)[] {
    return what === 'macro' ? this.texts.macros : this.texts.profiles;
  }

  rename(one: Profile | Macro, what: 'profile' | 'macro', name: string): void {
    if (this.now?.one !== one) {
      const { name: former } = one;
      const names = this.all(what).map((other) => other.name);
      // Nobody can tell which of two was meant, nor what calls something without a name.
      const isKnown = former.trim() && names.filter((other) => other === former).length === 1;
      const calls = what === 'macro' ? 'play' : what;
      const follow = isKnown ? callersOf(this.texts, calls, names, former) : () => undefined;
      this.now = { one, what, former, follow };
    }
    this.now.follow(name);
    one.name = name;
  }

  /** The name so far, if another one has it. On the way to a longer one it may. */
  get taken(): string | null {
    if (!this.now) return null;
    const { one, what, former } = this.now;
    const name = one.name.trim();
    if (!name || one.name === former) return null;
    const isTaken = this.all(what).some((other) => other !== one && other.name.trim() === name);
    return isTaken ? name : null;
  }

  /** The name is meant now. One that is taken gives way to the former; returns why. */
  settle(): string | null {
    const { now, taken } = this;
    this.now = null;
    if (!now || !taken) return null;
    now.follow(now.former);
    now.one.name = now.former;
    return tellTaken(now.what, taken, now.former);
  }

  /** For when everything changes at once. */
  forget(): void {
    this.now = null;
  }
}
