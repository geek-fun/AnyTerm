import { focusStep } from './keyboard';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const importedIds = (page: Page) =>
  page.evaluate(() => {
    const args = window.anytermFixture.arguments.findLast(
      ([command]) => command === 'import_hosts',
    )?.[1] as { archive: { hosts: { id: string }[] } };
    return args.archive.hosts.map(host => host.id);
  });

test('large inventories stay windowed and search across groups, names, and tags', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { largeHostLibrary: true });
  await page.goto('/');
  await expect(page.locator('#home-hosts table')).toHaveCount(0);

  const viewport = page.locator('.host-viewport');
  const rows = viewport.locator('.host-card');
  await expect.poll(() => rows.count()).toBeLessThan(30);
  await expect(viewport.getByText('Production', { exact: true })).toBeVisible();
  const firstGrid = viewport.locator('.host-grid').first();
  await expect(firstGrid.locator('.host-card')).toHaveCount(2);
  await page.setViewportSize({ width: 1500, height: 750 });
  await expect(firstGrid.locator('.host-card')).toHaveCount(3);
  await viewport.focus();
  await page.keyboard.press('End');
  await expect(viewport.getByText('Example host', { exact: true })).toBeInViewport();
  await expect.poll(() => rows.count()).toBeLessThan(30);

  await page.setViewportSize({ width: 400, height: 680 });
  await expect(firstGrid.locator('.host-card')).toHaveCount(1);
  await expect(viewport.getByText('Example host', { exact: true })).toBeInViewport();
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
  await page.addInitScript(installDesktopFixture, { importHostCount: 6 });
  await page.goto('/');
  const hostMenu = page.getByRole('button', { name: 'Add or transfer hosts' });
  await hostMenu.focus();
  await page.keyboard.press('Enter');
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  await expect(dialog.getByRole('button', { name: 'Import hosts' })).toBeDisabled();
  const closeButton = dialog.getByRole('button', { name: 'Close', exact: true });
  const dialogBounds = (await dialog.boundingBox())!;
  await expect
    .poll(async () => (await closeButton.boundingBox())!.x)
    .toBeGreaterThan(dialogBounds.x + dialogBounds.width - 48);
  const source = dialog.getByRole('combobox', { name: 'Source' });
  await expect(source).toHaveText('AnyTerm hosts (.json)');
  await source.click();
  await page.getByRole('option', { name: 'OpenSSH · ~/.ssh/config' }).click();
  const preview = dialog.getByRole('button', { name: 'Preview' });
  await expect(preview).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'preview_host_import',
  );
  await page.evaluate(() => window.anytermFixture.defer('preview_host_import'));
  const previewBounds = await preview.boundingBox();
  await preview.click();
  const reading = dialog.getByRole('button', { name: 'Reading…' });
  await expect(reading).toBeDisabled();
  await expect(source).toBeDisabled();
  expect(await reading.boundingBox()).toEqual(previewBounds);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('preview_host_import'));
  await expect(preview).toBeFocused();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments.filter(([command]) => command === 'preview_host_import'),
    ),
  ).toEqual([['preview_host_import', { source: 'openSshDefault' }]]);
  const submit = dialog.getByRole('button', { name: 'Import hosts' });
  await expect(submit).toBeDisabled();
  await expect(dialog.getByText('0 of 6 selected')).toBeVisible();
  await expect(dialog.getByText('Node 5')).toBeVisible();
  const runner = dialog.getByRole('checkbox', {
    name: /Build runner.*build@runner.example.test:2222/,
  });
  const label = dialog.getByText('Build runner', { exact: true });
  await label.hover();
  await page.mouse.down();
  await expect
    .poll(() => label.evaluate(el => getComputedStyle(el.closest('label')!, '::after').opacity))
    .toBe('1');
  await page.mouse.up();
  await expect(runner).toBeChecked();
  await expect(dialog.getByText('1 of 6 selected')).toBeVisible();
  await expect(dialog.getByRole('checkbox', { name: 'Select all' })).toBeChecked({
    indeterminate: true,
  });
  const bounds = await submit.boundingBox();
  await page.evaluate(() => window.anytermFixture.defer('import_hosts'));
  await submit.hover();
  await page.mouse.down();
  expect(await submit.evaluate(button => getComputedStyle(button, '::after').content)).toBe('""');
  expect(await submit.boundingBox()).toEqual(bounds);
  await page.mouse.up();
  const pending = dialog.getByRole('button', { name: 'Importing hosts…' });
  await expect(pending).toBeDisabled();
  await expect(runner).toBeDisabled();
  await expect(dialog.getByRole('checkbox', { name: 'Select all' })).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeDisabled();
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(call => call === 'import_hosts').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('import_hosts', 'fixture failure'));
  await expect(dialog.getByRole('alert')).toHaveText('Could not add these hosts. Try again.');
  await expect(submit).toBeFocused();
  await expect(runner).toBeChecked();
  await submit.click();
  await expect(dialog).toBeHidden();
  await expect(hostMenu).toBeFocused();
  await expect(page.getByText('Imported 1 host.')).toBeVisible();
  expect(await importedIds(page)).toEqual(['imported']);

  await page.getByRole('button', { name: 'Actions for host Build runner' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByRole('tab', { name: 'Options', exact: true }).click();
  await expect(editor.getByLabel('SSH keepalive interval (seconds)')).toHaveValue('45');
  await editor.getByText('Unapplied source options').click();
  await expect(editor.getByText('FutureDirective preserved')).toBeVisible();
  await editor.getByRole('button', { name: 'Group, tags and environment' }).click();
  await editor.getByLabel('Group', { exact: true }).fill('Build');
  await editor.getByLabel('Tags', { exact: true }).fill('automation, queue');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Build', { exact: true })).toBeVisible();
  await expect(page.getByText('automation', { exact: true })).toBeVisible();
  expect(
    await page.evaluate(
      () =>
        window.anytermFixture.arguments.find(([command]) => command === 'save_host_record')?.[1],
    ),
  ).toMatchObject({
    host: {
      group: 'Build',
      tags: ['automation', 'queue'],
      connections: [expect.objectContaining({ sshOptions: ['FutureDirective preserved'] })],
    },
  });

  await hostMenu.click();
  await page.getByRole('menuitem', { name: 'Export hosts' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Exported 2 hosts' })).toBeVisible();
});

test('compact Simplified Chinese import exposes the PuTTY sources and restores focus', async ({
  page,
  browserName,
}) => {
  await page.setViewportSize({ width: 400, height: 620 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, { importHostCount: 6 });
  await page.goto('/');
  const menu = page.locator('#home-add-item');
  await menu.click();
  await page.getByRole('menuitem', { name: '导入主机' }).click();
  const dialog = page.getByRole('dialog', { name: '导入主机' });
  const source = dialog.getByRole('combobox', { name: '来源' });
  await source.press('Space');
  await expect(page.getByRole('option', { name: 'PuTTY · Windows 注册表' })).toBeVisible();
  await page.getByRole('option', { name: 'PuTTY 注册表导出文件 (.reg)' }).click();
  await dialog.getByRole('button', { name: '选择文件…' }).click();
  const all = dialog.getByRole('checkbox', { name: '全选' });
  await expect(all).toBeVisible();
  await expect(dialog.locator('#host-import-preview')).toBeFocused();
  // macOS WebKit uses Option+Tab to include non-text controls in keyboard traversal.
  await page.keyboard.press(focusStep(browserName));
  await expect(all).toBeFocused();
  await expect(all).toHaveCSS('outline-width', '2px');
  await page.keyboard.press('Space');
  await expect(dialog.getByText('已选 6 台，共 6 台')).toBeVisible();
  await expect(dialog.getByRole('checkbox', { name: /Node 5/ })).toBeChecked();
  await page.keyboard.press('Space');
  await expect(dialog.getByRole('button', { name: '导入主机' })).toBeDisabled();
  await expect(dialog).toBeInViewport();
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  expect(
    await all.evaluate(el => getComputedStyle(el.closest('label')!, '::after').transitionDuration),
  ).toBe('0s');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(menu).toBeFocused();
});

test('creating and editing hosts start with the name and leave SSH config unread', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  for (const name of ['Add host', 'Edit host']) {
    if (name === 'Edit host') {
      await page.getByRole('button', { name: 'Actions for host Example host' }).click();
      await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
    }
    const editor = page.getByRole('dialog', { name });
    await expect(editor.locator('#conn-name')).toBeFocused();
    await expect(editor.getByText('Import from SSH config')).toHaveCount(0);
    await expect(editor.locator('#host-connection-form label').first()).toHaveAttribute(
      'for',
      'conn-name',
    );
    await page.keyboard.press('Escape');
    await expect(editor).toBeHidden();
  }
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls).not.toContain('list_ssh_config_hosts');
  expect(calls).not.toContain('preview_host_import');
});

test('a partial import requires explicit selection of jump hosts and preserves archive order', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { importHostCount: 7, importWithJump: true });
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  await dialog.getByRole('button', { name: 'Choose file…' }).click();
  const submit = dialog.getByRole('button', { name: 'Import hosts' });
  await dialog.getByRole('checkbox', { name: /Node 6/ }).check();
  await dialog.getByRole('checkbox', { name: /Node 1/ }).check();
  await expect(dialog.getByText('Select the jump host “Node 2” to import “Node 1”.')).toBeVisible();
  await expect(submit).toBeDisabled();
  const jump = dialog.getByRole('checkbox', { name: /Node 2/ });
  await expect(jump).not.toBeChecked();
  await jump.check();
  await expect(dialog.getByText('3 of 7 selected')).toBeVisible();
  await submit.click();
  await expect(dialog).toBeHidden();
  expect(await importedIds(page)).toEqual(['node-1', 'node-2', 'node-6']);
  await expect(page.getByText('Imported 3 hosts.')).toBeVisible();
});

