import type { Page } from '@playwright/test';
import { judge } from '../src/test/judge';

type Judge = typeof judge;

/** What the desktop app's core answers, by command. */
export const ANSWERS = {
  keyboard: { path: 'fake', vendorId: 0x342d, productId: 0xe51a, name: 'NUT65' },
  keyboards: [],
  refused_keyboard: null,
  restore_points: [],
  get_profiles: {
    paused: false,
    tapTime: 200,
    macros: [],
    snippets: [],
    scenes: [],
    rules: [],
    screen: { color: [3, 4], brightness: [3, 1], solid: null },
    profiles: [
      {
        name: 'Default',
        apps: [],
        titleWords: [],
        onlyOwnHotkeys: false,
        lighting: [],
        matchScreen: false,
        hotkeyLight: null,
        bindings: [
          { trigger: 'A', action: 'remap', value: 'ESC', when: 'tap', enabled: true },
          { trigger: 'A', action: 'remap', value: 'LCTL', when: 'hold', enabled: true },
          { trigger: 'Q', action: 'open', value: 'firefox', when: 'press', enabled: true },
          { trigger: 'Ctrl+W', action: 'window', value: 'left', when: 'press', enabled: true },
          { trigger: 'F13', action: 'volume', value: '+5', when: 'press', enabled: true },
        ],
      },
    ],
  },
  profiles_status: {
    paused: false,
    resting: false,
    app: 'Code.exe',
    profile: 'Default',
    pinned: false,
    onlyOwnHotkeys: false,
    scene: null,
    screen: false,
    recentApps: ['Code.exe'],
    notice: null,
    problems: [],
  },
  plugins: [],
  plugins_folder: { path: '/plugins', problems: [], notice: null },
  lights_status: {
    off: false,
    strip: 'ready',
    owner: null,
    frame: null,
    keys: null,
    keysOwner: null,
    marksOwner: null,
    singleKeys: true,
    own: true,
    problem: null,
  },
  quiet_lights: {
    locked: false,
    idle: 0,
    night: false,
    from: '22:00',
    to: '07:00',
    brightness: 30,
  },
  typing_stats: {
    enabled: true,
    since: 1_790_000_000,
    presses: { 4: 900, 5: 120, 8: 1400, 44: 2100, 21: 300 },
    chatter: { 8: 30 },
    fix: false,
  },
  layer_overlay: { settings: null, problem: null },
  overlay_view: { show: 'hotkeys' },
  about: { version: '1.2.3', startsAtLogin: true },
  window_shown: true,
  labels: { on: true, takesFocus: false },
  key_legends: null,
  check_everything: [],
  problem_report: 'rust-via 1.2.3\nSystem: Fedora Linux 43 (x86_64)\nOther problems: none',
  screen_displays: [],
  installed_apps: [
    { name: 'Calculator', program: 'CalculatorApp.exe', switches: true },
    { name: 'Control Panel', program: null, switches: false },
    { name: 'Word', program: 'WINWORD.EXE', switches: true },
  ],
  sound_outputs: [
    { name: 'Speakers', current: true },
    { name: 'Headset', current: false },
  ],
  keyboard_layouts: ['English (US)', 'Russian'],
  /** Keycodes that differ from what `withCore` says, by the place of their key in the keymap. */
  changed_keys: {},
};

/**
 * Stands in for the core, with other answers if given. Its keyboard has keys, and no more than
 * that. In the page, `answers` can be changed; `saved`, `tried` and `shown` hold what it was sent,
 * and `tell` has the page hear of an event.
 */
export async function withCore(page: Page, change: Record<string, unknown> = {}) {
  await page.addInitScript({ content: `window.judge = ${judge}` });
  await page.addInitScript(
    (answers: Record<string, unknown>) => {
      /** Keys that were written: layer, row, column and the two bytes of the keycode. */
      const keys: number[][] = [];
      const via = ([command = 0, ...rest]: number[]): number[] => {
        const [high = 0, low = 0, size = 0] = rest;
        if (command === 1) return [1, 0, 12];
        if (command === 0x05) {
          keys.push(rest.slice(0, 5));
          return [command, ...rest];
        }
        if (command === 0x11) return [command, 4];
        if (command !== 0x12) return [0xff, ...rest];
        // Every key of the first layer is a different one, from A on. The others are transparent.
        const changed = answers.changed_keys as Record<number, number>;
        const code = (key: number) => changed[key] ?? (key < 90 ? 4 + key : 1);
        const byte = (at: number) => (code(at >> 1) >> (at % 2 ? 0 : 8)) & 0xff;
        const start = high * 256 + low;
        return [0x12, high, low, size, ...Array.from({ length: size }, (_, i) => byte(start + i))];
      };
      const { judge } = window as unknown as { judge: Judge };
      type Profiles = Parameters<Judge>[0];
      /** Profiles with the places of what is not active, as the core keeps them. */
      const judged = (profiles: Profiles, before?: Profiles): Profiles => {
        const found = judge(profiles, before);
        return { ...profiles, inactive: found.map(({ unfinished: _, text: __, ...at }) => at) };
      };
      let last = judged(answers.get_profiles as Profiles);
      const save = (profiles: Profiles, finished: boolean) => {
        if (answers.cannot_save) throw answers.cannot_save;
        const next = judged(profiles, last);
        if (finished && next.inactive!.length > last.inactive!.length) throw 'it is not finished';
        last = next;
        saved.push(profiles);
        return next.inactive;
      };
      const saved: unknown[] = [];
      const tried: unknown[] = [];
      const shown: unknown[] = [];
      const callbacks: ((event: object) => void)[] = [];
      const listeners: { event: string; handler: number }[] = [];
      const tell = (event: string, payload: unknown) =>
        listeners
          .filter((one) => one.event === event)
          .forEach(({ handler }) => callbacks[handler]!({ event, id: handler, payload }));
      /** As the core does for a plugin that has never been on. */
      const turnOn = (id: string) => {
        const plugins = answers.plugins as { id: string; settings: { keys?: boolean } }[];
        const { strip } = answers.lights_status as { strip: string };
        const plugin = plugins.find((one) => one.id === id)!;
        const lightsKeys = strip === 'unsupported' && plugin.settings.keys === false;
        Object.assign(plugin, { enabled: true });
        if (lightsKeys) plugin.settings.keys = true;
        return { first: true, lightsKeys };
      };
      Object.assign(window, {
        answers,
        saved,
        keys,
        tried,
        shown,
        tell,
        isTauri: true,
        __TAURI_INTERNALS__: {
          transformCallback: (callback: (event: object) => void) => callbacks.push(callback) - 1,
          invoke: async (command: string, args: Record<string, never>) => {
            if (command === 'plugin:event|listen') return listeners.push(args as never);
            if (command === 'via_request') return via(args.command);
            if (command === 'get_profiles') return structuredClone(last);
            if (command === 'check_profiles') return judge(args.config, last);
            if (command === 'save_profiles') return save(args.config, args.finished);
            if (command === 'try_hotkeys') return tried.push(args.profile) && args.profile !== null;
            if (command === 'turn_on_plugin') return turnOn(args.id);
            if (command === 'show_plugin') return shown.push(args.id) > 0;
            // A copy, as from another process.
            return structuredClone(answers[command] ?? null);
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
      });
    },
    { ...ANSWERS, ...change },
  );
}
