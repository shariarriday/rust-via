import { readFile } from 'node:fs/promises';
import { expect, test, type Page } from '@playwright/test';

/** Opens the app in demo mode and fails the test on any console error. */
async function openDemo(page: Page) {
  const errors: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') errors.push(message.text());
  });
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the demo' }).click();
  await expect(page.getByRole('tablist', { name: 'Sections' })).toBeVisible();
  return errors;
}

test('shows the connect screen', async ({ page }) => {
  await page.goto('/');
  await expect(page).toHaveTitle('rust-via');
  await expect(page.getByRole('heading', { name: 'Configure your keyboard' })).toBeVisible();
  // Outside the desktop app only the demo keyboard is available.
  await expect(page.getByText('Running in a browser')).toBeVisible();
});

test('shows where the focus is in high contrast', async ({ page }) => {
  await page.emulateMedia({ forcedColors: 'active' });
  await page.goto('/');
  await page.keyboard.press('Tab');
  const button = page.getByRole('button', { name: 'Try the demo' });
  await expect(button).toBeFocused();
  // Shadows, which show it otherwise, are gone in this mode.
  await expect(button).toHaveCSS('box-shadow', 'none');
  await expect(button).toHaveCSS('outline-style', 'solid');
  await expect(button).not.toHaveCSS('outline-color', 'rgba(0, 0, 0, 0)');
});

test('remaps a key in the demo', async ({ page }) => {
  const errors = await openDemo(page);
  const key = page.getByTestId('key-0-1');
  await expect(key).toHaveAttribute('aria-label', /KC_1/);

  await key.click();
  await page.getByLabel('Search keycodes').fill('KC_HOME');
  await page
    .getByRole('group', { name: 'Keycodes' })
    .getByRole('button', { name: /^KC_HOME/ })
    .click();

  await expect(key).toHaveAttribute('aria-label', /KC_HOME/);
  await expect(page.getByTestId('key-0-2')).toHaveAttribute('aria-pressed', 'true');

  await page.getByRole('button', { name: 'Layer 1', exact: true }).click();
  await expect(key).toHaveAttribute('aria-label', /KC_F1/);
  expect(errors).toEqual([]);
});

test('hides lighting options that do not apply to the effect', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Lighting' }).click();
  await expect(page.getByLabel('Effect Speed')).toBeVisible();
  await page.getByLabel('Effect', { exact: true }).selectOption({ label: 'All Off' });
  await expect(page.getByLabel('Effect Speed')).toHaveCount(0);
  await page.getByLabel('Effect', { exact: true }).selectOption({ label: 'Breathing' });
  await expect(page.getByLabel('Color hue')).toBeVisible();
  expect(errors).toEqual([]);
});

test('changes a keyboard macro, which saves itself, and undoes that', async ({ page }) => {
  const errors = await openDemo(page);
  const macros = page.getByRole('region', { name: 'Keyboard macros' });
  await macros.getByRole('button', { name: 'Keyboard macros' }).click();
  const line = macros.getByRole('button', { name: /^M0/ });
  await line.click();
  const editor = macros.getByLabel('What M0 types');
  await expect(editor).toHaveValue('Hello from my NUT65!{KC_ENT}');
  await editor.fill('Thanks!{250}');
  await expect(macros.getByText('Saves when you leave this macro.')).toBeVisible();
  // At the cursor, and still in the same entry.
  await macros.getByLabel('Key to insert').selectOption('KC_ENT');
  await macros.getByRole('button', { name: 'Insert key' }).click();
  await expect(editor).toHaveValue('Thanks!{250}{KC_ENT}');
  await expect(macros.getByText('Saves when you leave this macro.')).toBeVisible();
  await page.getByRole('button', { name: 'Layer 1', exact: true }).click();
  await expect(macros.getByText('Saved on the keyboard.')).toBeVisible();
  await expect(line).toContainText('Type “Thanks!”, wait 250 ms, press Enter');

  // What is wrong stays where it is, and the keyboard goes on with the other.
  await editor.fill('{KC_NOPE}');
  await page.getByRole('button', { name: 'Layer 0', exact: true }).click();
  await expect(macros.getByText('Not saved: Unknown key "KC_NOPE".')).toBeVisible();
  await expect(macros.getByText('Saved on the keyboard, except M0.')).toBeVisible();
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(line).toContainText('Type “Thanks!”');
  await page.getByRole('button', { name: 'Undo' }).click();
  await expect(line).toContainText('Type “Hello from my NUT65!”, press Enter');
  await expect(macros.getByText('Saved on the keyboard.')).toBeVisible();
  expect(errors).toEqual([]);
});