test('search keeps other selections and selecting all includes hosts beyond the first batch', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { importHostCount: 103 });
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  const read = dialog.getByRole('button', { name: 'Choose file…' });
  await read.click();
  await dialog.getByRole('checkbox', { name: /Build runner/ }).check();
  await dialog.getByRole('button', { name: 'Show more hosts' }).click();
  await expect(dialog.getByRole('checkbox', { name: /Node 100/ })).toBeFocused();
  await expect(dialog.getByText('Node 102', { exact: true })).toBeVisible();
  const search = dialog.getByRole('searchbox');
  await search.fill('NODE 10');
  const matches = dialog.getByRole('checkbox', { name: 'Select all matches' });
  await matches.check();
  await expect(dialog.getByText('5 of 103 selected')).toBeVisible();
  await matches.uncheck();
  await expect(dialog.getByText('1 of 103 selected')).toBeVisible();
  await search.fill('unmatched');
  await expect(dialog.getByText('No matching hosts.')).toBeVisible();
  await expect(matches).toBeDisabled();
  await search.clear();
  await dialog.getByRole('checkbox', { name: 'Select all' }).check();
  await expect(dialog.getByText('103 of 103 selected')).toBeVisible();
  await dialog.getByRole('button', { name: 'Import hosts' }).click();
  await expect(dialog).toBeHidden();
  const ids = await importedIds(page);
  expect(ids).toHaveLength(103);
  expect(ids.at(-1)).toBe('node-102');
});

