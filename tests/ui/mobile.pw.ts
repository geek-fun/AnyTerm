import { focusStep } from './keyboard';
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
  await expect(button(page, 'Open tabs (2)')).toBeVisible();
  await expect(draft).toHaveValue('');
  await draft.fill('echo second');
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await expect(button(page, 'Choose SSH connection for Example host')).toBeVisible();
  await button(page, 'Open tabs (2)').tap();
  const sheet = page.locator('.tab-picker[data-mobile-surface="sheet"]');
  await expect(sheet).toBeVisible();
  await sheet.locator('.picker-select').last().tap();
  await expect(draft).toHaveValue('echo second');
  await page.setViewportSize({ width: 844, height: 390 });
  await button(page, 'Open tabs (2)').tap();
  await sheet.locator('.picker-select').first().tap();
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
      await expect(prompt).not.toHaveAttribute('data-mobile-surface', 'sheet');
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
test('touch selection opens the existing terminal copy menu', async ({ page, browserName }) => {
  await launch(page);
  await connect(page);
  const screen = page.locator('.xterm-screen');
  await expect(screen).toBeVisible();
  await page.evaluate(() => window.anytermFixture.terminalOutput('selection test'));
  await expect(page.locator('.xterm-rows')).toContainText('selection test');
  const rect = await screen.boundingBox();
  if (!rect) throw Error('Terminal not laid out');
  if (browserName === 'chromium') {
    const session = await page.context().newCDPSession(page);
    const start = { x: rect.x + 5, y: rect.y + 8 };
    await session.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [start] });
    await page.waitForTimeout(500);
    await session.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ ...start, x: start.x + 72 }],
    });
    await session.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
  } else {
    // WebKit has no CDP touch injector. Drive the same long-press handlers with touch coordinates.
    await screen.evaluate(async target => {
      const rect = target.getBoundingClientRect();
      const fire = (type: string, offset: number) => {
        const point = { clientX: rect.x + offset, clientY: rect.y + 8 };
        const event = new Event(type, { bubbles: true, cancelable: true });
        Object.assign(event, {
          touches: type === 'touchend' ? [] : [point],
          changedTouches: [point],
        });
        target.dispatchEvent(event);
      };
      fire('touchstart', 5);
      await new Promise(resolve => setTimeout(resolve, 500));
      fire('touchmove', 77);
      fire('touchend', 77);
    });
  }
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
  await sheet.getByRole('button', { name: 'Back', exact: true }).tap();
  await expect(sheet.locator('input[type=password]')).toBeVisible();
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
  test('iPad masks saved passwords when leaving the app and requires verification again', async ({
    page,
  }) => {
    await page.addInitScript(installDesktopFixture, { hasVaultPassword: true });
    await page.goto('/');
    await page
      .getByRole('button', { name: /^Example keychain/ })
      .first()
      .tap();
    const editor = page.locator('#keychain-editor-form');
    const show = editor.getByRole('button', { name: 'Show saved password' });
    const field = editor.getByLabel('Password', { exact: true });
    await expect(field).toHaveAccessibleDescription('Saved');
    const change = editor.getByRole('button', { name: 'Change password' });
    for (const action of [show, change]) {
      const bounds = (await action.boundingBox())!;
      expect(Math.min(bounds.width, bounds.height)).toBeGreaterThanOrEqual(44);
      await expect(action).toHaveText('');
    }
    await show.tap();
    await editor.getByLabel('Master password').fill('test fixture passphrase');
    await editor.getByRole('button', { name: 'Show for 15 seconds' }).tap();
    await expect(field).toHaveValue('fixture saved password');
    await page.evaluate(() => window.dispatchEvent(new Event('pagehide')));
    await expect(field).toHaveValue('');
    await show.tap();
    await expect(editor.getByLabel('Master password')).toHaveValue('');
    await editor.getByRole('button', { name: 'Cancel password verification' }).tap();
    await expect(show).toBeVisible();
    await expect(field).toHaveValue('');
    expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('save_keychain');
  });

  test('iPad shows master password requirements before typing and after clearing', async ({
    page,
  }) => {
    await page.addInitScript(installDesktopFixture, { freshVault: true });
    await page.goto('/');
    const setup = page.locator('.vault-setup');
    const field = setup.getByLabel('Master password', { exact: true });
    const requirements = setup.getByText(/at least 12 characters/i);
    await expect(requirements).toBeInViewport({ ratio: 1 });
    await expect(field).toHaveAccessibleDescription(
      'At least 12 characters. Letters, numbers, symbols and spaces are allowed.',
    );
    await expect(field).toHaveAttribute('placeholder', /Leave blank/);
    await field.tap();
    await field.fill('a'.repeat(11));
    const confirmation = setup.getByLabel('Confirm password');
    await confirmation.tap();
    await expect(confirmation).toBeFocused();
    await expect(setup.getByRole('alert')).toHaveText('Add 1 more character.');
    await expect(setup).not.toContainText(/bytes/i);
    await field.fill('a'.repeat(12));
    await expect(setup.getByText('Meets requirements')).toBeVisible();
    await field.fill('a'.repeat(11));
    await field.press('Enter');
    await expect(field).toBeFocused();
    await expect(requirements).toHaveCount(1);
    await expect(setup.getByRole('alert')).toHaveText('Add 1 more character.');
    await expect(field).toHaveAttribute('aria-invalid', 'true');
    await field.clear();
    await expect(setup.getByRole('button', { name: 'Generate master password' })).toBeVisible();
    await expect(requirements).toBeInViewport({ ratio: 1 });
    await expect(setup.getByRole('alert')).toHaveCount(0);
    expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('vault_setup');
  });

  test('iPad joins the selected tab to the session and keeps compact connection feedback', async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
    await launch(page);
    await connect(page);
    await expect(page.locator('.xterm-rows')).toContainText('fixture$');
    await expect(page.locator('.xterm-rows')).not.toContainText('Connecting');
    await button(page, 'New session').tap();
    await page.getByRole('menuitem', { name: 'Example host' }).tap();
    const tabs = page.locator('.session-tab-select');
    const indicator = page.locator('.session-tab-liquid-pill');
    const header = page.locator('.session-header');
    const status = header.getByRole('status');
    await expect(tabs).toHaveCount(2);
    for (const index of [1, 0]) {
      await tabs.nth(index).tap();
      await expect(tabs.nth(index)).toHaveAttribute('aria-pressed', 'true');
      const tab = (await page.locator('.session-tab[data-active=true]').boundingBox())!;
      const surface = await header.evaluate(el => getComputedStyle(el).backgroundColor);
      await expect(indicator).toHaveCSS('background-color', surface);
      await expect(page.locator('.app-main-bar')).not.toHaveCSS('background-color', surface);
      await expect(indicator).toHaveCSS('border-bottom-width', '0px');
      await expect(indicator).toHaveCSS('border-bottom-left-radius', '0px');
      await expect(indicator).toHaveCSS('border-top-style', 'solid');
      await expect.poll(() => indicator.boundingBox()).toEqual(tab);
      expect(tab.y + tab.height).toBe((await header.boundingBox())!.y);
    }
    await expect(status).toHaveText('Connected');
    await expect(status).toHaveAttribute('title', 'Connected');
    await expect(status).toHaveCSS('width', '6px');
    await expect(header.locator('.session-target-route')).toBeHidden();
    await page.setViewportSize({ width: 1180, height: 820 });
    await expect(status).not.toHaveCSS('width', '6px');
    await expect(header.locator('.session-target-route')).toBeVisible();
    await page.setViewportSize({ width: 820, height: 1180 });
    await expect(status).toHaveCSS('width', '6px');
    await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
    await expect(status).toHaveText('Disconnected');
    await expect(status).not.toHaveCSS('width', '6px');
    await expect(button(page, 'Reconnect')).toBeVisible();
  });

  test('iPad sends live input to the focused SSH tab and keeps drafting opt-in per pane', async ({
    page,
  }) => {
    await launch(page);
    await connect(page);
    const live = page.locator('.terminal-pane[data-focused=true] .xterm-helper-textarea');
    const draft = page.getByRole('textbox', { name: 'Command draft' });
    const writes = () =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([command]) => command === 'ssh_write')
          .map(([, args]) => args as { sessionId: string; data: string }),
      );
    await expect(draft).toHaveCount(0);
    await expect(live).toBeFocused();
    await page.keyboard.type('a');
    await expect.poll(writes).toHaveLength(1);
    await button(page, 'Command Mode').tap();
    await draft.fill('still editing');
    await button(page, 'New session').tap();
    await page.getByRole('menuitem', { name: 'Example host' }).tap();
    await expect(page.locator('.session-tab-select')).toHaveCount(2);
    await expect(page.getByText('Connected', { exact: true })).toBeVisible();
    await expect(draft).toHaveCount(0);
    await expect(live).toBeFocused();
    await page.keyboard.type('b');
    await expect.poll(writes).toHaveLength(2);
    const [first, second] = await writes();
    expect(first.data).toBe('a');
    expect(second.data).toBe('b');
    expect(first.sessionId).not.toBe(second.sessionId);
    await page.setViewportSize({ width: 520, height: 840 });
    await expect(button(page, 'Command Mode')).toBeVisible();
    await expect(draft).toHaveCount(0);
    await page.setViewportSize({ width: 1180, height: 768 });
    await page.locator('.session-tab-select').first().tap();
    await expect(draft).toHaveValue('still editing');
    await page.locator('.session-tab-close').first().tap();
    await expect(page.locator('.session-tab-select')).toHaveCount(1);
    await expect(live).toBeFocused();
    await page.keyboard.type('c');
    await expect
      .poll(writes)
      .toMatchObject([first, second, { sessionId: second.sessionId, data: 'c' }]);
  });

  test('iPad split keys target their own pane across rotation, tab changes and unlock', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1180, height: 820 });
    await launch(page, { hasVaultPassword: true });
    await connect(page);
    const panes = page.locator('.terminal-pane:visible');
    const left = panes.first();
    const right = panes.last();
    const input = '.xterm-helper-textarea';
    const writes = () =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'ssh_write')
          .map(([, args]) => args as { sessionId: string; data: string }),
      );
    await page.keyboard.type('a');
    await button(page, 'Split terminal').tap();
    await page.getByRole('menuitem', { name: 'Split right' }).tap();
    await expect(panes).toHaveCount(2);
    await expect(right.locator(input)).toBeFocused();
    await expect(right.getByRole('button', { name: 'Esc' })).toBeEnabled();
    await page.keyboard.type('b');
    await expect.poll(writes).toHaveLength(2);
    const [first, second] = await writes();
    expect(first.sessionId).not.toBe(second.sessionId);

    const escape = left.getByRole('button', { name: 'Esc' });
    const bounds = (await escape.boundingBox())!;
    await page.mouse.move(bounds.x + bounds.width / 2, bounds.y + bounds.height / 2);
    await page.mouse.down();
    await expect
      .poll(() => escape.evaluate(el => getComputedStyle(el, '::after').opacity))
      .toBe('1');
    await page.mouse.move(1, 1);
    await page.mouse.up();
    await expect(right.locator(input)).toBeFocused();
    expect(await writes()).toHaveLength(2);
    await escape.tap();
    await expect(left.locator(input)).toBeFocused();
    await right.getByRole('button', { name: 'Insert line break' }).tap();
    await expect(right.locator(input)).toBeFocused();
    await page.setViewportSize({ width: 820, height: 1180 });
    const header = page.locator('.session-header');
    await expect(header.getByRole('status')).toHaveCSS('width', '6px');
    await expect.poll(() => header.evaluate(el => el.clientHeight)).toBeLessThanOrEqual(48);
    await expect(header.locator('.broadcast-toggle')).toBeVisible();
    const tools = header.locator('.terminal-actions');
    await expect.poll(() => tools.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
    await left.getByRole('button', { name: 'Ctrl', exact: true }).tap();
    await expect(left.getByRole('button', { name: 'Ctrl', exact: true })).toHaveAttribute(
      'aria-pressed',
      'true',
    );
    await page.keyboard.type('c');
    await button(page, 'New session').tap();
    await page.getByRole('menuitem', { name: 'Example host' }).tap();
    await expect(panes).toHaveCount(1);
    await page.locator('.session-tab-select').first().tap();
    await expect(left.locator(input)).toBeFocused();
    await page.evaluate(() => window.anytermFixture.lockVault());
    await expect(panes).toHaveCount(0);
    await page.setViewportSize({ width: 1180, height: 820 });
    await page.locator('#vault-passphrase').fill('test fixture passphrase');
    await button(page, 'Unlock vault').tap();
    await expect(left.locator(input)).toBeFocused();
    await page.keyboard.type('d');
    await button(page, 'Close pane 2').tap();
    await expect(panes).toHaveCount(1);
    await expect(left.locator(input)).toBeFocused();
    await page.keyboard.type('e');
    await expect
      .poll(writes)
      .toMatchObject([
        first,
        second,
        { sessionId: first.sessionId, data: '\x1b' },
        { sessionId: second.sessionId, data: '\x1b[200~\n\x1b[201~' },
        { sessionId: first.sessionId, data: '\x03' },
        { sessionId: first.sessionId, data: 'd' },
        { sessionId: first.sessionId, data: 'e' },
      ]);
    expect(
      await page.evaluate(() =>
        window.anytermFixture.calls.filter(name =>
          ['ssh_connect', 'ssh_disconnect'].includes(name),
        ),
      ),
    ).toEqual(['ssh_connect', 'ssh_connect', 'ssh_connect', 'ssh_disconnect']);
    expect(
      await page.evaluate(
        () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_disconnect')?.[1],
      ),
    ).toMatchObject({ sessionId: second.sessionId });
  });

  test('stacked iPad terminals keep their rows and live keys when the keyboard opens', async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
    await page.setViewportSize({ width: 1180, height: 820 });
    await launch(page);
    await connect(page);
    await button(page, 'Split terminal').tap();
    await page.getByRole('menuitem', { name: 'Split down' }).tap();
    const panes = page.locator('.terminal-pane:visible');
    await expect(panes).toHaveCount(2);
    const allKeys = panes.locator('.terminal-keys');
    await expect(allKeys).toHaveCount(2);
    await page.setViewportSize({ width: 1180, height: 350 });
    for (const pane of [panes.first(), panes.last()]) {
      await expect(pane.locator('.pane-header .terminal-keys')).toBeVisible();
      await expect(pane.locator('.pane-header-actions')).toBeInViewport();
      await expect.poll(() => pane.locator('.xterm-rows > div').count()).toBeGreaterThanOrEqual(4);
    }
    await panes.first().getByRole('button', { name: 'Esc' }).tap();
    await expect(panes.first().locator('.xterm-helper-textarea')).toBeFocused();
    await panes.first().getByRole('button', { name: 'Command Mode' }).tap();
    const draft = page.getByRole('textbox', { name: 'Command draft' });
    await draft.fill('not submitted');
    await page.setViewportSize({ width: 820, height: 1180 });
    await expect(draft).toHaveValue('not submitted');
    await button(page, 'Terminal Mode').tap();
    await expect(panes.locator('.pane-viewport .terminal-keys')).toHaveCount(2);
    await page.setViewportSize({ width: 1180, height: 350 });
    await expect(panes.locator('.pane-header .terminal-keys')).toHaveCount(2);
    await panes.first().getByRole('button', { name: 'Command Mode' }).tap();
    await expect(draft).toHaveValue('not submitted');
    await button(page, 'Terminal Mode').tap();
    await button(page, 'Close pane 2').tap();
    await expect(panes).toHaveCount(1);
    await expect(button(page, 'Esc')).toBeVisible();
    await button(page, 'Esc').tap();
    await expect
      .poll(() =>
        page.evaluate(() =>
          window.anytermFixture.arguments
            .filter(([name]) => name === 'ssh_write')
            .map(([, args]) => args),
        ),
      )
      .toMatchObject([{ data: '\x1b' }, { data: '\x1b' }]);
  });

  test('portrait iPad fits the CLI line break key beside the navigation keys', async ({ page }) => {
    await page.setViewportSize({ width: 820, height: 840 });
    await launch(page);
    await connect(page);
    const keys = page.locator('.terminal-keys');
    const newline = button(page, 'Insert line break');
    await expect(newline).toBeVisible();
    await expect.poll(() => keys.evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
    await expect(newline).toBeInViewport({ ratio: 1 });
    expect(
      await keys
        .locator('button')
        .evaluateAll(buttons =>
          buttons.every(key => key.offsetWidth >= 44 && key.offsetHeight >= 44),
        ),
    ).toBe(true);
  });

  test('iPad keeps a streaming CLI and its approval prompt isolated across tab switches', async ({
    page,
  }) => {
    await launch(page, { echoTerminalInput: false });
    await connect(page);
    const writes = () =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([name]) => name === 'ssh_write')
          .map(([, args]) => args as { sessionId: string; data: string }),
      );
    const output = (text: string) =>
      page.evaluate(chunk => window.anytermFixture.terminalOutput(chunk, 0), text);
    const screen = page.locator('.xterm-rows:visible');
    const tabs = page.locator('.session-tab-select');
    await output('\x1b[?1049h\x1b[?1h\x1b[?2004h\x1b[HFirst answer');
    await expect(screen).toContainText('First answer');
    await page.keyboard.type('a');
    await page.keyboard.press('Enter');
    await expect.poll(writes).toHaveLength(2);
    const [first] = await writes();
    await output('\r\nStreaming 1');
    await button(page, 'New session').tap();
    await page.getByRole('menuitem', { name: 'Example host' }).tap();
    await expect(tabs).toHaveCount(2);
    await expect(page.getByText('Connected', { exact: true })).toBeVisible();
    await output('\r\x1b[KStreaming 2\r\nApprove file creation?');
    await page.keyboard.type('b');
    await page.keyboard.press('Enter');
    await expect.poll(writes).toHaveLength(4);
    const second = (await writes())[2];
    expect(second.sessionId).not.toBe(first.sessionId);
    await expect(screen).not.toContainText('Approve file creation?');
    await tabs.first().tap();
    await expect(screen).toContainText('Streaming 2');
    await expect(screen).toContainText('Approve file creation?');
    await expect(page.locator('.xterm-helper-textarea:visible')).toBeFocused();
    await button(page, 'Down arrow').tap();
    await button(page, 'Esc').tap();
    await output('\r\nRejected\r\nWorking');
    await button(page, 'Ctrl+C').tap();
    await output('\r\nInterrupted\r\nApprove a second action?');
    await tabs.last().tap();
    await tabs.first().tap();
    await expect(screen).toContainText('Interrupted');
    await expect(screen).toContainText('Approve a second action?');
    await expect.poll(writes).toHaveLength(7);
    await page.keyboard.press('Enter');
    await output('\r\nApproved');
    await expect(screen).toContainText('Approved');
    await page.keyboard.type('c');
    const focused = (data: string) => ({ sessionId: first.sessionId, data });
    await expect
      .poll(writes)
      .toMatchObject([
        focused('a'),
        focused('\r'),
        { sessionId: second.sessionId, data: 'b' },
        { sessionId: second.sessionId, data: '\r' },
        focused('\x1bOB'),
        focused('\x1b'),
        focused('\x03'),
        focused('\r'),
        focused('c'),
      ]);
    const calls = await page.evaluate(() => window.anytermFixture.calls);
    expect(calls.filter(name => name === 'ssh_connect')).toHaveLength(2);
    expect(calls).not.toContain('ssh_disconnect');
  });

  test('iOS offers a deliberate retry after local network access becomes available', async ({
    page,
  }) => {
    await launch(page);
    await page.evaluate(() => window.anytermFixture.defer('ssh_connect'));
    await button(page, 'Connect to Example host').tap();
    await expect
      .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('ssh_connect')))
      .toBe(true);
    const status = page.locator('.session-header').getByRole('status');
    await expect(status).toHaveText('Connecting');
    await expect(status).not.toHaveCSS('width', '6px');
    await page.evaluate(() =>
      window.anytermFixture.settle(
        'ssh_connect',
        'SSH_CONNECT_FAILED: No route to host (os error 65)',
      ),
    );
    await expect(page.getByRole('alert')).toContainText('Local Network');
    await expect(status).toHaveText('Failed');
    await expect(status).not.toHaveCSS('width', '6px');
    await button(page, 'Reconnect').tap();
    await expect(page.getByText('Connected', { exact: true })).toBeVisible();
    await expect(page.locator('.session-tab-select')).toHaveCount(1);
    await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  });

  test('a mobile vault lock protects live input and restores the same SSH session in place', async ({
    page,
  }) => {
    await launch(page, { hasVaultPassword: true, hasRecovery: true });
    await connect(page);
    const field = page.locator('.xterm-helper-textarea');
    const writes = () =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'ssh_write')
          .map(([, args]) => (args as { data: string }).data),
      );
    await expect(field).toBeFocused();
    await page.keyboard.type('a');
    await expect.poll(writes).toEqual(['a']);
    await button(page, 'Command palette').tap();
    await expect(page.locator('#command-palette-query')).toBeVisible();
    await page.evaluate(() => window.anytermFixture.lockVault());
    const password = page.locator('#vault-passphrase');
    await expect(password).toBeFocused();
    const unlock = button(page, 'Unlock vault');
    const original = await unlock.boundingBox();
    // WKWebView resizes the visual viewport while the layout viewport stays put.
    await page.locator('.app-shell').evaluate(el => (el.style.height = '670px'));
    await expect(unlock).toBeInViewport();
    expect(await unlock.boundingBox()).toEqual(original);
    await expect(field).toBeHidden();
    await expect(page.locator('.app-main-body')).toHaveJSProperty('inert', true);
    await expect(button(page, 'Command palette')).toHaveCount(0);
    await page.keyboard.press('Control+Shift+P');
    await expect(page.locator('#command-palette-query')).toHaveCount(0);
    await field.evaluate(node => {
      (node as HTMLTextAreaElement).value = 'x';
      node.dispatchEvent(new InputEvent('input', { data: 'x', bubbles: true }));
    });
    await button(page, 'Use Recovery Key').tap();
    await expect(button(page, 'Choose Recovery Key')).toBeVisible();
    await button(page, 'Cancel').tap();
    await password.fill('incorrect');
    await button(page, 'Unlock vault').tap();
    await expect(page.getByRole('alert')).toContainText('Could not unlock');
    await expect(field).toBeHidden();
    await password.fill('test fixture passphrase');
    await page.evaluate(() => window.anytermFixture.defer('vault_unlock'));
    await button(page, 'Unlock vault').tap();
    await expect(button(page, 'Working…')).toHaveAttribute('aria-busy', 'true');
    await expect(field).toBeHidden();
    await page.evaluate(() => window.anytermFixture.settle('vault_unlock'));
    await expect(field).toBeFocused();
    await page.keyboard.type('b');
    await expect.poll(writes).toEqual(['a', 'b']);
    expect(
      await page.evaluate(() =>
        window.anytermFixture.calls.filter(name =>
          ['ssh_connect', 'ssh_disconnect'].includes(name),
        ),
      ),
    ).toEqual(['ssh_connect']);
  });

  test('split view changes presentation without losing keychain fields or duplicating Save', async ({
    page,
  }) => {
    await launch(page);
    await button(page, 'Add keychain').tap();
    const editor = page.getByRole('dialog', { name: 'Add keychain' });
    await editor.getByLabel('Keychain name').fill('Rotation');
    await page.setViewportSize({ width: 520, height: 840 });
    const compact = page.getByRole('region', { name: 'Add keychain' });
    await expect(compact.getByLabel('Keychain name')).toHaveValue('Rotation');
    await expect(compact.locator('.mobile-page-bar button[type=submit]')).toBeVisible();
    await compact.getByLabel('Username').fill('admin');
    await page.setViewportSize({ width: 834, height: 1050 });
    await expect(editor.getByLabel('Username')).toHaveValue('admin');
    await expect(editor.getByRole('button', { name: 'Save', exact: true })).toHaveCount(1);
    await expect(editor.getByRole('button', { name: 'Cancel' })).toBeVisible();
    await expect(page.locator('[data-mobile-surface]')).toHaveCount(0);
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
    await page.locator('.session-tab-select').tap();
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
  const host = page.getByRole('region', { name: 'Edit host' });
  await host.locator('.connection-heading').tap();
  const dialog = page.getByRole('region', { name: 'SSH connection' });
  const forwarding = dialog.getByRole('button', { name: 'Port forwarding' });
  await forwarding.tap();
  const rules = page.getByRole('region', { name: 'Port forwarding' });
  await expectFrontPage(page, 'Port forwarding');
  await rules.getByRole('button', { name: 'Add rule' }).tap();
  await rules.getByLabel('Listen address').fill('127.0.0.2');
  await androidBack(page);
  await page.getByRole('alertdialog').getByRole('button', { name: 'Cancel' }).tap();
  await expect(rules.getByLabel('Listen address')).toHaveValue('127.0.0.2');
  await androidBack(page);
  await page.getByRole('alertdialog').getByRole('button', { name: 'Discard changes' }).tap();
  await expect(forwarding).toBeFocused();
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
  await expect(button(page, 'Open tabs (1)')).toBeVisible();
});

