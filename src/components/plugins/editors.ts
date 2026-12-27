import type { Component } from 'svelte';
import type { PluginStatus } from '$lib/plugins/model';
import type { PluginDraft, PluginsStore } from '$lib/state/plugins.svelte';
import AmbientEditor from './AmbientEditor.svelte';
import JsonEditor from './JsonEditor.svelte';
import MusicEditor from './MusicEditor.svelte';
import ProgressEditor from './ProgressEditor.svelte';
import SystemEditor from './SystemEditor.svelte';
import UsageEditor from './UsageEditor.svelte';

/** What every settings editor gets. It edits `draft.settings`, which applies by itself. */
export interface EditorProps {
  draft: PluginDraft;
  plugin: PluginStatus;
  store: PluginsStore;
}

/** Editors by plugin id. Plugins without one are edited as JSON. */
const EDITORS: Readonly<Record<string, Component<EditorProps>>> = {
  progress: ProgressEditor,
  usage: UsageEditor,
  music: MusicEditor,
  system: SystemEditor,
  ambient: AmbientEditor,
};

export const editorOf = (id: string): Component<EditorProps> => EDITORS[id] ?? JsonEditor;
