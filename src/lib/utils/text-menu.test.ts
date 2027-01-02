import { afterEach, describe, expect, it } from 'vitest';
import { isOnText } from './text-menu';

describe('isOnText', () => {
  afterEach(() => document.body.replaceChildren());

  const isOn = (target: Element) => {
    const event = new MouseEvent('contextmenu', { bubbles: true });
    target.dispatchEvent(event);
    return isOnText(event);
  };
  const add = (html: string) => {
    document.body.innerHTML = html;
    return document.body.firstElementChild!;
  };

  it('counts what is selected in a field that can only be read', () => {
    for (const html of ['<textarea readonly>{}</textarea>', '<input readonly value="{}" />']) {
      const field = add(html) as HTMLInputElement | HTMLTextAreaElement;
      field.setSelectionRange(0, 0);
      expect(isOn(field), html).toBe(false);
      field.setSelectionRange(0, 2);
      expect(isOn(field), html).toBe(true);
    }
  });

  it('counts a field to type in, and nothing that has no text', () => {
    expect(isOn(add('<input />'))).toBe(true);
    expect(isOn(add('<input type="checkbox" readonly />'))).toBe(false);
    expect(isOn(add('<button>Reset</button>'))).toBe(false);
  });
});
