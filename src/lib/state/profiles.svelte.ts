import { untrack } from 'svelte';
import { SvelteMap } from 'svelte/reactivity';
import type { ProfilesBackend } from '$lib/native';
import type { References } from '$lib/profiles/actions';
import { freeName, ownersOf, type Adopted, type Here } from '$lib/profiles/adopt';
import { isListed, programOf } from '$lib/profiles/apps';
import { listHotkeys, sameKeys } from '$lib/profiles/hotkeys';
import type { Starter } from '$lib/profiles/starters';
import { calledIn, renameEverywhere } from '$lib/profiles/rename';
import { newRule } from '$lib/profiles/rules';
import type { SharedProfile } from '$lib/profiles/share';
import { errorMessage } from '$lib/utils/async';
import {
  appId,
  DEFAULT_SCREEN,
  hasOwnWay,
  sameWindows,
  wordsId,
  type Binding,
  type ColourCommands,
  type Following,
  type Macro,
  type Place,
  type Profile,
  type ProfilesStatus,
  type Rule,
  type Scene,
  type ScreenSettings,
  type Setting,
  type Snippet,
} from '$lib/profiles/model';
import { InstalledApps } from './apps.svelte';
import { Edits } from './edits.svelte';
import { Matters, type Entry } from './matters.svelte';
import { Naming, tellTaken } from './naming';

/** What is typed for a profile to have, until it is added. */
interface Draft {
  readonly app: string;
  readonly words: string;
}
const NO_DRAFT: Draft = { app: '', words: '' };

/** After the last key, as asking for each letter would be of no use. */
const LOOK_AFTER_MS = 150;

const sameHotkey = (a: Binding, b: Binding) =>
  a.when === b.when && sameKeys(a.trigger) === sameKeys(b.trigger);

/** How something is saved at once. */
interface AtOnce {
  /** What changes besides the scenes. It is called for more than one copy. */
  readonly adapt?: (edited: Edited) => void;
  readonly finished?: boolean;
  readonly isStep?: boolean;
}

/** What a save hands to the engine, besides pausing and the scenes. */
interface Edited {
  profiles: Profile[];
  macros: Macro[];
  snippets: Snippet[];
  rules: Rule[];
  screen: ScreenSettings;
  tapTime: number;
}

/** A state of all that, to go back to. */
interface Step {
  readonly text: string;
  /** What was not active then, as far as the core has told. */
  inactive: readonly Place[];
}

/** How many entries there are, which is what the places of the others depend on. */
const size = ({ profiles, macros, snippets, rules }: Edited) =>
  [macros, snippets, rules, profiles, ...profiles.map(({ bindings }) => bindings)]
    .map(({ length }) => length)
    .join();

/** The tabs on which the edits are. */
interface Where {
  readonly hotkeys: boolean;
  readonly profiles: boolean;
}

/** Where to find what differs. */
function whereDiffers(a: Edited, b: Edited): Where {
  const same = (one: unknown, other: unknown) => JSON.stringify(one) === JSON.stringify(other);
  const listed = ({ profiles, macros, snippets, rules, tapTime }: Edited) => [
    profiles.flatMap(({ bindings }) => bindings),
    [macros, snippets, rules, tapTime],
  ];
  const others = ({ profiles, screen }: Edited) => [
    profiles.map((profile) => ({ ...profile, bindings: [] })),
    screen,
  ];
  return { hotkeys: !same(listed(a), listed(b)), profiles: !same(others(a), others(b)) };
}

/**
 * Makes a list as it was once. Entries that are in both stay the same objects, which is what
 * tells the lists on the screen that they are still unfolded.
 */
function putBack<T extends object>(
  now: readonly T[],
  then: readonly T[],
  change: (entry: T, to: T) => T = Object.assign,
): T[] {
  const left = [...now];
  const alike = then.map((one) => {
    const text = JSON.stringify(one);
    const at = left.findIndex((other) => JSON.stringify(other) === text);
    return at < 0 ? null : left.splice(at, 1)[0]!;
  });
  return then.map((one, index) => {
    const other = alike[index] ?? null;
    if (other) return other;
    const changed = left.shift();
    return changed ? change(changed, one) : one;
  });
}

