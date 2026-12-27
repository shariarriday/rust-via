import type { Component } from 'svelte';
import type { PluginStatus } from '$lib/plugins/model';
import type { Draft } from '$lib/state/draft.svelte';
import type { PluginsStore } from '$lib/state/plugins.svelte';
import AmbientEditor from './AmbientEditor.svelte';
import FieldsEditor from './FieldsEditor.svelte';
import JsonEditor from './JsonEditor.svelte';
import LanguageEditor from './LanguageEditor.svelte';
import MicrophoneEditor from './MicrophoneEditor.svelte';
import MusicEditor from './MusicEditor.svelte';
import NotificationsEditor from './NotificationsEditor.svelte';
import ProgressEditor from './ProgressEditor.svelte';
import SignalsEditor from './SignalsEditor.svelte';
import SystemEditor from './SystemEditor.svelte';
import TimerEditor from './TimerEditor.svelte';
import UsageEditor from './UsageEditor.svelte';

/** What every settings editor gets. It edits `draft.settings`, which applies by itself. */
export interface EditorProps {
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
  ambient: AmbientEditor,
};

/** Other plugins get a form when they describe their settings, and JSON when they do not. */
export const editorOf = ({ id, fields }: PluginStatus): Component<EditorProps> =>
  EDITORS[id] ?? (fields.length ? FieldsEditor : JsonEditor);
