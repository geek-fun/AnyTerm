import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test.use({
  hasTouch: true,
  isMobile: true,
  userAgent: 'Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X)',
  viewport: { width: 834, height: 1050 },
});

const calls = (page: Page, key: string) =>
  page.evaluate(
    name => window.anytermFixture.arguments.filter(([k]) => k === name).map(([, args]) => args),
    key,
  );
const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const field = (page: Page) => page.locator('.xterm-helper-textarea');
const saved = { id: 7, server: 123, created: 123456 };
const launch = async (page: Page, hardenedVault = false) => {
  await page.clock.install();
  await page.addInitScript(installDesktopFixture, { hasVaultPassword: true, hardenedVault });
  await page.addInitScript(tmux => {
    localStorage.setItem(
      'anyterm.workspaceLayout.v2',
      JSON.stringify({
        version: 2,
        activeId: 'old',
        tabs: [{ tree: 'old', focusedId: 'old' }],
        panes: [{ id: 'old', kind: 'ssh', connectionId: 'host-1', tmux }],
      }),
    );
  }, saved);
  await page.route('https://**/*', route => route.abort());
  await page.goto('/');
  await expect(button(page, 'Restore and connect')).toBeEnabled();
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  await button(page, 'Restore and connect').tap();
};
const unlock = async (page: Page) => {
  await page.locator('#vault-passphrase').fill('test fixture passphrase');
  await button(page, 'Unlock vault').tap();
};
const visibility = (page: Page, hidden: boolean) =>
  page.evaluate(value => {
    Object.defineProperty(document, 'hidden', { value, configurable: true });
    document.dispatchEvent(new Event('visibilitychange'));
  }, hidden);

test('a cold restore waits for vault unlock before attaching a saved tmux pane', async ({
  page,
}) => {
  await launch(page, true);
  await expect(page.locator('#vault-passphrase')).toBeVisible();
  await expect(field(page)).toBeHidden();
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  await unlock(page);
  await expect(field(page)).toBeFocused();
  await expect
    .poll(() => calls(page, 'ssh_connect'))
    .toMatchObject([{ args: { tmux: saved, sessionId: expect.not.stringMatching(/^old$/) } }]);
  expect(await calls(page, 'ssh_write')).toHaveLength(0);
});

test('a suspended tmux retry waits for unlock, keeps identity and never replays input', async ({
  page,
}) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await page.keyboard.type('a');
  await expect.poll(() => calls(page, 'ssh_write')).toHaveLength(1);
  await page.evaluate(() => {
    window.anytermFixture.lockVault();
    window.anytermFixture.emitSessionEvent('ssh-closed', 0);
  });
  await expect(page.locator('#vault-passphrase')).toBeVisible();
  await page.clock.fastForward(2300);
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
  await unlock(page);
  await expect
    .poll(() => calls(page, 'ssh_connect'))
    .toMatchObject([{ args: { tmux: saved } }, { args: { tmux: saved } }]);
  await expect(field(page)).toBeFocused();
  expect(await calls(page, 'ssh_write')).toHaveLength(1);
});

test('foreground content stays private until the current native vault check finishes', async ({
  page,
}) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await visibility(page, true);
  await page.evaluate(() => window.anytermFixture.defer('vault_status'));
  await visibility(page, false);
  await expect(field(page)).toBeHidden();
  await page.evaluate(() => window.anytermFixture.settle('vault_status', 'VAULT_UNAVAILABLE'));
  const retry = button(page, 'Retry');
  await expect(retry).toBeVisible();
  await expect(field(page)).toBeHidden();
  await page.evaluate(() => window.anytermFixture.defer('vault_status'));
  await retry.press('Enter');
  const pending = page.locator('.workspace-unlock button');
  await expect(pending).toBeDisabled();
  await expect(pending).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => window.anytermFixture.settle('vault_status'));
  await expect(field(page)).toBeFocused();
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
});

test('queued keys from before a lock cannot reach the shell after unlocking', async ({ page }) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  await page.keyboard.type('ab');
  await expect.poll(() => calls(page, 'ssh_write')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.lockVault());
  await unlock(page);
  await expect(field(page)).toBeFocused();
  await page.evaluate(() => window.anytermFixture.settle('ssh_write'));
  await page.keyboard.type('c');
  await expect.poll(() => calls(page, 'ssh_write')).toMatchObject([{ data: 'a' }, { data: 'c' }]);
});

test('a lost native session surfaces on the first failed write without replay', async ({
  page,
}) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  await page.keyboard.type('x');
  await expect.poll(() => calls(page, 'ssh_write')).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('ssh_write', 'SSH_SESSION_NOT_FOUND: closed'),
  );
  await expect(button(page, 'Reconnect')).toBeVisible();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(2);
  await expect(field(page)).toBeFocused();
  expect(await calls(page, 'ssh_write')).toHaveLength(1);
});

test('going offline postpones automatic tmux reattachment until the network returns', async ({
  page,
}) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await page.context().setOffline(true);
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
  await expect(button(page, 'Reconnect')).toBeVisible();
  await page.clock.fastForward(2300);
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
  await page.context().setOffline(false);
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(2);
  await expect(field(page)).toBeFocused();
});

test('exiting tmux deliberately never starts a new attachment on resume', async ({ page }) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await visibility(page, true);
  await page.evaluate(() => {
    window.anytermFixture.emitSessionEvent('ssh-shell-exited', 0);
    window.anytermFixture.emitSessionEvent('ssh-closed', 0);
  });
  await visibility(page, false);
  await expect(button(page, 'Reconnect')).toBeVisible();
  await page.clock.fastForward(2300);
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
});

test('a late read from an earlier foreground cannot undo a second vault lock', async ({ page }) => {
  await launch(page);
  await expect(field(page)).toBeFocused();
  await visibility(page, true);
  const reads = (await calls(page, 'vault_status')).length;
  await page.evaluate(() => window.anytermFixture.defer('vault_status'));
  await visibility(page, false);
  await expect.poll(() => calls(page, 'vault_status')).toHaveLength(reads + 1);
  await visibility(page, true);
  await page.evaluate(() => window.anytermFixture.lockVault());
  await visibility(page, false);
  await expect.poll(() => calls(page, 'vault_status')).toHaveLength(reads + 2);
  await expect(page.locator('#vault-passphrase')).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('vault_status', 'VAULT_UNAVAILABLE'));
  await page.clock.fastForward(100);
  await expect(button(page, 'Retry')).toHaveCount(0);
  await expect(field(page)).toBeHidden();
  await unlock(page);
  await expect(field(page)).toBeFocused();
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
});