test('changing the source or reading a fresh preview clears the previous selection', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  const read = dialog.getByRole('button', { name: 'Choose file…' });
  const submit = dialog.getByRole('button', { name: 'Import hosts' });
  await read.click();
  const host = dialog.getByRole('checkbox', { name: /Build runner/ });
  await host.check();
  await read.click();
  await expect(host).not.toBeChecked();
  await host.check();
  await dialog.getByRole('combobox').click();
  await page.getByRole('option', { name: 'OpenSSH config file' }).click();
  await expect(host).toHaveCount(0);
  await expect(submit).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.defer('preview_host_import'));
  await read.click();
  await page.evaluate(() =>
    window.anytermFixture.settle('preview_host_import', 'HOST_IMPORT_INVALID'),
  );
  await expect(dialog.getByRole('alert')).toHaveText(
    'This source does not contain a valid host configuration.',
  );
  await expect(read).toBeFocused();
  await read.click();
  await expect(host).not.toBeChecked();
  await expect(submit).toBeDisabled();
});

test('empty previews cannot be imported and closing clears the selected source', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { importHostCount: 0 });
  await page.goto('/');
  const openImport = async () => {
    await page.locator('#home-add-item').click();
    await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  };
  await openImport();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  const source = dialog.getByRole('combobox');
  await source.click();
  await page.getByRole('option', { name: 'PuTTY · Windows Registry' }).click();
  await dialog.getByRole('button', { name: 'Preview' }).click();
  await expect(dialog.getByText('No saved SSH hosts were found in this source.')).toBeVisible();
  await expect(dialog.getByRole('checkbox')).toHaveCount(0);
  await expect(dialog.getByRole('button', { name: 'Import hosts' })).toBeDisabled();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await openImport();
  await expect(source).toHaveText('AnyTerm hosts (.json)');
  await expect(dialog.getByText('No saved SSH hosts were found in this source.')).toHaveCount(0);
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('import_hosts');
});

