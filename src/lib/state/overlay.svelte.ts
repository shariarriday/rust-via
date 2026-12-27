import { resolveLayout, type ResolvedLayout } from '$lib/definition/layout';
import { unpackLayoutOptions } from '$lib/definition/layout-options';
import type { DefinitionRegistry } from '$lib/definition/registry';
import { CommandChannel } from '$lib/hid/command-channel';
import { KeycodeCodec } from '$lib/keycodes/codec';
import type { Native } from '$lib/native';
import { NativeKeyboard } from '$lib/native/keyboard';
import type { References } from '$lib/profiles/actions';
import { hotkeysNow, keyOf } from '$lib/profiles/hotkeys';
import type { Binding } from '$lib/profiles/model';
import { KeyboardService } from '$lib/services/keyboard-service';
import { ViaClient } from '$lib/via/client';

/** The keyboard as it is drawn: its keys and what the first layer has on them. */
export interface Board {
  readonly layout: ResolvedLayout;
  readonly codec: KeycodeCodec;
  readonly keys: readonly (readonly number[])[];
}

/** What the overlay shows: the hotkeys that work right now, and the keyboard. */
export class OverlayStore {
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
  });
  board = $state.raw<Board | null>(null);

  constructor(
    private readonly native: Native,
    private readonly registry: DefinitionRegistry,
  ) {}

  /** Shows what is true now, each time the window appears. */
  async refresh(): Promise<void> {
    const [{ profiles, macros, scenes }, status, plugins] = await Promise.all([
      this.native.getProfiles(),
      this.native.profilesStatus(),
      this.native.plugins(),
    ]);
    this.profile = status.profile ?? '';
    this.app = status.app ?? '';
    this.references = { macros, plugins, profiles, scenes, outputs: [] };
    this.hotkeys = hotkeysNow(profiles, status.profile);
    this.board = await this.readBoard().catch(() => null);
    this.loaded = true;
  }

  /** The hotkeys on a key by itself, and whether shortcuts use it too. */
  on(code: number): { alone: readonly Binding[]; shared: boolean } {
    const here = this.hotkeys.filter(({ trigger }) => this.codeOf(trigger) === code && code > 0);
    const alone = here.filter(({ trigger }) => !trigger.includes('+'));
    return { alone, shared: here.length > alone.length };
  }

  /** Hotkeys that a picture of the keyboard has no room or no key for, such as F1 on a small one. */
  get listed(): readonly Binding[] {
    const drawn = this.board?.keys.flat() ?? [];
    return this.hotkeys.filter(
      ({ trigger }) => trigger.includes('+') || !drawn.includes(this.codeOf(trigger)),
    );
  }

  private codeOf(trigger: string): number {
    try {
      return this.board?.codec.parse(`KC_${keyOf(trigger).toUpperCase()}`) ?? 0;
    } catch {
      return 0;
    }
  }

  private async readBoard(): Promise<Board | null> {
    const info = await this.native.keyboard();
    const definition = info && this.registry.find(info.vendorId, info.productId)?.definition;
    if (!definition) return null;
    const keyboard = new NativeKeyboard(this.native, info);
    await keyboard.open();
    const client = await ViaClient.connect(new CommandChannel(keyboard));
    const [keys] = await new KeyboardService(client, definition).readKeymap(1);
    const options = definition.layoutOptions.length ? await client.getLayoutOptions() : 0;
    return {
      layout: resolveLayout(
        definition.keys,
        unpackLayoutOptions(options, definition.layoutOptions),
      ),
      codec: new KeycodeCodec({
        protocolVersion: client.protocolVersion,
        customKeycodes: definition.customKeycodes,
      }),
      keys: keys ?? [],
    };
  }
}
