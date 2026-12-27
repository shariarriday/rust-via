import { mount } from 'svelte';
import Overlay from './components/overlay/Overlay.svelte';
import { BUILTIN_DEFINITIONS } from '$lib/definition/builtin';
import { DefinitionRegistry } from '$lib/definition/registry';
import { tauriNative } from '$lib/native';
import { browserStorage } from '$lib/utils/storage';
import './app.css';

const target = document.getElementById('app');
const native = tauriNative();
if (!target || !native) throw new Error('This page is for the desktop app.');

const registry = new DefinitionRegistry(browserStorage(), BUILTIN_DEFINITIONS);
mount(Overlay, { target, props: { native, registry } });