for (const importedAuth of ['keyFile', 'agent'] as const) {
  test('requires a supported method before using imported ' + importedAuth, async ({ page }) => {
    await launch(page, { importedAuth });
    await button(page, 'Actions for host Example host').tap();
    await page.getByRole('menuitem', { name: 'Edit', exact: true }).tap();
    const host = page.getByRole('region', { name: 'Edit host' });
    await host.locator('.connection-heading').tap();
    const dialog = page.getByRole('region', { name: 'SSH connection' });
    const method = dialog.locator('#conn-method');
    await expect(method).toHaveText(importedAuth === 'agent' ? 'SSH agent' : 'Private key file');
    await expect(dialog.getByText(/SSH agents and local key files/)).toBeVisible();
    await expect(dialog.locator('#conn-key-file, #conn-agent-socket, #conn-keychain')).toHaveCount(
      0,
    );
    await expect(button(page, 'Test SSH')).toBeDisabled();
    await dialog.getByRole('button', { name: 'Done' }).tap();
    await expect(host.getByRole('button', { name: 'Save' })).toBeDisabled();
    await host.locator('.connection-heading').tap();
    await method.tap();
    await page.getByRole('option', { name: 'Password', exact: true }).tap();
    await expect(button(page, 'Test SSH')).toBeEnabled();
    await dialog.getByRole('button', { name: 'Done' }).tap();
    await expect(host.getByRole('button', { name: 'Save' })).toBeEnabled();
    const calls = await page.evaluate(() => window.anytermFixture.calls);
    expect(calls).not.toContain('ssh_pick_key_file');
    expect(calls).not.toContain('ssh_agent_identities');
  });
}

