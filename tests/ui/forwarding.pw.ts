import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('saved rules restore into a terminal tab and a failed start can be retried', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { jumpHost: true });
  await page.goto('/');
  const menu = page.getByRole('button', { name: 'Actions for host Example host' });
  await menu.click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByRole('tab', { name: 'Route' }).click();
  await editor.getByRole('combobox', { name: 'Jump hosts' }).click();
  await page.getByRole('option', { name: 'Fixture jump' }).click();
  await editor.getByRole('button', { name: 'Add', exact: true }).click();
  await editor.getByRole('button', { name: 'Test SSH' }).click();
  await expect(editor.getByText('Connection test succeeded.')).toBeVisible();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_test_connection')?.[1],
    ),
  ).toMatchObject({ args: { routeHops: ['jump-1'] }, connectionId: 'host-1' });
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(menu).toBeFocused();

  await menu.press('Enter');
  await page.getByRole('menuitem', { name: 'Port forwarding' }).click();
  const dialog = page.getByRole('dialog', { name: 'Port forwarding' });
  await dialog.getByRole('button', { name: 'Add rule' }).click();
  await expect(dialog.getByRole('combobox', { name: 'Type' })).toBeFocused();
  await dialog.getByLabel('Target host').fill('127.0.0.1');
  await dialog.locator('#forwarding-target-port').fill('5432');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Start' })).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(menu).toBeFocused();

  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  const forwarding = page.getByRole('button', { name: 'Port forwarding' });
  await forwarding.click();
  await expect(dialog.getByText('127.0.0.1:43123')).toBeVisible();
  await expect(dialog.getByText('128 B transferred')).toBeVisible();
  await dialog.getByRole('button', { name: 'Stop' }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();

  await page.evaluate(() => window.anytermFixture.defer('set_forwarding_running'));
  const start = dialog.getByRole('button', { name: 'Start', exact: true });
  const size = await start.boundingBox();
  await start.hover();
  await page.mouse.down();
  expect(await start.evaluate(button => getComputedStyle(button, '::after').content)).toBe('""');
  await page.mouse.up();
  const pending = dialog.getByRole('button', { name: 'Starting…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(size);
  await page.keyboard.press('Enter');
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(cmd => cmd === 'set_forwarding_running'),
    ),
  ).toHaveLength(2);
  await page.evaluate(() =>
    window.anytermFixture.settle('set_forwarding_running', 'FORWARD_PORT_IN_USE: 127.0.0.1:43123'),
  );
  await expect(dialog.getByText(/already in use/)).toBeVisible();
  await start.focus();
  await page.keyboard.press('Space');
  await expect(dialog.getByText('Listening', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await page.locator('.session-tab-close').click();
  const warning = page.getByRole('dialog', { name: 'Disconnect shared SSH transport?' });
  await expect(warning).toContainText('1 running port forward(s)');
  await warning.getByRole('button', { name: 'Cancel' }).click();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('ssh_disconnect');
  await forwarding.click();
  await dialog.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Remove rule' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Remove', exact: true }).click();
  await expect(dialog.getByText('No forwarding rules saved.')).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Add rule' })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(forwarding).toBeFocused();
});

