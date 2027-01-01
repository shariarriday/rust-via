import type { Component } from 'svelte';
import { SCREEN_LIGHT, type PluginStatus } from '$lib/plugins/model';
import type { Draft } from '$lib/state/draft.svelte';
import type { PluginsStore } from '$lib/state/plugins.svelte';
import type { ProfilesStore } from '$lib/state/profiles.svelte';
import FieldsEditor from './FieldsEditor.svelte';
import JsonEditor from './JsonEditor.svelte';
import LanguageEditor from './LanguageEditor.svelte';
import MicrophoneEditor from './MicrophoneEditor.svelte';
import MusicEditor from './MusicEditor.svelte';
import NotificationsEditor from './NotificationsEditor.svelte';
import ProgressEditor from './ProgressEditor.svelte';
import ScreenLightEditor from './ScreenLightEditor.svelte';
import SignalsEditor from './SignalsEditor.svelte';
import SystemEditor from './SystemEditor.svelte';
import TimerEditor from './TimerEditor.svelte';
import UsageEditor from './UsageEditor.svelte';

/** What some plugins need to know besides their own settings. */
export interface Surroundings {
  /** Only the desktop app has them. */
  profiles?: ProfilesStore | null;
  /** The keys for the music mode of the light bar itself: see `musicKeys`. */
  musicKeys?: string | null;
}

/** What every settings editor gets. It edits `draft.settings`, which applies by itself. */
export interface EditorProps extends Surroundings {
  draft: Draft;
  plugin: PluginStatus;
  store: PluginsStore;
}

/** Editors by plugin id. */
const EDITORS: Readonly<Record<string, Component<EditorProps>>> = {
  signals: SignalsEditor,
  microphone: MicrophoneEditor,
  notifications: NotificationsEditor,
  timer: TimerEditor,
  progress: ProgressEditor,
  usage: UsageEditor,
  music: MusicEditor,
  system: SystemEditor,
  language: LanguageEditor,
  [SCREEN_LIGHT]: ScreenLightEditor,
};

/** Other plugins get a form when they describe their settings, and JSON when they do not. */
export const editorOf = ({ id, fields }: PluginStatus): Component<EditorProps> =>
  EDITORS[id] ?? (fields.length ? FieldsEditor : JsonEditor);
