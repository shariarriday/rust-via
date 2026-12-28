import type { ProfilesBackend } from '$lib/native';
import type { References } from '$lib/profiles/actions';
import type { Here } from '$lib/profiles/adopt';
import { programOf } from '$lib/profiles/apps';
import { sameKeys } from '$lib/profiles/hotkeys';
import { renameEverywhere } from '$lib/profiles/rename';
import { newRule } from '$lib/profiles/rules';
import type { SharedProfile } from '$lib/profiles/share';
import {
  appId,
  DEFAULT_SCREEN,
  sameWindows,
  wordsId,
  type Binding,
  type DisplayInfo,
  type Macro,
  type Profile,
  type ProfilesStatus,
  type Rule,
  type Scene,
  type ScreenSettings,
  type Setting,
  type Snippet,
} from '$lib/profiles/model';
import { errorMessage } from '$lib/utils/async';
import { InstalledApps } from './apps.svelte';

const sameHotkey = (a: Binding, b: Binding) =>
  a.when === b.when && sameKeys(a.trigger) === sameKeys(b.trigger);

/** What a save hands to the engine, besides pausing and the scenes. */
interface Edited {
  profiles: Profile[];
  macros: Macro[];
  snippets: Snippet[];
  rules: Rule[];
  screen: ScreenSettings;
  tapTime: number;
}

/** The profile for every app; a new one when there is none. */
function general(profiles: Profile[]): Profile {
  const found = profiles.find(({ apps }) => apps.length === 0);
  if (found) return found;
  const name = profiles.some((profile) => profile.name === 'Default') ? 'Every app' : 'Default';
  profiles.push({
    name,
    apps: [],
    titleWords: [],
    onlyOwnHotkeys: false,
    bindings: [],
    lighting: [],
    matchScreen: false,
    hotkeyLight: null,
  });
  return profiles.at(-1)!;
}

/** Per-app profiles being edited, and what the background engine is doing. */
export class ProfilesStore {
  /** The profiles being edited; `save` hands them to the engine. */
  profiles = $state<Profile[]>([]);
  /** Macros that hotkeys can play. */
  macros = $state<Macro[]>([]);
  /** Text shortcuts. */
  snippets = $state<Snippet[]>([]);
  /** Automations. */
  rules = $state<Rule[]>([]);
  /** Lighting scenes. They are saved by themselves, at once. */
  scenes = $state.raw<readonly Scene[]>([]);
  /** The names of devices that play sound. */
  outputs = $state.raw<readonly string[]>([]);
  /** What the computer's keyboard layouts are called. */
  layouts = $state.raw<readonly string[]>([]);
  /** How profiles that match the screen follow it. */
  screen = $state<ScreenSettings>(structuredClone(DEFAULT_SCREEN));
  tapTime = $state(200);
  status = $state<ProfilesStatus | null>(null);
  /** Displays the keyboard's colour can follow, and why they could not be listed. */
  displays = $state<DisplayInfo[]>([]);
  displaysProblem = $state<string | null>(null);
  selected = $state(0);
  loaded = $state(false);
  private saved = $state('');

