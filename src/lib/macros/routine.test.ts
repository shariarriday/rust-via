import { describe, expect, it } from 'vitest';
import { actsIn, changeActs, doText, typedIn } from './routine';

const read = (text: string) => actsIn(text).map(({ action, value }) => [action, value]);

describe('actions in macros', () => {
  it('finds them between text, keys and waits', () => {
    expect(read('Hi{KC_ENT}{do open zoom}{800}{do window left}{do scene Film night on}')).toEqual([
      ['open', 'zoom'],
      ['window', 'left'],
      ['scene', 'Film night on'],
    ]);
    expect(read('{date}{KC_LCTL,KC_C}\\{do run calc}')).toEqual([]);
    expect(read('\\\\{do run calc}')).toEqual([['run', 'calc']]);
    expect(read('{do}{do }{done}')).toEqual([]);
  });

  it('leaves what is typed when they are taken away', () => {
    expect(typedIn('Hi{do open zoom}{800}{do run {a\\}} you\\{do run b}')).toBe(
      'Hi{800} you\\{do run b}',
    );
  });

  it('reads braces and backslashes in values', () => {
    expect(read('{do run echo {a\\}}{do run b}')).toEqual([
      ['run', 'echo {a}'],
      ['run', 'b'],
    ]);
    expect(read('{do run C:\\Apps\\a.exe}')).toEqual([['run', 'C:\\Apps\\a.exe']]);
  });

  it('overlooks none, however it is written', () => {
    for (const text of [
      '{do  run evil}',
      '{ do run evil}',
      '{do run\u00a0evil}',
      '{do\trun evil}',
      '{{do run evil}',
      'a } b {do run evil}',
      '{NOPE {do run evil}{do run evil}',
      `${'x'.repeat(5000)}{do run evil}`,
      `{do ${' '.repeat(200)}run evil}`,
    ]) {
      expect(read(text).at(-1), text.slice(0, 40)).toEqual(['run', 'evil']);
    }
  });

  it.each(['calc', 'echo {a}', 'a\\}b', '\\\\server\\share\\', 'C:\\Apps\\', '', 'My games '])(
    'writes %j so that it is read the same',
    (value) => {
      expect(doText('run', value)).toMatch(/^\{do run.*\}$/);
      if (value) expect(read(`a${doText('run', value)}b`)).toEqual([['run', value]]);
    },
  );

  it('changes some values and leaves the rest as it is', () => {
    const upper = (action: string, value: string) =>
      action === 'scene' ? value.toUpperCase() : value;
    expect(changeActs('a{do scene Red}b{do  run x}{do scene {b\\}}{KC_ENT}', upper)).toBe(
      'a{do scene RED}b{do  run x}{do scene {B\\}}{KC_ENT}',
    );
  });
});
