import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const calls = (page: Page, command: string) =>
  page.evaluate(key => window.anytermFixture.calls.filter(c => c === key).length, command);

const open = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, { echoTerminalInput: true });
  await page.goto('/');
  await expect(page.locator('.sidebar a')).toHaveCount(4);
  await expect(page.getByRole('link', { name: 'Sessions' })).toHaveCount(0);
  await expect(page.locator('.session-tab, #workspace-switcher')).toHaveCount(0);
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};

test('open tabs stay in the app bar across destinations without reconnecting or selecting a hidden workspace', async ({
  page,
}) => {
  await open(page);
  const tab = page.locator('header .session-tab-select');
  const input = page.locator('.xterm-helper-textarea');
  const terminal = await input.elementHandle();
  const tabElement = await tab.elementHandle();
  for (const name of ['Hosts', 'Monitoring', 'Agents', 'Settings']) {
    await page.getByRole('link', { name, exact: true }).click();
    await expect(tab).toBeVisible();
    await expect(tab).toHaveAttribute('aria-pressed', 'false');
    await expect(page.locator('.session-tab-liquid-pill')).toBeHidden();
    await expect(input).toHaveCount(0);
    expect(await tabElement!.evaluate(el => el.isConnected)).toBe(true);
    const box = await tab.boundingBox();
    await tab.hover();
    await page.mouse.down();
    await expect
      .poll(() => tab.evaluate(el => getComputedStyle(el, '::after').opacity))
      .not.toBe('0');
    expect(await tab.boundingBox()).toEqual(box);
    await page.mouse.move(5, 400);
    await page.mouse.up();
    await expect(tab).toHaveAttribute('aria-pressed', 'false');
    await tab.press('Enter');
    await expect(input).toBeFocused();
    await expect(tab).toHaveAttribute('aria-pressed', 'true');
    expect(await terminal!.evaluate(el => el.isConnected)).toBe(true);
  }
  expect(await calls(page, 'ssh_connect')).toBe(1);
  expect(await calls(page, 'ssh_disconnect')).toBe(0);
});

test('short tab names fit the strip without a redundant overflow picker', async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await open(page);
  await page.getByRole('button', { name: 'Local terminal', exact: true }).click();
  await page.getByRole('menuitem', { name: 'zsh', exact: true }).click();
  await expect(page.locator('.session-tab[data-active=true]')).toContainText('zsh');
  const strip = page.locator('.session-tabs');
  await expect.poll(() => strip.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
  await expect(page.locator('#workspace-switcher')).toHaveCount(0);
});

test('closing a background tab stays on the current page until the final tab closes', async ({
  page,
}) => {
  await open(page);
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: /Default shell/ }).click();
  await expect(page.locator('.session-tab')).toHaveCount(2);
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.locator('.settings-sidebar')).toBeVisible();
  const close = page
    .locator('.session-tab')
    .filter({ hasText: 'Example host' })
    .getByRole('button', { name: 'Close Example host' });
  await page.evaluate(() => window.anytermFixture.defer('ssh_session_dependents'));
  const bounds = await close.boundingBox();
  await close.press('Enter');
  await expect(close).toBeDisabled();
  expect(await close.boundingBox()).toEqual(bounds);
  await page.keyboard.press('Enter');
  expect(await calls(page, 'ssh_session_dependents')).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('ssh_session_dependents'));
  await expect(page.locator('.session-tab')).toHaveCount(1);
  await expect(page.locator('.app-shell')).toHaveAttribute('data-page', 'Settings');
  await expect.poll(() => calls(page, 'ssh_disconnect')).toBe(1);
  await page.locator('.session-tab-close').click();
  await expect(page.locator('.app-shell')).toHaveAttribute('data-page', 'Home');
  await expect(page.locator('#home-add-item')).toBeFocused();
  await expect(page.locator('.session-tab, #workspace-switcher, .terminal-page')).toHaveCount(0);
  await expect.poll(() => calls(page, 'local_disconnect')).toBe(1);
});