test('VNC shares one password account, carries a typed username into creation and returns to prompt mode', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const editor = page.getByRole('dialog', { name: 'Add host' });
  await editor.getByLabel('Display name').fill('Studio');
  await editor.getByLabel('Host address').fill('studio.example');
  await editor.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: /VNC/ }).click();
  const user = editor.getByLabel('VNC username');
  await expect(user).toHaveCount(0);
  await editor.getByRole('combobox', { name: 'VNC security' }).click();
  await page.getByRole('option', { name: /RSA-AES.*Encrypted/ }).click();
  await user.fill('developer');
  const link = editor.getByRole('button', { name: 'Use keychain' });
  await link.hover();
  await page.mouse.down();
  await expect.poll(() => link.evaluate(el => getComputedStyle(el, '::after').content)).toBe('""');
  await page.mouse.up();
  await expect(user).toHaveCount(0);
  const select = editor.getByRole('combobox', { name: 'Keychain' });
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(select).toBeFocused();
  await editor.getByRole('button', { name: 'Add keychain' }).click();
  const create = page.getByRole('dialog', { name: 'Add keychain' });
  await expect(create.getByLabel('Username')).toHaveValue('developer');
  await expect(create.getByLabel('Keychain name')).toHaveAttribute(
    'placeholder',
    'developer@studio.example',
  );
  await create.getByLabel('Password', { exact: true }).fill('only-for-fixture');
  await create.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(select).toHaveText('developer@studio.example · developer');
  await editor.getByRole('button', { name: 'Ask when connecting' }).press('Space');
  await expect(user).toHaveValue('developer');
  await link.press('Enter');
  await select.click();
  await page.getByRole('option', { name: /Example keychain/ }).click();
  await expect(select).toHaveText('Example keychain · example');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editor).toBeHidden();
  const args = await page.evaluate(
    () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'save_host_record')?.[1],
  );
  expect(args).toMatchObject({
    host: { connections: [{ protocol: 'vnc', username: '', secretId: 'key-1' }] },
  });
  expect(JSON.stringify(args)).not.toContain('only-for-fixture');
});

