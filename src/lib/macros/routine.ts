/*
 * What macros of this computer do besides typing: `{do open zoom}{800}{do window left}`.
 * The desktop app reads and does it (src-tauri/src/macros.rs). In a value, `\}` is a "}",
 * and any other "\" is itself.
 */

/** An action in macro text, and where it is. */
export interface MacroAct {
  readonly action: string;
  readonly value: string;
  readonly start: number;
  readonly end: number;
}

/** Reads up to the closing brace. */
function closed(text: string, start: number): { body: string; end: number } | null {
  let body = '';
  for (let i = start; i < text.length; i++) {
    if (text[i] === '}') return { body, end: i + 1 };
    if (text[i] === '\\' && text[i + 1] === '}') i++;
    body += text[i]!;
  }
  return null;
}

/**
 * Finds the actions in macro text. What a restored backup starts is told by this, so it
 * takes for an action whatever the desktop app does, and rather more than less.
 */
export function actsIn(text: string): MacroAct[] {
  const acts: MacroAct[] = [];
  const begins = /\s*do\s/y;
  for (let i = 0; i < text.length; i++) {
    if (text[i] === '\\' && /[{\\]/.test(text[i + 1] ?? '')) {
      i++;
      continue;
    }
    begins.lastIndex = i + 1;
    const token = text[i] === '{' && begins.test(text) ? closed(text, i + 1) : null;
    if (!token) continue;
    const parts = /^\s*do\s+(\S+)\s?([\s\S]*)$/.exec(token.body);
    if (parts) {
      // The space after a last "\" only keeps it from the brace.
      const value = parts[2]!.replace(/\\ $/, '\\');
      acts.push({ action: parts[1]!, value, start: i, end: token.end });
    }
    i = token.end - 1;
  }
  return acts;
}

/** Writes an action as macro text. */
export function doText(action: string, value: string): string {
  const safe = value.replace(/\}/g, '\\}').replace(/\\$/, '\\ ');
  return `{do ${action}${safe && ` ${safe}`}}`;
}

/** Gives the actions in macro text other values. The rest stays as it was written. */
export function changeActs(
  text: string,
  change: (action: string, value: string) => string,
): string {
  let changed = text;
  for (const { action, value, start, end } of actsIn(text).reverse()) {
    const next = change(action, value);
    if (next !== value)
      changed = changed.slice(0, start) + doText(action, next) + changed.slice(end);
  }
  return changed;
}