test('provider retry and keyboard activation work without reopening the sheet', async ({
  page,
  browserName,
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
  await page.keyboard.press(focusStep(browserName));
  await page.keyboard.press(focusStep(browserName, true));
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
  await sheet.getByRole('button', { name: 'Back', exact: true }).tap();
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
  await expect(dialog).not.toHaveAttribute('data-mobile-surface', 'page');
  await expect(dialog.getByText(/仅支持桌面端/)).toBeVisible();
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBeTruthy();
});

test('phone chooses a protocol before editing an SSH connection', async ({ page }) => {
  await launch(page);
  await page.locator('#home-add-item').tap();
  await page.getByRole('menuitem', { name: 'Add host' }).tap();
  const editor = page.getByRole('region', { name: 'Add host' });
  const add = editor.getByRole('button', { name: 'Add connection' });
  await expect(editor).toContainText('multiple protocols');
  await add.tap();
  await expect(page.getByRole('menuitem', { name: /RDP ·/ })).toBeVisible();
  await expect(page.getByRole('menuitem', { name: /VNC ·/ })).toBeVisible();
  await page.getByRole('menuitem', { name: /SSH ·/ }).tap();
  const details = page.getByRole('region', { name: 'SSH connection' });
  await expect(details.getByLabel('Username', { exact: true })).toBeFocused();
  await details.getByLabel('Username', { exact: true }).fill('alice');
  await details.getByRole('button', { name: 'Done' }).tap();
  await expect(editor.locator('.connection-entry')).toHaveCount(1);
  await add.tap();
  await page.getByRole('menuitem', { name: /SSH ·/ }).tap();
  await details.getByLabel('Port', { exact: true }).fill('70000');
  await details.getByRole('button', { name: 'Back' }).tap();
  await expect(editor.locator('.connection-entry')).toHaveCount(2);
  await expect(editor.locator('[data-protocol="ssh"]')).toHaveCount(2);
  await editor.getByLabel('Display name').fill('Build');
  await editor.getByLabel('Host address').fill('192.0.2.87');
  await editor.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(details.getByRole('alert')).toContainText('65535');
  await expect(details.getByLabel('Port', { exact: true })).toBeFocused();
  await details.getByLabel('Port', { exact: true }).fill('22');
  await details.getByRole('button', { name: 'Done' }).tap();
  await editor.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(details.getByRole('alert')).toContainText('username');
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('save_host_record');
});

test('phone imports only the hosts selected from an explicit OpenSSH file', async ({ page }) => {
  await launch(page, { importHostCount: 5 });
  await page.locator('#home-add-item').tap();
  await page.getByRole('menuitem', { name: 'Import hosts' }).tap();
  const dialog = page.getByRole('region', { name: 'Import hosts' });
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

test('a narrow phone keeps credential types, inputs and save actions within the page', async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 640 });
  await launch(page);
  const opener = button(page, 'Add keychain');
  await opener.tap();
  const dialog = page.getByRole('region', { name: 'Add keychain' });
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
    await expect(dialog.getByRole('button', { name: 'Back' })).toBeInViewport({ ratio: 1 });
    if (name === 'SSH key') {
      await dialog.getByLabel('Key passphrase (optional)').scrollIntoViewIfNeeded();
      await expect(dialog.getByLabel('Key passphrase (optional)')).toBeInViewport({ ratio: 1 });
    }
  }
  await dialog.getByLabel('Keychain name').fill('Unfinished key');
  await dialog.getByRole('button', { name: 'Back' }).tap();
  const discard = page.getByRole('alertdialog');
  await expect(discard).toBeVisible();
  await discard.getByRole('button', { name: 'Discard changes' }).tap();
  await expect(dialog).toBeHidden();
  await expect(opener).toBeFocused();
});

