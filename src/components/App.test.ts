import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import App from '../App.svelte';
import { createDemoKeyboard } from '$lib/device/demo';
import { SimulatedKeyboard } from '$lib/device/simulated-keyboard';
import { KeycodeCodec } from '$lib/keycodes/codec';
import { played } from '../test/cable';
import { shareProfile } from '$lib/profiles/share';
import { FakeNative, newProfile } from '../test/fake-native';
import { freshNut65, nut65Keyboard } from '../test/fixtures';

const MYSTERY = {
  name: 'Mystery board',
  vendorId: '0x0001',
  productId: '0x0002',
  matrix: { rows: 1, cols: 1 },
  layouts: { keymap: [['0,0']] },
  menus: [],
};

const tabNames = () => screen.getAllByRole('tab').map((tab) => tab.textContent?.trim());

describe('App', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('offers the demo when running in a plain browser', () => {
    render(App, { props: { native: null } });
    expect(screen.getByText('Running in a browser')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument();
  });

  it('opens the demo keyboard and moves between sections', async () => {
    render(App, { props: { native: null } });
    await fireEvent.click(screen.getByRole('button', { name: 'Try the demo' }));

    const tabs = await screen.findByRole('tablist', { name: 'Sections' });
    expect(
      within(tabs)
        .getAllByRole('tab')
        .map((tab) => tab.textContent?.trim()),
    ).toEqual(['Keymap', 'Lighting', 'Live lights', 'Key tester', 'Settings']);
    expect(screen.getByText('Demo')).toBeInTheDocument();
    expect(screen.getByTestId('key-0-0')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    expect(await screen.findByLabelText('Brightness')).toBeInTheDocument();

    await fireEvent.keyDown(screen.getByRole('tab', { name: 'Lighting' }), { key: 'ArrowRight' });
    expect(screen.getByRole('tab', { name: 'Live lights' })).toHaveAttribute(
      'aria-selected',
      'true',
    );

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await waitFor(() =>
      expect(screen.getByRole('button', { name: 'Try the demo' })).toBeInTheDocument(),
    );
  });

  it('connects to the keyboard that is already plugged in', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
    expect(screen.queryByText('Demo')).not.toBeInTheDocument();

    // Per-app profiles live in the desktop app's Rust core.
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    expect(await screen.findByRole('navigation', { name: 'Profiles' })).toBeInTheDocument();
  });

  it('saves what is typed when the tab is left or the window loses the focus', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    const saved = () => native.profiles.profiles[0]?.name;
    const type = (value: string) =>
      fireEvent.input(screen.getByLabelText('Name'), { target: { value } });
    await screen.findByLabelText('Name');
    await type('Everywhere');
    expect(await screen.findByText('Saves when you leave this field.')).toBeVisible();
    expect(saved()).toBe('Default');
    // No tab has to be told apart meanwhile.
    expect(screen.getByRole('tab', { name: 'Profiles' })).toBeInTheDocument();
    await fireEvent.click(await screen.findByRole('tab', { name: 'Lighting' }));
    await waitFor(() => expect(saved()).toBe('Everywhere'));

    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    // It can still be undone.
    expect(screen.getByRole('button', { name: 'Undo' })).toBeEnabled();
    await type('All');
    await fireEvent.blur(window);
    await waitFor(() => expect(saved()).toBe('All'));
  });

  it('does not run half a command while the user looks for the rest', async () => {
    const native = new FakeNative();
    const begun = { trigger: { on: 'appFront', app: 'chrome.exe' }, action: 'run' } as const;
    native.profiles.rules = [{ ...begun, value: 'calc', enabled: true }];
    native.profiles.snippets = [{ typed: ';hi', text: 'Hello', enabled: true }];
    native.profiles.macros = [{ name: 'Greet', text: 'Hello' }];
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Hotkeys' }));
    const unfold = async (card: string) => {
      const region = within(await screen.findByRole('region', { name: card }));
      await fireEvent.click(region.getByRole('button', { expanded: false }));
    };
    const type = (label: string, value: string) =>
      fireEvent.input(screen.getByLabelText(label), { target: { value } });
    await unfold('Automations');
    await type('Action value', 'del C:\\tem');
    await fireEvent.blur(window);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(native.profiles.rules[0]?.value).toBe('calc');
    expect(screen.getByText('Saves when you leave this entry.')).toBeVisible();
    // Going on to another entry is another matter.
    await unfold('Text shortcuts');
    await waitFor(() => expect(native.profiles.rules[0]?.value).toBe('del C:\\tem'));

    await type('What takes its place', 'Hel');
    await fireEvent.blur(window);
    await unfold('Computer macros');
    await waitFor(() => expect(native.profiles.snippets[0]?.text).toBe('Hel'));
    await type('What Greet types', 'Hel');
    await fireEvent.blur(window);
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(native.profiles.macros[0]?.text).toBe('Hello');
    native.showWindow(false);
    await waitFor(() => expect(native.profiles.macros[0]?.text).toBe('Hel'));
  });

  it('rests while its window is closed, and is as it was afterwards', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    native.profiles.profiles.push(newProfile('Code', { apps: ['code'] }));
    const asked = vi.spyOn(native, 'viaRequest');
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    await fireEvent.click(await screen.findByRole('button', { name: /^Code/ }));
    await fireEvent.click(await screen.findByRole('tab', { name: 'Key tester' }));
    const goesOn = async () => {
      const before = asked.mock.calls.length;
      await waitFor(() => expect(asked.mock.calls.length).toBeGreaterThan(before + 2));
    };
    await goesOn();
    screen.getByRole('button', { name: 'Reset' }).focus();

    native.showWindow(false);
    await waitFor(() => expect(screen.queryByTestId('tested-count')).not.toBeInTheDocument());
    // One may still have been on its way.
    await new Promise((resolve) => setTimeout(resolve, 50));
    const closed = asked.mock.calls.length;
    await new Promise((resolve) => setTimeout(resolve, 200));
    expect(asked).toHaveBeenCalledTimes(closed);

    native.showWindow(true);
    expect(await screen.findByTestId('tested-count')).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: 'Key tester' })).toHaveFocus();
    await goesOn();
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    expect(screen.getByLabelText('Name')).toHaveValue('Code');
  });

  it('draws nothing after a start without a window, until it opens', async () => {
    const native = new FakeNative();
    native.open = false;
    render(App, { props: { native } });
    // The app itself is at work.
    expect(await screen.findByText(/^Closing this window/)).toBeInTheDocument();
    await waitFor(() => expect(native.unsaved).toBe(false));
    expect(screen.getByRole('tabpanel')).toBeEmptyDOMElement();
    const before = document.activeElement;
    native.showWindow(true);
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();
    // Nothing had the focus that could be given back.
    expect(before).toHaveFocus();
  });

  it('follows the keyboard while its window is closed', async () => {
    const native = new FakeNative();
    native.open = false;
    render(App, { props: { native } });
    native.plug(nut65Keyboard(), 'Desk');
    expect(await screen.findByText('Desk')).toBeInTheDocument();
    await waitFor(() => expect(tabNames()).toContain('Keymap'));
    expect(screen.queryByTestId('key-0-0')).not.toBeInTheDocument();
    native.showWindow(true);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('shows itself when the core cannot tell whether the window is open', async () => {
    const native = new FakeNative();
    native.windowShown = () => Promise.reject(new Error('no answer'));
    render(App, { props: { native } });
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();
  });

  it('saves a keyboard macro that is being typed when its window is closed', async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Keyboard macros', expanded: false }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'New macro' }));
    const text = await screen.findByLabelText('What M0 types');
    text.focus();
    await fireEvent.input(text, { target: { value: 'Hello' } });
    // Another window may have the focus by then, and that alone is not leaving it.
    vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    native.showWindow(false);
    await waitFor(() => expect(played(keyboard)).toBe('Hello'));
  });

  it('saves a name that was typed but not left when its window is closed', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    native.profiles.scenes = [{ name: 'Evening', lighting: [] }];
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Lighting' }));
    const name = await screen.findByDisplayValue<HTMLInputElement>('Evening');
    name.focus();
    await fireEvent.input(name, { target: { value: 'Late' } });
    // A browser does so by itself. Some do not when the field is just taken away.
    name.addEventListener('blur', () => void fireEvent.change(name));
    native.showWindow(false);
    await waitFor(() => expect(native.profiles.scenes[0]?.name).toBe('Late'));
    await waitFor(() => expect(name).not.toBeInTheDocument());
  });

  it('ends the key test when its window is closed', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    const tester = await screen.findByRole('tab', { name: 'Key tester' });
    await fireEvent.click(tester, { detail: 1 });
    expect(await screen.findByRole('button', { name: 'Stop testing' })).toBeInTheDocument();
    native.showWindow(false);
    await waitFor(() => expect(screen.queryByTestId('tested-count')).not.toBeInTheDocument());
    native.showWindow(true);
    expect(await screen.findByRole('button', { name: 'Start testing' })).toBeInTheDocument();
    expect(await fireEvent.keyDown(document.body, { key: 'Tab' })).toBe(true);
  });

  it('keeps a question, its answers and its focus while its window is closed', async () => {
    const native = new FakeNative();
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    const run = { trigger: 'F1', action: 'run', value: 'calc', when: 'press', enabled: true };
    const profile = newProfile('Code', { apps: ['code'], bindings: [run as never] });
    const text = JSON.stringify(shareProfile({ profile, macros: [], scenes: [] }));
    await fireEvent.change(await screen.findByLabelText('Profile file to import'), {
      target: { files: [new File([text], 'code.json')] },
    });
    const tick = await screen.findByRole('checkbox', { name: /^F1/ });
    expect(tick).not.toBeChecked();
    await fireEvent.click(tick);
    tick.focus();
    native.showWindow(false);
    await waitFor(() => expect(screen.getByRole('tabpanel')).toBeEmptyDOMElement());
    native.showWindow(true);
    await screen.findByLabelText('Profile file to import');
    expect(tick).toBeChecked();
    expect(tick).toHaveFocus();
    await fireEvent.click(screen.getByRole('button', { name: 'Add profile' }));
    await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument());
    expect(native.profiles.profiles[1]?.bindings[0]?.enabled).toBe(true);
  });

  it('is as large as the user wants, also after a start', async () => {
    const native = new FakeNative();
    const { unmount } = render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Settings' }));
    expect(await screen.findByText(/is drawn at 100%/)).toBeInTheDocument();
    const press = (key: string) => fireEvent.keyDown(document.body, { key, ctrlKey: true });
    // It is false where the page has used the key.
    expect(await press('=')).toBe(false);
    expect(await press('+')).toBe(false);
    expect(native.factor).toBe(1.25);
    expect(screen.getByText(/is drawn at 125%/)).toBeInTheDocument();
    unmount();

    const later = new FakeNative();
    render(App, { props: { native: later } });
    await waitFor(() => expect(later.factor).toBe(1.25));
    await press('0');
    expect(later.factor).toBe(1);
  });

  it('leaves its size to the browser, and a shortcut to the field that records it', async () => {
    const { unmount } = render(App, { props: { native: null } });
    const plus = { key: '+', code: 'Equal', ctrlKey: true };
    expect(await fireEvent.keyDown(document.body, plus)).toBe(true);
    unmount();
    const native = new FakeNative();
    const hotkey = { action: 'run', value: 'calc', when: 'press', enabled: true } as const;
    native.profiles.profiles[0]!.bindings = [{ ...hotkey, trigger: 'F1' }];
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Hotkeys' }));
    await fireEvent.click(await screen.findByRole('button', { name: /^F1/ }));
    await fireEvent.click(screen.getByRole('button', { name: /^Record/ }));
    const field = screen.getByLabelText('Key or shortcut');
    await fireEvent.keyDown(field, plus);
    expect(field).toHaveValue('Ctrl+EQL');
    expect(native.factor).toBe(1);
  });

  it("has the web view's menu only for text", async () => {
    const native = new FakeNative();
    const { unmount } = render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    // It is false where the page has done without the menu.
    expect(await fireEvent.contextMenu(await screen.findByLabelText('Name'))).toBe(true);
    expect(await fireEvent.contextMenu(screen.getByRole('tab', { name: 'Profiles' }))).toBe(false);
    unmount();
    render(App, { props: { native: null } });
    expect(await fireEvent.contextMenu(screen.getByText('Running in a browser'))).toBe(true);
  });

  it('starts the key test with a click, but not for whoever passes by with the keys', async () => {
    render(App, { props: { native: null } });
    await fireEvent.click(screen.getByRole('button', { name: 'Try the demo' }));
    const tester = await screen.findByRole('tab', { name: 'Key tester' });
    await fireEvent.click(tester, { detail: 1 });
    expect(screen.getByRole('button', { name: 'Stop testing' })).toBeInTheDocument();
    // Nor do the arrow keys leave the tab then.
    await fireEvent.keyDown(tester, { key: 'ArrowRight' });
    expect(tester).toHaveAttribute('aria-selected', 'true');

    const before = screen.getByRole('tab', { name: 'Live lights' });
    await fireEvent.click(before, { detail: 1 });
    await fireEvent.keyDown(before, { key: 'ArrowRight' });
    expect(tester).toHaveAttribute('aria-selected', 'true');
    expect(screen.getByRole('button', { name: 'Start testing' })).toBeInTheDocument();
    await fireEvent.keyDown(tester, { key: 'ArrowRight' });
    expect(tester).toHaveAttribute('aria-selected', 'false');
  });

  it('has the focus on its tab when something came back on another one', async () => {
    const native = new FakeNative();
    const hotkey = { action: 'run', value: 'calc', when: 'press', enabled: true } as const;
    native.profiles.profiles[0]!.bindings = [{ ...hotkey, trigger: 'F1' }];
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Hotkeys' }));
    await fireEvent.click(await screen.findByRole('button', { name: /^F1/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Remove key F1' }));
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    const message = (await screen.findByText('Deleted the hotkey F1.')).parentElement!;
    const undo = within(message).getByRole('button', { name: 'Undo' });
    undo.focus();
    await fireEvent.click(undo);
    await waitFor(() => expect(native.profiles.profiles[0]?.bindings).toHaveLength(1));
    await waitFor(() => expect(screen.getByRole('tab', { name: 'Profiles' })).toHaveFocus());
  });

  it('says so on any tab when edits could not be saved', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    await screen.findByLabelText('Name');
    native.rejectSave = 'the disk is full';
    await fireEvent.input(screen.getByLabelText('Name'), { target: { value: 'Everywhere' } });
    await fireEvent.click(screen.getByRole('tab', { name: 'Live lights' }));
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Could not save hotkeys and profiles: the disk is full',
    );
  });

  it('offers the keymap that an update has reset, but not after a reset here', async () => {
    const native = new FakeNative();
    const mine = freshNut65({ 1: 'KC_F13', 2: 'KC_F14', 3: 'KC_F15' });
    const codec = new KeycodeCodec({ protocolVersion: 12 });
    const setup = {
      vendorProductId: 0x342de51a,
      layers: mine.keymap.map((layer) => layer.flat().map((code) => codec.format(code))),
    };
    native.history.push({ id: 1, cause: 'daily', keyboard: 'NUT65', setup });
    native.plug(mine, 'NUT65');
    render(App, { props: { native } });
    await screen.findByTestId('key-0-0');
    await waitFor(() => expect(localStorage.getItem('rust-via.keyboards')).not.toBeNull());
    native.unplug();
    await screen.findByText(/Waiting for a keyboard/);

    const updated = freshNut65();
    native.plug(updated, 'NUT65');
    const question = { name: 'Was your keymap reset?' };
    const card = within(await screen.findByRole('region', question));
    expect(card.getByText(/has 3 keys that the keyboard no longer has/)).toBeInTheDocument();
    const keys = card.getAllByRole('listitem', { hidden: true });
    expect(keys.map((key) => key.textContent)).toEqual(['1 → F13', '2 → F14', '3 → F15']);
    await fireEvent.click(card.getByRole('button', { name: 'Put it back' }));
    expect(await screen.findByText('Your keymap is back.')).toBeInTheDocument();
    expect(updated.keymap).toEqual(mine.keymap);
    expect(screen.queryByRole('region', question)).not.toBeInTheDocument();

    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Reset keymap' }));
    const dialog = within(await screen.findByRole('dialog'));
    await fireEvent.click(dialog.getByRole('button', { name: 'Reset keymap' }));
    expect(await screen.findByText('Keymap reset to the default.')).toBeInTheDocument();
    expect(updated.keymap).toEqual(freshNut65().keymap);
    expect(screen.queryByRole('region', question)).not.toBeInTheDocument();
  });

  it('goes on with a keymap when putting it back was cut off', async () => {
    const native = new FakeNative();
    const codec = new KeycodeCodec({ protocolVersion: 12 });
    const mine = freshNut65({ 1: 'KC_F13' }).keymap;
    const setup = {
      vendorProductId: 0x342de51a,
      layers: mine.map((layer) => layer.flat().map((code) => codec.format(code))),
      macros: ['Hello'],
    };
    native.history.push({ id: 1, cause: 'daily', keyboard: 'NUT65', setup });
    const memory = { seen: 'mine', first: [], asked: 1, writing: 'macros' };
    localStorage.setItem('rust-via.keyboards', JSON.stringify({ '342de51a': memory }));
    const keyboard = freshNut65();
    native.plug(keyboard, 'NUT65');
    render(App, { props: { native } });
    const question = { name: 'Put back the rest of your keymap?' };
    const card = within(await screen.findByRole('region', question));
    expect(card.getByText(/was cut off\. Still to come: 1 key and 1 macro\./)).toHaveTextContent(
      'Until then, the keyboard may play no macros at all.',
    );
    await fireEvent.click(card.getByRole('button', { name: 'Put it back' }));
    expect(await screen.findByText('Your keymap is back.')).toBeInTheDocument();
    expect(keyboard.keymap).toEqual(mine);
    expect(screen.queryByRole('region', question)).not.toBeInTheDocument();
  });

  it('takes another keyboard for another one, also when it was given the same path', async () => {
    const native = new FakeNative();
    const first = native.plug(createDemoKeyboard(), 'NUT65');
    const other = createDemoKeyboard();
    Object.assign(other, { productId: 0x1234 });
    render(App, { props: { native } });
    await screen.findByRole('tab', { name: 'Keymap' });
    Object.assign(native.plug(other, 'Another'), { path: first.path });
    native.unplug();
    expect(await screen.findByRole('tab', { name: 'Connect' })).toBeInTheDocument();
    expect(await screen.findByText(/product ID 0x1234/i)).toBeInTheDocument();
  });

  it('keeps what was typed for a macro when the keyboard is unplugged meanwhile', async () => {
    const native = new FakeNative();
    const [mine, other] = [freshNut65(), createDemoKeyboard()];
    native.plug(mine, 'NUT65');
    render(App, { props: { native } });
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Keyboard macros', expanded: false }),
    );
    await fireEvent.click(screen.getByRole('button', { name: 'New macro' }));
    await fireEvent.input(screen.getByLabelText('What M0 types'), { target: { value: 'Half' } });
    native.unplug();
    expect(await screen.findByText(/^What you typed for its macros is not saved/)).toBeVisible();

    const line = { name: /^M0/ };
    native.plug(other, 'NUT65');
    await fireEvent.click(
      await screen.findByRole('button', { name: 'Keyboard macros', expanded: false }),
    );
    expect(screen.getByRole('button', line)).toHaveTextContent('Hello from my NUT65!');
    native.unplug();
    await screen.findByRole('tab', { name: 'Connect' });
    native.plug(mine, 'NUT65');
    // It is unfolded, as there is something to see.
    await waitFor(() => expect(screen.getByRole('button', line)).toHaveTextContent('Half'));
    expect(screen.getByText(/^Not saved: the keyboard was unplugged first. No key/)).toBeVisible();
    expect(played(mine), 'not without a word').toBe('');
    await fireEvent.click(screen.getByRole('button', line));
    await fireEvent.click(screen.getByRole('button', { name: 'Save what was typed' }));
    await waitFor(() => expect(played(mine)).toBe('Half'));
    expect(screen.queryByText(/^Not saved/)).not.toBeInTheDocument();
  });

  it('shows the hotkeys of one profile from the Profiles tab', async () => {
    const native = new FakeNative();
    const hotkey = { action: 'run', value: 'calc', when: 'press', enabled: true } as const;
    native.profiles.profiles = [
      newProfile('Default', { bindings: [{ ...hotkey, trigger: 'F1' }] }),
      newProfile('Code', { apps: ['code'], bindings: [{ ...hotkey, trigger: 'F2' }] }),
    ];
    render(App, { props: { native } });
    const openCode = async () => {
      await fireEvent.click(await screen.findByRole('tab', { name: /^Profiles/ }));
      await fireEvent.click(await screen.findByRole('button', { name: /^Code/ }));
      await fireEvent.click(screen.getByRole('button', { name: 'Show them in the Hotkeys tab' }));
      return screen.findByText(/^These are the hotkeys of/);
    };
    const triggers = () =>
      screen.getAllByLabelText<HTMLInputElement>('Key or shortcut').map(({ value }) => value);
    expect(await openCode()).toHaveTextContent('These are the hotkeys of Code.');
    await waitFor(() => expect(screen.getByRole('tab', { name: 'Hotkeys' })).toHaveFocus());
    expect(triggers()).toEqual(['F2']);

    // One more is for this profile, unless another one is chosen.
    await fireEvent.click(screen.getByRole('button', { name: 'Add hotkey' }));
    expect(triggers()).toEqual(['F2', '']);
    await waitFor(() => expect(screen.getAllByLabelText('Key or shortcut')[1]).toHaveFocus());
    await fireEvent.click(screen.getByRole('button', { name: 'Show those of every profile' }));
    const count = () => screen.getAllByLabelText(/^Use hotkey/).length;
    expect(count()).toBe(3);
    // Of the whole list only the new one is unfolded.
    expect(triggers()).toEqual(['']);
    expect(screen.getByRole('heading', { name: 'Hotkeys' })).toHaveFocus();

    // The tab by itself shows all of them.
    await openCode();
    await fireEvent.click(screen.getByRole('tab', { name: /^Profiles/ }));
    await fireEvent.click(screen.getByRole('tab', { name: /^Hotkeys/ }));
    await waitFor(() => expect(count()).toBe(3));
  });

  it('leads from the Profiles tab to a hotkey that is wrong', async () => {
    const native = new FakeNative();
    const hotkey = { action: 'run', value: 'calc', when: 'press', enabled: true } as const;
    const triggers = ['F1', 'Ctrl+nope', ''];
    const bindings = triggers.map((trigger) => ({ ...hotkey, trigger }));
    native.profiles.profiles = [newProfile('Default', { bindings })];
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: /^Profiles/ }));
    expect(await screen.findByText('Not active: 2 hotkeys in the Hotkeys tab.')).toBeVisible();
    await fireEvent.click(screen.getByRole('button', { name: 'Show what is not active' }));
    await waitFor(() => expect(screen.getByLabelText('Key or shortcut')).toHaveFocus());
    expect(screen.getByLabelText('Key or shortcut')).toHaveValue('Ctrl+nope');
    expect(screen.getByRole('tab', { name: 'Hotkeys' })).toHaveAttribute('aria-selected', 'true');

    // Whoever comes back to the tab begins at the list again.
    await fireEvent.click(screen.getByRole('tab', { name: /^Profiles/ }));
    await fireEvent.click(screen.getByRole('tab', { name: /^Hotkeys/ }));
    expect(screen.queryByLabelText('Key or shortcut')).not.toBeInTheDocument();

    // So does whoever has closed the window meanwhile.
    await fireEvent.click(screen.getByRole('tab', { name: /^Profiles/ }));
    await fireEvent.click(screen.getByRole('button', { name: 'Show what is not active' }));
    expect(await screen.findByLabelText('Key or shortcut')).toBeInTheDocument();
    native.showWindow(false);
    await waitFor(() => expect(screen.getByRole('tabpanel')).toBeEmptyDOMElement());
    native.showWindow(true);
    expect(await screen.findByRole('button', { name: /^F1/ })).toBeInTheDocument();
    expect(screen.queryByLabelText('Key or shortcut')).not.toBeInTheDocument();
  });

  it("reads the keyboard's own lighting again when profiles rest", async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Lighting' }));
    const brightness = await screen.findByRole('slider', { name: /brightness/i });
    expect(brightness).toHaveValue('128');

    // A profile's lighting was showing when the app read the keyboard; now it is put back.
    const report = new Uint8Array(32);
    report.set([0x07, 3, 1, 40]);
    await native.viaRequest(report);
    native.setStatus({ resting: true });
    await waitFor(() => expect(brightness).toHaveValue('40'));
  });

  it("does not take the lights being off for the keyboard's own lighting", async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    keyboard.setCustomValue('3,1', [0]);
    native.plug(keyboard);
    await native.turnLightsOff(true);
    native.status.resting = true;
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Profiles' }));
    const take = await screen.findByRole('button', { name: 'Use current lighting' });
    expect(take).toBeDisabled();

    // The core puts the lighting back, then says so.
    keyboard.setCustomValue('3,1', [128]);
    await native.turnLightsOff(false);
    await waitFor(() => expect(take).toBeEnabled());
    await waitFor(async () => {
      await fireEvent.click(take);
      expect(screen.getByText(/brightness 50%/)).toBeInTheDocument();
    });
  });

  it('follows the keyboard being unplugged and plugged back in', async () => {
    const native = new FakeNative();
    render(App, { props: { native } });
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();

    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();

    native.unplug();
    expect(await screen.findByText('The keyboard was disconnected.')).toBeInTheDocument();
    expect(screen.getByText(/Waiting for a keyboard/)).toBeInTheDocument();

    native.plug(keyboard);
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('offers what needs no keyboard while there is none', async () => {
    render(App, { props: { native: new FakeNative() } });
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();
    expect(tabNames()).toEqual(['Connect', 'Live lights', 'Hotkeys', 'Profiles', 'Settings']);
    await fireEvent.click(screen.getByRole('tab', { name: 'Hotkeys' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Add hotkey' }));
    expect(await screen.findByText('Not active: 1 hotkey.')).toBeVisible();
  });

  it('saves a lighting edit at once when another window comes to the front', async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    await screen.findByTestId('key-0-0');
    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    await fireEvent.input(await screen.findByLabelText('Brightness'), { target: { value: '50' } });
    expect(keyboard.savedChannels).toEqual([]);
    await fireEvent.blur(window);
    // Long before it would be saved otherwise.
    await waitFor(() => expect(keyboard.savedChannels).toEqual([3]), { timeout: 200 });
  });

  it('stays in a tab while the keyboard comes and goes', async () => {
    const native = new FakeNative();
    const keyboard = nut65Keyboard();
    native.plug(keyboard);
    render(App, { props: { native } });
    await screen.findByTestId('key-0-0');

    // This one works without the keyboard.
    await fireEvent.click(screen.getByRole('tab', { name: 'Profiles' }));
    await fireEvent.click(await screen.findByRole('button', { name: '+ firefox' }));
    native.unplug();
    await waitFor(() => expect(tabNames()).toContain('Connect'));
    expect(screen.getByLabelText('Name')).toHaveValue('firefox');
    native.plug(keyboard);
    await waitFor(() => expect(tabNames()).toContain('Lighting'));
    expect(screen.getByRole('tab', { name: /^Profiles/ })).toHaveAttribute('aria-selected', 'true');

    // This one does not, and is back when the keyboard is.
    await fireEvent.click(screen.getByRole('tab', { name: 'Lighting' }));
    native.unplug();
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();
    native.plug(keyboard);
    expect(await screen.findByLabelText('Brightness')).toBeInTheDocument();
  });

  it('goes from the light bar to the live lights, which know the profiles', async () => {
    const native = new FakeNative();
    native.profiles.profiles[0]!.matchScreen = true;
    native.lights = { strip: 'unsupported' };
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('tab', { name: 'Lighting' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Open Live lights' }));
    const tab = screen.getByRole('tab', { name: 'Live lights' });
    await waitFor(() => expect(tab).toHaveFocus());
    expect(tab).toHaveAttribute('aria-selected', 'true');
    const light = within(await screen.findByRole('region', { name: 'Screen light' }));
    expect(light.getByText(/The profile Default matches the screen's colour/)).toBeInTheDocument();
    const music = within(await screen.findByRole('region', { name: 'Music light' }));
    await fireEvent.click(music.getByRole('switch'));
    expect(await music.findByText(/has a music mode of its own/)).toBeInTheDocument();
  });

  it('keeps the settings of the demo to the demo', async () => {
    const native = new FakeNative();
    native.profiles.profiles[0]!.matchScreen = true;
    render(App, { props: { native } });
    await fireEvent.click(await screen.findByRole('button', { name: 'Try the demo' }));
    await screen.findByText('Demo');
    await fireEvent.click(screen.getByRole('tab', { name: 'Live lights' }));
    const music = async () => within(await screen.findByRole('region', { name: 'Music light' }));
    // Nor does the demo have the user's own profiles.
    expect(screen.queryByText(/The profile Default matches/)).not.toBeInTheDocument();
    await fireEvent.click((await music()).getByRole('switch'));
    await fireEvent.change(await (await music()).findByLabelText('Style'), {
      target: { value: 'pulse' },
    });

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await waitFor(() => expect(tabNames()).toContain('Connect'));
    const own = (await music()).getByRole('switch');
    expect(own).not.toBeChecked();
    await fireEvent.click(own);
    expect(await (await music()).findByLabelText('Style')).toHaveValue('spectrum');
  });

  it('says why a keyboard cannot be used, until it can', async () => {
    const native = new FakeNative();
    const keyboard = { path: '/dev/hidraw3', vendorId: 0x342d, productId: 0xe51a, name: 'NUT65' };
    native.refusal = { keyboard, reason: 'Permission denied (os error 13)', system: 'linux' };
    render(App, { props: { native } });
    const title = 'Found your keyboard, but may not open it';
    expect(await screen.findByRole('heading', { name: title })).toBeInTheDocument();
    expect(screen.getByText(/Permission denied/)).toBeInTheDocument();
    expect(screen.queryByText(/Waiting for a keyboard/)).not.toBeInTheDocument();

    native.refuse(null);
    expect(await screen.findByText(/Waiting for a keyboard/)).toBeInTheDocument();
    native.refuse({ keyboard, reason: 'Access is denied.', system: 'windows' });
    expect(await screen.findByRole('heading', { name: title })).toBeInTheDocument();
    native.plug(nut65Keyboard());
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('reconnects on request after leaving a keyboard', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard(), 'NUT65');
    render(App, { props: { native } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();

    await fireEvent.click(screen.getByRole('button', { name: 'Disconnect' }));
    await fireEvent.click(await screen.findByRole('button', { name: 'Connect NUT65' }));
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('turns every light off with one click, wherever that was asked for', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard());
    render(App, { props: { native } });
    const button = await screen.findByRole('button', { name: 'RGB off' });
    await fireEvent.click(button);
    await waitFor(() => expect(button).toHaveAttribute('aria-pressed', 'true'));
    expect((await native.lightsStatus()).off).toBe(true);

    // From the tray or with a hotkey.
    await native.turnLightsOff(false);
    await waitFor(() => expect(button).toHaveAttribute('aria-pressed', 'false'));

    native.rejectSave = 'the keyboard did not answer';
    await fireEvent.click(button);
    expect(await screen.findByText(/the keyboard did not answer/)).toBeInTheDocument();
    expect(button).toHaveAttribute('aria-pressed', 'false');
  });

  it('switches between keyboards that are plugged in', async () => {
    const native = new FakeNative();
    native.plug(nut65Keyboard(), 'Desk');
    render(App, { props: { native } });
    expect(await screen.findByText('Desk')).toBeInTheDocument();
    expect(screen.queryByLabelText('Keyboard')).not.toBeInTheDocument();

    native.plug(new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 }), 'Other');
    const picker = await screen.findByLabelText('Keyboard');
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
    await fireEvent.change(picker, { target: { value: 'fake:1:2' } });
    expect(await screen.findByText('Unknown keyboard')).toBeInTheDocument();
    expect(screen.queryByText('The keyboard was disconnected.')).not.toBeInTheDocument();
    await fireEvent.change(picker, { target: { value: 'fake:13357:58650' } });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('asks for a definition when the keyboard is unknown', async () => {
    const writeText = vi.fn(async (_text: string) => {});
    vi.stubGlobal('navigator', { ...navigator, clipboard: { writeText } });
    const native = new FakeNative();
    native.plug(new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 }), 'Mystery');
    render(App, { props: { native } });
    expect(await screen.findByText('Unknown keyboard')).toBeInTheDocument();
    expect(screen.getByText('Mystery')).toBeInTheDocument();
    expect(screen.getByText(/download page of the keyboard's maker/)).toBeInTheDocument();
    // The core can turn its lights off without one.
    expect(screen.getByRole('button', { name: 'RGB off' })).toBeEnabled();

    // Where to get one, and how to tell the right one.
    await fireEvent.click(screen.getByRole('button', { name: "Open VIA's collection" }));
    expect(native.pages).toEqual(['definitions']);
    await fireEvent.click(screen.getByRole('button', { name: 'Copy the numbers' }));
    expect(writeText).toHaveBeenCalledWith('Vendor ID 0x0001, product ID 0x0002');
    expect(await screen.findByText('Copied.')).toBeInTheDocument();

    await fireEvent.change(screen.getByLabelText(/Load VIA definition/), {
      target: { files: [new File([JSON.stringify(MYSTERY)], 'mystery.json')] },
    });
    expect(await screen.findByTestId('key-0-0')).toBeInTheDocument();
  });

  it('connects an unknown keyboard when its definition is added in the settings', async () => {
    const native = new FakeNative();
    native.plug(new SimulatedKeyboard({ vendorId: 1, productId: 2, rows: 1, cols: 1 }), 'Mystery');
    render(App, { props: { native } });
    expect(await screen.findByText('Unknown keyboard')).toBeInTheDocument();
    await fireEvent.click(screen.getByRole('tab', { name: 'Settings' }));
    await fireEvent.change(screen.getByLabelText('VIA definition file'), {
      target: { files: [new File([JSON.stringify(MYSTERY)], 'mystery.json')] },
    });
    expect(await screen.findByRole('tab', { name: 'Keymap' })).toBeInTheDocument();
    expect(screen.getByText('Added the definition for Mystery board.')).toBeInTheDocument();
    expect(screen.getByRole('tab', { name: 'Settings' })).toHaveAttribute('aria-selected', 'true');
  });
});