test('adding RDP keeps the form short and works without sign-in or an upgrade', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { ultimate: false });
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const editor = page.getByRole('dialog', { name: 'Add host' });
  const form = editor.locator('#host-connection-form');
  expect((await editor.boundingBox())!.width).toBeLessThanOrEqual(600);
  await editor.getByLabel('Display name').fill('local-win');
  const add = editor.getByRole('button', { name: 'Add connection' });
  await expect(add).toHaveAccessibleDescription('You can use multiple protocols on the same host.');
  await expect(editor).not.toContainText(/SSH|RDP|VNC|Ultimate/);
  await expect(editor.locator('.connection-entry')).toHaveCount(0);
  await add.hover();
  await page.mouse.down();
  await expect.poll(() => add.evaluate(el => getComputedStyle(el, '::after').content)).toBe('""');
  await page.mouse.up();
  const menu = page.getByRole('menu');
  await expect(menu.getByRole('menuitem')).toHaveCount(3);
  await expect(menu).not.toContainText('Ultimate');
  await expect(menu.getByRole('menuitem', { name: /SSH · Terminal/ })).toBeVisible();
  await expect(menu.getByRole('menuitem', { name: /VNC · Screen sharing/ })).toBeVisible();
  await menu.getByRole('menuitem', { name: /RDP · Remote desktop/ }).click();
  await expect(editor.locator('.connection-entry')).toHaveCount(1);
  await expect(editor).not.toContainText(/SSH|VNC/);
  await expect(editor).not.toContainText(/Ultimate|Sign in with GEEKFUN/);
  await expect(editor.getByLabel('Windows account')).toBeFocused();
  await expect(editor.getByLabel('Port', { exact: true })).toHaveValue('3389');
  await expect(editor.getByRole('button', { name: 'Ask when connecting' })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await expect(editor.getByRole('combobox', { name: 'Keychain' })).toHaveCount(0);
  await expect(editor).not.toContainText(
    /account\.open|—:3389|Inherit host address|Effective destination/,
  );
  await expect(editor.getByText('Resolution', { exact: true })).toHaveCount(0);
  expect(await form.evaluate(el => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);
  const save = editor.getByRole('button', { name: 'Save', exact: true });
  await save.click();
  const address = editor.getByLabel('Host address', { exact: true });
  await expect(address).toBeFocused();
  await expect(address).toHaveAccessibleDescription('Enter an IP address or hostname.');
  await address.fill('192.0.2.10');
  await editor.getByLabel('Windows account').fill('designer');
  await expect(editor.getByRole('button', { name: 'Account', exact: true })).toHaveCount(0);
  await expect(editor.getByLabel('Windows account')).toHaveValue('designer');
  const more = editor.getByRole('button', { name: 'More settings' });
  await more.press('Space');
  await expect(more).toHaveAttribute('aria-expanded', 'true');
  await editor.getByLabel('Connection name (optional)').fill('Studio');
  await editor.getByRole('combobox', { name: 'Resolution' }).click();
  await page.getByRole('option', { name: '1600x900' }).click();
  await more.press('Enter');
  await expect(more).toHaveAttribute('aria-expanded', 'false');
  await editor.getByRole('button', { name: 'Remove RDP · Studio' }).click();
  await expect(add).toBeFocused();
  await expect(editor.locator('.connection-entry')).toHaveCount(0);
  await expect(editor).not.toContainText('Ultimate');
  await editor.getByRole('button', { name: 'Undo removal of RDP · Studio' }).click();
  await expect(editor.getByLabel('Windows account')).toHaveValue('designer');
  await save.click();
  await expect(editor).toBeHidden();
  const request = await page.evaluate(
    () => window.anytermFixture.arguments.find(([command]) => command === 'save_host_record')?.[1],
  );
  expect(request).toMatchObject({
    host: {
      name: 'local-win',
      address: '192.0.2.10',
      connections: [
        {
          protocol: 'rdp',
          label: 'Studio',
          desktopResolution: '1600x900',
          username: 'designer',
          port: 3389,
          hostOverride: null,
        },
      ],
    },
  });
});