// Hit testing normally skips inactive pages even when they visually cover the current one.
const expectFrontPage = async (page: Page, name: string) => {
  const active = page.getByRole('region', { name, exact: true });
  await expect(active).toBeVisible();
  await expect
    .poll(() =>
      active.evaluate(el => {
        const style = document.createElement('style');
        style.textContent = '[data-mobile-surface="page"] { pointer-events: auto !important }';
        document.head.append(style);
        try {
          return (
            document
              .elementFromPoint(innerWidth / 2, 24)
              ?.closest('[data-mobile-surface="page"]') === el
          );
        } finally {
          style.remove();
        }
      }),
    )
    .toBe(true);
};

const androidBack = (page: Page) => page.evaluate(() => window.anytermFixture.androidBack());

test('phone pages keep the host draft, apply the new keychain and save the host only once', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await launch(page);
  await page.locator('#home-add-item').tap();
  const menu = page.getByRole('menu');
  await expect(menu).toHaveAttribute('data-mobile-surface', 'sheet');
  await expect
    .poll(async () => (await menu.boundingBox())!.y + (await menu.boundingBox())!.height)
    .toBeCloseTo(844, 0);
  await menu.getByRole('menuitem', { name: 'Add host' }).tap();
  const host = page.getByRole('region', { name: 'Add host', exact: true });
  await expect(host).toHaveAttribute('data-mobile-surface', 'page');
  await expect(page.locator('.sidebar')).toBeHidden();
  await expect(host).toBeInViewport({ ratio: 1 });
  await expect(host).toHaveCSS('width', '390px');
  await expect(host).toHaveCSS('height', '844px');
  await host.getByLabel('Display name').fill('Build');
  await host.getByLabel('Host address').fill('192.0.2.87');
  await host.getByRole('button', { name: 'Add connection' }).tap();
  await page.getByRole('menuitem', { name: /SSH ·/ }).tap();
  const ssh = page.getByRole('region', { name: 'SSH connection' });
  await ssh.getByLabel('Username').fill('ops');
  await ssh.getByRole('button', { name: 'Use keychain' }).tap();
  await ssh.getByRole('combobox', { name: 'Keychain' }).tap();
  const picker = page.getByRole('listbox');
  await expect(picker).toHaveAttribute('data-mobile-surface', 'sheet');
  await expect(picker.getByRole('option', { name: 'Example keychain' })).toBeInViewport({
    ratio: 1,
  });
  await androidBack(page);
  await expect(picker).toBeHidden();
  await expect(ssh.getByLabel('Username')).toHaveCount(0);
  await ssh.getByRole('button', { name: 'Add keychain' }).tap();
  const key = page.getByRole('region', { name: 'Add keychain' });
  await expectFrontPage(page, 'Add keychain');
  await key.getByLabel('Keychain name').fill('Build SSH');
  await expect(key.getByLabel('Username')).toHaveValue('ops');
  await expect(key.getByLabel('Credential type')).toHaveCount(0);
  await key.getByLabel('Password', { exact: true }).fill('fixture-only');
  await page.setViewportSize({ width: 844, height: 320 });
  const saveKey = key.getByRole('button', { name: 'Save', exact: true });
  await expect(saveKey).toBeInViewport({ ratio: 1 });
  await page.evaluate(() => window.anytermFixture.defer('save_keychain'));
  await saveKey.tap();
  await expect(key.locator('[aria-busy=true]')).toBeDisabled();
  await expect(key.getByRole('button', { name: 'Back' })).toBeDisabled();
  await androidBack(page);
  await expect(key).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('save_keychain', 'UNAVAILABLE'));
  await expect(key.getByRole('alert')).toBeVisible();
  await expect(key.getByLabel('Keychain name')).toHaveValue('Build SSH');
  await page.setViewportSize({ width: 390, height: 844 });
  await saveKey.tap();
  await expect(ssh.getByRole('combobox', { name: 'Keychain' })).toHaveText('Build SSH · ops');
  await expectFrontPage(page, 'SSH connection');
  await expect(ssh.getByRole('button', { name: 'Add keychain' })).toBeFocused();
  await androidBack(page);
  await expect(host.getByLabel('Display name')).toHaveValue('Build');
  await expect(host.locator('.connection-heading')).toContainText('ops@192.0.2.87:22');
  await androidBack(page);
  const confirm = page.getByRole('alertdialog');
  await expect(confirm).toContainText('Discard changes?');
  await confirm.getByRole('button', { name: 'Cancel' }).tap();
  await host.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(host).toBeHidden();
  await expect(page.locator('.sidebar')).toBeVisible();
  const args = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([cmd]) => cmd === 'save_host_record'),
  );
  expect(args).toHaveLength(1);
  expect(args[0][1]).toMatchObject({
    host: { name: 'Build', connections: [{ username: '', secretId: expect.any(String) }] },
  });
});

