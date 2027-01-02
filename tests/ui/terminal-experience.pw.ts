import { chooseCommand } from './palette';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const appShortcut = (key: string) => `ControlOrMeta+Shift+${key}`;
const argsFor = (page: Page, name: string) =>
  page.evaluate(
    command =>
      window.anytermFixture.arguments.filter(([key]) => key === command).map(([, args]) => args),
    name,
  );
const openHost = async (page: Page) => {
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const terminal = (page: Page) =>
  page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea');

test('the palette opens saved hosts and terminal search wraps through scrollback', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await expect(page.getByText('Example host', { exact: true })).toBeVisible();
  const launch = page.getByRole('button', { name: 'Command palette' });
  await launch.hover();
  await page.mouse.down();
  await expect
    .poll(() => launch.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  await expect(palette).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(launch).toBeFocused();
  await page.keyboard.press(appShortcut('P'));
  const query = palette.getByRole('combobox');
  await expect(query).toBeFocused();
  await query.fill('opn exm hst');
  await expect(palette.getByRole('option', { name: /Open host Example host/ })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await query.press('Enter');
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await expect(terminal(page)).toBeFocused();

  await page.evaluate(() =>
    window.anytermFixture.terminalOutput(
      '\r\nneedle above\r\n' + 'ordinary output\r\n'.repeat(90) + 'needle below\r\n',
    ),
  );
  await page.keyboard.press(appShortcut('F'));
  const find = page.getByRole('textbox', { name: 'Find in terminal' });
  await expect(find).toBeFocused();
  await find.fill('needle');
  const summary = page.getByRole('search').getByRole('status');
  await expect(summary).toHaveText(/^[12] of 2$/);
  const first = await summary.textContent();
  await find.press('Enter');
  await expect(summary).not.toHaveText(first!);
  await find.press('Enter');
  await expect(summary).toHaveText(first!);
  await find.press('Shift+Enter');
  await expect(summary).not.toHaveText(first!);
  await expect(page.locator('.xterm-decoration').first()).toBeAttached();
  await find.press('Escape');
  await expect(terminal(page)).toBeFocused();
  await expect(page.getByRole('search')).toBeHidden();

  await page.keyboard.press(appShortcut('P'));
  await query.fill('new connection');
  await query.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Add host', exact: true })).toBeVisible();
});

test('snippets recover from a failed save and insert without Enter, and history survives reload', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { echoTerminalInput: true });
  await page.goto('/');
  await openHost(page);
  await page.keyboard.press(appShortcut('J'));
  const snippets = page.getByRole('dialog', { name: 'Snippets' });
  await snippets.getByRole('button', { name: 'Add snippet' }).click();
  await snippets.getByLabel('Name', { exact: true }).fill('Current location');
  await snippets.getByLabel('Command', { exact: true }).fill('pwd');
  const save = snippets.locator('button[type=submit]');
  await page.evaluate(() => window.anytermFixture.defer('save_terminal_snippet'));
  await save.hover();
  const bounds = await save.boundingBox();
  await save.click();
  await expect(save).toBeDisabled();
  expect(await save.boundingBox()).toEqual(bounds);
  await expect.poll(() => argsFor(page, 'save_terminal_snippet')).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('save_terminal_snippet', 'disk unavailable'),
  );
  await expect(snippets.getByRole('alert')).toHaveText(/Could not access saved commands/);
  await expect(snippets.getByLabel('Command', { exact: true })).toHaveValue('pwd');
  await save.click();
  await snippets.getByRole('button', { name: /Current location.*pwd/ }).click();

  await expect(terminal(page)).toBeFocused();
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toEqual([{ sessionId: expect.any(String), data: '\x1b[200~pwd\x1b[201~' }]);
  expect(await argsFor(page, 'remember_terminal_command')).toHaveLength(0);
  await page.keyboard.press('Enter');
  await expect
    .poll(() => argsFor(page, 'remember_terminal_command'))
    .toEqual([{ connectionId: 'host-1', command: 'pwd' }]);
  await page.keyboard.type(' private');
  await page.keyboard.press('Enter');

  await page.reload();
  await openHost(page);
  await page.keyboard.press(appShortcut('H'));
  const history = page.getByRole('dialog', { name: 'Command history' });
  await history.getByRole('textbox', { name: 'Filter commands' }).fill('pw');
  await expect(history.getByRole('button', { name: /pwd.*Example host/ })).toBeVisible();
  await history.getByRole('textbox', { name: 'Filter commands' }).fill('private');
  await expect(history.getByText('No matching commands')).toBeVisible();
  await page.keyboard.press('Escape');
  await page.keyboard.press(appShortcut('J'));
  await expect(snippets.getByText('Current location')).toBeVisible();
  await snippets.getByRole('button', { name: 'Edit snippet Current location' }).click();
  const remove = snippets.getByRole('button', { name: 'Delete snippet' });
  await remove.click();
  await expect(snippets.getByRole('alert')).toContainText('Current location');
  await snippets.getByRole('button', { name: 'Cancel' }).click();
  await expect(remove).toBeFocused();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'remove_terminal_snippet',
  );
  await remove.click();
  await remove.click();
  await expect(snippets.getByText('Save a command for quick insertion.')).toBeVisible();
});

