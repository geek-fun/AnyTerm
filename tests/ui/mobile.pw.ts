import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const launch = async (page: Page, options: Parameters<typeof installDesktopFixture>[0] = {}) => {
  await page.addInitScript(installDesktopFixture, {
    assistant: true,
    echoTerminalInput: true,
    ultimate: false,
    ...options,
  });
  await page.route('https://**/*', route => route.abort());
  await page.goto('/');
  await expect(button(page, 'Connect to Example host')).toBeVisible();
};
const connect = async (page: Page) => {
  await button(page, 'Connect to Example host').tap();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const account = async (page: Page) => {
  await page.locator('.sidebar-footer a').tap();
  await page.locator('.settings-sidebar a').filter({ hasText: 'Account' }).tap();
};
test.use({
  hasTouch: true,
  isMobile: true,
  userAgent: 'Mozilla/5.0 (Linux; Android 15)',
  viewport: { width: 390, height: 844 },
});

test('phone retains separate SSH drafts across host navigation and rotation', async ({ page }) => {
  await launch(page);
  await connect(page);
  const draft = page.getByRole('textbox', { name: 'Command draft' });
  await draft.fill('echo first');
  await button(page, 'New session').tap();
  await page.getByRole('menuitem', { name: 'Example host' }).tap();
  await expect(page.locator('.session-tab')).toHaveCount(2);
  await expect(draft).toHaveValue('');
  await draft.fill('echo second');
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await expect(button(page, 'Choose SSH connection for Example host')).toBeVisible();
  await page.getByRole('link', { name: 'Sessions', exact: true }).tap();
  await expect(draft).toHaveValue('echo second');
  await page.setViewportSize({ width: 844, height: 390 });
  await page.locator('.session-tab-select').first().tap();
  await expect(draft).toHaveValue('echo first');
  await expect(draft).toBeInViewport({ ratio: 1 });
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_connect')),
  ).toHaveLength(2);
});
test('phone filters saved favorites and records only successful sessions', async ({ page }) => {
  await launch(page);
  await button(page, 'Actions for host Example host').tap();
  await page.getByRole('menuitem', { name: 'Add to favorites' }).tap();
  await page.reload();
  await button(page, 'Filter hosts, All hosts').tap();
  await page.getByRole('menuitem', { name: 'Favorites' }).tap();
  await expect(button(page, 'Connect to Example host')).toBeVisible();
  await button(page, 'Filter hosts, Favorites').tap();
  await expect(page.getByRole('menuitem', { name: 'Favorites' })).toHaveAttribute(
    'aria-current',
    'true',
  );
  await page.getByRole('menuitem', { name: 'Recently connected' }).tap();
  await expect(button(page, 'Connect to Example host')).toHaveCount(0);
  await page.reload();
  await connect(page);
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await button(page, 'Filter hosts, All hosts').tap();
  await page.getByRole('menuitem', { name: 'Recently connected' }).tap();
  await expect(button(page, 'Open Example host')).toBeVisible();
});
for (const accept of [true, false]) {
  test(
    'phone host key prompt ' +
      (accept ? 'returns the displayed fingerprint' : 'cancels without trusting'),
    async ({ page }) => {
      await launch(page, { sshAuthentication: 'hostKey' });
      await button(page, 'Connect to Example host').tap();
      const prompt = page.getByRole('dialog');
      await expect(prompt.locator('code')).toHaveText('SHA256:fixture-key');
      await prompt
        .getByRole('button', { name: accept ? 'Trust and save' : 'Cancel', exact: true })
        .tap();
      await expect(prompt).toBeHidden();
      const answers = await page.evaluate(() =>
        window.anytermFixture.arguments.filter(([name]) => name === 'ssh_auth_answer'),
      );
      expect(answers).toHaveLength(1);
      const answer = (answers[0][1] as { answer?: unknown }).answer;
      if (accept) {
        expect(answer).toEqual({ values: ['SHA256:fixture-key'] });
        await expect(page.getByText('Connected', { exact: true })).toBeVisible();
      } else {
        expect(answer ?? null).toBeNull();
        expect(
          await page.evaluate(() => JSON.parse(localStorage.getItem('host-recent') || '[]')),
        ).toEqual([]);
      }
    },
  );
}
test('touch selection opens the existing terminal copy menu', async ({ page }) => {
  await launch(page);
  await connect(page);
  const screen = page.locator('.xterm-screen');
  await expect(screen).toBeVisible();
  await page.evaluate(() => window.anytermFixture.terminalOutput('selection test'));
  await expect(page.locator('.xterm-rows')).toContainText('selection test');
  const rect = await screen.boundingBox();
  if (!rect) throw Error('Terminal not laid out');
  const session = await page.context().newCDPSession(page);
  const start = { x: rect.x + 5, y: rect.y + 8 };
  await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [start] });
  await page.waitForTimeout(500);
  await session.send('Input.dispatchTouchEvent', {
    type: 'touchMove',
    touchPoints: [{ ...start, x: start.x + 72 }],
  });
  await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  await expect(
    page.locator('.terminal-context-menu').getByText('Copy', { exact: true }),
  ).toBeVisible();
});
test('in-app login, registration and recovery stay reachable on a narrow phone', async ({
  page,
}) => {
  await launch(page);
  await account(page);
  await button(page, 'Log in').tap();
  const sheet = page.locator('.account-sheet');
  await expect(sheet.locator('input[type=password]')).toBeVisible();
  await sheet.getByText('Forgot password?').tap();
  await expect(button(page, 'Send reset link')).toBeVisible();
  await sheet.locator('.dialog-close-button').tap();
  await button(page, 'Create account').tap();
  await expect(sheet.locator('button[aria-pressed=true]')).toHaveText('Create account');
  await expect(sheet.locator('input[type=email]')).toBeVisible();
  expect(await sheet.evaluate(el => el.scrollWidth <= el.clientWidth)).toBeTruthy();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'start_anyterm_sign_in',
  );
});
test.describe('tablet', () => {
  test.use({
    viewport: { width: 834, height: 1050 },
    userAgent: 'Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X)',
  });
  test('keeps account management and device verification inside the app', async ({ page }) => {
    await launch(page, { mobileProfile: true });
    await account(page);
    await button(page, 'demo@example.test').tap();
    await expect(button(page, 'Merge accounts')).toBeVisible();
    await button(page, 'Manage devices').tap();
    await expect(page.getByText(/Test tablet/)).toBeVisible();
    await button(page, 'Sign out other devices').tap();
    await expect(page.locator('.account-sheet input[type=password]')).toBeVisible();
    expect(
      await page.evaluate(() =>
        window.anytermFixture.arguments.filter(
          ([name, args]) =>
            name === 'mobile_account' &&
            (args as { request: { action: string } }).request.action === 'security',
        ),
      ),
    ).toHaveLength(1);
  });
  test('keeps agent activity and desktop navigation available alongside a session', async ({
    page,
  }) => {
    await launch(page);
    await connect(page);
    await expect(page.locator('.sidebar')).toBeVisible();
    await page.getByRole('link', { name: 'Agents', exact: true }).tap();
    await expect(page.locator('#audit-title')).toBeVisible();
    await page.getByRole('link', { name: 'Sessions', exact: true }).tap();
    await expect(page.locator('.session-tab')).toHaveCount(1);
  });
});

