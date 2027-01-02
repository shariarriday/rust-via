import { expect, test, type Page } from '@playwright/test';
import { ANSWERS, withCore } from './fake-core';

test('draws the hotkeys in the overlay window', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 1080, height: 560 });
  await page.goto('/overlay.html');
  const keyboard = page.getByRole('group', { name: 'Hotkeys' });
  await expect(keyboard).toContainText('Escape Hold: Left Ctrl');
  await expect(keyboard).toContainText('Open firefox');
  const shortcuts = page.getByRole('list', { name: 'Shortcuts' });
  await expect(shortcuts).toContainText('Ctrl+W Left half');
  await expect(shortcuts).toContainText('F13 Volume +5%');
  // Everything fits in the window, and the desktop shows behind it.
  await expect(page.getByRole('heading', { name: 'Default' })).toBeInViewport({ ratio: 1 });
  await expect(shortcuts).toBeInViewport({ ratio: 1 });
  const background = await page.evaluate(() => getComputedStyle(document.body).background);
  expect(background).toContain('rgba(0, 0, 0, 0)');
});

test('has a key on the Fn layer open an app', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Layer 1', exact: true }).click();
  await page.getByTestId('key-1-6').click();
  await page.getByRole('button', { name: 'Do something on the computer' }).click();
  const card = page.getByRole('region', { name: 'On the computer' });
  await expect(card).toContainText('does nothing while the app is not running');
  await card.getByLabel('Action value').fill('firefox');
  await card.getByRole('button', { name: 'Put it on this key' }).click();
  await expect(page.getByTestId('key-1-6')).toContainText('Open firefox');
  const saved = await page.evaluate(
    () => (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved,
  );
  // F13 changes the volume already.
  expect(saved[0]?.profiles[0]?.bindings.at(-1)).toEqual({
    trigger: 'F14',
    action: 'open',
    value: 'firefox',
    when: 'press',
    enabled: true,
  });
});

test('prints the layers, and nothing else', async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => document.body.setAttribute('data-printed', '');
  });
  await withCore(page);
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  // Layer 1 has nothing yet. The core has a hotkey on F13.
  await page.getByRole('button', { name: 'Layer 1', exact: true }).click();
  await page.getByTestId('key-0-14').click();
  await page.getByRole('button', { name: 'Advanced' }).click();
  await page.getByLabel('Keycode expression').fill('KC_F13');
  await page.getByLabel('Keycode expression').press('Enter');
  await expect(page.getByTestId('key-0-14')).toContainText('Volume +5%');

  const title = page.getByRole('heading', { name: 'Layer 0 · Windows' });
  await page.getByRole('button', { name: 'Print…' }).click();
  await expect(page.locator('body[data-printed]')).toBeVisible();
  await expect(title).toBeHidden();
  await expect(page.getByRole('tab', { name: 'Keymap' })).toBeVisible();

  await page.emulateMedia({ media: 'print', colorScheme: 'dark' });
  await expect(title).toBeVisible();
  await expect(page.getByRole('tab')).toHaveCount(0);
  await expect(page.getByRole('button')).toHaveCount(0);
  const layers = page.getByRole('group', { name: /^Layer/ });
  await expect(layers).toHaveCount(2);
  await expect(layers.last()).toContainText('Volume +5%');
  await expect(page.locator('body')).toHaveCSS('background-color', 'rgb(255, 255, 255)');
  await expect(title).toHaveCSS('color', 'rgb(0, 0, 0)');
  // Seen without shades and colours, which printers leave out.
  const key = layers.first().getByRole('img', { name: 'A', exact: true });
  await expect(key).toHaveCSS('color', 'rgb(0, 0, 0)');
  await expect(key.locator('.cap')).toHaveCSS('border-top-color', 'rgb(0, 0, 0)');

  // Two keyboards fit on a page on its side, and all of them stay whole when it is upright.
  const pages = async (landscape: boolean) => {
    const pdf = await page.pdf({ format: 'A4', landscape });
    return pdf.toString('latin1').match(/\/Type \/Page$/gm)?.length;
  };
  expect([await pages(true), await pages(false)]).toEqual([1, 1]);
  await expect(page.locator('section', { has: title })).toHaveCSS('break-inside', 'avoid');
});

test('lists the names of hotkeys that printed keys have no room for', async ({ page }) => {
  await page.addInitScript(() => {
    window.print = () => document.body.setAttribute('data-printed', '');
  });
  const open = { trigger: 'F13', action: 'open', value: 'Microsoft Visual Studio Code Insiders' };
  const held = { trigger: 'F15', action: 'open', value: 'Control Panel' };
  const bindings = [
    { ...open, when: 'press', enabled: true },
    { trigger: 'F14', action: 'open', value: 'Word', when: 'press', enabled: true },
    { ...held, when: 'tap', enabled: true },
    { ...held, value: 'Calculator', when: 'hold', enabled: true },
    { ...held, value: 'Spotify', when: 'double', enabled: true },
  ];
  const { get_profiles } = ANSWERS;
  await withCore(page, {
    get_profiles: { ...get_profiles, profiles: [{ ...get_profiles.profiles[0]!, bindings }] },
    // F13 to F15, on keys of the first layer.
    changed_keys: { 0: 0x68, 1: 0x69, 2: 0x6a },
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Print…' }).click();
  await expect(page.locator('body[data-printed]')).toBeVisible();
  await expect(page.getByRole('heading', { name: 'Layer 0 · Windows' })).toBeHidden();

  await page.emulateMedia({ media: 'print' });
  await expect(page.getByRole('listitem')).toHaveText([
    'F13 Open Microsoft Visual Studio Code Insiders',
    'F15 Open Control Panel Hold: Open Calculator 2×: Open Spotify',
  ]);
  // The key says where in the list to look.
  const keyboard = page.getByRole('group', { name: 'Layer 0 · Windows' });
  await expect(keyboard.getByText('F13')).toBeVisible();
  await expect(keyboard.getByText('F14')).toHaveCount(0);
});

test('draws the layer whose key is held', async ({ page }) => {
  await withCore(page, { overlay_view: { show: 'layer', layer: 1, below: [0] } });
  await page.setViewportSize({ width: 1080, height: 560 });
  await page.goto('/overlay.html');
  const keyboard = page.getByRole('group', { name: 'Layer 1 · Windows Fn' });
  await expect(keyboard).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('heading', { name: 'Layer 1' })).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('list', { name: 'Shortcuts' })).toHaveCount(0);
});

test('says for a moment what a hotkey did', async ({ page }) => {
  await withCore(page, { overlay_view: { show: 'label', text: 'Sound: Headset', failed: false } });
  await page.setViewportSize({ width: 1080, height: 560 });
  await page.goto('/overlay.html');
  const label = page.getByText('Sound: Headset');
  await expect(label).toBeInViewport({ ratio: 1 });
  // Near the bottom, in the middle, and nothing else.
  const box = (await label.boundingBox())!;
  expect(box.y).toBeGreaterThan(480);
  expect(Math.abs(box.x + box.width / 2 - 540)).toBeLessThan(2);
  await expect(page.getByRole('heading')).toHaveCount(0);
});

