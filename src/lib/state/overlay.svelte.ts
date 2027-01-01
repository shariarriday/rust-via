import { resolveLayout, type ResolvedLayout } from '$lib/definition/layout';
import { unpackLayoutOptions } from '$lib/definition/layout-options';
import type { DefinitionRegistry } from '$lib/definition/registry';
import { CommandChannel } from '$lib/hid/command-channel';
import { KeycodeCodec } from '$lib/keycodes/codec';
import type { KeyboardModel } from '$lib/device/model';
import { modelOf } from '$lib/device/models';
import type { OverlayView, ShownLayer } from '$lib/layers/model';
import type { Native } from '$lib/native';
import { NativeKeyboard } from '$lib/native/keyboard';
import type { References } from '$lib/profiles/actions';
import { hotkeysNow, keyOf, ordinaryKeys, withoutUnfinished } from '$lib/profiles/hotkeys';
import type { Binding } from '$lib/profiles/model';
import { KeyboardService } from '$lib/services/keyboard-service';
import { browserStorage } from '$lib/utils/storage';
import { ViaClient } from '$lib/via/client';
import type { Keymap } from '$lib/via/keymap';
import { LegendsStore } from './legends.svelte';

/** The keyboard as it is drawn, and what its keys do. */
export interface Board {
  readonly layout: ResolvedLayout;
  readonly codec: KeycodeCodec;
  readonly model: KeyboardModel;
  /** The layer to show; for hotkeys the first one, which has the keys that people know. */
  readonly keys: readonly (readonly number[])[];
  /** The layers that show through where that one has nothing, the topmost first. */
  readonly below: Keymap;
}

/**
 * What the overlay shows: the hotkeys that work right now or a layer, on the keyboard, or a
 * label. The rest stays while something else shows, so that it is back at once.
 */
export class OverlayStore {
  /** Null while the window is hidden. */
  view = $state.raw<OverlayView | null>(null);
  /** The layer whose key is held; null for the hotkeys. */
  layer = $state.raw<ShownLayer | null>(null);
  loaded = $state(false);
  profile = $state('');
  app = $state('');
  hotkeys = $state.raw<readonly Binding[]>([]);
  references = $state.raw<References>({
    macros: [],
    plugins: [],
    profiles: [],
    scenes: [],
    outputs: [],
    layouts: [],
  });
  board = $state.raw<Board | null>(null);
  /** Counts refreshes, as a slow one must not undo a later one. */
  private turn = 0;
  private readonly legends: LegendsStore;

  constructor(
    private readonly native: Native,
    private readonly registry: DefinitionRegistry,
  ) {
    this.legends = new LegendsStore(native, browserStorage());
  }

  /** Shows what is true now, each time the window appears. */
  async refresh(view: OverlayView | null): Promise<void> {
    const turn = ++this.turn;
    this.view = view;
    if (!view || view.show === 'label') return;
    const layer = view.show === 'layer' ? view : null;
    // Rather nothing for a moment than what was there last time.
    if (layer?.layer !== this.layer?.layer) this.loaded = false;
    this.layer = layer;
    const [{ profiles, macros, scenes }, status, plugins, board] = await Promise.all([
      this.readProfiles(),
      this.native.profilesStatus(),
      this.native.plugins(),
      this.readBoard(layer).catch(() => null),
      this.legends.refresh(),
    ]);
    if (turn !== this.turn) return;
    this.profile = status.profile ?? '';
    this.app = status.app ?? '';
    this.references = { macros, plugins, profiles, scenes, outputs: [], layouts: [] };
    this.hotkeys = hotkeysNow(profiles, status.profile);
    this.board = board;
    this.loaded = true;
  }

  /** What is unfinished does nothing yet, and so is not shown. */
  private async readProfiles() {
    const config = await this.native.getProfiles();
    const matters = await this.native.checkProfiles(config);
    return { ...config, profiles: withoutUnfinished(config.profiles, matters) };
  }

  /** The hotkeys on a key by itself, and whether shortcuts use it too. */
  on(code: number): { alone: readonly Binding[]; shared: boolean } {
    const uses = (name: string) => code > 0 && this.codeOf(name) === code;
    const here = this.hotkeys.filter(({ trigger }) => ordinaryKeys(trigger).some(uses));
    const alone = here.filter(({ trigger }) => !trigger.includes('+'));
    return { alone, shared: here.length > alone.length };
  }

  /** Hotkeys that a picture of the keyboard has no room or no key for, such as F1 on a small one. */
  get listed(): readonly Binding[] {
    const drawn = this.board?.keys.flat() ?? [];
    return this.hotkeys.filter(
      ({ trigger }) => trigger.includes('+') || !drawn.includes(this.codeOf(keyOf(trigger))),
    );
  }

  private codeOf(name: string): number {
    try {
      return this.board?.codec.parse(`KC_${name.toUpperCase()}`) ?? 0;
    } catch {
      return 0;
    }
  }

  private async readBoard(shown: ShownLayer | null): Promise<Board | null> {
    const info = await this.native.keyboard();
    const definition = info && this.registry.find(info.vendorId, info.productId)?.definition;
    if (!definition) return null;
    const keyboard = new NativeKeyboard(this.native, info);
    await keyboard.open();
    const client = await ViaClient.connect(new CommandChannel(keyboard));
    const service = new KeyboardService(client, definition);
    const keys = await service.readLayer(shown?.layer ?? 0);
    const below: number[][][] = [];
    for (const layer of shown?.below ?? []) below.push(await service.readLayer(layer));
    const options = definition.layoutOptions.length ? await client.getLayoutOptions() : 0;
    return {
      layout: resolveLayout(
        definition.keys,
        unpackLayoutOptions(options, definition.layoutOptions),
      ),
      codec: new KeycodeCodec({
        protocolVersion: client.protocolVersion,
        customKeycodes: definition.customKeycodes,
        legends: this.legends.shown,
      }),
      model: modelOf(definition.vendorId, definition.productId),
      keys,
      below,
    };
  }
}
