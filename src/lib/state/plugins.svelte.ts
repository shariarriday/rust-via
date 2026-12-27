import { NO_LIGHTS, type PluginBackend, type PluginStatus } from '$lib/plugins/model';
import type { DisplayInfo } from '$lib/profiles/model';
import { debounce, errorMessage, sleep } from '$lib/utils/async';

const STATUS_MS = 1000;
/** Often enough for a preview to move with the light bar. */
const FRAME_MS = 100;
const APPLY_DELAY_MS = 300;

/** The plugins and the lights they draw on. */
export class PluginsStore {
  plugins = $state.raw<readonly PluginStatus[]>([]);
  lights = $state.raw(NO_LIGHTS);
  folder = $state<string | null>(null);
  displays = $state.raw<readonly DisplayInfo[]>([]);
  displaysProblem = $state('');
  problem = $state('');
  /** Counts switches, so that a status read before one cannot undo it. */
  private switches = 0;

  constructor(private readonly backend: PluginBackend) {}

  /** The plugin that draws on the light bar now. */
  get owner(): PluginStatus | undefined {
    return this.plugins.find(({ id }) => id === this.lights.owner);
  }

  /** Follows the lights going off and on. Resolves to a function that stops it. */
  async load(): Promise<() => void> {
    const stop = await this.backend.onLightsOff((off) => this.switched(off));
    await this.refresh();
    return stop;
  }

  async refresh(): Promise<void> {
    try {
      [this.plugins] = await Promise.all([this.backend.plugins(), this.readLights()]);
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }

  /** Keeps everything up to date while it is on screen. Returns a function that stops it. */
  watch(): () => void {
    let stopped = false;
    const follow = async () => {
      let refreshedAt = -Infinity;
      while (!stopped) {
        if (performance.now() - refreshedAt >= STATUS_MS) {
          refreshedAt = performance.now();
          await this.refresh();
        } else {
          await this.readLights().catch(() => {});
        }
        await sleep(this.lights.frame ? FRAME_MS : STATUS_MS);
      }
    };
    void follow();
    return () => (stopped = true);
  }

  /** What only the settings of plugins need. */
  async loadDetails(): Promise<void> {
    this.folder = await this.backend.pluginsFolder().catch(() => null);
    try {
      this.displays = await this.backend.screenDisplays();
      this.displaysProblem = '';
    } catch (error) {
      this.displays = [];
      this.displaysProblem = errorMessage(error);
    }
  }

  async enable(id: string, enabled: boolean): Promise<void> {
    await this.backend.enablePlugin(id, enabled);
    await this.refresh();
  }

  async configure(id: string, settings: object): Promise<void> {
    await this.backend.configurePlugin(id, settings);
    await this.refresh();
  }

  /** Moves a plugin one place up (-1) or down (1). The first ones get the lights first. */
  async move(id: string, by: -1 | 1): Promise<void> {
    const ids = this.plugins.map((plugin) => plugin.id);
    const from = ids.indexOf(id);
    const other = ids[from + by];
    if (from < 0 || other === undefined) return;
    ids[from + by] = id;
    ids[from] = other;
    await this.backend.orderPlugins(ids);
    await this.refresh();
  }

  async turnOff(off: boolean): Promise<void> {
    await this.backend.turnLightsOff(off);
    this.switched(off);
  }

  private switched(off: boolean): void {
    this.switches++;
    this.lights = { ...this.lights, off };
  }

  private async readLights(): Promise<void> {
    const { switches } = this;
    const lights = await this.backend.lightsStatus();
    if (switches === this.switches) this.lights = lights;
  }
}

/** One plugin's settings while they are edited. Each change applies a moment later. */
export class PluginDraft {
  settings = $state<object>({});
  /** Why the plugin refused the settings. */
  problem = $state('');
  private applied: string;
  private readonly apply = debounce(() => this.send(), APPLY_DELAY_MS);

  constructor(
    private readonly store: PluginsStore,
    private readonly id: string,
    settings: object,
  ) {
    this.settings = structuredClone(settings);
    this.applied = JSON.stringify(settings);
  }

  /** Call when the settings may have changed. */
  touch(): void {
    if (JSON.stringify(this.settings) !== this.applied) this.apply();
  }

  /** Applies a change that is still waiting, before the editor goes away. */
  flush(): Promise<void> {
    return this.apply.flush();
  }

  private async send(): Promise<void> {
    const settings = $state.snapshot(this.settings);
    try {
      await this.store.configure(this.id, settings);
      this.applied = JSON.stringify(settings);
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }
}