test('tells how it starts and quits', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  const welcome = page.getByRole('region', { name: 'How the app starts and quits' });
  await expect(welcome.getByRole('switch', { name: 'Start at login' })).toBeChecked();
  await welcome.getByRole('button', { name: 'Got it' }).click();
  await expect(welcome).toHaveCount(0);

  await page.getByRole('tab', { name: 'Settings' }).click();
  const app = page.getByRole('region', { name: 'App', exact: true });
  await expect(app).toContainText('Version 1.2.3');

  // Quitting loses nothing, so it does not ask.
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByRole('tab', { name: 'Settings' }).click();
  await app.getByRole('button', { name: 'Quit' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('tablist')).toBeVisible();
  await expect(welcome).toHaveCount(0);
});

/** Closes the window, or opens it again, as far as the page can tell. */
const showWindow = (page: Page, shown: boolean) =>
  page.evaluate(
    (shown) =>
      (window as unknown as { tell: (...event: unknown[]) => void }).tell('window-shown', shown),
    shown,
  );

test('rests while its window is closed, and is back where it was', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 1000, height: 400 });
  await page.goto('/');
  await page.getByRole('button', { name: 'Got it' }).click();
  await page.getByRole('tab', { name: 'Settings' }).click();
  await page.getByRole('region', { name: 'Restore points' }).scrollIntoViewIfNeeded();
  const scrolled = () => page.evaluate(() => window.scrollY);
  await expect.poll(scrolled).toBeGreaterThan(50);
  const before = await scrolled();
  await showWindow(page, false);
  await expect(page.getByRole('tabpanel').locator('*')).toHaveCount(0);
  await expect(page.getByRole('tab', { name: 'Settings' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await showWindow(page, true);
  await expect(page.getByRole('region', { name: 'Restore points' })).toBeVisible();
  expect(await scrolled()).toBe(before);

  // What was typed, but not left, counts.
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByLabel('Name', { exact: true }).fill('Everywhere');
  await showWindow(page, false);
  await expect(page.getByLabel('Name', { exact: true })).toHaveCount(0);
  await showWindow(page, true);
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Everywhere');
  await expect(page.getByRole('tab', { name: 'Profiles' })).toBeFocused();
  const saved = await page.evaluate(
    () => (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved,
  );
  expect(saved.at(-1)?.profiles[0]?.name).toBe('Everywhere');
});

test('saves a name that was typed but not left when its window is closed', async ({ page }) => {
  const scenes = [{ name: 'Evening', lighting: [] }];
  await withCore(page, { get_profiles: { ...ANSWERS.get_profiles, scenes } });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Lighting' }).click();
  // It counts when the field tells of a change, which only a real browser does by itself.
  await page.getByLabel('Scene name').click();
  await page.keyboard.type('Late ');
  const typed = await page.getByLabel('Scene name').inputValue();
  expect(typed).not.toBe('Evening');
  await showWindow(page, false);
  await expect(page.getByLabel('Scene name')).toHaveCount(0);
  const saved = () =>
    page.evaluate(() => (window as unknown as { saved: { scenes: unknown }[] }).saved.at(-1));
  await expect.poll(async () => (await saved())?.scenes).toMatchObject([{ name: typed.trim() }]);
});

test('works in the smallest window at twice the size', async ({ page }) => {
  await withCore(page);
  // 720 x 560, as in `tauri.conf.json`.
  await page.setViewportSize({ width: 360, height: 280 });
  await page.goto('/');
  for (const tab of await page.getByRole('tab').all()) {
    await tab.click();
    await expect(tab).toHaveAttribute('aria-selected', 'true');
    const room = () =>
      page.evaluate(() => document.documentElement.scrollWidth - document.body.clientWidth);
    expect(await room(), (await tab.textContent()) ?? '').toBeLessThanOrEqual(0);
  }
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByLabel('Name', { exact: true }).fill('Everywhere');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(page.getByLabel('Name', { exact: true })).toHaveValue('Default');
});

test('starts without a window, and has one when it is opened', async ({ page }) => {
  await withCore(page, { window_shown: false, keyboard: null });
  await page.goto('/');
  await expect(page.getByRole('tab', { name: 'Connect' })).toBeVisible();
  await expect(page.getByRole('tabpanel').locator('*')).toHaveCount(0);
  await showWindow(page, true);
  await expect(page.getByText('Waiting for a keyboard')).toBeVisible();
});

test("has the web view's menu only where there is text", async ({ page }) => {
  const works = { name: 'Lights', state: 'works', text: 'They do.', help: null };
  await withCore(page, { check_everything: [works] });
  await page.goto('/');
  await page.evaluate(() => {
    const menus: boolean[] = [];
    Object.assign(window, { menus });
    window.addEventListener('contextmenu', (event) => menus.push(!event.defaultPrevented));
  });
  const last = () => page.evaluate(() => (window as unknown as { menus: boolean[] }).menus.at(-1));
  const text = page.getByText('Keyboard edits are stored on the keyboard.');
  await text.click({ button: 'right' });
  expect(await last()).toBe(false);
  await text.selectText();
  await text.click({ button: 'right' });
  expect(await last()).toBe(true);
  // The text is still selected, but this is another place.
  await page.getByRole('tab', { name: 'Settings' }).click({ button: 'right' });
  expect(await last()).toBe(false);
  await page.getByLabel('Search keycodes').click({ button: 'right' });
  expect(await last()).toBe(true);

  // What is selected in a field is not part of the page's selection, and this one is only to read.
  await page.getByRole('tab', { name: 'Settings' }).click();
  await page.getByRole('button', { name: 'Check everything' }).click();
  await page.getByRole('button', { name: 'Copy a problem report…' }).click();
  const report = page.getByLabel('Problem report');
  await report.click({ button: 'right' });
  expect(await last()).toBe(false);
  await report.selectText();
  await report.click({ button: 'right' });
  expect(await last()).toBe(true);
});

test('has the app first in Settings, and the keyboard folded away', async ({ page }) => {
  await withCore(page);
  // As large as the window is to begin with.
  await page.setViewportSize({ width: 1280, height: 860 });
  await page.goto('/');
  await page.getByRole('button', { name: 'Got it' }).click();
  await page.getByRole('tab', { name: 'Settings' }).click();
  for (const name of ['Start at login', 'Say on the screen what a hotkey did']) {
    await expect(page.getByRole('switch', { name })).toBeInViewport({ ratio: 1 });
  }
  await expect(page.getByRole('button', { name: 'Export backup' })).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('region', { name: 'Restore points' })).toBeInViewport();

  const keyboard = page.getByRole('group', { name: 'This keyboard' });
  await expect(keyboard).toContainText('NUT65: details, VIA definitions and resets');
  const reset = keyboard.getByRole('button', { name: 'Factory reset' });
  await expect(reset).toBeHidden();
  await keyboard.getByRole('heading', { name: 'This keyboard' }).click();
  await expect(reset).toBeVisible();
  await expect(keyboard.getByText('0x342D / 0xE51A')).toBeVisible();
  await expect(keyboard.getByText('Load VIA definition…')).toBeVisible();
  await page.setViewportSize({ width: 340, height: 860 });
  const width = await page.evaluate(() => document.documentElement.scrollWidth);
  expect(width).toBeLessThanOrEqual(340);
});

test('says which parts work here, and what to do about the others', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
  const line = (name: string, state: string, text: string, help: object | null = null) => ({
    name,
    state,
    text,
    help,
  });
  const rest = [
    line('Key presses', 'fails', 'Key bindings are off: Permission denied.', {
      rule: { ...ANSWERS.keyboard, path: '/dev/hidraw3' },
    }),
    line('Light bar', 'unused', 'This keyboard has none.'),
  ];
  await withCore(page, {
    check_everything: [line('Typing for you', 'unchecked', 'Press any key.'), ...rest],
  });
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Settings' }).click();
  const card = page.getByRole('region', { name: 'Does everything work here?' });
  await card.getByRole('button', { name: 'Check everything' }).click();
  const parts = card.getByRole('list', { name: 'Parts of the app' }).locator('> li');
  await expect(parts.first()).toContainText('Not checked');
  await expect(card.getByRole('status')).toHaveText('One part does not work.');
  await card.getByText('Let the app read the keys').click();
  await expect(card.getByText('ATTRS{idProduct}=="e51a"').first()).toBeVisible();
  const wide = await page.evaluate(() => document.body.scrollWidth > window.innerWidth);
  expect(wide).toBe(false);

  // Nobody asks again, but a key has come meanwhile.
  await page.evaluate(
    (check_everything) => Object.assign((window as never)['answers'], { check_everything }),
    [line('Typing for you', 'works', 'The system took the last keys.'), ...rest],
  );
  await expect(parts.first()).toContainText('Works');

  await card.getByRole('button', { name: 'Copy a problem report…' }).click();
  await expect(card.getByLabel('Problem report')).toHaveValue(ANSWERS.problem_report);
  await card.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(card).toContainText('Copied.');
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toBe(ANSWERS.problem_report);
});

