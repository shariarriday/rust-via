import { SvelteMap } from 'svelte/reactivity';
import type { ProfilesBackend } from '$lib/native';
import type {
  Binding,
  Macro,
  Matter,
  Profile,
  ProfilesConfig,
  Rule,
  Snippet,
} from '$lib/profiles/model';

/** What the Hotkeys tab lists. */
export type Entry = Binding | Macro | Snippet | Rule;

/**
 * What keeps entries from working while they are edited. Only the core decides that: what it
 * tells of is what it leaves out, so nothing here can say otherwise.
 */
export class Matters {
  private found = $state.raw<ReadonlyMap<Entry | Profile, Matter>>(new SvelteMap());
  /** Counts questions, as a slow answer must not undo a later one. */
  private turn = 0;

  constructor(private readonly native: Pick<ProfilesBackend, 'checkProfiles'>) {}

  /** Null for one that is at work. */
  of = (entry: Entry | Profile): Matter | null => this.found.get(entry) ?? null;

  /**
   * Asks about entries as they are now. They may have moved by the time of the answer. Returns
   * whether there was one that counts.
   */
  async look(config: Omit<ProfilesConfig, 'paused'>): Promise<boolean> {
    const turn = ++this.turn;
    const { profiles, macros, snippets, rules } = config;
    const lists = {
      profiles: [...profiles],
      macros: [...macros],
      snippets: [...snippets],
      rules: [...rules],
    };
    const bindings = profiles.map((profile) => [...profile.bindings]);
    const entry = ({ list, profile = 0, at }: Matter): Entry | Profile | undefined =>
      list === 'bindings' ? bindings[profile]?.[at] : lists[list][at];
    const asked = $state.snapshot(config) as ProfilesConfig;
    // Without an answer, those from before are the best there are.
    const matters = await this.native.checkProfiles({ ...asked, paused: false }).catch(() => null);
    if (!matters || turn !== this.turn) return false;
    this.found = new SvelteMap(
      matters.flatMap((matter): [Entry | Profile, Matter][] => {
        const about = entry(matter);
        return about ? [[about, matter]] : [];
      }),
    );
    return true;
  }
}
