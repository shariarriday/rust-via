import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { UsageSettings, UsageStatus } from '$lib/lighting/usage';
import type { DisplayInfo, ProfilesConfig, ProfilesStatus } from '$lib/profiles/model';

/** A VIA keyboard found by the desktop app. */
export interface NativeKeyboardInfo {
  readonly path: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly name: string;
}

/**
 * What the desktop app's Rust core offers the UI. Absent when the UI runs in a
 * plain browser (development and demo), where only the simulated keyboard works.
 */
export interface Native {
  /** The keyboard the Rust core is connected to, if any. */
  keyboard(): Promise<NativeKeyboardInfo | null>;
  /** Called whenever a keyboard is plugged in or removed. Resolves to an unsubscribe function. */
  onKeyboardChanged(listener: (info: NativeKeyboardInfo | null) => void): Promise<() => void>;
  /** Sends one VIA command and resolves with the keyboard's 32-byte reply. */
  viaRequest(command: Uint8Array): Promise<Uint8Array>;
  getProfiles(): Promise<ProfilesConfig>;
  /** Checks and saves profiles; rejects with a message naming what is wrong. */
  saveProfiles(config: ProfilesConfig): Promise<void>;
  pauseProfiles(paused: boolean): Promise<void>;
  profilesStatus(): Promise<ProfilesStatus>;
  onProfilesStatus(listener: (status: ProfilesStatus) => void): Promise<() => void>;
  /** The displays the keyboard's colour can follow, the primary one first. */
  screenDisplays(): Promise<DisplayInfo[]>;
  usageStatus(): Promise<UsageStatus>;
  saveUsage(settings: UsageSettings): Promise<void>;
}

/** The Rust core of the desktop app, or null in a plain browser. */
export function tauriNative(): Native | null {
  if (!isTauri()) return null;
  return {
    keyboard: () => invoke<NativeKeyboardInfo | null>('keyboard'),
    onKeyboardChanged: (listener) =>
      listen<NativeKeyboardInfo | null>('keyboard-changed', (event) => listener(event.payload)),
    viaRequest: async (command) =>
      Uint8Array.from(await invoke<number[]>('via_request', { command: Array.from(command) })),
    getProfiles: () => invoke<ProfilesConfig>('get_profiles'),
    saveProfiles: (config) => invoke('save_profiles', { config }),
    pauseProfiles: (paused) => invoke('pause_profiles', { paused }),
    profilesStatus: () => invoke<ProfilesStatus>('profiles_status'),
    onProfilesStatus: (listener) =>
      listen<ProfilesStatus>('profiles-status', (event) => listener(event.payload)),
    screenDisplays: () => invoke<DisplayInfo[]>('screen_displays'),
    usageStatus: () => invoke<UsageStatus>('usage_status'),
    saveUsage: (settings) => invoke('save_usage', { settings }),
  };
}