test('phone authentication sheet follows the visible keyboard edge and Back cancels without sending', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await launch(page, { sshAuthentication: 'keyboardInteractive' });
  await button(page, 'Connect to Example host').tap();
  const sheet = page.getByRole('dialog');
  await expect(sheet).toHaveAttribute('data-mobile-surface', 'sheet');
  await expect(sheet).toHaveCSS('animation-name', 'none');
  await sheet.getByLabel('Remote password').fill('not-sent');
  await page.setViewportSize({ width: 390, height: 410 });
  await sheet.getByLabel('Verification code').focus();
  await expect(sheet.getByLabel('Verification code')).toBeInViewport();
  await expect
    .poll(async () => {
      const box = (await sheet.boundingBox())!;
      return box.y + box.height;
    })
    .toBeCloseTo(410, 0);
  await androidBack(page);
  await expect(sheet).toBeHidden();
  const answers = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([cmd]) => cmd === 'ssh_auth_answer'),
  );
  expect(answers).toHaveLength(1);
  expect((answers[0][1] as { answer?: unknown }).answer ?? null).toBeNull();
});

test('phone setup cannot be bypassed and leaves the generated password step on Back', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const setup = page.getByRole('region', { name: 'Set up your credential vault' });
  await expect(setup).toHaveAttribute('data-mobile-surface', 'page');
  await androidBack(page);
  await expect(setup).toBeVisible();
  await setup.getByRole('button', { name: 'Generate master password' }).tap();
  const generated = page.getByRole('region', { name: 'Save your master password' });
  await expect(generated).toBeVisible();
  await androidBack(page);
  await expect(setup).toBeVisible();
  await expect(page.locator('.vault-setup code')).toHaveCount(0);
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('vault_setup');
});