test('tries hotkeys out in a box, and nowhere else in the window', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const card = page.getByRole('region', { name: 'Try them here' });
  const tried = () =>
    page.evaluate(() => (window as unknown as { tried: (string | null)[] }).tried);
  await expect(card.getByRole('status')).toHaveText('Hotkeys rest.');
  expect(await tried()).toEqual([]);
  await card.getByLabel('Box to try hotkeys in').click();
  await expect(card.getByRole('status')).toContainText('Hotkeys work now');
  // It asks again and again, as the core lends them for a second only.
  await expect.poll(async () => (await tried()).length).toBeGreaterThan(2);
  expect(new Set(await tried())).toEqual(new Set(['Default']));

  await page.getByRole('button', { name: /^A tapped/ }).click();
  await page
    .getByRole('button', { name: /^Record key/ })
    .first()
    .click();
  await expect(card.getByRole('status')).toHaveText('Hotkeys rest.');
  await expect.poll(async () => (await tried()).at(-1)).toBeNull();
  const count = (await tried()).length;
  await page.waitForTimeout(700);
  expect(await tried()).toHaveLength(count);

  await page.keyboard.press('F8');
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await expect(page.getByText('F8 works now.')).toBeVisible();
});

test('gives a key a hold action and saves it', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: /^Q Open/ }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByLabel('Key or shortcut').last().fill('Q');
  // Before there is an app to open, the keys are known to be taken. Only the new one says so.
  await expect(page.getByText('Q is already used: Open firefox')).toBeVisible();
  await expect(page.getByText(/^Not finished: say what it does\. Q is already used/)).toBeVisible();
  await page.getByLabel('How it is pressed').first().selectOption('tap');
  await page.getByLabel('How it is pressed').last().selectOption('hold');
  await expect(page.getByText('Q is already used')).toHaveCount(0);
  await page.getByLabel('Action', { exact: true }).last().selectOption('overlay');
  await expect(page.getByText(/^Not active/)).toHaveCount(0);
  await page.getByLabel('How it is pressed').last().selectOption('tap');
  const taken = page.getByText('Not active: Q is already used, tapped: Open firefox.');
  await expect(taken).toHaveCount(1);
  await page.getByLabel('How it is pressed').last().selectOption('hold');
  await expect(taken).toHaveCount(0);
  const saved = await savedLast(page);
  expect(saved.profiles[0]?.bindings.at(-1)).toEqual({
    trigger: 'Q',
    action: 'overlay',
    value: '',
    when: 'hold',
    enabled: true,
  });
});

test('changes the selected text with a key and in a macro', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByLabel('Key or shortcut').last().fill('Ctrl+Alt+U');
  await page.getByLabel('Action', { exact: true }).last().selectOption('Change the selected text');
  await expect(page.getByLabel('Action value').last()).toHaveValue('plain');
  await page.getByLabel('Action value').last().selectOption('UPPER CASE');

  const library = page.getByRole('region', { name: 'Computer macros' });
  await library.getByRole('button', { name: 'New macro' }).click();
  await library.getByRole('button', { name: 'Add action to Macro 1' }).click();
  await library.getByLabel('Action', { exact: true }).selectOption('Change the selected text');
  await library.getByLabel('Action value').selectOption('Trim and join lines');
  await library.getByRole('button', { name: 'Insert' }).click();
  await expect(library.getByLabel('What Macro 1 types')).toHaveValue('{do text join}');

  // Nobody selects anything for what happens by itself.
  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  const offered = automations.getByLabel('Action', { exact: true }).getByRole('option');
  await expect(offered.filter({ hasText: 'Set the volume' })).toHaveCount(1);
  await expect(offered.filter({ hasText: 'Change the selected text' })).toHaveCount(0);
  await automations.getByRole('button', { name: /^Remove/ }).click();

  const saved = await savedLast(page);
  expect(saved.profiles[0]?.bindings.at(-1)).toEqual({
    trigger: 'Ctrl+Alt+U',
    action: 'text',
    value: 'upper',
    when: 'press',
    enabled: true,
  });
});

test('goes back to a restore point without a keyboard', async ({ page }) => {
  const { paused: _, ...profiles } = ANSWERS.get_profiles;
  await withCore(page, {
    keyboard: null,
    restore_points: [{ id: 1_790_000_000_000, cause: 'factory-reset', keyboard: 'NUT65' }],
    read_restore_point: {
      name: 'NUT65',
      vendorProductId: 0x342de51a,
      layers: [['KC_A']],
      desktop: {
        profiles: { ...profiles, snippets: [{ typed: ';hi', text: 'Hello', enabled: true }] },
        plugins: [],
        quiet: ANSWERS.quiet_lights,
      },
    },
  });
  await page.goto('/');
  await expect(page.getByText('Waiting for a keyboard.')).toBeVisible();
  const tabs = page.getByRole('tab');
  await expect(tabs).toHaveText(['Connect', 'Live lights', 'Hotkeys', 'Profiles', 'Settings']);
  await page.getByRole('tab', { name: 'Settings' }).click();
  const points = page.getByRole('region', { name: 'Restore points' });
  await expect(points).toContainText('Before the factory reset · NUT65');
  await points.getByRole('button', { name: 'Restore the copy' }).click();
  const question = page.getByRole('dialog');
  await expect(question).toContainText('no keyboard is connected: they are for NUT65');
  await expect(question).toContainText('It can start these programs: firefox.');
  await question.getByRole('button', { name: 'Restore' }).click();
  await expect(page.getByText('Backup restored.')).toBeVisible();
  const saved = await page.evaluate(
    () => (window as unknown as { saved: { snippets: object[] }[] }).saved,
  );
  expect(saved[0]?.snippets).toHaveLength(1);
});