/** The profile for every app, of several the one at work; a new one when there is none. */
function general(profiles: Profile[], working?: string): Profile {
  const all = profiles.filter(({ apps }) => apps.length === 0);
  const found = all.find(({ name }) => name === working) ?? all[0];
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

/**
 * Per-app profiles being edited, and what the background engine is doing. Edits save themselves:
 * `occasions` says when.
 */
export class ProfilesStore {
  /** The profiles being edited. */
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
  /** How profiles that match the screen show its colour. */
  screen = $state<ScreenSettings>(structuredClone(DEFAULT_SCREEN));
  tapTime = $state(200);
  status = $state<ProfilesStatus | null>(null);
  selected = $state(0);
  /** Somebody's profile, while the user looks through it and has not added it. */
  offered = $state.raw<Adopted | null>(null);
  loaded = $state(false);
  /** Why the last edits are not saved, if that failed. */
  problem = $state('');
  /** As the core has it. */
  private saved = $state.raw<Step>({ text: '', inactive: [] });
  /** As the user meant it: what is being typed is not in here, and so is never saved. */
  private meant = $state.raw<Step>({ text: '', inactive: [] });
  /** Something is being typed. Once it is saved, it may start by itself. */
  private typing = $state.raw<false | { readonly startsItself: boolean }>(false);
  private readonly now = $derived(JSON.stringify(this.edited()));
  private readonly edits = new Edits<Step>();
  private turn: Promise<unknown> = Promise.resolve();
  /** What is typed for a profile, and not in it yet: an app, and words for the title. */
  private readonly drafts = new SvelteMap<Profile, Draft>();

  readonly dirty = $derived(this.loaded && this.now !== this.saved.text);
  /** It is saved once the user is done with it. */
  readonly waits = $derived(this.typing !== false && this.now !== this.meant.text);
  readonly current = $derived(this.profiles[this.selected] ?? null);
  readonly apps: InstalledApps;
  /** What is unfinished or wrong, also in what is not saved yet. */
  readonly matters: Matters;
  /** What that is about, as the answer comes a little after the edit. */
  private judged = $state('');
  private readonly asSaved = $derived(
    this.saved.text ? (JSON.parse(this.saved.text) as Edited) : null,
  );
  /** The user has neither a hotkey nor a text shortcut yet. */
  readonly isNew = $derived(this.loaded && !this.bindings.length && !this.snippets.length);
  /** The profiles that are at work, with the hotkeys that are. */
  readonly working: readonly Profile[] = $derived(
    this.profiles
      .filter((profile) => !this.matters.of(profile))
      .map((profile) => ({
        ...profile,
        bindings: profile.bindings.filter((binding) => !this.matters.of(binding)),
      })),
  );
  /**
   * The hotkeys and text shortcuts that are at work and turned on; null while that is not
   * certain.
   */
  readonly atWork: readonly (Binding | Snippet)[] | null = $derived.by(() => {
    if (this.dirty || this.judged !== this.now) return null;
    const snippets = this.snippets.filter((snippet) => !this.matters.of(snippet));
    const all = [...this.working.flatMap(({ bindings }) => bindings), ...snippets];
    return all.filter(({ enabled }) => enabled);
  });
  /** Every hotkey, and what it has to do with others. */
  readonly hotkeys = $derived(listHotkeys(this.profiles, (one) => this.matters.of(one) !== null));
  /** What is not at work, in the order of the tabs. */
  readonly amiss: { readonly hotkeys: readonly Entry[]; readonly profiles: readonly Profile[] } =
    $derived.by(() => {
      const { bindings, rules, macros, snippets, profiles, matters } = this;
      const all: Entry[] = [...bindings, ...rules, ...macros, ...snippets];
      return { hotkeys: all.filter(matters.of), profiles: profiles.filter(matters.of) };
    });
  /** The profiles that match the screen's colour, by name. */
  readonly matching = $derived(
    this.profiles.filter(({ matchScreen }) => matchScreen).map(({ name }) => name),
  );
  /** Their own way to follow the screen, if they have one. */
  readonly ownWay = $derived.by((): Following | null =>
    hasOwnWay(this.screen) ? this.screen : null,
  );

  constructor(
    private readonly native: ProfilesBackend,
    private readonly tell: (kind: 'error', message: string) => unknown = () => {},
  ) {
    this.apps = new InstalledApps(native);
    this.matters = new Matters(native);
  }

  /** Loads the profiles and follows the engine's status. Resolves to a stop function. */
  async load(): Promise<() => void> {
    const stop = await this.native.onProfilesStatus((status) => (this.status = status));
    this.status = await this.native.profilesStatus();
    await this.reload();
    const stopFollowing = $effect.root(() => {
      $effect(() => {
        // Whatever changes while nobody types is a choice.
        void this.now;
        untrack(() => !this.typing && void this.done());
      });
      $effect(() => {
        void [this.now, this.scenes];
        const later = setTimeout(() => void this.look(), LOOK_AFTER_MS);
        return () => clearTimeout(later);
      });
    });
    return () => {
      stopFollowing();
      stop();
    };
  }

  private async look(): Promise<void> {
    const { now, meant } = this;
    // After going back to it, the core may not have heard of that yet.
    const inactive = now === meant.text ? meant.inactive : [];
    const scenes = [...this.scenes];
    if (await this.matters.look({ ...this.edited(), scenes, inactive })) this.judged = now;
  }

  /** Takes the saved profiles, and forgets edits. */
  async reload(): Promise<void> {
    await this.inTurn(async () => {
      const config = await this.native.getProfiles();
      const { profiles, macros, snippets, rules, scenes, screen, tapTime, inactive = [] } = config;
      this.put({ profiles, macros, snippets, rules, screen, tapTime });
      this.meant = this.saved = { text: this.now, inactive };
      this.scenes = scenes;
      this.problem = '';
      this.typing = false;
      this.edits.forget();
      this.goOn();
      this.loaded = true;
    });
    await this.look();
  }

  /** The user is typing something: what it is so far is not meant yet. */
  hold(startsItself = false): void {
    this.typing = { startsItself };
  }

  /**
   * Another window is in front. People go there to try a hotkey, and that takes a key. But they
   * also go there for the rest of a command, and half of it must not start by itself meanwhile.
   */
  lookAway(): void {
    if (this.typing && (this.typing.startsItself || this.naming.taken)) return;
    void this.done();
  }

  /**
   * What there is by now is meant. Saves it, or what could not be saved the last time. Resolves
   * when that is done; `problem` tells how it went.
   */
  done(): Promise<void> {
    this.typing = false;
    const refused = this.naming.settle();
    if (refused) this.tell('error', refused);
    this.take();
    return this.inTurn(() => this.save());
  }

  /** Makes a change that is a step of its own, also while the user is typing. */
  step(change: () => void): void {
    void this.done();
    change();
    void this.done();
  }

  /** Takes what there is as meant. If it is anything new, that is a step that can be undone. */
  private take(): void {
    if (!this.loaded || this.now === this.meant.text) return;
    this.edits.note(this.meant);
    this.meant = { text: this.now, inactive: [] };
    this.goOn();
  }

  /** Whoever offers to undo the last step has to stop once it is not the last any more. */
  private passed: (() => void)[] = [];

  onNextStep(passed: () => void): void {
    this.passed.push(passed);
  }

  private goOn(): void {
    this.passed.splice(0).forEach((passed) => passed());
  }

  get canUndo(): boolean {
    return this.edits.canUndo || this.waits;
  }

  get canRedo(): boolean {
    return this.edits.canRedo && !this.waits;
  }

  /** Takes back the last step, saved or not. Tells on which tabs that was; null for nowhere. */
  undo(): Where | null {
    return this.travel('undo');
  }

  redo(): Where | null {
    return this.travel('redo');
  }

  private travel(way: 'undo' | 'redo'): Where | null {
    void this.done();
    const before = [...this.profiles];
    let where: Where | null = null;
    this.edits[way]((step) => {
      const [from, to] = [this.meant, JSON.parse(step.text) as Edited];
      where = whereDiffers(JSON.parse(from.text) as Edited, to);
      this.put(to);
      this.meant = step;
      return from;
    });
    // Whoever gets one back wants to see it.
    const back = this.profiles.findIndex((profile) => !before.includes(profile));
    if (back >= 0) this.selected = back;
    this.goOn();
    void this.done();
    return where;
  }

  /**
   * Saves what is meant, unless it is saved. Never fails: what went wrong is told, and it is
   * tried again the next time something is done.
   */
  private async save(): Promise<void> {
    const { meant } = this;
    try {
      if (meant.text !== this.saved.text) {
        // For whoever comes back to it, also when there is something newer by then.
        meant.inactive = await this.send(
          JSON.parse(meant.text) as Edited,
          this.scenes,
          meant.inactive,
        );
        this.saved = meant;
      }
      meant.inactive = this.saved.inactive;
      this.problem = '';
    } catch (error) {
      this.problem = errorMessage(error);
    }
  }

  /** One after the other, so that none overtakes another. */
  private inTurn(task: () => Promise<void>): Promise<void> {
    const result = this.turn.then(task);
    this.turn = result.catch(() => undefined);
    return result;
  }

  /** Has profiles follow the screen as the screen light does. What is being typed stays so. */
  shareScreenLight(): Promise<void> {
    const save = async () => {
      await this.native.shareScreenLight(true);
      return this.saved.inactive;
    };
    return this.atOnce(save, (edited) => void (edited.screen.shared = true));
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

  /** Saves lighting under a name, in the place of a scene that has it already. */
  async saveScene(name: string, lighting: Setting[]): Promise<void> {
    const scene = { name, lighting };
    await this.saveScenes((all) =>
      all.some((other) => other.name === name)
        ? all.map((other) => (other.name === name ? scene : other))
        : [...all, scene],
    );
  }

  /** The user has read what happened to the profiles. */
  dismissNotice(): Promise<void> {
    return this.native.dismissProfilesNotice();
  }

  /**
   * Renames a scene and what calls it.
   * @throws when another one has that name: what calls the one would show the other.
   */
  async renameScene(scene: Scene, name: string): Promise<void> {
    const names = this.scenes.map((other) => other.name);
    if (name !== scene.name && names.includes(name))
      throw new Error(tellTaken('lighting scene', name, scene.name));
    await this.saveScenes(
      (all) => all.map((other) => (other === scene ? { ...other, name } : other)),
      { adapt: (edited) => renameEverywhere(edited, 'scene', names, scene.name, name) },
    );
  }

  removeScene(scene: Scene): Promise<void> {
    // Refused while a hotkey shows it, which would do nothing from then on.
    return this.saveScenes((all) => all.filter((other) => other !== scene), { finished: true });
  }

  /** The name of the profile that works in every app. */
  private get everywhere(): string | undefined {
    return this.working.find(({ apps }) => !apps.length)?.name;
  }

  /**
   * Saves a hotkey for every app at once, in the place of one with the same keys.
   * @throws the engine's explanation when it would not work.
   */
  saveHotkey(hotkey: Binding): Promise<void> {
    const { everywhere } = this;
    const adapt = ({ profiles }: Edited) => {
      const { bindings } = general(profiles, everywhere);
      const at = bindings.findIndex((other) => sameHotkey(other, hotkey));
      bindings.splice(at < 0 ? bindings.length : at, 1, { ...hotkey });
    };
    return this.saveScenes((all) => all, { adapt, finished: true, isStep: true });
  }

  /** Takes a hotkey for every app away again, as if there never was one. */
  removeHotkey(hotkey: Binding): Promise<void> {
    const { everywhere } = this;
    const adapt = ({ profiles }: Edited) => {
      const profile = general(profiles, everywhere);
      profile.bindings = profile.bindings.filter((other) => !sameHotkey(other, hotkey));
    };
    return this.saveScenes((all) => all, { adapt });
  }

  /**
   * Adds somebody's profile at once. Its apps no longer belong to others for the same windows.
   * @throws the engine's explanation when something in it would not work.
   */
  async addShared({ profile, macros, scenes }: SharedProfile): Promise<void> {
    const ids = profile.apps.map(appId);
    const adapt = (edited: Edited) => {
      const rivals = edited.profiles.filter(({ titleWords }) =>
        sameWindows(titleWords, profile.titleWords),
      );
      for (const other of rivals)
        other.apps = other.apps.filter((app) => !ids.includes(appId(app)));
      edited.profiles.push(structuredClone(profile));
      edited.macros.push(...structuredClone([...macros]));
    };
    await this.saveScenes((all) => [...all, ...scenes], { adapt, finished: true, isStep: true });
    this.selected = this.profiles.length - 1;
  }

  /** Everything as edited and as saved: neither's names and apps are free for others. */
  get known(): Here {
    const both = [this.edited(), ...(this.asSaved ? [this.asSaved] : [])];
    const called = (what: keyof Here['called']) => both.flatMap((texts) => calledIn(texts, what));
    return {
      profiles: both.flatMap(({ profiles }) => profiles),
      macros: both.flatMap(({ macros }) => macros),
      scenes: this.scenes,
      called: { play: called('play'), scene: called('scene'), profile: called('profile') },
    };
  }

  /** The keys of every hotkey, as edited and as saved: neither is free for another. */
  get triggers(): string[] {
    const all = [...(this.asSaved?.profiles ?? []), ...this.profiles];
    return all.flatMap(({ bindings }) => bindings.map((binding) => binding.trigger));
  }

  /** Goes back to the lighting of the profile. */
  endScene(): Promise<void> {
    return this.native.endScene();
  }

  /**
   * Saves scenes at once, and what they have to do with the rest. With `finished`, it is refused
   * when it would leave something that is not at work.
   */
  private saveScenes(
    change: (all: readonly Scene[]) => readonly Scene[],
    { adapt = () => undefined, finished = false, isStep = false }: AtOnce = {},
  ): Promise<void> {
    const save = async (edited: Edited) => {
      const scenes = change(this.scenes);
      const inactive = await this.send(edited, scenes, [], finished);
      this.scenes = scenes;
      return inactive;
    };
    return this.atOnce(save, adapt, isStep);
  }

  /**
   * Makes a change that is saved at once, or not made at all when that fails. What the user is
   * typing stays as it is, and is not meant any sooner. Unless it is a step itself, which can be
   * undone, the other steps follow it: none of them may bring back how it was before.
   */
  private atOnce(
    save: (edited: Edited) => Promise<readonly Place[]>,
    adapt: (edited: Edited) => void,
    isStep = false,
  ): Promise<void> {
    const changed = ({ text, inactive }: Step): Step => {
      const edited = JSON.parse(text) as Edited;
      const before = size(edited);
      adapt(edited);
      const isInPlace = size(edited) === before;
      return { text: JSON.stringify(edited), inactive: isInPlace ? inactive : [] };
    };
    return this.inTurn(async () => {
      const { text } = changed(this.saved);
      this.saved = { text, inactive: await save(JSON.parse(text) as Edited) };
      const { meant } = this;
      const next = changed(meant);
      this.meant = next.text === text ? this.saved : next;
      adapt(this);
      if (!isStep) this.edits.adapt(changed, (step) => step.text === next.text);
      else if (next.text !== meant.text) {
        this.edits.note(meant);
        this.goOn();
      }
    });
  }

  private send(
    edited: Edited,
    scenes: readonly Scene[],
    inactive: readonly Place[],
    finished = false,
  ): Promise<readonly Place[]> {
    const paused = this.status?.paused ?? false;
    const known = inactive.length && { inactive };
    const config = { paused, ...edited, scenes: [...scenes], ...known };
    return this.native.saveProfiles(config, finished);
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

  /** Adds a profile, for an app when given, and selects it. */
  addProfile(app?: string): void {
    const name = freeName(app?.replace(/\.exe$/i, '') ?? 'New profile', this.known.called.profile);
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

  private readonly naming = new Naming(this);

  /** Renames a profile and what calls it, for each letter. */
  renameProfile(profile: Profile, name: string): void {
    this.naming.rename(profile, 'profile', name);
  }

  /** What was typed for the selected profile and is not added to it. */
  get draft(): Draft {
    return (this.current && this.drafts.get(this.current)) ?? NO_DRAFT;
  }

  set draft(draft: Draft) {
    if (!this.current) return;
    if (draft.app.trim() || draft.words.trim()) this.drafts.set(this.current, draft);
    else this.drafts.delete(this.current);
  }

  /** What was typed for any profile and is left there without being added, by its name. */
  get unadded(): { readonly text: string; readonly name: string }[] {
    if (this.typing) return [];
    return this.profiles.flatMap((profile) => {
      const { app, words } = this.drafts.get(profile) ?? NO_DRAFT;
      const texts = [app.trim(), words.trim()].filter(Boolean);
      return texts.map((text) => ({ text, name: profile.name }));
    });
  }

  /** Why a profile cannot have windows that another one has: it would stop as a whole. */
  private rivalry(profile: Profile, app: string, words: readonly string[]): string | null {
    const others = this.profiles.filter((other) => other !== profile);
    const [owner] = ownersOf(app, words, others);
    if (!owner) return null;
    const windows = words.length
      ? `${app} with “${words.join('” or “')}” in the title`
      : `“${app}”`;
    return `${windows} is in the profile “${owner.name || 'Unnamed'}” already. Two can only share an app when they have different words for the title.`;
  }

  /**
   * Adds an app to the selected profile, by its program once the list of apps is there. Returns
   * why not, if so. A new profile may take one that another has: it does nothing yet, and is
   * about to ask for words in the title.
   */
  addApp(app: string): string | null {
    const name = app.trim();
    const profile = this.current;
    if (!name || !profile || profile.apps.includes(name)) return null;
    const { apps } = profile;
    const isNew = !apps.length && general(this.profiles, this.everywhere) !== profile;
    const refusal = (app: string) =>
      isNew ? null : this.rivalry(profile, app, profile.titleWords);
    const problem = refusal(programOf(this.apps.all, name)) ?? refusal(name);
    if (problem) return problem;
    apps.push(name);
    void this.apps.refresh().then(() => {
      const program = programOf(this.apps.all, name);
      const at = apps.indexOf(name);
      if (at < 0 || program === name) return;
      const problem = refusal(program);
      this.amend(() => {
        if (problem || apps.includes(program)) apps.splice(at, 1);
        else apps[at] = program;
      });
      if (problem) this.tell('error', problem);
    });
    return null;
  }

  /** Whether that is an app somebody knows, and not half the name of one. */
  knowsApp(app: string): boolean {
    const isRecent = (this.status?.recentApps ?? []).some((other) => appId(other) === appId(app));
    return isRecent || isListed(this.apps.all, app) || /.\.exe$/i.test(app.trim());
  }

  /** Changes something by itself that the user has done: nobody would want to undo only that. */
  private amend(change: () => void): void {
    if (!this.typing) this.take();
    change();
    if (this.typing) return;
    this.meant = { text: this.now, inactive: [] };
    void this.done();
  }

  /** Has the selected profile ask for words in the title of the window. Returns why not, if so. */
  addTitleWords(text: string): string | null {
    const profile = this.current;
    const words = text.trim();
    if (!profile || !words || profile.titleWords.map(wordsId).includes(wordsId(words))) return null;
    for (const app of profile.apps) {
      const problem = this.rivalry(profile, app, [words]);
      if (problem) return problem;
    }
    profile.titleWords.push(words);
    return null;
  }

  addBinding(profile = this.current ?? general(this.profiles, this.everywhere)): Binding {
    const binding = {
      trigger: '',
      action: 'open',
      value: '',
      when: 'press',
      enabled: true,
    } as const;
    profile.bindings.push(binding);
    return profile.bindings.at(-1)!;
  }

  /** Adds something ready-made, for every app. Returns what it consists of. */
  addStarter({ bindings = [], snippet }: Starter): Entry[] {
    const list = general(this.profiles, this.everywhere).bindings;
    list.push(...structuredClone([...bindings]));
    return [
      ...list.slice(list.length - bindings.length),
      ...(snippet ? [this.addSnippet(snippet)] : []),
    ];
  }

  /** Every hotkey of every profile. */
  get bindings(): Binding[] {
    return this.profiles.flatMap((profile) => profile.bindings);
  }

  addMacro(): Macro {
    const taken = [...this.macros.map((macro) => macro.name), ...this.known.called.play];
    let number = 1;
    while (taken.includes(`Macro ${number}`)) number++;
    this.macros.push({ name: `Macro ${number}`, text: '' });
    return this.macros.at(-1)!;
  }

  /** Renames a macro and what plays it, for each letter. */
  renameMacro(macro: Macro, name: string): void {
    this.naming.rename(macro, 'macro', name);
  }

  /** The hotkeys and automations that play a macro. Without a name it cannot be played. */
  playing({ name }: Macro): { hotkeys: Binding[]; rules: Rule[] } {
    const plays = ({ action, value }: Binding | Rule) =>
      action === 'play' && value === name && name.trim() !== '';
    return { hotkeys: this.bindings.filter(plays), rules: this.rules.filter(plays) };
  }

  addRule(): Rule {
    this.rules.push(newRule());
    return this.rules.at(-1)!;
  }

  addSnippet(snippet: Snippet = { typed: '', text: '', enabled: true }): Snippet {
    this.snippets.push({ ...snippet });
    return this.snippets.at(-1)!;
  }

  setLighting(lighting: Setting[]): void {
    if (this.current) this.current.lighting = lighting;
  }

  /**
   * Turns screen matching on or off for the selected profile. Turning it on
   * also takes the keyboard's colour settings from its definition.
   */
  setMatchScreen(on: boolean, commands: ColourCommands | null): void {
    if (!this.current) return;
    this.current.matchScreen = on;
    if (on && commands) Object.assign(this.screen, structuredClone(commands));
  }

  private edited(): Edited {
    const { profiles, macros, snippets, rules, screen, tapTime } = this;
    return { profiles, macros, snippets, rules, screen, tapTime };
  }

  private put(edited: Edited): void {
    const { current } = this;
    this.profiles = putBack(this.profiles, edited.profiles, (profile, to) =>
      Object.assign(profile, { ...to, bindings: putBack(profile.bindings, to.bindings) }),
    );
    this.macros = putBack(this.macros, edited.macros);
    this.snippets = putBack(this.snippets, edited.snippets);
    this.rules = putBack(this.rules, edited.rules);
    this.screen = edited.screen;
    this.tapTime = edited.tapTime;
    this.naming.forget();
    const at = this.profiles.findIndex((profile) => profile === current);
    const last = Math.max(this.profiles.length - 1, 0);
    this.selected = at < 0 ? Math.min(this.selected, last) : at;
  }
}
