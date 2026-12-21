import { describe, expect, it } from 'vitest';
import { MemoryStorage } from '../../test/fixtures';
import { NUT65_DEFINITION } from './builtin';
import nut65 from './builtin/nut65.json';
import { DefinitionError } from './errors';
import { DEFINITIONS_STORAGE_KEY, DefinitionRegistry } from './registry';

const other = {
  name: 'Other',
  vendorId: '0x1111',
  productId: '0x2222',
  matrix: { rows: 1, cols: 1 },
  layouts: { keymap: [['0,0']] },
  menus: [],
};

describe('DefinitionRegistry', () => {
  it('finds built-in definitions', () => {
    const registry = new DefinitionRegistry(null, [NUT65_DEFINITION]);
    expect(registry.find(0x342d, 0xe51a)).toEqual({
      definition: NUT65_DEFINITION,
      source: 'builtin',
    });
    expect(registry.find(1, 2)).toBeNull();
  });

  it('adds, persists and restores user definitions', () => {
    const storage = new MemoryStorage();
    const registry = new DefinitionRegistry(storage, [NUT65_DEFINITION]);
    registry.add(other);
    expect(registry.find(0x1111, 0x2222)?.source).toBe('user');
    expect(storage.getItem(DEFINITIONS_STORAGE_KEY)).toContain('Other');

    const restored = new DefinitionRegistry(storage, [NUT65_DEFINITION]);
    expect(restored.find(0x1111, 0x2222)?.definition.name).toBe('Other');
    expect(restored.list().map((entry) => entry.source)).toEqual(['user', 'builtin']);
  });

  it('lets user definitions override built-ins until removed', () => {
    const registry = new DefinitionRegistry(new MemoryStorage(), [NUT65_DEFINITION]);
    registry.add({ ...nut65, name: 'NUT65 custom' });
    expect(registry.find(0x342d, 0xe51a)?.definition.name).toBe('NUT65 custom');
    expect(registry.remove(0x342d, 0xe51a)).toBe(true);
    expect(registry.remove(0x342d, 0xe51a)).toBe(false);
    expect(registry.find(0x342d, 0xe51a)?.source).toBe('builtin');
  });

  it('rejects invalid definitions and ignores corrupt storage', () => {
    const storage = new MemoryStorage();
    const registry = new DefinitionRegistry(storage, []);
    expect(() => registry.add({ name: 'bad' })).toThrow(DefinitionError);

    storage.setItem(DEFINITIONS_STORAGE_KEY, 'not json');
    expect(new DefinitionRegistry(storage, []).list()).toEqual([]);
    storage.setItem(DEFINITIONS_STORAGE_KEY, JSON.stringify({ a: { name: 'broken' } }));
    expect(new DefinitionRegistry(storage, []).list()).toEqual([]);
  });

  it('survives storage that refuses writes', () => {
    const storage = {
      getItem: () => null,
      setItem: () => {
        throw new Error('quota');
      },
    };
    const registry = new DefinitionRegistry(storage, []);
    expect(() => registry.add(other)).not.toThrow();
    expect(registry.find(0x1111, 0x2222)).not.toBeNull();
  });
});
