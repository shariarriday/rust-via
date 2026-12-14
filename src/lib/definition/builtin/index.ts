import { parseDefinition } from '../parse';
import type { KeyboardDefinition } from '../types';
import nut65 from './nut65.json';

/** The Weikav NUT65 VIA definition, exactly as published by the vendor. */
export const NUT65_DEFINITION: KeyboardDefinition = parseDefinition(nut65);

/** Definitions that ship with the app. */
export const BUILTIN_DEFINITIONS: readonly KeyboardDefinition[] = [NUT65_DEFINITION];