test('phone security Back returns to devices, then the profile, then Settings', async ({
  page,
}) => {
  await launch(page, { mobileProfile: true });
  await account(page);
  const profile = button(page, 'demo@example.test');
  await profile.tap();
  await button(page, 'Manage devices').tap();
  await button(page, 'Sign out other devices').tap();
  await expect(page.locator('.account-sheet input[type=password]')).toBeVisible();
  await androidBack(page);
  await expect(button(page, 'Sign out other devices')).toBeVisible();
  await androidBack(page);
  await expect(button(page, 'Manage devices')).toBeVisible();
  await androidBack(page);
  await expect(page.locator('.account-sheet')).toBeHidden();
  await expect(profile).toBeVisible();
});

test.describe('iPhone', () => {
  test.use({ userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X)' });
  test('only an intentional edge swipe navigates back and a dirty host still needs confirmation', async ({
    page,
  }) => {
    await page.emulateMedia({ colorScheme: 'dark' });
    await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
    await page.addInitScript(installDesktopFixture, {});
    await page.goto('/');
    const opener = page.locator('#home-add-item');
    await opener.tap();
    await page.getByRole('menuitem', { name: '添加主机' }).tap();
    const host = page.getByRole('region', { name: '添加主机' });
    await host.locator('#conn-name').fill('Build');
    await host.locator('#add-connection').tap();
    await page.getByRole('menuitem', { name: /SSH ·/ }).tap();
    const swipe = (start: number, end: number, dy = 0) =>
      page
        .locator('[data-mobile-surface="page"]')
        .last()
        .evaluate(
          (el, { start, end, dy }) => {
            // WebKit exposes native touches but does not allow constructing Touch objects.
            el.dispatchEvent(
              Object.assign(new Event('touchstart', { bubbles: true }), {
                touches: [{ identifier: 1, clientX: start, clientY: 220 }],
              }),
            );
            el.dispatchEvent(
              Object.assign(new Event('touchend', { bubbles: true }), {
                changedTouches: [{ identifier: 1, clientX: end, clientY: 220 + dy }],
              }),
            );
          },
          { start, end, dy },
        );
    const ssh = page.getByRole('region', { name: 'SSH 连接' });
    await expect(ssh).toBeVisible();
    await swipe(90, 210);
    await swipe(8, 105, 160);
    await expect(ssh).toBeVisible();
    await swipe(8, 160);
    await expect(ssh).toBeHidden();
    await expect(host.locator('#conn-name')).toHaveValue('Build');
    await swipe(6, 155);
    await expect(page.getByRole('alertdialog')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('alertdialog')).toBeHidden();
    await expect(host.locator('#conn-name')).toHaveValue('Build');
    expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
      'save_host_record',
    );
  });
});

