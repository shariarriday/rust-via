import type { Native } from '$lib/native';
import {
  DEFAULT_SCREEN,
  type Binding,
  type DisplayInfo,
  type Profile,
  type ProfilesStatus,
  type ScreenSettings,
  type Setting,
} from '$lib/profiles/model';
import { errorMessage } from '$lib/utils/async';

/** What a save hands to the engine, besides pausing. */
interface Edited {
  profiles: Profile[];
  screen: ScreenSettings;
}

/** Per-app profiles being edited, and what the background engine is doing. */
export class ProfilesStore {
  /** The profiles being edited; `save` hands them to the engine. */
  profiles = $state<Profile[]>([]);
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

  constructor(private readonly native: Native) {}

  /** Loads the profiles and follows the engine's status. Resolves to a stop function. */
  async load(): Promise<() => void> {
    const stop = await this.native.onProfilesStatus((status) => (this.status = status));
    const [config, status] = await Promise.all([
      this.native.getProfiles(),
      this.native.profilesStatus(),
    ]);
    this.status = status;
    this.reset({ profiles: config.profiles, screen: config.screen });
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

  addBinding(): void {
    const binding: Binding = { trigger: '', action: 'macro', value: '' };
    this.current?.bindings.push(binding);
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
    return { profiles: this.profiles, screen: this.screen };
  }

  private reset(edited: Edited): void {
    this.profiles = edited.profiles;
    this.screen = edited.screen;
    this.saved = JSON.stringify(edited);
    this.selected = Math.min(this.selected, Math.max(edited.profiles.length - 1, 0));
  }
}