test('says how to let the app open a keyboard on Linux', async ({ page }) => {
  await withCore(page, {
    keyboard: null,
    refused_keyboard: {
      keyboard: { ...ANSWERS.keyboard, path: '/dev/hidraw3' },
      reason: 'failed to open device with path /dev/hidraw3: Permission denied (os error 13)',
      system: 'linux',
    },
  });
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await expect(page.getByText('Found your keyboard, but may not open it')).toBeVisible();
  await expect(page.getByText('ATTRS{idProduct}=="e51a"').first()).toBeVisible();
  // The long lines scroll by themselves, and not the page.
  const wide = await page.evaluate(() => document.body.scrollWidth > window.innerWidth);
  expect(wide).toBe(false);
});

test('sends a window to a third, or on with each press', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  const add = async (key: string, place: string) => {
    await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
    await hotkeys.getByLabel('Key or shortcut').last().fill(key);
    await hotkeys.getByLabel('Action', { exact: true }).last().selectOption('window');
    await hotkeys.getByLabel('Action value').last().selectOption(place);
  };
  await add('F14', 'Middle third');
  const value = hotkeys.getByLabel('Action value').last();
  await expect(value).toHaveValue('middle-third');
  await expect(value.getByRole('option', { name: 'Left third', exact: true })).toHaveCount(1);
  await expect(value.locator('optgroup[label="Thirds"] > option')).toHaveCount(5);
  await add('F15', 'Left: half, third, two thirds');
  await add('F16', 'Middle, at its own size');

  // Nobody sees which place would be the next when it happens by itself.
  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('Action', { exact: true }).selectOption('window');
  const places = automations.getByLabel('Action value').getByRole('option');
  await expect(places.filter({ hasText: 'Left two thirds' })).toHaveCount(1);
  await expect(places.filter({ hasText: 'half, third' })).toHaveCount(0);
  await automations.getByRole('button', { name: /^Remove/ }).click();

  const saved = await savedLast(page);
  const values = saved.profiles[0]?.bindings.slice(-3).map(({ value }) => value);
  expect(values).toEqual(['middle-third', 'left-cycle', 'middle']);

  const overlay = await page.context().newPage();
  await withCore(overlay, { get_profiles: saved });
  await overlay.goto('/overlay.html');
  const shortcuts = overlay.getByRole('list', { name: 'Shortcuts' });
  await expect(shortcuts).toContainText('F15 Left: half, third, two thirds');
});

test('makes an automation that plays a macro with actions', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const library = page.getByRole('region', { name: 'Computer macros' });
  await library.getByRole('button', { name: 'New macro' }).click();
  await library.getByLabel('What Macro 1 types').fill('Hi{KC_ENT}');
  await library.getByRole('button', { name: 'Add action to Macro 1' }).click();
  await library.getByLabel('Action', { exact: true }).selectOption('window');
  await library.getByLabel('Action value').selectOption('Left half');
  await library.getByRole('button', { name: 'Insert' }).click();
  await expect(library.getByLabel('What Macro 1 types')).toHaveValue('Hi{KC_ENT}{do window left}');

  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('Time').fill('17:45');
  await automations.getByRole('button', { name: 'Sun' }).click();
  await automations.getByLabel('Action', { exact: true }).selectOption('play');
  await expect(automations.getByLabel('Action value')).toHaveValue('Macro 1');
  await expect(library).toContainText('Played by 1 automation');
  const saved = await savedLast(page);
  expect(saved.rules).toEqual([
    {
      trigger: { on: 'time', at: '17:45', days: ['mon', 'tue', 'wed', 'thu', 'fri', 'sat'] },
      action: 'play',
      value: 'Macro 1',
      enabled: true,
    },
  ]);
});

test('adds a profile from a file once its commands were seen', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  const hotkey = { when: 'press', enabled: true };
  const profile = {
    name: 'Default',
    apps: [],
    bindings: [
      { ...hotkey, trigger: 'F5', action: 'run', value: `calc${' '.repeat(300)}& evil` },
      { ...hotkey, trigger: 'F6', action: 'play', value: 'Greeting' },
    ],
    lighting: [],
    matchScreen: false,
    hotkeyLight: null,
  };
  const macros = [{ name: 'Greeting', text: 'Kind regards{KC_ENT}' }];
  const file = { kind: 'rust-via-profile', version: 1, profile, macros, scenes: [], rules: ['?'] };
  const choose = () =>
    page.getByLabel('Profile file to import').setInputFiles({
      name: 'theirs.json',
      mimeType: 'application/json',
      buffer: Buffer.from(JSON.stringify(file)),
    });
  const review = page.getByRole('dialog');
  const button = page.getByLabel('Profile file to import');
  await button.focus();
  await choose();
  await review.getByRole('button', { name: 'Cancel' }).click();
  await expect(review).toHaveCount(0);
  await expect(button).toBeFocused();
  await choose();
  await expect(review.getByRole('heading', { name: 'Add the profile' })).toBeInViewport();
  const commands = review.getByRole('list', { name: 'Can run commands' });
  await expect(commands.getByText('& evil')).toBeVisible();
  await expect(commands.getByLabel('F5')).not.toBeChecked();
  await expect(review.getByText('Kind regards{KC_ENT}')).toBeVisible();
  // It would be for every app, as another one is.
  const add = review.getByRole('button', { name: 'Add profile' });
  await expect(add).toBeDisabled();
  await review.getByLabel('App it is for').fill('code');
  const wide = await review.evaluate((dialog) => dialog.scrollWidth > dialog.clientWidth);
  expect(wide).toBe(false);
  await add.click();
  await expect(page.getByText('Added the profile “Default (2)”.')).toBeVisible();
  await expect(page.getByLabel('Name')).toHaveValue('Default (2)');
  const saved = await page.evaluate(
    () => (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved,
  );
  expect(saved).toHaveLength(1);
  expect(saved[0]?.rules).toEqual([]);
  expect(saved[0]?.profiles[1]).toMatchObject({ name: 'Default (2)', apps: ['code'] });
  expect(saved[0]?.profiles[1]?.bindings.map(({ enabled }) => enabled)).toEqual([false, true]);
});