test('narrow phone keeps the close target, transfer controls, and command input usable', async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 740 });
  await launch(page);
  await connect(page);
  await expect(button(page, 'Close Example host')).toBeInViewport({ ratio: 1 });
  const draft = page.getByRole('textbox', { name: 'Command draft' });
  expect((await draft.boundingBox())?.width).toBeGreaterThan(150);
  await button(page, 'Session tools').tap();
  for (const name of ['Port forwarding', 'Open SFTP', 'Monitor']) {
    await expect(page.getByRole('menuitem', { name, exact: true })).toBeInViewport({ ratio: 1 });
  }
  await page.keyboard.press('Escape');
  await button(page, 'Toggle Assistant panel').tap();
  await expect(button(page, 'Toggle Assistant panel')).toHaveAttribute('aria-expanded', 'true');
});
test('pasting multiple lines in live mode waits for confirmation and cancellation writes nothing', async ({
  page,
}) => {
  await launch(page);
  await connect(page);
  await button(page, 'Terminal Mode').tap();
  await page.locator('.xterm-helper-textarea').evaluate(el => {
    const data = new DataTransfer();
    data.setData('text/plain', 'printf hello\nprintf there');
    el.dispatchEvent(
      new ClipboardEvent('paste', { bubbles: true, cancelable: true, clipboardData: data }),
    );
  });
  await expect(page.locator('.paste-preview')).toContainText('printf there');
  await page.locator('#terminal-paste-cancel').tap();
  await expect(page.locator('.paste-preview')).toHaveCount(0);
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('ssh_write');
});
test('phone keeps jump hosts and forwarding in the host editor and prevents duplicate SSH tests', async ({
  page,
}) => {
  await launch(page, { jumpHost: true });
  await button(page, 'Actions for host Example host').tap();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).tap();
  const dialog = page.getByRole('dialog', { name: 'Edit host' });
  await dialog.getByRole('tab', { name: 'Port forwarding' }).tap();
  await expect(button(page, 'Add rule')).toBeVisible();
  await dialog.getByRole('tab', { name: 'Route', exact: true }).tap();
  await dialog.getByRole('combobox', { name: 'Jump hosts' }).tap();
  await page.getByRole('option', { name: 'Fixture jump' }).tap();
  await button(page, 'Add').tap();
  await page.evaluate(() => window.anytermFixture.defer('ssh_test_connection'));
  const run = button(page, 'Test SSH');
  await expect(run).toBeInViewport({ ratio: 1 });
  const bounds = await run.boundingBox();
  if (!bounds) throw Error('Missing test button');
  await run.tap();
  const pending = dialog.locator('button[aria-busy=true]');
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await page.touchscreen.tap(bounds.x + 15, bounds.y + 12);
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_test_connection')),
  ).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('ssh_test_connection', 'SSH_AUTH_CANCELLED'),
  );
  await expect(run).toBeEnabled();
});
test('landscape software keyboard preserves multiple PTY rows and restores the session header', async ({
  page,
}) => {
  await launch(page);
  await connect(page);
  await button(page, 'Terminal Mode').tap();
  await page.setViewportSize({ width: 822, height: 155 });
  await expect(page.locator('.sidebar-heading')).toBeHidden();
  await expect(page.locator('.session-header')).toBeHidden();
  await expect(button(page, 'Ctrl+C')).toBeInViewport({ ratio: 1 });
  await expect(page.getByRole('link', { name: 'Browse hosts' })).toBeInViewport({ ratio: 1 });
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'ssh_resize')
          .map(([, args]) => (args as { rows: number }).rows)
          .at(-1),
      ),
    )
    .toBeGreaterThanOrEqual(4);
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await expect(page.locator('.session-tab')).toHaveCount(1);
});

