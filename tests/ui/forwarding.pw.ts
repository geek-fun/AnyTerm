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
  await editor.getByLabel('Jump host').click();
  await page.getByRole('option', { name: 'Fixture jump' }).click();
  await editor.getByRole('button', { name: 'Test SSH' }).click();
  await expect(editor.getByText('Connection test succeeded.')).toBeVisible();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_test_connection')?.[1],
    ),
  ).toMatchObject({ args: { jumpHostId: 'jump-1' }, connectionId: 'host-1' });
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
  await page.getByRole('option', { name: 'SOCKS5 (-D)' }).click();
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
  ).toMatchObject({ rule: { kind: 'socks5', allowNonLoopback: true, destinationPort: null } });
});

test('Community keeps direct SSH and saved rules available while starts require Ultimate', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { ultimate: false, jumpHost: true });
  await page.goto('/');

  const connect = page.getByRole('button', { name: 'Connect to Example host' });
  await connect.click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: 'Port forwarding' }).click();
  const dialog = page.getByRole('dialog', { name: 'Port forwarding' });
  await expect(
    dialog.getByText('Starting forwarding rules requires an active Ultimate subscription.'),
  ).toBeVisible();
  await dialog.getByRole('button', { name: 'Add rule' }).click();
  await dialog.getByLabel('Target host').fill('127.0.0.1');
  await dialog.locator('#forwarding-target-port').fill('5432');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog.getByText('Stopped', { exact: true })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Start', exact: true })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Close Example host' }).click();
  await page.getByRole('link', { name: 'Browse hosts' }).click();

  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await editor.getByLabel('Jump host').click();
  await page.getByRole('option', { name: 'Fixture jump' }).click();
  await editor.getByRole('button', { name: 'Test SSH' }).click();
  await expect(editor.getByRole('alert')).toContainText(/sign in/i);
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await connect.click();
  await expect(page.getByRole('alert')).toContainText(/sign in/i);
  await expect(page.getByRole('button', { name: 'Reconnect' })).toBeVisible();
});