test('says which hotkeys are worth a look, and finds one by its keys', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByText('Worth a look (2)').click();
  const list = page.getByRole('list', { name: 'Worth a look' });
  await expect(list).toContainText('Ctrl+W in Default hides what it usually does');
  await list.getByRole('button', { name: /^F13 in Default is on no layer/ }).click();
  const triggers = page.getByLabel('Key or shortcut');
  await expect(triggers.last()).toBeFocused();
  await expect(triggers.last()).toHaveValue('F13');

  await page.getByRole('button', { name: 'Press its keys' }).click();
  await page.keyboard.press('Q');
  await expect(page.getByText('Q does something in Default.')).toBeVisible();
  await expect(triggers).toHaveCount(1);
  await page.getByRole('button', { name: 'Press its keys' }).click();
  await page.keyboard.press('Space');
  await expect(page.getByText('SPC is free.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Press its keys' })).toBeVisible();
  await page.getByRole('button', { name: 'Show all hotkeys' }).click();
  await expect(page.getByLabel(/^Use hotkey/)).toHaveCount(5);
});

/** The settings of somebody who has just installed the app. */
function fresh() {
  const config = structuredClone(ANSWERS.get_profiles);
  config.profiles[0]!.bindings = [];
  return config;
}

/** What the core was sent last, once whatever is being typed is left. */
async function savedLast(page: Page) {
  await page.getByRole('tab', { selected: true }).focus();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  return page.evaluate(() =>
    (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved.at(-1)!,
  );
}

test('makes a hotkey without a button to save it', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await expect(page.getByRole('button', { name: /save|revert/i })).toHaveCount(0);
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByRole('button', { name: 'Record key without keys' }).click();
  await page.keyboard.press('Control+F9');
  await page.getByLabel('Action', { exact: true }).selectOption('run');
  await page.getByLabel('Action value').pressSequentially('format c:');
  await expect(page.getByText('Saves when you leave this entry.')).toBeVisible();
  const saved = () =>
    page.evaluate(() =>
      (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved.map(({ profiles }) =>
        profiles[0]!.bindings.at(-1)!,
      ),
    );
  // So far there is only an empty one: half a command must not run.
  expect((await saved()).every(({ trigger, value }) => !trigger && !value)).toBe(true);
  await page.getByLabel('Action value').press('Tab');
  await page.getByRole('button', { name: /^Ctrl\+F9 Run/ }).click();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  expect((await saved()).at(-1)).toMatchObject({ trigger: 'Ctrl+F9', value: 'format c:' });

  // It can be tried at once, and a window that loses the focus is as good as leaving the field.
  await expect(page.getByText('Ctrl+F9 works now.')).toBeVisible();
  await page.getByRole('button', { name: 'Try it' }).click();
  await expect(page.getByLabel('Box to try hotkeys in')).toBeFocused();
  await page.getByRole('button', { name: /^Ctrl\+F9 Run/ }).click();
  await page.getByLabel('Action value').fill('calc');
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect.poll(async () => (await saved()).at(-1)?.value).toBe('calc');
});

test('does not run half an automation while another window is in front', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('When').selectOption('appFront');
  await automations.getByLabel('App', { exact: true }).fill('chrome.exe');
  await automations.getByLabel('Action', { exact: true }).selectOption('run');
  const command = automations.getByLabel('Action value');
  await command.fill('del C:\\tem');
  const values = () =>
    page.evaluate(() =>
      (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved.map(
        ({ rules }) => (rules as { value: string }[])[0]?.value,
      ),
    );
  // A click beside the fields does not leave the entry, and nor does a look at another window.
  await automations.getByText('then', { exact: true }).click();
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect(page.getByText('Saves when you leave this entry.')).toBeVisible();
  expect(await values()).not.toContain('del C:\\tem');
  await command.fill('del C:\\temp\\old.txt');
  await page.getByRole('tab', { name: 'Hotkeys' }).focus();
  await expect(page.getByText('Saved.', { exact: true })).toBeVisible();
  expect((await values()).at(-1)).toBe('del C:\\temp\\old.txt');
  expect(await values()).not.toContain('del C:\\tem');
});

test('has a deleted profile back', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  const list = page.getByRole('navigation', { name: 'Profiles' });
  const names = async () => (await savedLast(page)).profiles.map(({ name }) => name);
  await page.getByRole('button', { name: '+ Code.exe' }).click();
  await page.getByLabel("Only this profile's hotkeys").check();
  expect(await names()).toEqual(['Default', 'Code']);
  await page.getByRole('button', { name: 'Delete profile' }).click();
  await expect(page.getByLabel('Name')).toHaveValue('Default');
  expect(await names()).toEqual(['Default']);

  const message = page.getByRole('status').filter({ hasText: 'Deleted the profile “Code”.' });
  await message.getByRole('button', { name: 'Undo' }).click();
  await expect(message).toHaveCount(0);
  await expect(page.getByLabel('Name')).toHaveValue('Code');
  await expect(list.getByRole('button', { name: /^Code/ })).toBeFocused();
  await expect(page.getByLabel("Only this profile's hotkeys")).toBeChecked();
  expect(await names()).toEqual(['Default', 'Code']);

  // Also from another tab, and with the keys, step by step.
  await page.keyboard.press('Control+y');
  await expect(list.getByRole('button', { name: /^Code/ })).toHaveCount(0);
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.keyboard.press('Control+z');
  await expect(page.getByText('Undone in the Profiles tab.')).toBeVisible();
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await expect(list.getByRole('button', { name: /^Code/ })).toBeVisible();
});

test('has the first of two hotkeys on one key go on working', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByLabel('Key or shortcut').fill('Q');
  await page.getByLabel('Action value').fill('Word');
  const { bindings } = (await savedLast(page)).profiles[0]!;
  expect(bindings.filter(({ trigger }) => trigger === 'Q')).toHaveLength(2);
  const line = (name: RegExp) => page.getByRole('button', { name });
  await expect(line(/^Q Open Word/)).toHaveAccessibleDescription(
    'Not active: Q is already used: Open firefox.',
  );
  await expect(line(/^Q Open firefox/)).toHaveAccessibleDescription('');
  await expect(page.getByText('Not active: 1 hotkey.')).toBeVisible();
  await expect(page.getByText('Q works now.')).toHaveCount(0);

  // Without the first one the other has its turn, and with it again it waits again.
  await line(/^Q Open firefox/).click();
  await page.getByRole('button', { name: 'Remove key Q', exact: true }).first().click();
  await expect(line(/^Q Open Word/)).toHaveAccessibleDescription('');
  await page.getByRole('button', { name: 'Undo' }).first().click();
  await expect(line(/^Q Open Word/)).toHaveAccessibleDescription(/^Not active/);
  await expect(line(/^Q Open firefox/)).toHaveAccessibleDescription('');

  await page.getByRole('button', { name: 'Show what is not active' }).click();
  await page.getByLabel('Key or shortcut').fill('F8');
  await page.getByRole('tab', { name: 'Hotkeys' }).focus();
  await expect(page.getByText('F8 works now.')).toBeVisible();
  await expect(page.getByText(/^Not active/)).toHaveCount(0);
});

