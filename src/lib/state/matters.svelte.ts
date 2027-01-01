import { SvelteMap } from 'svelte/reactivity';
import type { ProfilesBackend } from '$lib/native';
import type { Binding, Macro, Matter, ProfilesConfig, Rule, Snippet } from '$lib/profiles/model';

/** What the Hotkeys tab lists. */
export type Entry = Binding | Macro | Snippet | Rule;

/**
 * What is the matter with entries while they are edited. Only the core decides that: what it
 * takes for unfinished is what it leaves out, so nothing here can say otherwise.
 */
export class Matters {
  private found = $state.raw<ReadonlyMap<Entry, Matter>>(new SvelteMap());
  /** Counts questions, as a slow answer must not undo a later one. */
  private turn = 0;

  constructor(private readonly native: Pick<ProfilesBackend, 'checkProfiles'>) {}

  of = (entry: Entry): Matter | null => this.found.get(entry) ?? null;

  isUnfinished = (entry: Entry): boolean => this.of(entry)?.unfinished ?? false;

  /** What an entry lacks; null for one that is finished, or wrong. */
  lacks = (entry: Entry): string | null => {
    const matter = this.of(entry);
    return matter?.unfinished ? matter.text : null;
  };

  /** Asks about entries as they are now. They may have moved by the time of the answer. */
  async look(config: Omit<ProfilesConfig, 'paused'>): Promise<void> {
    const turn = ++this.turn;
    const { macros, snippets, rules } = config;
    const lists = { macros: [...macros], snippets: [...snippets], rules: [...rules] };
    const bindings = config.profiles.map((profile) => [...profile.bindings]);
    const entry = ({ list, profile = 0, at }: Matter): Entry | undefined =>
      list === 'bindings' ? bindings[profile]?.[at] : lists[list][at];
    const asked = $state.snapshot(config) as ProfilesConfig;
    // Without an answer, those from before are the best there are.
    const matters = await this.native.checkProfiles({ ...asked, paused: false }).catch(() => null);
    if (!matters || turn !== this.turn) return;
    this.found = new SvelteMap(
      matters.flatMap((matter): [Entry, Matter][] => {
        const about = entry(matter);
        return about ? [[about, matter]] : [];
      }),
    );
  }
}