for (const importedAuth of ['keyFile', 'agent'] as const) {
  test('requires a supported method before using imported ' + importedAuth, async ({ page }) => {
    await launch(page, { importedAuth });
    await button(page, 'Actions for host Example host').tap();
    await page.getByRole('menuitem', { name: 'Edit', exact: true }).tap();
    const dialog = page.getByRole('dialog', { name: 'Edit host' });
    const method = dialog.locator('#conn-method');
    await expect(method).toHaveText(importedAuth === 'agent' ? 'SSH agent' : 'Private key file');
    await expect(dialog.getByText(/SSH agents and local key files/)).toBeVisible();
    await expect(dialog.locator('#conn-key-file, #conn-agent-socket, #conn-keychain')).toHaveCount(
      0,
    );
    await expect(button(page, 'Test SSH')).toBeDisabled();
    await expect(button(page, 'Save')).toBeDisabled();
    await method.tap();
    await page.getByRole('option', { name: 'Password', exact: true }).tap();
    await expect(button(page, 'Test SSH')).toBeEnabled();
    await expect(button(page, 'Save')).toBeEnabled();
    const calls = await page.evaluate(() => window.anytermFixture.calls);
    expect(calls).not.toContain('ssh_pick_key_file');
    expect(calls).not.toContain('ssh_agent_identities');
  });
}

