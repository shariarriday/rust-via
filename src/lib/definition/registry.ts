import { parseDefinition } from './parse';
import { vendorProductId, type KeyboardDefinition } from './types';

export type DefinitionSource = 'builtin' | 'user';

export interface RegisteredDefinition {
  readonly definition: KeyboardDefinition;
  readonly source: DefinitionSource;
}

type KeyValueStorage = Pick<Storage, 'getItem' | 'setItem'>;

export const DEFINITIONS_STORAGE_KEY = 'nut65-configurator.definitions.v1';

/**
 * Knows which VIA definition belongs to which keyboard. Ships with built-in
 * definitions; users can add their own (e.g. for a firmware variant), which
 * are persisted in local storage and take precedence over built-ins.
 */
export class DefinitionRegistry {
  private readonly builtins = new Map<number, KeyboardDefinition>();
  private readonly user = new Map<number, { raw: unknown; definition: KeyboardDefinition }>();

  constructor(
    private readonly storage: KeyValueStorage | null,
    builtins: readonly KeyboardDefinition[],
  ) {
    for (const definition of builtins) {
      this.builtins.set(vendorProductId(definition.vendorId, definition.productId), definition);
    }
    this.restore();
  }

  find(vendorId: number, productId: number): RegisteredDefinition | null {
    const id = vendorProductId(vendorId, productId);
    const user = this.user.get(id);
    if (user) return { definition: user.definition, source: 'user' };
    const builtin = this.builtins.get(id);
    return builtin ? { definition: builtin, source: 'builtin' } : null;
  }

  /** Validates, stores and returns a user-supplied definition. */
  add(raw: unknown): KeyboardDefinition {
    const definition = parseDefinition(raw);
    this.user.set(vendorProductId(definition.vendorId, definition.productId), { raw, definition });
    this.persist();
    return definition;
  }

  /** Removes a user definition. Built-ins cannot be removed. */
  remove(vendorId: number, productId: number): boolean {
    const removed = this.user.delete(vendorProductId(vendorId, productId));
    if (removed) this.persist();
    return removed;
  }

  list(): RegisteredDefinition[] {
    return [
      ...[...this.user.values()].map(({ definition }) => ({
        definition,
        source: 'user' as const,
      })),
      ...[...this.builtins.values()].map((definition) => ({
        definition,
        source: 'builtin' as const,
      })),
    ];
  }

  private restore(): void {
    if (!this.storage) return;
    let stored: unknown;
    try {
      stored = JSON.parse(this.storage.getItem(DEFINITIONS_STORAGE_KEY) ?? '{}');
    } catch {
      return;
    }
    if (typeof stored !== 'object' || stored === null) return;
    for (const raw of Object.values(stored)) {
      try {
        const definition = parseDefinition(raw);
        this.user.set(vendorProductId(definition.vendorId, definition.productId), {
          raw,
          definition,
        });
      } catch {
        // Ignore entries that no longer validate.
      }
    }
  }

  private persist(): void {
    if (!this.storage) return;
    const data = Object.fromEntries([...this.user].map(([id, { raw }]) => [String(id), raw]));
    try {
      this.storage.setItem(DEFINITIONS_STORAGE_KEY, JSON.stringify(data));
    } catch {
      // Storage can be full or disabled; the definition still works this session.
    }
  }
}