test('asks before quitting only when something could not be saved', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.evaluate(() =>
    Object.assign((window as never)['answers'], { cannot_save: 'the disk is full' }),
  );
  await page.getByLabel('Name').fill('Mine');
  await page.getByRole('tab', { name: 'Settings' }).click();
  await expect(page.getByRole('alert')).toContainText('the disk is full');
  await page.getByRole('button', { name: 'Quit', exact: true }).click();
  const question = page.getByRole('dialog');
  await expect(question).toContainText('could not be saved: the disk is full');
  await question.getByRole('button', { name: 'Cancel' }).click();

  await page.getByRole('tab', { name: 'Profiles' }).click();
  await expect(page.getByText('Could not save: the disk is full')).toBeVisible();
  await page.evaluate(() => Object.assign((window as never)['answers'], { cannot_save: null }));
  await page.getByLabel('Match the screen').check();
  const [profile] = (await savedLast(page)).profiles;
  expect(profile).toMatchObject({ name: 'Mine', matchScreen: true });
});

test('makes the first hotkeys in a minute, and tries them out', async ({ page }) => {
  await withCore(page, { get_profiles: fresh() });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  await hotkeys.getByRole('button', { name: 'Caps Lock as Esc and Ctrl' }).click();
  await expect(hotkeys.getByRole('button', { name: 'CAPS tapped Act as Escape' })).toBeFocused();
  await page.keyboard.press('ArrowDown');
  await expect(hotkeys.getByRole('button', { name: 'CAPS held Act as Left Ctrl' })).toBeFocused();

  await hotkeys.getByRole('button', { name: 'A key for the microphone' }).click();
  await expect(hotkeys.getByLabel('Key or shortcut')).toBeFocused();
  await expect(page.getByText('Not active: 1 hotkey.')).toBeVisible();
  await page.keyboard.type('F9');
  await expect(page.getByText(/^Not active/)).toHaveCount(0);

  // By the keyboard alone, the message is the next stop after the line below. There is one only.
  await page.getByRole('button', { name: 'Undo' }).focus();
  await expect(page.getByText('F9 works now.')).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Try it' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.getByLabel('Box to try hotkeys in')).toBeFocused();
  await expect(page.getByText('Hotkeys work now.')).toBeVisible();
  const { bindings } = (await savedLast(page)).profiles[0]!;
  expect(bindings.map(({ trigger, value, when }) => [trigger, value, when])).toEqual([
    ['CAPS', 'ESC', 'tap'],
    ['CAPS', 'LCTL', 'hold'],
    ['F9', 'microphone', 'press'],
  ]);
  // Whoever wants one of these may want more, until the tab is opened the next time.
  await expect(hotkeys.getByRole('button', { name: 'A key for an app' })).toBeVisible();
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await expect(hotkeys.getByRole('button', { name: 'A key for an app' })).toHaveCount(0);

  // From now on, there are links to the rest of the tab.
  await page.getByRole('link', { name: 'Text shortcuts 0' }).click();
  const heading = page.getByRole('heading', { name: 'Text shortcuts' });
  await expect(heading).toBeInViewport();
  await expect(heading).toBeFocused();
});

test('saves what works, and keeps the rest with the reason beside it', async ({ page }) => {
  await withCore(page);
  // As with text of twice the size in a small window.
  await page.setViewportSize({ width: 340, height: 700 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
  await hotkeys.getByRole('button', { name: /^F13 Volume/ }).click();
  const keys = hotkeys.getByLabel('Key or shortcut');
  await keys.first().fill('Ctrl+nope');
  await expect(hotkeys.getByText('Not active: unknown key "nope" in "Ctrl+nope".')).toBeVisible();
  expect((await savedLast(page)).profiles[0]?.bindings.at(-2)?.trigger).toBe('Ctrl+nope');
  await expect(page.getByText('Not active: 2 hotkeys.')).toBeVisible();

  await keys.first().fill('F14');
  await expect(page.getByText('Not active: 1 hotkey.')).toBeVisible();
  const width = () => page.evaluate(() => document.documentElement.scrollWidth);
  expect(await width()).toBeLessThanOrEqual(340);

  // After a start it is still there, folded like the others.
  const saved = await savedLast(page);
  expect(saved.profiles[0]?.bindings.slice(-2).map(({ trigger }) => trigger)).toEqual(['F14', '']);
  const later = await page.context().newPage();
  await withCore(later, { get_profiles: saved });
  await later.goto('/');
  await later.getByRole('tab', { name: 'Hotkeys' }).click();
  await expect(later.getByText('Not finished: it has no keys yet.', { exact: true })).toBeVisible();
  const field = later.getByLabel('Key or shortcut');
  await expect(field).toHaveCount(0);
  await later.getByRole('button', { name: 'Show what is not active' }).click();
  await expect(field).toBeFocused();
  await expect(field).toBeInViewport();
  await field.fill('F15');
  await later.getByLabel('Action value').fill('Word');
  await expect(later.getByRole('button', { name: 'F15 Open Word' })).toBeVisible();
  expect((await savedLast(later)).profiles[0]?.bindings.at(-1)).toMatchObject({ value: 'Word' });
  await expect(later.getByText(/^Not active/)).toHaveCount(0);
});

test('sets up a call: push to talk, the volume of the app and an automation', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  const add = async (key: string, action: string) => {
    await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
    await hotkeys.getByLabel('Key or shortcut').last().fill(key);
    await hotkeys.getByLabel('Action', { exact: true }).last().selectOption(action);
  };
  await add('F14', 'Microphone while held');
  await expect(hotkeys.getByLabel('Action value').last()).toHaveValue('push');
  await add('F15', 'Set the volume');
  await hotkeys.getByLabel('Whose volume').last().selectOption('The app in front');
  await hotkeys.getByLabel('Action value').last().selectOption('Exactly');
  await hotkeys.getByLabel('Volume in percent').last().fill('40');

  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('When').selectOption('A call begins');
  const action = automations.getByLabel('Action', { exact: true });
  await expect(action.getByRole('option', { name: 'Microphone while held' })).toHaveCount(0);
  await action.selectOption('toggle');
  await automations.getByLabel('Action value').selectOption('Stay awake');
  const saved = await savedLast(page);
  const common = { when: 'press', enabled: true };
  expect(saved.profiles[0]?.bindings.slice(-2)).toEqual([
    { trigger: 'F14', action: 'talk', value: 'push', ...common },
    { trigger: 'F15', action: 'volume', value: 'app 40', ...common },
  ]);
  expect(saved.rules).toEqual([
    { trigger: { on: 'callBegan' }, action: 'toggle', value: 'awake on', enabled: true },
  ]);
});

test('keeps a window on top and dims the screen with keys, in a macro and by itself', async ({
  page,
}) => {
  await withCore(page);
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  const add = async (key: string, action: string, value: string) => {
    await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
    await hotkeys.getByLabel('Key or shortcut').last().fill(key);
    await hotkeys.getByLabel('Action', { exact: true }).last().selectOption(action);
    await hotkeys.getByLabel('Action value').last().selectOption(value);
  };
  await add('F14', 'Move the window, or keep it on top', 'Keep on top, or not');
  await add('F15', 'Set the screen brightness', 'Darker by');
  await hotkeys.getByLabel('Brightness in percent').fill('20');
  await expect(hotkeys).toContainText('the one with the window in front');

  const library = page.getByRole('region', { name: 'Computer macros' });
  await library.getByRole('button', { name: 'New macro' }).click();
  await library.getByRole('button', { name: 'Add action to Macro 1' }).click();
  await library.getByLabel('Action', { exact: true }).selectOption('Set the screen brightness');
  await library.getByLabel('Action value').selectOption('Exactly');
  await library.getByRole('button', { name: 'Insert' }).click();
  await expect(library.getByLabel('What Macro 1 types')).toHaveValue('{do brightness 10}');

  // Nobody looks how things are, so it has to say which way.
  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('When').selectOption('A call begins');
  await automations.getByLabel('Action', { exact: true }).selectOption('window');
  const value = automations.getByLabel('Action value');
  await expect(value.getByRole('option', { name: 'Keep on top, or not' })).toHaveCount(0);
  await value.selectOption('Keep on top');
  const wide = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  );
  expect(wide).toBe(false);
  const saved = await savedLast(page);
  const common = { when: 'press', enabled: true };
  expect(saved.profiles[0]?.bindings.slice(-2)).toEqual([
    { trigger: 'F14', action: 'window', value: 'on-top', ...common },
    { trigger: 'F15', action: 'brightness', value: '-20', ...common },
  ]);
  expect(saved.rules).toEqual([
    { trigger: { on: 'callBegan' }, action: 'window', value: 'on-top on', enabled: true },
  ]);
});

