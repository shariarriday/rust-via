import type { KeyboardDefinition } from '$lib/definition/types';
import type { KeyboardModel } from '$lib/device/model';

/*
 * A layer on the screen while its key is held. The desktop app finds out which
 * layer it is (src-tauri/src/layers.rs); the overlay draws it.
 */

/** Whether and how one model of keyboard shows its layers. */
export interface LayerOverlaySettings {
  vendorId: number;
  productId: number;
  /** The size of the switch matrix, which the core cannot know by itself. */
  rows: number;
  cols: number;
  enabled: boolean;
  /** Milliseconds to hold a layer key before its layer shows. */
  delay: number;
  /** The layer that is typed on while no layer key is held. */
  base: number;
}

export interface LayerOverlayStatus {
  /** Null for a keyboard that never had it turned on. */
  readonly settings: LayerOverlaySettings | null;
  /** Why no layer shows. */
  readonly problem: string | null;
}

/** A layer in the overlay, and those that show through where it has nothing, the topmost first. */
export interface ShownLayer {
  readonly layer: number;
  readonly below: readonly number[];
}

/** What the overlay's window shows (src-tauri/src/overlay.rs). */
export type OverlayView =
  | { readonly show: 'hotkeys' }
  | ({ readonly show: 'layer' } & ShownLayer)
  /** What a hotkey did, or why it failed. */
  | { readonly show: 'label'; readonly text: string; readonly failed: boolean };

/** Shows layers on the screen, for the keyboard the core is connected to. */
export interface LayerBackend {
  layerOverlay(): Promise<LayerOverlayStatus>;
  /** Checks and saves settings; rejects with a message naming what is wrong. */
  configureLayerOverlay(settings: LayerOverlaySettings): Promise<void>;
  /** What the overlay's window should show now; null for nothing. */
  overlayView(): Promise<OverlayView | null>;
}

/** The settings of a keyboard: what was saved, or how it begins. */
export function layerSettings(
  { vendorId, productId, matrix }: KeyboardDefinition,
  model: KeyboardModel,
  saved: LayerOverlaySettings | null,
): LayerOverlaySettings {
  return {
    enabled: false,
    delay: 250,
    base: model.baseLayers[0] ?? 0,
    ...saved,
    vendorId,
    productId,
    rows: matrix.rows,
    cols: matrix.cols,
  };
}