test('the command library switches by keyboard and ignores superseded reloads', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  await expect(terminal(page)).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('list_terminal_snippets'));
  await page.keyboard.press(appShortcut('J'));
  const snippets = page.getByRole('dialog', { name: 'Snippets' });
  await expect(snippets.getByRole('status')).toBeVisible();
  await snippets.getByRole('button', { name: 'Add snippet' }).click();
  const name = snippets.getByLabel('Name', { exact: true });
  await name.fill('Bad\x1bname');
  const command = snippets.getByLabel('Command', { exact: true });
  await command.fill('pwd');
  const save = snippets.getByRole('button', { name: 'Save', exact: true });
  await save.click();
  await expect(name).toBeFocused();
  await expect(name).toHaveAttribute('aria-invalid', 'true');
  await expect(name).toHaveAccessibleDescription(/command|snippet/i);
  expect(await argsFor(page, 'save_terminal_snippet')).toHaveLength(0);

  await name.fill('Current location');
  await expect(name).not.toHaveAttribute('aria-invalid');
  await save.click();
  const row = snippets.getByRole('button', { name: /Current location.*pwd/ });
  await expect(row).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.settle('list_terminal_snippets', 'late failure'));
  await expect(row).toBeEnabled();
  await expect(snippets.getByRole('alert')).toBeHidden();

  await page.keyboard.press(appShortcut('H'));
  const history = page.getByRole('dialog', { name: 'Command history' });
  await expect(history.getByRole('textbox', { name: 'Filter commands' })).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('list_terminal_snippets'));
  await page.keyboard.press(appShortcut('J'));
  await expect(snippets.getByRole('status')).toBeVisible();
  await page.evaluate(() =>
    window.anytermFixture.settle('list_terminal_snippets', 'reload failed'),
  );
  await expect(snippets.getByRole('alert')).toBeVisible();
  await expect(row).toBeHidden();
  await snippets.getByRole('button', { name: 'Retry' }).click();
  await expect(row).toBeVisible();
  await page.keyboard.press(appShortcut('J'));
  await expect(terminal(page)).toBeFocused();

  await page.keyboard.press(appShortcut('J'));
  await expect(snippets).toBeVisible();
  await page.keyboard.press(appShortcut('P'));
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  await expect(palette.getByRole('combobox')).toBeFocused();
  await expect(snippets).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(terminal(page)).toBeFocused();
  await page.keyboard.press(appShortcut('H'));
  await expect(history).toBeVisible();
  await page.keyboard.press(appShortcut('F'));
  await expect(page.getByRole('textbox', { name: 'Find in terminal' })).toBeFocused();
  await expect(history).toBeHidden();
});

