import type { ProfilesBackend } from '$lib/native';
import {
  DEFAULT_SCREEN,
  type Binding,
  type DisplayInfo,
  type Macro,
  type Profile,
  type ProfilesStatus,
  type ScreenSettings,
  type Setting,
} from '$lib/profiles/model';
import { errorMessage } from '$lib/utils/async';

/** What a save hands to the engine, besides pausing. */
interface Edited {
  profiles: Profile[];
  macros: Macro[];
  screen: ScreenSettings;
}

/** Per-app profiles being edited, and what the background engine is doing. */
export class ProfilesStore {
  /** The profiles being edited; `save` hands them to the engine. */
  profiles = $state<Profile[]>([]);
  /** Macros that hotkeys can play. */
  macros = $state<Macro[]>([]);
  /** How profiles that match the screen follow it. */
  screen = $state<ScreenSettings>(structuredClone(DEFAULT_SCREEN));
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
    const [config, status] = await Promise.all([
      this.native.getProfiles(),
      this.native.profilesStatus(),
    ]);
    this.status = status;
    const { profiles, macros, screen } = config;
    this.reset({ profiles, macros, screen });
    this.loaded = true;
    return stop;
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

  /** Saves the edited profiles. @throws the engine's explanation when one is invalid. */
  async save(): Promise<void> {
    const edited = $state.snapshot(this.edited()) as Edited;
    await this.native.saveProfiles({ paused: this.status?.paused ?? false, ...edited });
    this.saved = JSON.stringify(edited);
  }

  async setPaused(paused: boolean): Promise<void> {
    await this.native.pauseProfiles(paused);
    if (this.status) this.status.paused = paused;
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
    };
    this.profiles.push(profile);
    this.selected = this.profiles.length - 1;
  }

  removeProfile(index: number): void {
    this.profiles.splice(index, 1);
    this.selected = Math.min(this.selected, Math.max(this.profiles.length - 1, 0));
  }

  addApp(app: string): void {
    const name = app.trim();
    if (name && this.current && !this.current.apps.includes(name)) this.current.apps.push(name);
  }

  addBinding(profile = this.current): void {
    const binding: Binding = { trigger: '', action: 'macro', value: '', enabled: true };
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
    return { profiles: this.profiles, macros: this.macros, screen: this.screen };
  }

  private reset(edited: Edited): void {
    this.profiles = edited.profiles;
    this.macros = edited.macros;
    this.screen = edited.screen;
    this.saved = JSON.stringify(edited);
    this.selected = Math.min(this.selected, Math.max(edited.profiles.length - 1, 0));
  }
}