test('gets from a key to its keyboard macro and back', async ({ page }) => {
  const errors = await openDemo(page);
  const key = page.getByTestId('key-0-1');
  await key.click();
  await page.getByLabel('Search keycodes').fill('MC_5');
  await page
    .getByRole('group', { name: 'Keycodes' })
    .getByRole('button', { name: /^MC_5:/ })
    .click();
  await page.getByRole('button', { name: 'Write macro M5' }).click();
  const macros = page.getByRole('region', { name: 'Keyboard macros' });
  const editor = macros.getByLabel('What M5 types');
  await expect(editor).toBeFocused();
  await page.keyboard.type('Kind regards');
  await page.getByRole('button', { name: 'Layer 2', exact: true }).click();
  await expect(macros.getByRole('button', { name: /^M5/ })).toContainText('Type “Kind regards”');
  await expect(macros.getByText('Saved on the keyboard.')).toBeVisible();

  await macros.getByRole('button', { name: 'Show 1 on layer 0' }).click();
  await expect(key).toBeFocused();
  await expect(key).toBeInViewport();
  await expect(page.getByRole('button', { name: 'Edit macro M5' })).toBeVisible();

  // Deleting it asks nothing, and can be taken back.
  await macros.getByRole('button', { name: 'Delete M5' }).click();
  await expect(macros.getByRole('button', { name: /^M5/ })).toHaveCount(0);
  await page.getByRole('button', { name: 'Undo', exact: true }).last().click();
  await expect(macros.getByRole('button', { name: /^M5/ })).toBeFocused();
  await expect(macros.getByRole('button', { name: /^M5/ })).toContainText('Kind regards');
  expect(errors).toEqual([]);
});

test('detects key presses in the key tester', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Key tester' }).click();
  await expect(page.getByTestId('tested-count')).toHaveText('0');
  await page.keyboard.down('q');
  await expect(page.getByTestId('tester-1-1')).toHaveClass(/pressed/);
  await page.keyboard.up('q');
  await page.keyboard.press('w');
  await expect(page.getByTestId('tested-count')).toHaveText('2');
  expect(errors).toEqual([]);
});

