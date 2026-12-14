import type { Native } from '$lib/native';
import type { Binding, Profile, ProfilesStatus, Setting } from '$lib/profiles/model';

/** Per-app profiles being edited, and what the background engine is doing. */
export class ProfilesStore {
  /** The profiles being edited; `save` hands them to the engine. */
  profiles = $state<Profile[]>([]);
  status = $state<ProfilesStatus | null>(null);
  selected = $state(0);
  loaded = $state(false);
  private saved = $state('[]');

  readonly dirty = $derived(JSON.stringify(this.profiles) !== this.saved);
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
    this.reset(config.profiles);
    this.loaded = true;
    return stop;
  }

  /** Saves the edited profiles. @throws the engine's explanation when one is invalid. */
  async save(): Promise<void> {
    const profiles = $state.snapshot(this.profiles) as Profile[];
    await this.native.saveProfiles({ paused: this.status?.paused ?? false, profiles });
    this.saved = JSON.stringify(profiles);
  }

  async setPaused(paused: boolean): Promise<void> {
    await this.native.pauseProfiles(paused);
    if (this.status) this.status.paused = paused;
  }

  revert(): void {
    this.reset(JSON.parse(this.saved) as Profile[]);
  }

  /** Adds a profile, for an app when given, and selects it. */
  addProfile(app?: string): void {
    const name = app ? app.replace(/\.exe$/i, '') : 'New profile';
    this.profiles.push({ name, apps: app ? [app] : [], bindings: [], lighting: [] });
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

  private reset(profiles: Profile[]): void {
    this.profiles = profiles;
    this.saved = JSON.stringify(profiles);
    this.selected = Math.min(this.selected, Math.max(profiles.length - 1, 0));
  }
}
