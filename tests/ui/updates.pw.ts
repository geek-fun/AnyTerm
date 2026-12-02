import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('updates are opt-in and install only the release reviewed in Settings', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'About' }).click();

  const toggle = page.getByRole('switch', { name: 'Check for updates at startup' });
  const diagnostics = page.getByRole('switch', { name: 'Update diagnostics' });
  const check = page.getByRole('button', { name: 'Check now' });
  const checkBounds = await check.boundingBox();
  await expect(toggle).not.toBeChecked();
  await expect(diagnostics).not.toBeChecked();
  await expect(check).toBeDisabled();
  expect(await page.evaluate(() => window.anytermFixture.updateChecks)).toEqual([]);

  await page.evaluate(() => window.anytermFixture.defer('check_app_update'));
  await toggle.press('Space');
  const checking = page.getByRole('button', { name: 'Checking…' });
  await expect(checking).toBeDisabled();
  expect(await checking.boundingBox()).toEqual(checkBounds);
  await toggle.click();
  await toggle.click();
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(command => command === 'check_app_update').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('check_app_update', 'Fixture offline'));
  await expect(page.getByRole('alert')).toContainText('Couldn’t check for updates');

  await diagnostics.click();
  await page.evaluate(() =>
    window.anytermFixture.setUpdate({
      rid: 21,
      version: '1.2.3',
      notes: '<img src="unexpected">\nFaster terminal startup',
    }),
  );
  await check.press('Enter');
  const notes = page.getByRole('region', { name: 'Release notes' });
  await expect(notes).toContainText('Faster terminal startup');
  await expect(notes).toContainText('<img src="unexpected">');
  await expect(notes.locator('img')).toHaveCount(0);
  expect(await page.evaluate(() => window.anytermFixture.updateChecks)).toEqual([true]);

  await page.evaluate(() => window.anytermFixture.defer('install_app_update'));
  await page.getByRole('button', { name: 'Install update' }).click();
  await expect(page.getByRole('button', { name: 'Updating…' })).toBeDisabled();
  await expect(toggle).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('install_app_update', 'Fixture failure'));
  await expect(page.getByRole('alert')).toContainText('Couldn’t install the update');
  await expect(notes).toContainText('Faster terminal startup');
  await page.getByRole('button', { name: 'Install update' }).click();
  await expect(page.getByRole('button', { name: 'Restart AnyTerm' })).toBeVisible();
  await page.getByRole('button', { name: 'Restart AnyTerm' }).press('Enter');
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(command => command === 'check_app_update').length,
    ),
  ).toBe(2);
});

test('a pending result is discarded after opt-out and startup respects the saved choice', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'About' }).click();
  const toggle = page.getByRole('switch', { name: 'Check for updates at startup' });

  await page.evaluate(() => {
    window.anytermFixture.setUpdate({ rid: 21, version: '1.2.3', notes: 'Pending update' });
    window.anytermFixture.defer('check_app_update');
  });
  await toggle.click();
  await expect(page.getByRole('button', { name: 'Checking…' })).toBeVisible();
  await toggle.click();
  await page.evaluate(() => window.anytermFixture.settle('check_app_update'));
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('plugin:resources|close')))
    .toBe(true);
  await expect(page.getByText('AnyTerm 1.2.3 is available')).toHaveCount(0);
  await page.reload();
  await expect(page.getByRole('link', { name: 'Settings', exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('check_app_update');

  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'About' }).click();
  await toggle.click();
  await expect(page.getByText('You’re up to date.')).toBeVisible();
  await page.reload();
  await expect.poll(() => page.evaluate(() => window.anytermFixture.updateChecks)).toEqual([false]);
});

test('a build without an updater verification key explains why updates are unavailable', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'About' }).click();

  await page.evaluate(() => window.anytermFixture.defer('check_app_update'));
  await page.getByRole('switch', { name: 'Check for updates at startup' }).click();
  await page.evaluate(() =>
    window.anytermFixture.settle('check_app_update', 'UPDATER_KEY_REQUIRED'),
  );

  await expect(page.getByRole('alert')).toHaveText('This build has no update verification key.');
  await expect(page.getByRole('button', { name: 'Install update' })).toHaveCount(0);
});
