import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const commands = (page: Page, name: string) =>
  page.evaluate(
    key =>
      window.anytermFixture.arguments
        .filter(([command]) => command === key)
        .map(([, args]) => args),
    name,
  );
const about = async (page: Page) => {
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'About', exact: true }).click();
};
const checkButton = (page: Page) =>
  page.getByRole('button', { name: 'Check for updates', exact: true });

test('startup checks once, then waits for review and explicit installation', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { deferStartupUpdate: true });
  await page.goto('/');
  await expect.poll(() => commands(page, 'check_app_update')).toHaveLength(1);
  await expect(page.getByRole('link', { name: 'Hosts', exact: true })).toBeVisible();
  await page.evaluate(() => {
    window.anytermFixture.setUpdate({
      rid: 21,
      version: '1.2.3',
      notes: '<img src="unexpected">\nFaster terminal startup',
    });
    window.anytermFixture.settle('check_app_update');
  });
  await page.getByRole('button', { name: 'View update' }).click();
  await expect(page.getByRole('heading', { name: 'About', exact: true })).toBeVisible();
  await expect(page.getByRole('switch')).toHaveCount(0);
  await expect(page.getByText(/Check for updates at startup|Update diagnostics/)).toHaveCount(0);
  const notes = page.getByRole('region', { name: 'Release notes' });
  await expect(notes).toContainText('Faster terminal startup');
  await expect(notes).toContainText('<img src="unexpected">');
  await expect(notes.locator('img')).toHaveCount(0);
  expect(await commands(page, 'install_app_update')).toHaveLength(0);
  await page.evaluate(() => window.anytermFixture.defer('install_app_update'));
  await page.getByRole('button', { name: 'Install update' }).click();
  await expect(page.getByRole('button', { name: 'Updating…' })).toBeDisabled();
  await expect(checkButton(page)).toBeDisabled();
  expect(await commands(page, 'install_app_update')).toMatchObject([{ rid: 21 }]);
  await page.evaluate(() => window.anytermFixture.settle('install_app_update', 'Fixture failure'));
  await expect(page.getByRole('alert')).toContainText('Couldn’t install the update');
  await expect(notes).toContainText('Faster terminal startup');
  await page.getByRole('button', { name: 'Install update' }).click();
  await expect(page.getByRole('button', { name: 'Restart AnyTerm' })).toBeVisible();
  await expect(checkButton(page)).toHaveCount(0);
  expect(await commands(page, 'plugin:process|restart')).toHaveLength(0);
  await page.getByRole('button', { name: 'Restart AnyTerm' }).press('Enter');
  await expect.poll(() => commands(page, 'plugin:process|restart')).toHaveLength(1);
  expect(await commands(page, 'check_app_update')).toHaveLength(1);
  expect(await commands(page, 'plugin:resources|close')).toContainEqual({ rid: 21 });
});

test('old switches no longer gate startup and manual retry does not duplicate in-flight checks', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      'app',
      JSON.stringify({ updateChecksEnabled: false, updateDiagnosticsEnabled: true }),
    ),
  );
  await page.addInitScript(installDesktopFixture, { deferStartupUpdate: true });
  await page.goto('/');
  await about(page);
  const checking = page.getByRole('button', { name: 'Checking…' });
  await expect(checking).toBeDisabled();
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await about(page);
  await expect(checking).toBeDisabled();
  expect(await commands(page, 'check_app_update')).toEqual([{}]);
  await page.evaluate(() => window.anytermFixture.settle('check_app_update', 'Fixture offline'));
  await expect(page.getByRole('alert')).toContainText('Couldn’t check for updates');
  const check = checkButton(page);
  const bounds = await check.boundingBox();
  await page.evaluate(() => window.anytermFixture.defer('check_app_update'));
  await check.press('Enter');
  await expect(checking).toBeDisabled();
  expect(await checking.boundingBox()).toEqual(bounds);
  await page.evaluate(() => window.anytermFixture.settle('check_app_update'));
  await expect(page.getByText('You’re up to date.')).toBeVisible();
  expect(await commands(page, 'check_app_update')).toHaveLength(2);
  await page.reload();
  await expect.poll(() => commands(page, 'check_app_update')).toHaveLength(1);
});

test('a build without a verification key offers no unusable update actions', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { deferStartupUpdate: true });
  await page.goto('/');
  await expect.poll(() => commands(page, 'check_app_update')).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('check_app_update', 'UPDATER_KEY_REQUIRED'),
  );
  await about(page);
  await expect(page.getByText('Updates are unavailable in this build.')).toBeVisible();
  await expect(checkButton(page)).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Install update' })).toHaveCount(0);
});

test('detached remote desktops never start their own updater', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/desktop-window?session=fixture');
  await expect(page.locator('.desktop-window-shell')).toBeVisible();
  await expect.poll(() => commands(page, 'desktop_attach_view')).toHaveLength(1);
  expect(await commands(page, 'check_app_update')).toHaveLength(0);
});
