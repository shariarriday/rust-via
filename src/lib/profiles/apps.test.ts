import { describe, expect, it } from 'vitest';
import { goesOn, isListed, programOf, suggestApps, type InstalledApp } from './apps';

const app = (name: string, program: string | null): InstalledApp => ({
  name,
  program,
  switches: program !== null,
});
const APPS: InstalledApp[] = [
  app('Control Panel', null),
  app('Éditeur', 'gedit'),
  app('Firefox', 'firefox.exe'),
  app('Google Chrome', 'chrome.exe'),
  app('Word', 'WINWORD.EXE'),
  app('WordPad', 'wordpad.exe'),
];

describe('apps', () => {
  const names = (typed: string, fills: 'name' | 'program' = 'name') =>
    suggestApps(APPS, typed, fills).map(({ name }) => name);

  it('are found by name or program, those that begin with it first', () => {
    expect(names('')).toEqual(APPS.map(({ name }) => name));
    expect(names(' wor')).toEqual(['Word', 'WordPad']);
    expect(names('c')).toEqual(['Control Panel', 'Google Chrome']);
    expect(names('winword')).toEqual(['Word']);
    expect(names('EDIT')).toEqual(['Éditeur']);
    expect(names('C:\\Games\\a.exe')).toEqual([]);
  });

  it('fill in what is needed', () => {
    const [word] = suggestApps(APPS, 'word', 'name');
    expect(word).toEqual({ value: 'Word', name: 'Word', hint: 'WINWORD.EXE' });
    expect(suggestApps(APPS, 'word', 'program')[0]?.value).toBe('WINWORD.EXE');
    // It can be opened, but nobody knows its windows.
    expect(names('control')).toEqual(['Control Panel']);
    expect(names('control', 'program')).toEqual([]);
  });

  it('come after those seen lately, each once', () => {
    const found = suggestApps(APPS, '', 'program', ['winword.exe', 'my-tool.exe']);
    expect(found.slice(0, 3)).toEqual([
      { value: 'winword.exe', name: 'Word', hint: 'winword.exe' },
      { value: 'my-tool.exe', name: 'my-tool.exe', hint: '' },
      { value: 'gedit', name: 'Éditeur', hint: 'gedit' },
    ]);
    expect(found.filter(({ name }) => name === 'Word')).toHaveLength(1);
  });

  it('are in the list by the names that open them', () => {
    for (const known of [' word ', 'winword', 'Firefox.exe', 'éditeur', 'Control Panel']) {
      expect(isListed(APPS, known), known).toBe(true);
    }
    // The desktop app would start a program of that name instead.
    for (const other of ['editeur', 'word.exe', 'logoff', '']) {
      expect(isListed(APPS, other), other).toBe(false);
    }
  });

  it('go on to the next window where the desktop app can do that', () => {
    for (const does of ['word', 'winword', 'my-tool', '']) expect(goesOn(APPS, does)).toBe(true);
    for (const does of ['Control Panel', 'https://example.com']) {
      expect(goesOn(APPS, does)).toBe(false);
    }
    const nowhere = APPS.map((app) => ({ ...app, switches: false }));
    for (const does of ['word', 'my-tool', '']) expect(goesOn(nowhere, does)).toBe(false);
    expect(goesOn([], '')).toBe(false);
  });

  it('are meant when their name is typed', () => {
    expect(programOf(APPS, 'word ')).toBe('WINWORD.EXE');
    expect(programOf(APPS, 'editeur')).toBe('gedit');
    // These are programs already, or nothing that is known.
    for (const typed of ['firefox', 'Control Panel', 'code.exe', '']) {
      expect(programOf(APPS, typed)).toBe(typed);
    }
  });
});