  readonly dirty = $derived(this.loaded && JSON.stringify(this.edited()) !== this.saved);
  /** Which tabs show something that is not saved. */
  readonly unsaved = $derived.by(() => {
    if (!this.dirty) return { hotkeys: false, profiles: false };
    const [now, saved] = [this.edited(), JSON.parse(this.saved) as Edited];
    const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);
    const listed = ({ profiles, macros, snippets, rules, tapTime }: Edited) => [
      profiles.flatMap(({ bindings }) => bindings),
      [macros, snippets, rules, tapTime],
    ];
    const others = ({ profiles, screen }: Edited) => [
      profiles.map((profile) => ({ ...profile, bindings: [] })),
      screen,
    ];
    return {
      hotkeys: !same(listed(now), listed(saved)),
      profiles: !same(others(now), others(saved)),
    };
  });
  readonly current = $derived(this.profiles[this.selected] ?? null);
  readonly apps: InstalledApps;
  /** The profiles that are at work, without the edits. */
  readonly savedProfiles = $derived.by(() =>
    this.saved ? (JSON.parse(this.saved) as Edited).profiles : [],
  );

  constructor(private readonly native: ProfilesBackend) {
    this.apps = new InstalledApps(native);
  }

  /** Loads the profiles and follows the engine's status. Resolves to a stop function. */
  async load(): Promise<() => void> {
    const stop = await this.native.onProfilesStatus((status) => (this.status = status));
    this.status = await this.native.profilesStatus();
    await this.reload();
    return stop;
  }

  /** Takes the saved profiles, and forgets edits. */
  async reload(): Promise<void> {
    const config = await this.native.getProfiles();
    const { profiles, macros, snippets, rules, scenes, screen, tapTime } = config;
    this.reset({ profiles, macros, snippets, rules, screen, tapTime });
    this.scenes = scenes;
    this.loaded = true;
  }

  /** Lists the displays again, as they may have changed. */
  async loadDisplays(): Promise<void> {
    try {
      this.displays = await this.native.screenDisplays();
      this.displaysProblem = null;
    } catch (error) {
      this.displays = [];
      this.displaysProblem = errorMessage(error);
    }
  }

  /**
   * Lists what the computer has for hotkeys to choose from again: devices that play sound,
   * and keyboard layouts. They can do without the lists.
   */
  async loadComputer(): Promise<void> {
    const [outputs, layouts] = await Promise.all([
      this.native.soundOutputs().catch(() => []),
      this.native.keyboardLayouts().catch(() => []),
    ]);
    this.outputs = outputs.map(({ name }) => name);
    this.layouts = layouts;
  }

  /** What hotkeys can refer to. */
  references(plugins: References['plugins']): References {
    const { macros, profiles, scenes, outputs, layouts, apps } = this;
    return { macros, profiles, scenes, outputs, layouts, plugins, apps };
  }

  /** Saves the edited profiles. @throws the engine's explanation when one is invalid. */
  async save(): Promise<void> {
    const edited = $state.snapshot(this.edited()) as Edited;
    await this.send(edited, this.scenes);
    this.saved = JSON.stringify(edited);
    // Whoever saves has seen what happened to the profiles before.
    if (this.status?.notice) await this.dismissNotice();
  }

  /** Saves lighting under a name, in the place of a scene that has it already. */
  async saveScene(name: string, lighting: Setting[]): Promise<void> {
    const scene = { name, lighting };
    const known = this.scenes.some((other) => other.name === name);
    const scenes = known
      ? this.scenes.map((other) => (other.name === name ? scene : other))
      : [...this.scenes, scene];
    await this.saveScenes(scenes);
  }

  /** The user has read what happened to the profiles. */
  dismissNotice(): Promise<void> {
    return this.native.dismissProfilesNotice();
  }

  /** Renames a scene and what calls it. */
  async renameScene(scene: Scene, name: string): Promise<void> {
    const names = this.scenes.map((other) => other.name);
    const scenes = this.scenes.map((other) => (other === scene ? { ...other, name } : other));
    await this.saveScenes(scenes, (edited) =>
      renameEverywhere(edited, 'scene', names, scene.name, name),
    );
  }

  removeScene(scene: Scene): Promise<void> {
    return this.saveScenes(this.scenes.filter((other) => other !== scene));
  }

  /**
   * Saves a hotkey for every app at once, in the place of one with the same keys, and
   * leaves unsaved edits as they are. @throws the engine's explanation when it is invalid.
   */
  saveHotkey(hotkey: Binding): Promise<void> {
    return this.saveScenes(this.scenes, ({ profiles }) => {
      const { bindings } = general(profiles);
      const at = bindings.findIndex((other) => sameHotkey(other, hotkey));
      bindings.splice(at < 0 ? bindings.length : at, 1, { ...hotkey });
    });
  }

  /** Takes a hotkey for every app away again, also at once. */
  removeHotkey(hotkey: Binding): Promise<void> {
    return this.saveScenes(this.scenes, ({ profiles }) => {
      const profile = general(profiles);
      profile.bindings = profile.bindings.filter((other) => !sameHotkey(other, hotkey));
    });
  }

  /**
   * Adds somebody's profile at once, and leaves unsaved edits as they are. Its apps no
   * longer belong to others for the same windows. @throws the engine's explanation when it is invalid.
   */
  async addShared({ profile, macros, scenes }: SharedProfile): Promise<void> {
    const ids = profile.apps.map(appId);
    await this.saveScenes([...this.scenes, ...scenes], (edited) => {
      const rivals = edited.profiles.filter(({ titleWords }) =>
        sameWindows(titleWords, profile.titleWords),
      );
      for (const other of rivals)
        other.apps = other.apps.filter((app) => !ids.includes(appId(app)));
      edited.profiles.push(structuredClone(profile));
      edited.macros.push(...structuredClone([...macros]));
    });
    this.selected = this.profiles.length - 1;
  }

  /** Everything as edited and as saved: neither's names and apps are free for others. */
  get known(): Here {
    const saved = this.saved ? (JSON.parse(this.saved) as Edited) : null;
    return {
      profiles: [...this.profiles, ...(saved?.profiles ?? [])],
      macros: [...this.macros, ...(saved?.macros ?? [])],
      scenes: this.scenes,
    };
  }

  /** The keys of every hotkey, as edited and as saved: neither is free for another. */
  get triggers(): string[] {
    const all = [...this.savedProfiles, ...this.profiles];
    return all.flatMap(({ bindings }) => bindings.map((binding) => binding.trigger));
  }

  /** Goes back to the lighting of the profile. */
  endScene(): Promise<void> {
    return this.native.endScene();
  }

  /** Saves scenes at once, and leaves unsaved edits of everything else as they are. */
  private async saveScenes(
    scenes: readonly Scene[],
    adapt: (edited: Edited) => void = () => undefined,
  ): Promise<void> {
    const saved = JSON.parse(this.saved) as Edited;
    adapt(saved);
    await this.send(saved, scenes);
    adapt(this);
    this.scenes = scenes;
    this.saved = JSON.stringify(saved);
  }

  private send(edited: Edited, scenes: readonly Scene[]): Promise<void> {
    const paused = this.status?.paused ?? false;
    return this.native.saveProfiles({ paused, ...edited, scenes: [...scenes] });
  }

  async setPaused(paused: boolean): Promise<void> {
    await this.native.pauseProfiles(paused);
    if (this.status) this.status.paused = paused;
  }

  /** See `HotkeyTrial`, which asks again and again. */
  tryHotkeys(profile: string | null): Promise<boolean> {
    return this.native.tryHotkeys(profile);
  }

  /** Stays with a profile, whatever app is in front; null follows apps again. */
  stayWith(name: string | null): Promise<void> {
    return this.native.stayWithProfile(name);
  }

  revert(): void {
    this.reset(JSON.parse(this.saved) as Edited);
  }

  /** Adds a profile, for an app when given, and selects it. */
  addProfile(app?: string): void {
    const name = app ? app.replace(/\.exe$/i, '') : 'New profile';
    const profile = {
      name,
      apps: app ? [app] : [],
      titleWords: [],
      onlyOwnHotkeys: false,
      bindings: [],
      lighting: [],
      matchScreen: false,
      hotkeyLight: null,
    };
    this.profiles.push(profile);
    this.selected = this.profiles.length - 1;
  }

  removeProfile(index: number): void {
    this.profiles.splice(index, 1);
    this.selected = Math.min(this.selected, Math.max(this.profiles.length - 1, 0));
  }

  /** Renames a profile and what calls it. */
  renameProfile(profile: Profile, name: string): void {
    const names = this.profiles.map((other) => other.name);
    if (names.filter((other) => other === profile.name).length === 1) {
      renameEverywhere(this, 'profile', names, profile.name, name);
    }
    profile.name = name;
  }

  /** Adds an app to the selected profile, by its program once the list of apps is there. */
  addApp(app: string): void {
    const name = app.trim();
    const apps = this.current?.apps;
    if (!name || !apps || apps.includes(name)) return;
    apps.push(name);
    void this.apps.refresh().then(() => {
      const program = programOf(this.apps.all, name);
      const at = apps.indexOf(name);
      if (at < 0 || program === name) return;
      if (apps.includes(program)) apps.splice(at, 1);
      else apps[at] = program;
    });
  }

  /** Has the selected profile ask for words in the title of the window. */
  addTitleWords(text: string): void {
    const known = this.current?.titleWords.map(wordsId) ?? [];
    if (text.trim() && !known.includes(wordsId(text))) this.current?.titleWords.push(text.trim());
  }

  addBinding(profile = this.current): void {
    const binding: Binding = {
      trigger: '',
      action: 'macro',
      value: '',
      when: 'press',
      enabled: true,
    };
    profile?.bindings.push(binding);
  }

  /** Every hotkey of every profile. */
  get bindings(): Binding[] {
    return this.profiles.flatMap((profile) => profile.bindings);
  }

  addMacro(): Macro {
    const taken = this.macros.map((macro) => macro.name);
    let number = 1;
    while (taken.includes(`Macro ${number}`)) number++;
    this.macros.push({ name: `Macro ${number}`, text: '' });
    return this.macros.at(-1)!;
  }

  /** Renames a macro and what plays it. */
  renameMacro(macro: Macro, name: string): void {
    if (!this.macros.some((other) => other !== macro && other.name === macro.name)) {
      const { hotkeys, rules } = this.playing(macro);
      for (const asked of [...hotkeys, ...rules]) asked.value = name;
    }
    macro.name = name;
  }

  /** The hotkeys and automations that play a macro. */
  playing(macro: Macro): { hotkeys: Binding[]; rules: Rule[] } {
    const plays = ({ action, value }: Binding | Rule) => action === 'play' && value === macro.name;
    return { hotkeys: this.bindings.filter(plays), rules: this.rules.filter(plays) };
  }

  addRule(): void {
    this.rules.push(newRule());
  }

  addSnippet(): void {
    this.snippets.push({ typed: '', text: '', enabled: true });
  }

  setLighting(lighting: Setting[]): void {
    if (this.current) this.current.lighting = lighting;
  }

  /**
   * Turns screen matching on or off for the selected profile. Turning it on
   * also takes the keyboard's colour settings from its definition.
   */
  setMatchScreen(
    on: boolean,
    commands: Pick<ScreenSettings, 'color' | 'brightness' | 'solid'> | null,
  ): void {
    if (!this.current) return;
    this.current.matchScreen = on;
    if (on && commands) Object.assign(this.screen, structuredClone(commands));
  }

  private edited(): Edited {
    const { profiles, macros, snippets, rules, screen, tapTime } = this;
    return { profiles, macros, snippets, rules, screen, tapTime };
  }

  private reset(edited: Edited): void {
    this.profiles = edited.profiles;
    this.macros = edited.macros;
    this.snippets = edited.snippets;
    this.rules = edited.rules;
    this.screen = edited.screen;
    this.tapTime = edited.tapTime;
    this.saved = JSON.stringify(edited);
    this.selected = Math.min(this.selected, Math.max(edited.profiles.length - 1, 0));
  }
}