test('tests Tab, Enter and the like, and lets go of them for whoever has no mouse', async ({
  page,
}) => {
  const errors = await openDemo(page);
  const tester = page.getByRole('tab', { name: 'Key tester' });
  const count = page.getByTestId('tested-count');
  await tester.click();
  // Longer than it takes to look at the keys once.
  const press = (key: string) => page.keyboard.press(key, { delay: 80 });
  await press('F5');
  await press('F10');
  const keys = ['Tab', 'Enter', 'Space', 'Alt', 'ArrowRight', 'ArrowLeft', 'Escape'];
  for (const key of keys) await press(key);
  await expect(count).toHaveText(String(keys.length));
  // Nor does a button react that was just clicked.
  await page.getByRole('button', { name: 'Reset' }).click();
  await expect(count).toHaveText('0');
  await press('q');
  await press('Enter');
  await press('Space');
  await expect(count).toHaveText('3');
  await expect(tester).toHaveAttribute('aria-selected', 'true');

  await page.keyboard.press('Escape');
  await page.keyboard.press('Escape');
  const start = page.getByRole('button', { name: 'Start testing' });
  await expect(start).toBeFocused();
  await page.keyboard.press('Shift+Tab');
  await expect(tester).toBeFocused();
  // The arrow keys lead past it, and into it only when asked to.
  await page.keyboard.press('ArrowRight');
  await expect(page.getByRole('tab', { name: 'Settings' })).toBeFocused();
  await page.keyboard.press('ArrowLeft');
  await expect(tester).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(start).toBeFocused();
  await page.keyboard.press('Space');
  await expect(page.getByRole('button', { name: 'Stop testing' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('button', { name: 'Stop testing' })).toBeFocused();
  expect(errors).toEqual([]);
});

test('exports a readable backup', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Settings' }).click();
  const [download] = await Promise.all([
    page.waitForEvent('download'),
    page.getByRole('button', { name: 'Export backup' }).click(),
  ]);
  expect(download.suggestedFilename()).toMatch(/^nut65-\d{4}-\d{2}-\d{2}\.json$/);
  const backup = JSON.parse(await readFile(await download.path(), 'utf8')) as {
    name: string;
    layers: string[][];
    macros: string[];
  };
  expect(backup.name).toBe('NUT65');
  expect(backup.layers).toHaveLength(4);
  expect(backup.layers[0]?.[0]).toBe('KC_ESC');
  expect(backup.macros[0]).toBe('Hello from my NUT65!{KC_ENT}');
  expect(errors).toEqual([]);
});

test('works on a narrow screen', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const errors = await openDemo(page);
  await expect(page.getByTestId('key-0-0')).toBeVisible();
  const macros = page.getByRole('region', { name: 'Keyboard macros' });
  const unfold = async () => {
    await macros.getByRole('button', { name: 'Keyboard macros' }).click();
    await macros.getByRole('button', { name: /^M0/ }).click();
    await expect(macros.getByLabel('What M0 types')).toBeVisible();
  };

  // Down to a window of 640 pixels at a zoom of 200%.
  for (const width of [420, 390, 320]) {
    await page.setViewportSize({ width, height: 844 });
    for (const tab of await page.getByRole('tab').all()) {
      await tab.click();
      if ((await tab.innerText()) === 'Keymap') await unfold();
      const wide = await page.evaluate(() => document.documentElement.scrollWidth);
      expect(wide, `${await tab.innerText()} at ${width}`).toBeLessThanOrEqual(width);
    }
    await expect(page.getByRole('button', { name: 'Disconnect' })).toBeInViewport({ ratio: 1 });
  }
  expect(errors).toEqual([]);
});

test('tells what each live light does on a narrow screen', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Live lights' }).click();
  const about = page.getByText('Any script flashes the lights with one command');
  const head = async () => (await about.boundingBox())!.height;
  const line = await head();
  for (const width of [420, 320]) {
    await page.setViewportSize({ width, height: 844 });
    expect(await head()).toBeGreaterThan(line * 1.5);
    const cut = await about.evaluate((it) => it.scrollWidth > it.clientWidth);
    expect(cut).toBe(false);
  }
  expect(errors).toEqual([]);
});

test('previews the lighting', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Lighting' }).click();
  await expect(page.getByTestId('preview-effect')).toHaveText('Cycle Left Right');
  await page.getByLabel('Effect', { exact: true }).selectOption({ label: 'Breathing' });
  await expect(page.getByTestId('preview-effect')).toHaveText('Breathing');
  await page.getByRole('button', { name: 'Red', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Red', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(page.getByRole('heading', { name: 'Light bar' })).toBeVisible();
  expect(errors).toEqual([]);
});

test('shows usage limits and task activity without a live account', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Live lights' }).click();
  const usage = page.getByRole('region', { name: 'Claude and Codex limits' });
  await usage.getByRole('switch').check();
  await expect(usage.getByText('Claude · 35% used')).toBeVisible();
  await expect(usage.getByText('Codex · 92% used')).toBeVisible();
  await usage.getByLabel('Fill with').selectOption({ label: 'What remains' });
  await expect(usage.getByText('Codex · 8% remaining')).toBeVisible();
  await usage.getByLabel('Measure').selectOption('task');
  await expect(usage.getByText('Claude · Working')).toBeVisible();
  await usage.getByLabel('Show').selectOption('auto');
  await expect(usage.getByText('Codex · 60% complete')).toHaveCount(0);

  // The preview shows what the plugin draws, and the settings are still there later.
  await page.getByRole('tab', { name: 'Lighting' }).click();
  await expect(page.getByText('The light bar shows Claude and Codex limits.')).toBeVisible();
  await page.getByRole('tab', { name: 'Live lights' }).click();
  await expect(usage.getByLabel('Show')).toHaveValue('auto');
  expect(errors).toEqual([]);
});