test('broadcast shares editing, keeps clipboard and PTY replies local, and records history once', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { echoTerminalInput: true });
  await page.goto('/');
  await openHost(page);
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  const left = page.getByRole('region', { name: 'Pane 1', exact: true });
  const right = page.getByRole('region', { name: 'Pane 2', exact: true });
  await expect(right).toBeVisible();
  await expect(page.getByRole('button', { name: 'Broadcast', exact: true })).toBeEnabled();
  const connects = (await argsFor(page, 'ssh_connect')) as { args: { sessionId: string } }[];
  const [first, second] = connects.map(({ args }) => args.sessionId);
  await page.getByRole('button', { name: 'Broadcast', exact: true }).click();
  await right.getByRole('button', { name: 'Pane 2', exact: true }).click();

  await page.evaluate(() =>
    window.anytermFixture.terminalOutput('\r\nfixture$ \x1b[28G[right prompt]\x1b[11G', 1),
  );
  await expect(right.locator('.xterm-rows')).toHaveText(/right prompt/);
  await page.keyboard.type('pwd');
  await page.keyboard.press('Enter');
  await expect
    .poll(() => argsFor(page, 'remember_terminal_command'))
    .toEqual([{ connectionId: 'host-1', command: 'pwd' }]);

  await page.keyboard.press('Control+ArrowLeft');
  await page.keyboard.press('Control+Delete');
  await terminal(page).evaluate(el => {
    const clipboardData = new DataTransfer();
    clipboardData.setData('text/plain', 'first line\nsecond line');
    el.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true }));
  });
  const paste = page.getByRole('dialog', { name: 'Paste multiline text?' });
  await paste.getByRole('button', { name: 'Paste', exact: true }).click();
  const shared = ['\x1b[1;5D', '\x1b[3;5~'];
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toEqual(
      expect.arrayContaining([
        ...shared.flatMap(data => [first, second].map(sessionId => ({ sessionId, data }))),
        { sessionId: second, data: '\x1b[200~first line\rsecond line\x1b[201~' },
      ]),
    );
  await page.evaluate(() => window.anytermFixture.terminalOutput('\x1b[c', 1));
  await expect
    .poll(async () => {
      const writes = (await argsFor(page, 'ssh_write')) as { sessionId: string; data: string }[];
      return writes
        .filter(({ data }) => data.startsWith('\x1b[?') && data.endsWith('c'))
        .map(({ sessionId }) => sessionId);
    })
    .toEqual([second]);
  expect(await argsFor(page, 'remember_terminal_command')).toHaveLength(1);

  await page.keyboard.press(appShortcut('P'));
  const query = page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox');
  await query.fill('open host example');
  await query.press('Enter');
  await expect(left).toHaveAttribute('data-focused', 'true');
  await expect(terminal(page)).toBeFocused();

  await page.keyboard.press(appShortcut('F'));
  await expect(left.getByRole('textbox', { name: 'Find in terminal' })).toBeFocused();
  await right.getByRole('button', { name: 'Close pane 2' }).click();
  await expect(right).toBeHidden();
});