test('shared SSH close still asks for confirmation over Hosts and cancellation keeps the transport alive', async ({
  page,
}) => {
  await open(page);
  await page.evaluate(() => {
    const args = window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_connect')![1] as {
      args: { sessionId: string };
    };
    window.anytermFixture.setMcpShared([args.args.sessionId]);
  });
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  const close = page.locator('.session-tab-close');
  await close.click();
  const dialog = page.getByRole('dialog', { name: 'Disconnect shared SSH transport?' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(close).toBeFocused();
  expect(await calls(page, 'ssh_disconnect')).toBe(0);
  await close.click();
  await dialog.getByRole('button', { name: 'Disconnect', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_disconnect')).toBe(1);
  await expect(page.locator('#home-add-item')).toBeFocused();
});

test('quick SSH starts from the shell, preserves fields on a failed save and opens only one tab on retry', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  const create = page.locator('#new-session');
  await create.press('Enter');
  const quick = page.getByRole('menuitem', { name: /Quick connect/ });
  await quick.click();
  const dialog = page.getByRole('dialog', { name: /Quick connect/ });
  await dialog.getByLabel('Host', { exact: true }).fill('test.example');
  await dialog.getByLabel('Username').fill('ops');
  await dialog.getByLabel('Save to Hosts').check();
  await page.evaluate(() => window.anytermFixture.defer('save_host_record'));
  const connect = dialog.getByRole('button', { name: 'Connect', exact: true });
  const bounds = await connect.boundingBox();
  await connect.click();
  await expect(connect).toHaveAttribute('aria-busy', 'true');
  expect(await connect.boundingBox()).toEqual(bounds);
  await page.keyboard.press('Enter');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('save_host_record', 'STORAGE_ERROR'));
  await expect(dialog.getByRole('alert')).toBeVisible();
  await expect(dialog.getByLabel('Host', { exact: true })).toHaveValue('test.example');
  expect(await calls(page, 'ssh_connect')).toBe(0);
  await connect.click();
  await expect(page.locator('.session-tab[data-active=true]')).toContainText('test.example');
  await expect.poll(() => calls(page, 'ssh_connect')).toBe(1);
  expect(await calls(page, 'save_host_record')).toBe(2);
});

test('compact desktop keeps global tabs and host search separate and restores keyboard focus', async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 620 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { platform: 'windows' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.goto('/');
  await page.getByRole('button', { name: '连接 Example host' }).click();
  await page.getByRole('link', { name: '主机', exact: true }).click();
  for (const width of [920, 380, 1280]) {
    await page.setViewportSize({ width, height: 620 });
    const picker = page.locator('#workspace-switcher');
    await expect(picker).toBeInViewport({ ratio: 1 });
    const search = await page.getByRole('searchbox').boundingBox();
    const trigger = await picker.boundingBox();
    expect(trigger!.x + trigger!.width).toBeLessThanOrEqual(search!.x);
    await picker.press('Enter');
    await expect(page.locator('.tab-picker')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(picker).toBeFocused();
  }
  await page.locator('#workspace-switcher').click();
  await page.locator('.picker-select').click();
  await expect(page.locator('.session-tab[data-active=true]')).toHaveCount(1);
  expect(await calls(page, 'ssh_connect')).toBe(1);
});

test('a late file attachment cannot recreate a workspace after its host tab closes', async ({
  page,
}) => {
  await open(page);
  await page.evaluate(installFileFixture);
  await page.evaluate(() => window.anytermFixture.defer('sftp_attach'));
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  await expect.poll(() => calls(page, 'sftp_attach')).toBe(1);
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  await page.locator('.session-tab-close').click();
  await expect(page.locator('#home-add-item')).toBeFocused();
  await page.evaluate(() => window.anytermFixture.settle('sftp_attach'));
  await expect.poll(() => calls(page, 'sftp_detach')).toBe(1);
  await expect(page.locator('.session-tab, #workspace-switcher')).toHaveCount(0);
  await expect(page.locator('#home-add-item')).toBeFocused();
});

test('the command palette switches to an existing tab without opening a new session', async ({
  page,
}) => {
  await open(page);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.getByRole('button', { name: 'Command palette' }).click();
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  await expect(palette.getByRole('option', { name: 'Sessions', exact: true })).toHaveCount(0);
  await palette.getByRole('combobox').fill('Switch to Example host');
  await expect(palette.getByRole('option')).toContainText('SSH · #1');
  await page.keyboard.press('Enter');
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  expect(await calls(page, 'ssh_connect')).toBe(1);
});