test('switches keyboard layouts with keys, for an app and for a mistyped word', async ({
  page,
}) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  const add = async (key: string, action: string, value: string) => {
    await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
    await hotkeys.getByLabel('Key or shortcut').last().fill(key);
    await hotkeys.getByLabel('Action', { exact: true }).last().selectOption(action);
    await hotkeys.getByLabel('Action value').last().selectOption(value);
  };
  await add('F14', 'Switch keyboard layout', 'Russian');
  await add('F15', 'Switch keyboard layout', 'The next one');
  await add('F16', 'Change the selected text', 'Retype in the next layout');
  await expect(hotkeys).toContainText('the word just before the cursor, or else the selected text');

  const automations = page.getByRole('region', { name: 'Automations' });
  await automations.getByRole('button', { name: 'New automation' }).click();
  await automations.getByLabel('When').selectOption('App comes to the front');
  await automations.getByLabel('App').fill('Code.exe');
  await automations.getByLabel('Action', { exact: true }).selectOption('Switch keyboard layout');
  await expect(automations.getByLabel('Action value')).toHaveValue('English (US)');
  const saved = await savedLast(page);
  const common = { when: 'press', enabled: true };
  expect(saved.profiles[0]?.bindings.slice(-3)).toEqual([
    { trigger: 'F14', action: 'language', value: 'Russian', ...common },
    { trigger: 'F15', action: 'language', value: 'next', ...common },
    { trigger: 'F16', action: 'text', value: 'retype', ...common },
  ]);
  expect(saved.rules).toEqual([
    {
      trigger: { on: 'appFront', app: 'Code.exe' },
      action: 'language',
      value: 'English (US)',
      enabled: true,
    },
  ]);
});

test('makes a profile for one website', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByRole('button', { name: 'New profile', exact: true }).click();
  await page.getByLabel('Name').fill('Videos');
  await page.getByLabel('App to add').fill('chrome.exe');
  // As slow as a person. The line below says more meanwhile, and must not grow over the button.
  const line = page.locator('.saved-line');
  const height = () => line.evaluate((node) => node.clientHeight);
  const before = await height();
  await page.getByRole('button', { name: 'Add app' }).click({ delay: 150 });
  const words = page.getByLabel('Words in the title');
  await words.fill('YouTube');
  expect(await height()).toBe(before);
  await words.press('Enter');
  await expect(words).toHaveValue('');
  await expect(page.getByRole('button', { name: 'Remove YouTube' })).toBeVisible();
  const list = page.getByRole('navigation', { name: 'Profiles' });
  await expect(list).toContainText('chrome.exe with “YouTube” in the title');
  const wide = await page.evaluate(
    () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
  );
  expect(wide).toBe(false);
  const saved = await savedLast(page);
  expect(saved.profiles[1]).toMatchObject({
    name: 'Videos',
    apps: ['chrome.exe'],
    titleWords: ['YouTube'],
  });
});

test('draws the keys with the layout in use', async ({ page }) => {
  await withCore(page, {
    key_legends: { 28: ['z', 'Z'], 29: ['y', 'Y'], 45: ['ß', '?'], 46: ['´', '`'], 51: ['ö', 'Ö'] },
  });
  await page.goto('/');
  // The keys of this keyboard are in the order of their keycodes.
  const y = page.getByTestId('key-1-9');
  await expect(y).toHaveText('Z');
  await y.click();
  await expect(page.getByText('KC_Y: Z (Y on a US keyboard)')).toBeVisible();
  const search = page.getByLabel('Search keycodes');
  const found = page.getByRole('group', { name: 'Keycodes', exact: true });
  for (const query of ['ö', ';']) {
    await search.fill(query);
    await expect(found.getByRole('button', { name: /^KC_SCLN: Ö/ })).toBeVisible();
  }
  await page.getByRole('tab', { name: 'Settings' }).click();
  await page.getByRole('switch', { name: "Draw the keys with your computer's layout" }).uncheck();
  await page.getByRole('tab', { name: 'Keymap' }).click();
  await expect(y).toHaveText('Y');
  await page.reload();
  await expect(y).toHaveText('Y');
});

test('has a long list of apps that Tab passes by and the mouse can scroll', async ({ page }) => {
  const apps = Array.from({ length: 60 }, (_, index) => ({
    name: `App ${index}`,
    program: `app${index}`,
    switches: true,
  }));
  await withCore(page, { installed_apps: apps });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByRole('button', { name: 'New profile', exact: true }).click();
  const field = page.getByLabel('App to add');
  const list = page.getByRole('listbox', { name: 'Apps' });
  await field.pressSequentially('app');
  await expect(list).toBeVisible();
  // Scrollbars are hidden here, but the edge around the apps is no app either.
  await list.click({ position: { x: 2, y: 60 } });
  await expect(list).toBeVisible();
  await expect(field).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(list).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Add app' })).toBeFocused();
});