test('moves the light bar with music, until every light is turned off', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Live lights' }).click();
  const music = page.getByRole('region', { name: 'Music light' });
  await music.getByRole('switch').check();
  await expect(music.getByText('On the light bar')).toBeVisible();
  await music.getByLabel('Style').selectOption('pulse');

  await page.getByRole('tab', { name: 'Lighting' }).click();
  await expect(page.getByTestId('preview-source')).toHaveText('Calculated like the firmware does');
  const off = page.getByRole('button', { name: 'RGB off' });
  await off.click();
  await expect(page.getByTestId('preview-source')).toHaveText('Lights off');
  await expect(page.getByLabel('Effect', { exact: true })).toBeDisabled();
  await off.click();
  await expect(page.getByLabel('Effect', { exact: true })).toBeEnabled();
  expect(errors).toEqual([]);
});

test('shows progress and temperatures, the higher in the list first', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Live lights' }).click();
  const progress = page.getByRole('region', { name: 'Progress' });
  const system = page.getByRole('region', { name: 'System monitor' });
  await progress.getByRole('switch').check();
  await expect(progress.getByText('File Explorer · 42%')).toBeVisible();
  await system.getByRole('switch').check();
  await expect(system.getByText('64 °C · 38% busy')).toBeVisible();
  // It goes first for five seconds, as it is on for the first time.
  await expect(system.getByText('On the light bar')).toBeVisible();
  await expect(progress.getByText('On the light bar')).toBeVisible({ timeout: 10_000 });

  const up = system.getByRole('button', { name: 'Move System monitor up' });
  // The button may go off between a look at it and the click, which would then wait for ever.
  await expect(async () => {
    if (await up.isEnabled()) await up.click({ timeout: 500 });
    await expect(up).toBeDisabled({ timeout: 100 });
  }).toPass({ timeout: 10_000 });
  await expect(system.getByText('On the light bar')).toBeVisible();
  await page.getByRole('tab', { name: 'Lighting' }).click();
  await expect(page.getByText('The light bar shows System monitor.')).toBeVisible();
  expect(errors).toEqual([]);
});

test('controls the light bar separately and with the keys', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Lighting' }).click();
  const mode = page.getByLabel('Bar mode');
  await expect(page.getByLabel('Keys and bar')).toHaveValue('-1');
  await mode.selectOption({ label: 'Blue' });
  await page.getByLabel('Bar brightness').press('ArrowLeft');
  await expect(page.getByLabel('Bar brightness')).toHaveValue('4');
  const music = page.getByRole('switch', { name: 'Music mode' });
  await music.check();
  await expect(mode).toBeDisabled();
  await music.uncheck();
  await page.getByLabel('Keys and bar').selectOption({ label: 'Splash' });
  await expect(page.getByTestId('preview-effect')).toHaveText('Splash');
  await page.getByLabel('Keys and bar').selectOption({ label: 'Separate lighting' });
  await expect(page.getByTestId('preview-effect')).toHaveText('Cycle Left Right');
  await expect(mode).toHaveValue('9');
  await page.getByText('Assign a shortcut').click();
  await expect(page.getByLabel('Shortcut key')).toHaveValue('-1');
  await expect(page.getByRole('button', { name: 'Assign key' })).toBeDisabled();
  await page.getByLabel('Shortcut key').selectOption('1');
  await page.getByRole('button', { name: 'Assign key' }).click();
  await page.getByRole('tab', { name: 'Keymap' }).click();
  await page.getByRole('button', { name: 'Layer 1', exact: true }).click();
  await expect(page.getByTestId('key-0-1')).toContainText('RL_MOD');
  expect(errors).toEqual([]);
});
