import type { ProfilesBackend } from '$lib/native';
import type { References } from '$lib/profiles/actions';
import { sameKeys } from '$lib/profiles/hotkeys';
import {
  DEFAULT_SCREEN,
  type Binding,
  type DisplayInfo,
  type Macro,
  type Profile,
  type ProfilesStatus,
  type Scene,
  type ScreenSettings,
  type Setting,
  type Snippet,
} from '$lib/profiles/model';
import { errorMessage } from '$lib/utils/async';

const sameHotkey = (a: Binding, b: Binding) =>
  a.when === b.when && sameKeys(a.trigger) === sameKeys(b.trigger);

/** What a save hands to the engine, besides pausing and the scenes. */
interface Edited {
  profiles: Profile[];
  macros: Macro[];
  snippets: Snippet[];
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
  /** Lighting scenes. They are saved by themselves, at once. */
  scenes = $state.raw<readonly Scene[]>([]);
  /** The names of devices that play sound. */
  outputs = $state.raw<readonly string[]>([]);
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

  readonly dirty = $derived(JSON.stringify(this.edited()) !== this.saved);
  readonly current = $derived(this.profiles[this.selected] ?? null);

  constructor(private readonly native: ProfilesBackend) {}

  /** Loads the profiles and follows the engine's status. Resolves to a stop function. */
  async load(): Promise<() => void> {
    const stop = await this.native.onProfilesStatus((status) => (this.status = status));
    this.status = await this.native.profilesStatus();
    await this.reload();
    return stop;
  }

  /** Takes the saved profiles, and forgets edits. */
  async reload(): Promise<void> {
    const { profiles, macros, snippets, scenes, screen, tapTime } = await this.native.getProfiles();
    this.reset({ profiles, macros, snippets, screen, tapTime });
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

  /** Lists the devices that play sound again. Hotkeys can do without the list. */
  async loadOutputs(): Promise<void> {
    const outputs = await this.native.soundOutputs().catch(() => []);
    this.outputs = outputs.map(({ name }) => name);
  }

  /** What hotkeys can refer to. */
  references(plugins: References['plugins']): References {
    const { macros, profiles, scenes, outputs } = this;
    return { macros, profiles, scenes, outputs, plugins };
  }

  /** Saves the edited profiles. @throws the engine's explanation when one is invalid. */
  async save(): Promise<void> {
    const edited = $state.snapshot(this.edited()) as Edited;
    await this.send(edited, this.scenes);
    this.saved = JSON.stringify(edited);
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

  /** Renames a scene and what hotkeys call it. */
  async renameScene(scene: Scene, name: string): Promise<void> {
    const scenes = this.scenes.map((other) => (other === scene ? { ...other, name } : other));
    await this.saveScenes(scenes, (profiles) => {
      for (const binding of profiles.flatMap(({ bindings }) => bindings)) {
        if (binding.action === 'scene' && binding.value === scene.name) binding.value = name;
      }
    });
  }

  removeScene(scene: Scene): Promise<void> {
    return this.saveScenes(this.scenes.filter((other) => other !== scene));
  }

  /**
   * Saves a hotkey for every app at once, in the place of one with the same keys, and
   * leaves unsaved edits as they are. @throws the engine's explanation when it is invalid.
   */
  saveHotkey(hotkey: Binding): Promise<void> {
    return this.saveScenes(this.scenes, (profiles) => {
      const { bindings } = general(profiles);
      const at = bindings.findIndex((other) => sameHotkey(other, hotkey));
      bindings.splice(at < 0 ? bindings.length : at, 1, { ...hotkey });
    });
  }

  /** Takes a hotkey for every app away again, also at once. */
  removeHotkey(hotkey: Binding): Promise<void> {
    return this.saveScenes(this.scenes, (profiles) => {
      const profile = general(profiles);
      profile.bindings = profile.bindings.filter((other) => !sameHotkey(other, hotkey));
    });
  }

  /** The keys of every hotkey, as edited and as saved: neither is free for another. */
  get triggers(): string[] {
    const saved = this.saved ? (JSON.parse(this.saved) as Edited).profiles : [];
    return [...saved, ...this.profiles].flatMap(({ bindings }) => bindings.map((b) => b.trigger));
  }

  /** Goes back to the lighting of the profile. */
  endScene(): Promise<void> {
    return this.native.endScene();
  }

  /** Saves scenes at once, and leaves unsaved edits of everything else as they are. */
  private async saveScenes(
    scenes: readonly Scene[],
    adapt: (profiles: Profile[]) => void = () => undefined,
  ): Promise<void> {
    const saved = JSON.parse(this.saved) as Edited;
    adapt(saved.profiles);
    await this.send(saved, scenes);
    adapt(this.profiles);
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

  /** Renames a profile and what hotkeys call it. */
  renameProfile(profile: Profile, name: string): void {
    if (!this.profiles.some((other) => other !== profile && other.name === profile.name)) {
      for (const binding of this.bindings) {
        if (binding.action === 'profile' && binding.value === profile.name) binding.value = name;
      }
    }
    profile.name = name;
  }

  addApp(app: string): void {
    const name = app.trim();
    if (name && this.current && !this.current.apps.includes(name)) this.current.apps.push(name);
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

  /** Renames a macro and the hotkeys that play it. */
  renameMacro(macro: Macro, name: string): void {
    if (!this.macros.some((other) => other !== macro && other.name === macro.name)) {
      for (const binding of this.playing(macro)) binding.value = name;
    }
    macro.name = name;
  }

  /** The hotkeys that play a macro. */
  playing(macro: Macro): Binding[] {
    return this.bindings.filter(({ action, value }) => action === 'play' && value === macro.name);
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
    const { profiles, macros, snippets, screen, tapTime } = this;
    return { profiles, macros, snippets, screen, tapTime };
  }

  private reset(edited: Edited): void {
    this.profiles = edited.profiles;
    this.macros = edited.macros;
    this.snippets = edited.snippets;
    this.screen = edited.screen;
    this.tapTime = edited.tapTime;
    this.saved = JSON.stringify(edited);
    this.selected = Math.min(this.selected, Math.max(edited.profiles.length - 1, 0));
  }
}
