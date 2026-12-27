import { expect, test } from '@playwright/test';
import { withCore, type ANSWERS } from './fake-core';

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

test('gives a key a hold action and saves it', async ({ page }) => {
  await withCore(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the demo' }).click();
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
