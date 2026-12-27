import { expect, test } from '@playwright/test';
import { ANSWERS, withCore } from './fake-core';

test('draws the hotkeys in the overlay window', async ({ page }) => {
  await withCore(page);
  await page.setViewportSize({ width: 1080, height: 560 });
  await page.goto('/overlay.html');
  const keyboard = page.getByRole('group', { name: 'Hotkeys' });
  await expect(keyboard).toContainText('ESC Hold: LCTL');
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

test('tells how it starts and quits, and what is wrong', async ({ page, context }) => {
  await context.grantPermissions(['clipboard-read', 'clipboard-write']);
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
  await app.getByRole('button', { name: 'Copy a problem report…' }).click();
  await expect(app.getByLabel('Problem report')).toHaveValue(ANSWERS.problem_report);
  await app.getByRole('button', { name: 'Copy', exact: true }).click();
  await expect(app).toContainText('Copied.');
  const copied = await page.evaluate(() => navigator.clipboard.readText());
  expect(copied).toBe(ANSWERS.problem_report);

  // Quitting would lose an edit, so it asks.
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await expect(page.getByRole('tab', { name: 'Hotkeys (unsaved changes)' })).toBeVisible();
  await page.getByRole('tab', { name: 'Settings' }).click();
  await app.getByRole('button', { name: 'Quit' }).click();
  await expect(page.getByRole('dialog')).toContainText('Quit without saving?');
  await page.reload();
  await expect(page.getByRole('tablist')).toBeVisible();
  await expect(welcome).toHaveCount(0);
});

test('gives a key a hold action and saves it', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  await page.getByRole('button', { name: 'Add hotkey' }).click();
  await page.getByLabel('Key or shortcut').last().fill('Q');
  await expect(page.getByText(/cannot be told apart|Used twice/).first()).toBeVisible();
  await page.getByLabel('How it is pressed').nth(2).selectOption('tap');
  await page.getByLabel('How it is pressed').last().selectOption('hold');
  await expect(page.getByText(/cannot be told apart|Used twice/)).toHaveCount(0);
  await page.getByLabel('Action', { exact: true }).last().selectOption('overlay');
  await page.getByRole('button', { name: 'Save hotkeys' }).click();
  await expect(page.getByText('Hotkeys saved.')).toBeVisible();
  const saved = await page.evaluate(
    () => (window as unknown as { saved: (typeof ANSWERS.get_profiles)[] }).saved,
  );
  expect(saved[0]?.profiles[0]?.bindings.at(-1)).toEqual({
    trigger: 'Q',
    action: 'overlay',
    value: '',
    when: 'hold',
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
  await expect(tabs).toHaveText(['Connect', 'Plugins', 'Hotkeys', 'Profiles', 'Settings']);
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

test('makes an automation that plays a macro with actions', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('tab', { name: 'Hotkeys' }).click();
  const library = page.getByRole('region', { name: 'Macro library' });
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
  await page.getByRole('button', { name: 'Save hotkeys' }).click();
  await expect(page.getByText('Hotkeys saved.')).toBeVisible();
  const saved = await page.evaluate(
    () => (window as unknown as { saved: { rules: unknown[] }[] }).saved,
  );
  expect(saved[0]?.rules).toEqual([
    {
      trigger: { on: 'time', at: '17:45', days: ['mon', 'tue', 'wed', 'thu', 'fri', 'sat'] },
      action: 'play',
      value: 'Macro 1',
      enabled: true,
    },
  ]);
});