test('compact Chinese editor asks for explicit non-loopback consent', async ({ page }) => {
  await page.setViewportSize({ width: 520, height: 540 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => {
    localStorage.lang = 'zhCN';
  });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('#host-actions-host-1').click();
  await page.getByRole('menuitem', { name: '端口转发' }).click();
  const dialog = page.getByRole('dialog', { name: '端口转发' });
  await dialog.getByRole('button', { name: '添加规则' }).click();
  await dialog.getByRole('combobox', { name: '类型' }).click();
  await page.getByRole('option', { name: '动态', exact: true }).click();
  await dialog.getByRole('combobox', { name: '动态代理协议' }).click();
  await page.getByRole('option', { name: 'SOCKS5', exact: true }).click();
  await dialog.getByLabel('监听地址').fill('0.0.0.0');
  const consent = dialog.getByRole('checkbox', { name: /非回环监听地址/ });
  await expect(consent).not.toBeChecked();
  await dialog.locator('button[type=submit]').click();
  expect(
    await page.evaluate(() => window.anytermFixture.calls.includes('save_forwarding_rule')),
  ).toBe(false);
  await consent.check();
  await dialog.locator('button[type=submit]').click();
  await expect(dialog.getByRole('cell', { name: '0.0.0.0:自动' })).toBeVisible();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'save_forwarding_rule')?.[1],
    ),
  ).toMatchObject({
    rule: { kind: 'dynamic', protocol: 'socks5', allowNonLoopback: true, destinationPort: null },
  });
});

test('signed-out users can start forwarding and keep their SSH jump route', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
    jumpHost: true,
  });
  await page.goto('/');

  const connect = page.getByRole('button', { name: 'Connect to Example host' });
  await connect.click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: 'Port forwarding' }).click();
  const dialog = page.getByRole('dialog', { name: 'Port forwarding' });
  await expect(dialog).not.toContainText(/Ultimate|Sign in with GEEKFUN/);
  await dialog.getByRole('button', { name: 'Add rule' }).click();
  await dialog.getByLabel('Target host').fill('127.0.0.1');
  await dialog.locator('#forwarding-target-port').fill('5432');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Start', exact: true }).click();
  await expect(dialog.getByRole('button', { name: 'Stop', exact: true })).toBeVisible();
  await dialog.getByRole('button', { name: 'Stop', exact: true }).click();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Close Example host' }).click();
  await expect(page.locator('#home-add-item')).toBeFocused();

  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByRole('tab', { name: 'Route' }).click();
  await editor.getByRole('combobox', { name: 'Jump hosts' }).click();
  await page.getByRole('option', { name: 'Fixture jump' }).click();
  await editor.getByRole('button', { name: 'Add', exact: true }).click();
  await editor.getByRole('button', { name: 'Test SSH' }).click();
  await expect(editor.getByText(/saved route is skipped/)).toHaveCount(0);
  await expect(editor.getByText('Connection test succeeded.')).toBeVisible();
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await connect.click();
  await expect(page.getByText(/saved route is skipped/)).toHaveCount(0);
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_test_connection')?.[1],
    ),
  ).toMatchObject({ args: { routeHops: ['jump-1'] } });
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'get_anyterm_account',
  );
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
});

test('an ordered route can be reordered by keyboard and a saved fingerprint can be cleared', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { jumpHost: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await expect(editor.getByText('SHA256:fixture-host-key')).toBeVisible();
  await editor.getByRole('button', { name: 'Clear fingerprint' }).click();
  await page.getByRole('alertdialog').getByRole('button', { name: 'Clear fingerprint' }).click();
  await expect(editor.getByText(/saved on first connection/)).toBeVisible();
  await editor.getByRole('tab', { name: 'Route' }).click();
  for (const label of ['Fixture jump', 'Second jump']) {
    await editor.getByRole('combobox', { name: 'Jump hosts' }).click();
    await page.getByRole('option', { name: label }).click();
    await editor.getByRole('button', { name: 'Add', exact: true }).click();
  }
  await editor.getByRole('button', { name: 'Move Second jump up' }).press('Space');
  await expect(editor.getByText(/Second jump.*→.*Fixture jump.*→.*Example host/)).toBeVisible();
  await editor.getByRole('checkbox', { name: 'System HTTP proxy' }).check();
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'save_host_record')?.[1],
    ),
  ).toMatchObject({
    host: {
      connections: [
        expect.objectContaining({ routeHops: ['jump-2', 'jump-1'], useSystemProxy: true }),
      ],
    },
  });
});