test('provider retry and keyboard activation work without reopening the sheet', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
  await launch(page, { mobileGoogle: true });
  await account(page);
  await page.evaluate(() => window.anytermFixture.defer('mobile_account'));
  await button(page, 'Log in').tap();
  const sheet = page.locator('.account-sheet');
  await expect(sheet).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('mobile_account', 'network'));
  const retry = button(page, 'Retry sign-in options');
  await expect(retry).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('mobile_account'));
  await retry.tap();
  await expect(sheet.locator('button:disabled')).not.toHaveCount(0);
  await page.evaluate(() => window.anytermFixture.settle('mobile_account'));
  const google = button(page, 'Sign in with Google');
  await expect(google).toBeVisible();
  for (const result of ['cancelled', 'unavailable']) {
    await page.evaluate(() => window.anytermFixture.defer('mobile_account'));
    await google.tap();
    await expect(google).toBeHidden();
    await page.evaluate(status => window.anytermFixture.settle('mobile_account', status), result);
    await expect(google).toBeVisible();
    if (result === 'cancelled') await expect(sheet.getByRole('alert')).toHaveCount(0);
    else await expect(sheet.getByRole('alert')).toHaveText('Unavailable on this device');
  }
  const register = sheet.locator('button[aria-pressed=false]');
  await register.focus();
  await page.keyboard.press('Tab');
  await page.keyboard.press('Shift+Tab');
  await expect(register).toBeFocused();
  await expect(register).toHaveCSS('outline-style', 'solid');
  await page.keyboard.press('Enter');
  await sheet.locator('input[type=email]').fill('demo@example.test ');
  await expect(button(page, 'Send code')).toBeEnabled();
  await page.keyboard.press('Escape');
  await expect(sheet).toBeHidden();
  await expect(button(page, 'Log in')).toBeFocused();
});

test('verification iframe can reload and only the latest port submits', async ({ page }) => {
  await launch(page);
  await page.route('https://console.geekfun.club/mobile-verification.html', route =>
    route.fulfill({
      contentType: 'text/html',
      body: '<script>onmessage = e => { window.ports = [...(window.ports || []),e.ports[0]] }</script>',
    }),
  );
  await account(page);
  await button(page, 'Log in').tap();
  const sheet = page.locator('.account-sheet');
  await sheet.locator('input[type=email]').fill('demo@example.test');
  await sheet.locator('input[type=password]').fill('test-password');
  await sheet.locator('button[type=submit]').tap();
  const frame = sheet.frameLocator('iframe').locator('body');
  const count = () =>
    frame.evaluate(() => (window as Window & { ports?: MessagePort[] }).ports?.length);
  await expect.poll(count).toBe(1);
  await sheet.locator('iframe').dispatchEvent('load');
  await expect.poll(count).toBe(2);
  await frame.evaluate(() => {
    const ports = (window as Window & { ports?: MessagePort[] }).ports!;
    ports[0].postMessage({ status: 'failed' });
    ports[1].postMessage({ status: 'verified', token: 'fixture-verification' });
    ports[1].postMessage({ status: 'verified', token: 'duplicate' });
  });
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'mobile_account')
          .map(([, args]) => (args as { request: { verification?: string } }).request.verification)
          .filter(Boolean),
      ),
    )
    .toEqual(['fixture-verification']);
});

test('profile refresh recovers sign-in methods and email changes update Settings', async ({
  page,
}) => {
  await launch(page, { mobileProfile: true, mobileGoogle: true });
  await account(page);
  await page.evaluate(() => window.anytermFixture.defer('mobile_account'));
  await button(page, 'demo@example.test').tap();
  const sheet = page.locator('.account-sheet');
  await expect(sheet.getByText('Merge accounts')).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('mobile_account', 'network'));
  await expect(sheet.getByRole('button', { name: /Link Google/ })).toHaveCount(0);
  await sheet.getByRole('button', { name: 'Refresh' }).tap();
  await expect(sheet.getByRole('button', { name: /Link Google/ })).toBeEnabled();
  const row = sheet.getByRole('button', { name: /Verify or change email/ });
  await row.hover();
  await page.mouse.down();
  await expect.poll(() => row.evaluate(el => getComputedStyle(el, '::after').opacity)).toBe('1');
  await page.mouse.move(1, 1);
  await page.mouse.up();
  await expect(row).toBeVisible();
  await row.tap();
  await sheet.locator('input[type=password]').fill('test-password');
  await sheet.locator('input[name=new-email]').fill('new@example.test');
  await button(page, 'Send code').tap();
  await sheet.locator('input[name=code]').fill('123456');
  await button(page, 'Verify email').tap();
  await expect(sheet.getByText('new@example.test')).toBeVisible();
  await sheet.locator('.dialog-close-button').tap();
  await expect(button(page, 'new@example.test')).toBeVisible();
});