test('Android Back dismisses the switcher, leaves the terminal running and restores Hosts after the last close', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 320, height: 650 });
  await launch(page);
  await connect(page);
  await expect(page.locator('.sidebar')).toBeHidden();
  const picker = button(page, 'Open tabs (1)');
  const sheet = page.locator('.tab-picker[data-mobile-surface="sheet"]');
  const draft = page.getByRole('textbox', { name: 'Command draft' });
  await draft.fill('pwd');
  await picker.tap();
  await expect(sheet.locator('.picker-select')).toHaveAttribute('aria-pressed', 'true');
  await androidBack(page);
  await expect(sheet).toBeHidden();
  await expect(draft).toHaveValue('pwd');
  await androidBack(page);
  await expect(page.locator('.sidebar a')).toHaveCount(4);
  await expect(page.locator('.home-actions')).toBeVisible();
  const search = page.getByRole('searchbox');
  await expect(search).toBeInViewport({ ratio: 1 });
  const box = (await picker.boundingBox())!;
  expect(box.width).toBeGreaterThanOrEqual(44);
  expect(box.height).toBeGreaterThanOrEqual(44);
  expect(box.x + box.width).toBeLessThanOrEqual((await search.boundingBox())!.x);
  await page.getByRole('link', { name: 'Agents', exact: true }).tap();
  await picker.tap();
  await expect(sheet.locator('.picker-select')).toHaveAttribute('aria-pressed', 'false');
  await sheet.locator('.picker-select').tap();
  await expect(draft).toHaveValue('pwd');
  await page.getByRole('link', { name: 'Browse hosts' }).tap();
  await picker.tap();
  const close = sheet.getByRole('button', { name: 'Close Example host' });
  await expect(close).toBeInViewport({ ratio: 1 });
  expect((await close.boundingBox())!.height).toBeGreaterThanOrEqual(44);
  await close.tap();
  await expect(picker).toHaveCount(0);
  await expect(page.locator('.sidebar')).toBeVisible();
  await expect(page.locator('.app-shell')).toHaveAttribute('data-page', 'Home');
  await expect
    .poll(() =>
      page.evaluate(
        () => window.anytermFixture.calls.filter(cmd => cmd === 'ssh_disconnect').length,
      ),
    )
    .toBe(1);
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(cmd => cmd === 'ssh_connect').length,
    ),
  ).toBe(1);
});

