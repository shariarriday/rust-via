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
  await expect(page).toHaveTitle('NUT65 Configurator');
  await expect(page.getByRole('heading', { name: 'Configure your NUT65' })).toBeVisible();
  // Playwright's Chromium supports WebHID, so the connect button is offered.
  await expect(page.getByRole('button', { name: 'Connect keyboard' })).toBeVisible();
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

test('edits and saves a macro', async ({ page }) => {
  const errors = await openDemo(page);
  await page.getByRole('tab', { name: 'Macros' }).click();
  const editor = page.getByLabel('Macro 0 text');
  await expect(editor).toHaveValue('Hello from my NUT65!{KC_ENT}');
  await editor.fill('Thanks!{250}{KC_LCTL,KC_S}');
  await page.getByRole('button', { name: 'Save macros' }).click();
  await expect(page.getByText('Macros saved to the keyboard.')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save macros' })).toBeDisabled();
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
  await page.getByRole('tab', { name: 'Macros' }).click();
  await expect(page.getByLabel('Macro 0 text')).toBeVisible();
  expect(errors).toEqual([]);
});

test('keeps working offline after the first visit', async ({ page, context }) => {
  await page.goto('/');
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  // The service worker caches the app shell and assets as they are fetched.
  await page.reload();
  await expect(page.getByRole('button', { name: 'Try the demo' })).toBeVisible();

  await context.setOffline(true);
  await page.reload();
  await page.getByRole('button', { name: 'Try the demo' }).click();
  await expect(page.getByTestId('key-0-0')).toBeVisible();
});

test('meets the browser requirements for installing as an app', async ({ page, context }) => {
  await page.goto('/');
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready;
  });
  const cdp = await context.newCDPSession(page);
  const { installabilityErrors } = await cdp.send('Page.getInstallabilityErrors');
  expect(installabilityErrors).toEqual([]);

  const manifest = await (await page.request.get('/manifest.webmanifest')).json();
  for (const icon of manifest.icons) {
    expect((await page.request.get(new URL(icon.src, page.url()).href)).ok()).toBe(true);
  }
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