test('a compact host keeps the selected accounts and focuses errors in collapsed connections', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 650 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const editor = page.getByRole('dialog', { name: 'Add host' });
  await expect(editor).not.toHaveAttribute('data-mobile-surface');
  await expect(editor.getByRole('button', { name: 'Cancel' })).toBeVisible();
  await editor.getByLabel('Display name').fill('Studio');
  await editor.getByLabel('Host address').fill('192.0.2.20');
  const add = editor.getByRole('button', { name: 'Add connection' });
  await add.press('Enter');
  await expect(page.getByRole('menu')).not.toHaveAttribute('data-mobile-surface');
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(add).toBeFocused();
  await expect(editor.locator('.connection-entry')).toHaveCount(0);
  await add.press('Space');
  const rdp = page.getByRole('menuitem', { name: /RDP/ });
  await rdp.press('Enter');
  await expect(editor.getByLabel('Windows account')).toBeFocused();
  await editor.getByRole('button', { name: 'Remove RDP' }).click();
  await add.click();
  await rdp.click();
  await expect(editor.getByText(/Undo removal/)).toHaveCount(0);
  await add.press('Enter');
  await page.getByRole('menuitem', { name: /SSH/ }).press('Enter');
  await expect(editor.getByLabel('Username')).toBeFocused();
  await editor.getByLabel('Username').fill('ops');
  await expect(editor.getByRole('button', { name: /RDP Remote desktop/ })).toHaveAttribute(
    'aria-expanded',
    'false',
  );
  const save = editor.getByRole('button', { name: 'Save', exact: true });
  await expect(save).toBeInViewport({ ratio: 1 });
  await save.click();
  await expect(editor.getByLabel('Windows account')).toBeFocused();
  await expect(editor.getByRole('alert')).toContainText('Windows account');
  await editor.getByLabel('Windows account').fill('designer');
  await expect(editor.getByRole('button', { name: /SSH Terminal/ })).toContainText(
    'ops@192.0.2.20:22',
  );
  expect(
    await editor.locator('#host-connection-form').evaluate(el => el.scrollWidth <= el.clientWidth),
  ).toBe(true);
  await save.click();
  await expect(editor).toBeHidden();
});

test('a host card edits tags without connecting or losing the detected system', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    initialHostRecords: [
      {
        id: 'host-1',
        name: 'Example host',
        address: 'example.test',
        tags: ['backend'],
        favorite: false,
        operatingSystem: 'Debian 12',
        connections: [],
        revision: 1,
        updatedAt: 0,
      },
    ],
  });
  await page.goto('/');
  const card = page.getByRole('article', { name: 'Example host' });
  const metadata = card.getByRole('button', { name: 'Edit group and tags for Example host' });
  await expect(card.locator('[data-system-logo="debian"]')).toBeVisible();
  await expect(card.locator('.host-status')).toHaveText('Not connected');
  await metadata.hover();
  const resting = await metadata.boundingBox();
  await page.mouse.down();
  await expect
    .poll(() => metadata.evaluate(el => getComputedStyle(el, '::after').opacity))
    .not.toBe('0');
  expect(await metadata.boundingBox()).toEqual(resting);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.mouse.up();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  const tags = editor.getByLabel('Tags', { exact: true });
  await expect(tags).toBeFocused();
  await expect(editor.getByLabel('Operating system')).toHaveCount(0);
  await editor.getByLabel('Tags', { exact: true }).fill('backend, cache, staging, inventory, eu');
  const save = editor.getByRole('button', { name: 'Save', exact: true });
  await page.evaluate(() => window.anytermFixture.defer('save_host_record'));
  const bounds = await save.boundingBox();
  await save.click();
  const saving = editor.getByRole('button', { name: 'Saving…' });
  await expect(saving).toBeDisabled();
  expect(await saving.boundingBox()).toEqual(bounds);
  await page.keyboard.press('Enter');
  await expect(page.locator('[data-host-id="host-1"] .host-system')).toHaveText('Debian 12');
  await page.evaluate(() => window.anytermFixture.settle('save_host_record', 'STORAGE_ERROR'));
  await expect(editor.getByRole('alert')).toBeVisible();
  await expect(tags).toHaveValue('backend, cache, staging, inventory, eu');
  await expect(save).toBeEnabled();
  await save.press('Enter');
  await expect(editor).toBeHidden();
  await expect(metadata).toBeFocused();
  await expect(card.locator('.host-system')).toHaveText('Debian 12');
  await expect(card.locator('.more-tags')).toHaveText('+2');
  await expect(metadata).toHaveAccessibleDescription(/inventory.*eu/);
  const search = page.getByRole('searchbox');
  await search.fill('debian inventory');
  await expect(card).toBeVisible();
  await search.fill('fedora');
  await expect(card).toHaveCount(0);
  await search.fill('');
  await metadata.press('Enter');
  await expect(tags).toBeFocused();
  await expect(editor.getByLabel('Tags', { exact: true })).toHaveValue(
    'backend, cache, staging, inventory, eu',
  );
  await page.keyboard.press('Escape');
  await expect(metadata).toBeFocused();
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls.filter(c => c === 'save_host_record')).toHaveLength(2);
  expect(calls).not.toContain('ssh_connect');
  expect(calls).not.toContain('desktop_open');
});

