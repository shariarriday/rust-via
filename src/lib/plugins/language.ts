/** A language the computer can type in. */
export interface Language {
  /** Such as `en-US`, or `us` on Linux. */
  readonly code: string;
  readonly name: string;
}

/** Settings of the keyboard language plugin (src-tauri/src/plugins/language.rs). */
export interface LanguageSettings {
  /** Others leave the lights as they are. */
  languages: { language: string; name: string; color: string }[];
  bar: boolean;
  keys: boolean;
}

export interface LanguageReadings {
  /** The one in use, when the desktop tells. */
  readonly now: Language | null;
}

export const DEFAULT_LANGUAGE: LanguageSettings = { languages: [], bar: true, keys: true };