test('split panes retain their PTYs, fit, and record and broadcast only in scope', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  const split = page.getByRole('button', { name: 'Split terminal' });
  const first = (await argsFor(page, 'ssh_connect'))[0] as {
    args: { sessionId: string; cols: number };
  };
  await split.click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  await expect(page.getByRole('region', { name: 'Pane 2', exact: true })).toBeVisible();
  await expect(terminal(page)).toBeFocused();
  await expect(page.getByRole('button', { name: 'Broadcast', exact: true })).toBeEnabled();
  const second = (await argsFor(page, 'ssh_connect'))[1] as { args: { sessionId: string } };
  await expect
    .poll(async () => {
      const resize = (await argsFor(page, 'ssh_resize')) as { sessionId: string; cols: number }[];
      return resize.some(
        entry => entry.sessionId === first.args.sessionId && entry.cols < first.args.cols,
      );
    })
    .toBe(true);

  await page.getByRole('button', { name: 'Broadcast', exact: true }).click();
  const broadcast = page.getByRole('button', { name: 'Broadcast on' });
  await expect(broadcast).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('button', { name: 'Pane 2', exact: true }).click();
  await page.keyboard.type('X');
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toEqual(
      expect.arrayContaining([
        { sessionId: first.args.sessionId, data: 'X' },
        { sessionId: second.args.sessionId, data: 'X' },
      ]),
    );

  const record = page.getByRole('button', { name: 'Start recording' });
  await page.evaluate(() => window.anytermFixture.defer('start_terminal_recording'));
  await record.click();
  await expect(record).toBeDisabled();
  await expect
    .poll(() => argsFor(page, 'start_terminal_recording'))
    .toEqual([{ sessionId: second.args.sessionId }]);
  await page.evaluate(() => window.anytermFixture.settle('start_terminal_recording', 'no space'));
  await expect(page.getByRole('alert')).toContainText('Could not write the recording');
  await page.evaluate(() => window.anytermFixture.defer('start_terminal_recording'));
  await record.click();
  await expect.poll(() => argsFor(page, 'start_terminal_recording')).toHaveLength(2);
  await page.evaluate(() => {
    window.anytermFixture.terminalRecordingError(1);
    window.anytermFixture.settle('start_terminal_recording');
  });
  await expect(record).toBeEnabled();
  await expect(page.getByRole('alert')).toContainText('Could not write the recording');
  await expect(page.getByText('Recording to /fixture/session.log')).toBeHidden();

  await record.click();
  await expect(page.getByText('Recording to /fixture/session.log')).toBeVisible();
  await expect(
    page
      .getByRole('region', { name: 'Pane 2', exact: true })
      .getByRole('img', { name: /Recording/ }),
  ).toBeVisible();
  await page.getByRole('button', { name: 'Stop recording' }).click();
  await expect
    .poll(() => argsFor(page, 'stop_terminal_recording'))
    .toEqual([{ sessionId: second.args.sessionId }]);
  await expect(page.getByText('Recording to /fixture/session.log')).toBeHidden();

  await split.click();
  await page.getByRole('menuitem', { name: 'Split down' }).click();
  await expect(page.getByRole('region', { name: 'Pane 3', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Broadcast', exact: true })).toHaveAttribute(
    'aria-pressed',
    'false',
  );
  await expect.poll(() => argsFor(page, 'ssh_connect')).toHaveLength(3);
  const count = (await argsFor(page, 'ssh_resize')).length;
  await page.setViewportSize({ width: 520, height: 460 });
  await expect.poll(async () => (await argsFor(page, 'ssh_resize')).length).toBeGreaterThan(count);
  await expect(split).toBeDisabled();
  await page.getByRole('button', { name: 'Close pane 2', exact: true }).click();
  await expect
    .poll(() => argsFor(page, 'ssh_disconnect'))
    .toContainEqual({ sessionId: second.args.sessionId });
  await expect.poll(() => argsFor(page, 'ssh_connect')).toHaveLength(3);
});

test('schemes, scrollback, and a re-bound shortcut persist per install', async ({ page }) => {
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 720, height: 660 });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page
    .getByRole('navigation', { name: 'Settings sections' })
    .getByRole('link', { name: 'Terminal settings', exact: true })
    .click();
  const light = page.getByRole('combobox', { name: 'Light', exact: true });
  const dark = page.getByRole('combobox', { name: 'Dark', exact: true });
  await light.click();
  await page.getByRole('option', { name: /Solarized Light/ }).click();
  await dark.click();
  await page.getByRole('option', { name: /Nord/ }).click();
  await page.getByRole('button', { name: 'Import scheme' }).click();
  await dark.click();
  await expect(page.getByRole('option', { name: /Fixture scheme/ })).toBeVisible();
  await page.keyboard.press('Escape');

  await page.getByRole('spinbutton', { name: 'Scrollback lines' }).fill('7500');
  await page.getByRole('button', { name: 'Save', exact: true }).click();
  await page.getByRole('button', { name: 'Change shortcut for Command palette' }).click();
  await expect(
    page.getByRole('button', { name: 'Press a shortcut for Command palette' }),
  ).toBeFocused();
  await page.keyboard.press(appShortcut('K'));
  await expect(
    page.getByRole('button', { name: 'Change shortcut for Command palette' }),
  ).toBeFocused();
  await page.getByRole('button', { name: 'Reset shortcuts' }).focus();
  await page.keyboard.press(appShortcut('K'));
  const query = page.getByRole('dialog', { name: 'Command palette' }).getByRole('combobox');
  await query.fill('terminal');
  await query.press('ArrowDown');
  await page.keyboard.press('Escape');
  await chooseCommand(page, /^Switch to /);
  const viewport = page.locator('.terminal-container');
  await expect(viewport).toHaveCSS('background-color', 'rgb(253, 246, 227)');
  await page.keyboard.press(appShortcut('K'));
  await query.fill('toggle theme');
  await query.press('Enter');
  await expect(viewport).toHaveCSS('background-color', 'rgb(46, 52, 64)');

  await page.reload();
  await openHost(page);
  await expect(viewport).toHaveCSS('background-color', 'rgb(46, 52, 64)');
  await page.keyboard.press(appShortcut('K'));
  await query.fill('terminal settings');
  await query.press('Enter');
  await expect(page.getByRole('spinbutton', { name: 'Scrollback lines' })).toHaveValue('7500');
  await expect(light).toContainText('Solarized Light');
  await expect(dark).toContainText('Nord');
  await page.getByRole('link', { name: 'General', exact: true }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.keyboard.press(appShortcut('K'));
  await expect(page.getByRole('dialog', { name: '命令面板' })).toBeVisible();
});