test('host summaries follow SSH state and a closed transport is never counted as connected', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const card = page.getByRole('article', { name: 'Example host' });
  const status = card.locator('.host-status');
  const ssh = card.locator('[data-protocol="ssh"]');
  await page.evaluate(() => window.anytermFixture.defer('ssh_connect'));
  await ssh.press('Enter');
  const hosts = page.getByRole('link', { name: 'Hosts', exact: true });
  await expect
    .poll(() =>
      page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_connect').length),
    )
    .toBe(1);
  await hosts.click();
  await expect(status).toHaveText('Connecting');
  const pending = await card.boundingBox();
  await page.evaluate(() => window.anytermFixture.settle('ssh_connect'));
  await expect(status).toHaveText('Connected');
  expect(await card.boundingBox()).toEqual(pending);
  await expect(ssh).toHaveAccessibleDescription('Connected');
  await expect(status.locator('.sr-only')).toHaveText('Connected');
  await expect(ssh.locator('.proto-dot')).toHaveCount(0);
  await expect(ssh.locator('svg')).toBeVisible();
  expect(await ssh.locator('svg').evaluate(icon => getComputedStyle(icon).color)).toBe(
    await status.evaluate(element => getComputedStyle(element).color),
  );
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
  await expect(status).toHaveText('Disconnected');
  await expect(ssh).toHaveAccessibleDescription('Disconnected');
  await ssh.click();
  await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toBeVisible();
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_connect')),
  ).toHaveLength(1);
});

test('compact Chinese touch cards keep long metadata and 44px actions inside the host', async ({
  browser,
}) => {
  const page = await browser.newPage({
    viewport: { width: 320, height: 675 },
    colorScheme: 'dark',
    reducedMotion: 'reduce',
    userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)',
    hasTouch: true,
    isMobile: true,
  });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {
    initialHostRecords: [
      {
        id: 'long',
        name: '开发环境'.repeat(10),
        address: '2001:db8:0000:abcd:0000:0000:0000:0001',
        operatingSystem: 'Red Hat Enterprise Linux 9.6',
        environment: 'production',
        tags: ['processing-queue-east', 'long-label'.repeat(8), 'build'],
        favorite: true,
        revision: 1,
        updatedAt: 0,
        connections: [
          {
            id: 'long-ssh',
            hostId: 'long',
            label: '',
            protocol: 'ssh',
            effectiveHost: 'example.test',
            port: 22,
            username: 'ops',
            authMethod: 'agent',
            sshOptions: [],
            routeHops: [],
            secretId: null,
            useSystemProxy: false,
            desktopPreferences: { viewOnly: false, sound: false, span: false, rsa: 'off' },
            desktopTls: false,
            desktopResolution: '1920x1080',
            revision: 1,
            updatedAt: 0,
          },
        ],
      },
    ],
  });
  await page.goto('/');
  const card = page.locator('.host-card');
  await expect(card.locator('.host-status')).toHaveText('未连接');
  await expect(card.locator('.more-tags')).toHaveText('+1');
  const box = (await card.boundingBox())!;
  expect(box.x + box.width).toBeLessThanOrEqual(320);
  expect(await card.evaluate(el => el.scrollWidth === el.clientWidth)).toBeTruthy();
  const buttons = card.getByRole('button');
  await expect(buttons).toHaveCount(4);
  for (const control of await buttons.all()) {
    const target = (await control.boundingBox())!;
    expect(target.height).toBeGreaterThanOrEqual(44);
    expect(target.width).toBeGreaterThanOrEqual(44);
    expect(target.x + target.width).toBeLessThanOrEqual(box.x + box.width);
  }
  await expect(card.locator('.host-marker [data-system-logo="redhat"]')).toBeVisible();
  await card.locator('.more-tags').tap();
  await expect(page.getByLabel('标签', { exact: true })).toBeVisible();
  await expect(page.getByLabel('操作系统')).toHaveCount(0);
  await page.close();
});