test('a second terminal shows the same listener and takes ownership when the first closes', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { ultimate: false });
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByRole('tab', { name: 'Port forwarding' }).click();
  await editor.getByRole('button', { name: 'Add rule' }).click();
  await editor.getByLabel('Target host').fill('127.0.0.1');
  await editor.locator('#forwarding-target-port').fill('5432');
  await editor.locator('form button[type=submit]').click();
  await expect(editor.getByText('Stopped', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'New session' }).click();
  await page.getByRole('menuitem', { name: /Example host/ }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  const forwarding = page.getByRole('button', { name: 'Port forwarding' });
  await forwarding.click();
  const dialog = page.getByRole('dialog', { name: 'Port forwarding' });
  await expect(dialog.getByText('Running in tab 1')).toBeVisible();
  await expect(dialog.getByText('127.0.0.1:43123')).toBeVisible();
  await dialog.getByRole('button', { name: 'Switch to owner tab' }).click();
  await expect(dialog).toBeHidden();
  await expect(
    page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea'),
  ).toBeFocused();
  await page.getByRole('button', { name: 'Close Example host' }).first().click();
  await page.getByRole('dialog').getByRole('button', { name: 'Disconnect', exact: true }).click();
  await forwarding.click();
  await expect(dialog.getByText('Running in this tab')).toBeVisible();
  await dialog.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();
});

test('editing a host does not discard inline rules or inherit a closed SSH test', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const menu = page.getByRole('button', { name: 'Actions for host Example host' });
  const edit = async () => {
    await menu.click();
    await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  };
  await edit();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByRole('tab', { name: 'Port forwarding' }).click();
  await editor.getByRole('button', { name: 'Add rule' }).click();
  await editor.getByLabel('Target host').fill('db.test');
  await editor.getByLabel('Display name').fill('Updated');
  await expect(editor.getByLabel('Target host')).toHaveValue('db.test');
  await page.evaluate(() => window.anytermFixture.defer('ssh_test_connection'));
  await editor.getByRole('button', { name: 'Test SSH' }).click();
  await expect(editor.getByRole('button', { name: 'Testing…' })).toBeDisabled();
  await editor.locator('#host-editor-cancel').click();
  await edit();
  await expect(editor.getByRole('button', { name: 'Test SSH' })).toBeEnabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('ssh_test_connection', 'SSH_CONNECT_FAILED'),
  );
  await expect(editor.getByRole('alert')).toHaveCount(0);
  await expect(editor.getByRole('button', { name: 'Save', exact: true })).toBeEnabled();
});

test('moving the same connection twice refreshes dependencies and restores focus', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { jumpHost: true });
  await page.goto('/');
  const menu = page.getByRole('button', { name: 'Actions for host Example host' });
  const dialog = page.getByRole('dialog', { name: 'Move connection to another host' });
  for (let i = 1; i <= 2; i++) {
    await page.evaluate(() => window.anytermFixture.defer('preview_move_connection'));
    await menu.click();
    await page.getByRole('menuitem', { name: 'Move connection to another host' }).click();
    const save = dialog.getByRole('button', { name: 'Save', exact: true });
    await expect(save).toBeDisabled();
    await expect
      .poll(() =>
        page.evaluate(
          () => window.anytermFixture.calls.filter(c => c === 'preview_move_connection').length,
        ),
      )
      .toBe(i);
    await page.evaluate(() => window.anytermFixture.settle('preview_move_connection'));
    await expect(save).toBeEnabled();
    await dialog.getByRole('button', { name: 'Cancel' }).click();
    await expect(menu).toBeFocused();
  }
  await page.evaluate(() => window.anytermFixture.defer('preview_remove_host'));
  await menu.click();
  await page.getByRole('menuitem', { name: 'Remove', exact: true }).click();
  const remove = page.getByRole('button', { name: 'Remove', exact: true });
  await expect(remove).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('preview_remove_host'));
  await expect(remove).toBeEnabled();
});