test('a rejected security request returns to sign-in', async ({ page }) => {
  await launch(page, { mobileProfile: true });
  await account(page);
  await button(page, 'demo@example.test').tap();
  const sheet = page.locator('.account-sheet');
  await expect(sheet.getByText('Merge accounts')).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('mobile_account'));
  await sheet.getByText('Verify or change email').tap();
  await sheet.locator('input[type=password]').fill('test-password');
  await sheet.locator('input[name=new-email]').fill('new@example.test');
  await button(page, 'Send code').tap();
  await page.evaluate(() => window.anytermFixture.settle('mobile_account', 'SESSION_REJECTED'));
  await expect(sheet.getByText(/Your session expired/)).toBeVisible();
  await expect(sheet.locator('input[name=password]')).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).toContain('sign_out_anyterm');
});

test('the Chinese host editor explains unsupported authentication on a tablet', async ({
  page,
}) => {
  await page.setViewportSize({ width: 834, height: 1050 });
  await page.emulateMedia({ colorScheme: 'light' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, { importedAuth: 'agent' });
  await page.goto('/');
  expect((await page.locator('.sidebar-heading').boundingBox())!.height).toBe(48);
  expect((await page.locator('.app-main-bar').boundingBox())!.height).toBe(48);
  const toggleBox = (await page.locator('.sidebar-toggle').boundingBox())!;
  expect(toggleBox.width).toBeGreaterThanOrEqual(40);
  expect(toggleBox.height).toBeGreaterThanOrEqual(40);
  await button(page, '主机 Example host 的操作').tap();
  await page.getByRole('menuitem', { name: '编辑', exact: true }).tap();
  const dialog = page.getByRole('dialog', { name: '编辑主机' });
  await expect(dialog.getByText(/仅支持桌面端/)).toBeVisible();
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBeTruthy();
});

test('phone imports only the hosts selected from an explicit OpenSSH file', async ({ page }) => {
  await launch(page, { importHostCount: 5 });
  await page.locator('#home-add-item').tap();
  await page.getByRole('menuitem', { name: 'Import hosts' }).tap();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  await dialog.getByRole('combobox', { name: 'Source' }).tap();
  await expect(page.getByRole('option', { name: 'OpenSSH · ~/.ssh/config' })).toHaveCount(0);
  await page.getByRole('option', { name: 'OpenSSH config file' }).tap();
  await dialog.getByRole('button', { name: 'Choose file…' }).tap();
  const selectAllLabel = dialog.locator('label', { hasText: 'Select all' });
  expect((await selectAllLabel.boundingBox())!.height).toBeGreaterThanOrEqual(42);
  await dialog.getByText('Node 2', { exact: true }).tap();
  await expect(dialog.getByText('1 of 5 selected')).toBeVisible();
  await dialog.getByRole('button', { name: 'Import hosts' }).tap();
  await expect(dialog).toBeHidden();
  await expect(button(page, 'Connect to Node 2')).toBeVisible();
  await expect(button(page, 'Connect to Build runner')).toHaveCount(0);
});

test('a narrow phone keeps credential types, inputs and save actions within the dialog', async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await launch(page);
  const opener = button(page, 'Add keychain');
  await opener.tap();
  const dialog = page.getByRole('dialog', { name: 'Add keychain' });
  const type = dialog.getByRole('combobox', { name: 'Credential type' });
  await expect(type).toHaveText('Username and password');
  for (const name of ['SSH key', 'Key passphrase', 'One-time code', 'Username and password']) {
    await type.tap();
    await page.getByRole('option', { name, exact: true }).tap();
    await expect(type).toHaveText(name);
    expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
    expect((await type.boundingBox())!.height).toBeGreaterThanOrEqual(42);
    await expect(dialog.getByRole('button', { name: 'Save', exact: true })).toBeInViewport({
      ratio: 1,
    });
    await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeInViewport({ ratio: 1 });
    if (name === 'SSH key') {
      await dialog.getByLabel('Key passphrase (optional)').scrollIntoViewIfNeeded();
      await expect(dialog.getByLabel('Key passphrase (optional)')).toBeInViewport({ ratio: 1 });
    }
  }
  await dialog.getByRole('button', { name: 'Cancel' }).tap();
  await expect(dialog).toBeHidden();
  await expect(opener).toBeFocused();
});