test('a failed SSH tab remains available for retry without appearing as connected', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const card = page.getByRole('article', { name: 'Example host' });
  await page.evaluate(() => window.anytermFixture.defer('ssh_connect'));
  await card.locator('[data-protocol="ssh"]').click();
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('ssh_connect')))
    .toBeTruthy();
  await page.evaluate(() => window.anytermFixture.settle('ssh_connect', 'SSH_CONNECTION_FAILED'));
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await expect(card.locator('.host-status')).toHaveText('Failed');
  await expect(card.locator('[data-protocol="ssh"]')).toHaveAccessibleDescription('Failed');
  await card.locator('[data-protocol="ssh"]').press('Enter');
  await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Reconnect', exact: true }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await expect(card.locator('.host-status')).toHaveText('Connected');
});

test('live system detection replaces the fallback marker and rejects outdated results', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const card = page.getByRole('article', { name: 'Example host' });
  await expect(card.locator('.host-marker .lucide-server')).toBeVisible();
  await expect(card).not.toContainText('Set system');
  await expect(card.locator('.host-system')).toHaveCount(0);
  const announce = (operatingSystem: string, revision: number) =>
    page.evaluate(
      ({ operatingSystem, revision }) => {
        window.anytermFixture.emitEvent('host-system-detected', {
          hostId: 'host-1',
          operatingSystem,
          revision,
          updatedAt: 100,
        });
      },
      { operatingSystem, revision },
    );
  await announce('Windows', 2);
  await expect(card.locator('.host-marker [data-system-logo="windows"]')).toBeVisible();
  await announce('Ubuntu 24.04', 3);
  await announce('Windows', 2);
  await expect(card.locator('.host-system')).toHaveText('Ubuntu 24.04');
  await expect(card.locator('.host-marker [data-system-logo="ubuntu"]')).toBeVisible();
  await expect(card.locator('.host-system svg')).toHaveCount(0);
  await page.getByRole('searchbox').fill('ubuntu');
  await expect(card).toBeVisible();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(c => c === 'ssh_connect' || c === 'desktop_open'),
    ),
  ).toHaveLength(0);
});

test('testing an unsaved SSH endpoint fills in the system without a manual field and drops stale results', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { testedSystem: 'macOS 15.6' });
  await page.goto('/');
  for (const changeTarget of [false, true]) {
    const name = changeTarget ? 'Retargeted' : 'Mac studio';
    await page.locator('#home-add-item').click();
    await page.getByRole('menuitem', { name: 'Add host' }).click();
    const dialog = page.getByRole('dialog', { name: 'Add host' });
    await dialog.getByLabel('Display name', { exact: true }).fill(name);
    await dialog.getByLabel('Host address', { exact: true }).fill('original.example.test');
    await dialog.getByRole('button', { name: 'Add connection' }).click();
    await page.getByRole('menuitem', { name: /SSH/ }).click();
    await dialog.getByLabel('Username', { exact: true }).fill('ops');
    await dialog.getByRole('button', { name: 'Test SSH' }).click();
    await expect(dialog.getByRole('status')).toContainText('macOS 15.6');
    if (changeTarget)
      await dialog.getByLabel('Host address', { exact: true }).fill('other.example.test');
    await dialog.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(dialog).toBeHidden();
    const card = page.getByRole('article', { name });
    await expect(card).toBeVisible();
    await expect(card.locator('[data-system-logo="apple"]')).toHaveCount(changeTarget ? 0 : 1);
    await expect(card.locator('.host-system')).toHaveCount(changeTarget ? 0 : 1);
  }
});
