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
  await button(page, 'New terminal session').tap();
  await page.getByRole('menuitem', { name: 'Example host' }).tap();
  await expect(page.locator('.session-tab')).toHaveCount(2);
  await expect(draft).toHaveValue('');
  await draft.fill('echo second');
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await expect(button(page, 'Open Example host')).toBeVisible();
  await page.getByRole('link', { name: 'Terminal', exact: true }).tap();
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
  await button(page, 'Filter hosts').tap();
  await page.getByRole('menuitem', { name: 'Favorites' }).tap();
  await expect(button(page, 'Connect to Example host')).toBeVisible();
  await button(page, 'Filter hosts').tap();
  await page.getByRole('menuitem', { name: 'Recently connected' }).tap();
  await expect(button(page, 'Connect to Example host')).toHaveCount(0);
  await page.reload();
  await connect(page);
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await button(page, 'Filter hosts').tap();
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
    await page.getByRole('link', { name: 'Terminal', exact: true }).tap();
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
