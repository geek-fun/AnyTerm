import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('large inventories stay windowed and search across groups, names, and tags', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { largeHostLibrary: true });
  await page.goto('/');
  await expect(page.locator('#home-hosts thead')).toHaveCount(0);

  const viewport = page.locator('.host-viewport');
  const rows = viewport.locator('.host-row');
  await expect.poll(() => rows.count()).toBeLessThan(30);
  await expect(viewport.getByText('Production', { exact: true })).toBeVisible();
  await viewport.focus();
  await page.keyboard.press('End');
  await expect(viewport.getByText('Example host', { exact: true })).toBeInViewport();
  await expect.poll(() => rows.count()).toBeLessThan(30);

  await page.setViewportSize({ width: 400, height: 680 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  const query = page.getByRole('searchbox', { name: 'Find a host…' });
  await query.fill('staging 239 queue');
  await expect(viewport.getByText('Staging', { exact: true })).toBeVisible();
  await expect(viewport.getByText('Worker 239', { exact: true })).toBeVisible();
  await expect(viewport.getByText('queue', { exact: true })).toBeVisible();
  await expect(viewport.getByText('1 of 241 saved')).toBeVisible();
  await expect(rows).toHaveCount(1);
  await expect(viewport.locator('[data-host-color="teal"]')).toBeVisible();
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(400);
});

test('import preview, pending recovery, editing, and export use the Home actions', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const hostMenu = page.getByRole('button', { name: 'Add or transfer hosts' });
  await hostMenu.focus();
  await page.keyboard.press('Enter');
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  await expect(dialog.getByRole('button', { name: 'Import hosts' })).toBeDisabled();
  await dialog.getByRole('button', { name: 'Preview' }).click();
  await expect(dialog.getByText('Build runner')).toBeVisible();
  const submit = dialog.getByRole('button', { name: 'Import hosts' });
  const bounds = await submit.boundingBox();
  await page.evaluate(() => window.anytermFixture.defer('import_hosts'));
  await submit.hover();
  await page.mouse.down();
  expect(await submit.evaluate(button => getComputedStyle(button, '::after').content)).toBe('""');
  expect(await submit.boundingBox()).toEqual(bounds);
  await page.mouse.up();
  const pending = dialog.getByRole('button', { name: 'Importing hosts…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeDisabled();
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(call => call === 'import_hosts').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('import_hosts', 'fixture failure'));
  await expect(dialog.getByRole('alert')).toHaveText('Could not add these hosts. Try again.');
  await submit.click();
  await expect(dialog).toBeHidden();
  await expect(hostMenu).toBeFocused();
  await expect(page.getByText('Imported 1 host.')).toBeVisible();

  await page.getByRole('button', { name: 'Actions for host Build runner' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await expect(editor.getByLabel('SSH keepalive interval (seconds)')).toHaveValue('45');
  await editor.getByText('Unapplied source options').click();
  await expect(editor.getByText('FutureDirective preserved')).toBeVisible();
  await editor.getByRole('tab', { name: 'Organization' }).click();
  await editor.getByLabel('Group', { exact: true }).fill('Build');
  await editor.getByLabel('Tags', { exact: true }).fill('automation, queue');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Build', { exact: true })).toBeVisible();
  await expect(page.getByText('automation', { exact: true })).toBeVisible();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([command]) => command === 'save_host')?.[1],
    ),
  ).toMatchObject({
    host: {
      group: 'Build',
      tags: ['automation', 'queue'],
      sshOptions: ['FutureDirective preserved'],
    },
  });

  await hostMenu.click();
  await page.getByRole('menuitem', { name: 'Export hosts' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Exported 2 hosts' })).toBeVisible();
});

test('compact Simplified Chinese import exposes the PuTTY sources and restores focus', async ({
  page,
}) => {
  await page.setViewportSize({ width: 400, height: 620 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const menu = page.locator('#home-add-item');
  await menu.click();
  await page.getByRole('menuitem', { name: '导入主机' }).click();
  const dialog = page.getByRole('dialog', { name: '导入主机' });
  const source = dialog.getByRole('combobox', { name: '来源' });
  await source.press('Space');
  await expect(page.getByRole('option', { name: 'PuTTY · Windows 注册表' })).toBeVisible();
  await page.getByRole('option', { name: 'PuTTY 注册表导出文件 (.reg)' }).click();
  await expect(dialog.getByRole('button', { name: '选择文件…' })).toBeVisible();
  await expect(dialog).toBeInViewport();
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(menu).toBeFocused();
});
