import type { Choice } from '$lib/profiles/actions';

/**
 * A setting a plugin describes instead of having an editor of its own, an external one in its
 * `plugin.json` (src-tauri/src/plugins/fields.rs).
 */
export type Field = { readonly key: string; readonly label: string } & (
  | { readonly type: 'text' | 'switch' | 'color' }
  | {
      readonly type: 'number';
      readonly min: number;
      readonly max: number;
      readonly step: number;
      readonly unit: string;
    }
  | { readonly type: 'choice'; readonly choices: readonly Choice[] }
);