test('picks apps by the names people know', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const hotkeys = page.getByRole('region', { name: 'Hotkeys', exact: true });
  await hotkeys.getByRole('button', { name: 'Add hotkey' }).click();
  await hotkeys.getByLabel('Key or shortcut').last().fill('F14');
  await hotkeys.getByLabel('Action', { exact: true }).last().selectOption('Open or focus app');
  const app = hotkeys.getByRole('combobox', { name: 'Action value' }).last();
  await app.focus();
  await expect(hotkeys.getByText(/^Pressed again, the key goes on/)).toBeVisible();
  await app.pressSequentially('wo');
  const list = page.getByRole('listbox', { name: 'Apps' });
  await expect(list.getByRole('option')).toHaveText(/Word\s+WINWORD.EXE/);
  await app.press('ArrowDown');
  await app.press('Enter');
  await expect(app).toHaveValue('Word');
  await expect(list).toHaveCount(0);

  await page.getByRole('tab', { name: 'Profiles' }).click();
  await page.getByRole('button', { name: 'New profile', exact: true }).click();
  const added = page.getByLabel('App to add');
  await added.click();
  // Those seen lately go first, and every option can be reached.
  await expect(list.getByRole('option').first()).toHaveText('Code.exe');
  await list.getByRole('option', { name: 'Calculator' }).click();
  await expect(added).toHaveValue('CalculatorApp.exe');
  await expect(added).toBeFocused();
  await added.press('Enter');
  await added.fill('word');
  await added.press('Enter');
  await expect(list).toHaveCount(0);
  const saved = await savedLast(page);
  expect(saved.profiles[0]?.bindings.at(-1)).toMatchObject({ action: 'open', value: 'Word' });
  expect(saved.profiles[1]?.apps).toEqual(['CalculatorApp.exe', 'WINWORD.EXE']);
});

test("has the other hotkeys rest in a game's profile", async ({ page }) => {
  await withCore(page);
  // As small as the line below still stays in view.
  await page.setViewportSize({ width: 480, height: 520 });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Profiles' }).click();
  const line = page.locator('.saved-line');
  await expect(line).toBeInViewport({ ratio: 1 });
  await expect(line).toContainText('Saved.');
  await page.getByRole('button', { name: '+ Code.exe' }).click();

  const rest = page.getByLabel("Only this profile's hotkeys");
  await rest.check();
  await expect(page.getByText(/text shortcuts rest here/)).toBeVisible();
  // Whatever gets the focus is above the line.
  for (const button of [page.getByRole('button', { name: 'Delete profile' }), rest]) {
    await button.focus();
    const [above, below] = [await button.boundingBox(), await line.boundingBox()];
    expect(above!.y + above!.height).toBeLessThanOrEqual(below!.y);
    expect(above!.y).toBeGreaterThanOrEqual(0);
  }
  const saved = await savedLast(page);
  expect(saved.profiles.map(({ onlyOwnHotkeys }) => onlyOwnHotkeys)).toEqual([false, true]);
  // A message does not hide behind the line, nor does it cover that.
  await page.getByRole('button', { name: 'Delete profile' }).click();
  const message = page.getByRole('status').filter({ hasText: 'Deleted the profile' });
  await expect(message).toBeInViewport({ ratio: 1 });
  const [above, below] = [await message.boundingBox(), await line.boundingBox()];
  expect(above!.y + above!.height).toBeLessThanOrEqual(below!.y);

  // On a lower window the line would take too much of it.
  await page.setViewportSize({ width: 480, height: 400 });
  await page.evaluate(() => window.scrollTo(0, 0));
  await expect(line).not.toBeInViewport();
});

test('puts back a keymap that a firmware update has reset', async ({ page }) => {
  // What `withCore` has on its keyboard is what this firmware comes with.
  const firmware = Array.from({ length: 4 }, (_, layer) =>
    Array.from({ length: 90 }, (_, i) => (layer ? 'KC_TRNS' : `0x${(4 + i).toString(16)}`)),
  );
  const mine = firmware.map((layer) => [...layer]);
  mine[0]!.splice(1, 3, 'KC_F13', 'KC_F14', 'LCTL(KC_C)');
  await withCore(page, {
    restore_points: [{ id: 1_790_000_000_000, cause: 'daily', keyboard: 'NUT65' }],
    read_restore_point: { name: 'NUT65', vendorProductId: 0x342de51a, layers: mine },
  });
  await page.addInitScript((first) => {
    if (localStorage.getItem('rust-via.keyboards')) return;
    const memory = { seen: 'mine', first, resetAt: 1 };
    localStorage.setItem('rust-via.keyboards', JSON.stringify({ '342de51a': memory }));
  }, firmware);
  const written = () => page.evaluate(() => (window as unknown as { keys: number[][] }).keys);
  await page.goto('/');
  const card = page.getByRole('region', { name: 'Was your keymap reset?' });
  await expect(card).toContainText('has 3 keys that the keyboard no longer has.');
  await card.getByText('What would come back').click();
  await expect(card.getByRole('listitem').last()).toHaveText('D → Ctrl + C');

  // Until it is answered, it is asked again.
  await page.reload();
  await expect(card).toBeVisible();
  expect(await written()).toEqual([]);
  await card.getByRole('button', { name: 'Put it back' }).click();
  await expect(page.getByText('Your keymap is back.')).toBeVisible();
  await expect(card).toBeHidden();
  expect(await written()).toEqual([
    [0, 0, 1, 0, 0x68],
    [0, 0, 2, 0, 0x69],
    [0, 0, 3, 1, 0x06],
  ]);
});

test('shows music on the keys the first time, where the bar cannot be drawn on', async ({
  page,
}) => {
  const music = {
    id: 'music',
    name: 'Music light',
    description: 'The light bar moves with the sound your computer plays.',
    program: null,
    fields: [],
    enabled: false,
    begun: false,
    settings: {
      style: 'spectrum',
      rainbow: true,
      color: '#7c4dff',
      sensitivity: 100,
      smoothing: 70,
      keys: false,
    },
    readings: null,
    problem: null,
    showing: true,
    onlyOnStrip: false,
  };
  await withCore(page, {
    plugins: [music],
    lights_status: { ...ANSWERS.lights_status, strip: 'unsupported', singleKeys: false },
    // As the maker ships it: Fn, and the music mode of the bar on Fn + Delete, for both systems.
    changed_keys: { 71: 0x5221, 119: 0x7e0c, [180 + 71]: 0x5223, [180 + 119]: 0x7e0c },
  });
  await page.goto('/');
  await page.getByRole('tab', { name: 'Lighting' }).click();
  await page.getByRole('button', { name: 'Open Live lights' }).click();
  await expect(page.getByRole('tab', { name: 'Live lights' })).toBeFocused();

  const card = page.getByRole('region', { name: 'Music light' });
  await expect(card.getByLabel('Style')).toBeHidden();
  const { height } = (await card.boundingBox())!;
  expect(height).toBeLessThan(70);
  await card.getByRole('switch').check();
  await expect(card.getByRole('button', { name: 'Showing…' })).toBeDisabled();
  await expect(card.getByText(/so this lights the keys instead/)).toBeVisible();
  await expect(card.getByLabel('Light the keys too')).toBeChecked();
  await expect(card.getByText(/music mode of its own/)).toContainText('press Fn + Delete.');
  const shown = () => page.evaluate(() => (window as unknown as { shown: string[] }).shown);
  expect(await shown()).toEqual(['music']);
  await expect(card.getByRole('button', { name: 'Show for 5 seconds' })).toBeEnabled({
    timeout: 10_000,
  });
});