test('mobile quick connect is reachable without an open tab and never exposes a local shell or remote desktop', async ({
  page,
}) => {
  await launch(page);
  const create = button(page, 'New session');
  await create.tap();
  await expect(page.getByRole('menuitem', { name: /Default shell/ })).toHaveCount(0);
  await expect(page.getByRole('menuitem', { name: 'Remote desktop' })).toBeVisible();
  await page.getByRole('menuitem', { name: /Quick connect/ }).tap();
  const dialog = page.getByRole('dialog', { name: /Quick connect/ });
  await expect(dialog).toHaveAttribute('data-mobile-surface', 'sheet');
  await androidBack(page);
  await expect(create).toBeFocused();
  await create.tap();
  await page.getByRole('menuitem', { name: /Quick connect/ }).tap();
  await dialog.getByLabel('Host', { exact: true }).fill('dev.example');
  await dialog.getByLabel('Username').fill('ops');
  await dialog.getByRole('button', { name: 'Connect', exact: true }).tap();
  await expect(button(page, 'Open tabs (1)')).toBeVisible();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('save_host_record');
  await page.evaluate(() =>
    window.anytermFixture.terminalOutput('\x1b]633;P;User=builder\x07\x1b]633;P;Cwd=/srv/app\x07'),
  );
  await expect(page.locator('.shell-context')).toContainText('builder');
  await expect(page.locator('.shell-directory')).toContainText('/srv/app');
  await button(page, 'Close dev.example').tap();
  await expect(page.locator('.home-actions')).toBeVisible();
});

test('a narrow phone keeps tabs, transfers and tools separate during an upload', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 650 });
  await launch(page, {
    initialTransfers: [
      {
        id: 'sample',
        hostId: 'host-1',
        host: 'example.test',
        direction: 'upload',
        status: 'running',
        local: '/sample.txt',
        remote: '/sample.txt',
        bytes: 0,
        total: 10,
        error: null,
      },
    ],
  });
  await connect(page);
  const header = page.getByRole('banner');
  const targets = await header
    .locator('button:visible, a:visible')
    .evaluateAll(els => els.map(el => el.getBoundingClientRect()).sort((a, b) => a.x - b.x));
  for (const [index, target] of targets.entries()) {
    expect(target.x).toBeGreaterThanOrEqual(targets[index - 1]?.right ?? 0);
    expect(target.right).toBeLessThanOrEqual(320);
  }
  await button(page, 'Session tools').tap();
  await expect(page.getByRole('menuitem', { name: 'Toggle Assistant panel' })).toBeVisible();
  await page.keyboard.press('Escape');
  await button(page, 'Close Example host').tap();
  await expect(page.locator('#workspace-switcher')).toHaveCount(0);
  await button(page, 'Transfers').tap();
  await expect(page.locator('.transfer-popover')).toContainText('sample.txt');
});

test('compact host keeps SSH, RDP and VNC drafts together with protocol-specific controls', async ({
  page,
}) => {
  await launch(page);
  await page.locator('#home-add-item').tap();
  await page.getByRole('menuitem', { name: 'Add host' }).tap();
  const host = page.getByRole('region', { name: 'Add host' });
  await host.getByLabel('Display name').fill('Studio');
  await host.getByLabel('Host address').fill('lab.example.test');
  for (const method of ['SSH', 'VNC', 'RDP']) {
    await host.getByRole('button', { name: 'Add connection' }).tap();
    await page.getByRole('menuitem', { name: new RegExp('^' + method + ' ·') }).tap();
    const editor = page.getByRole('region', { name: method + ' connection', exact: true });
    await expect(editor).toBeVisible();
    if (method === 'VNC') {
      await editor.getByRole('combobox', { name: 'VNC security' }).tap();
      await page.getByRole('option', { name: /RSA-AES.*Encrypted/ }).tap();
    }
    if (method !== 'SSH') {
      await expect(
        editor.getByText(/Forwarding|Test connection|Play remote audio|Use all local monitors/),
      ).toHaveCount(0);
      await editor.getByRole('button', { name: 'Use keychain' }).tap();
      await editor.getByRole('combobox', { name: 'Keychain' }).tap();
      await page.getByRole('option', { name: /Example keychain/ }).tap();
      await expect(editor.getByRole('textbox', { name: /username|Windows account/i })).toHaveCount(
        0,
      );
    } else await editor.getByLabel('Username', { exact: true }).fill('ops');
    await editor.getByRole('button', { name: 'Done' }).tap();
    await expect(host.locator('[data-protocol="' + method.toLowerCase() + '"]')).toHaveCount(1);
  }
  await host.getByRole('button', { name: 'Save', exact: true }).tap();
  await expect(host).toBeHidden();
  const card = page.getByRole('article', { name: 'Studio', exact: true });
  await expect(card.getByRole('button', { name: /VNC/ })).toBeVisible();
  await expect(card.getByRole('button', { name: /RDP/ })).toBeVisible();
});
