import { chooseCommand, paletteTrigger } from './palette';
import { focusStep } from './keyboard';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const primary = (key: string) => `ControlOrMeta+Shift+${key}`;
const platformClipboard = (key: 'C' | 'V') =>
  process.platform === 'darwin' ? `Meta+${key}` : primary(key);
const platformTab = (key: 'T' | 'W') =>
  process.platform === 'darwin' ? `Meta+${key}` : primary(key);
const terminal = (page: Page) =>
  page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea');
const argsFor = (page: Page, command: string) =>
  page.evaluate(
    name => window.anytermFixture.arguments.filter(([key]) => key === name).map(([, args]) => args),
    command,
  );
const openHost = async (page: Page) => {
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Connected' })).toBeVisible();
  await expect(terminal(page)).toBeFocused();
};
const openLocal = async (page: Page) => {
  await page.keyboard.press(platformTab('T'));
  await expect(terminal(page)).toBeFocused();
  await expect.poll(() => argsFor(page, 'local_open')).not.toHaveLength(0);
};

test('switches through local, SSH, and Files tabs in order and closes the selected tab', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  await page.evaluate(() => window.anytermFixture.terminalOutput('\r\nretained scrollback\r\n'));
  await page.keyboard.press('Control+Tab');
  await expect(terminal(page)).toBeFocused();
  expect(await argsFor(page, 'ssh_write')).toHaveLength(0);

  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP', exact: true }).click();
  const files = page.locator('[id^="files-tab-"]');
  await expect(files).toBeFocused();
  const file = page.getByRole('button', { name: 'example.js', exact: true });
  await file.press('Enter');
  const editor = page.getByRole('dialog', { name: 'Remote file editor' });
  const editorInput = editor.getByRole('textbox', { name: 'Remote file editor' });
  await expect(editorInput).toBeFocused();
  await page.keyboard.press(platformTab('T'));
  await page.keyboard.press(platformTab('W'));
  await page.keyboard.press(primary('P'));
  await expect(editorInput).toBeFocused();
  await expect(page.getByRole('dialog', { name: 'Command palette' })).toBeHidden();
  expect(await argsFor(page, 'local_open')).toHaveLength(0);
  await editor.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(file).toBeFocused();
  await files.focus();
  await openLocal(page);
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Default shell');

  await page.keyboard.press('Control+Tab');
  await expect(terminal(page)).toBeFocused();
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Example host');
  await expect(page.locator('.terminal-pane[data-focused="true"] .xterm-rows')).toContainText(
    'retained scrollback',
  );
  await page.keyboard.press('Control+Tab');
  await expect(files).toBeFocused();

  await page.keyboard.press('Control+Shift+Tab');
  await expect(terminal(page)).toBeFocused();
  await terminal(page).dispatchEvent('keydown', {
    key: 'Unidentified',
    code: 'Tab',
    ctrlKey: true,
    shiftKey: false,
  });
  await expect(files).toBeFocused();
  await page.keyboard.press(platformTab('W'));
  await expect(files).toHaveCount(0);
  await expect(terminal(page)).toBeFocused();
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Default shell');

  await page.keyboard.press('Control+Tab');
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Example host');
  await page.getByRole('button', { name: 'Split terminal', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  await expect(page.getByRole('button', { name: 'Pane 2', exact: true })).toBeVisible();
  await page.keyboard.press(platformTab('W'));
  await expect(terminal(page)).toBeFocused();
  await expect.poll(() => argsFor(page, 'ssh_disconnect')).toHaveLength(2);
  await page.keyboard.press(platformTab('W'));
  await expect(page.locator('#home-add-item')).toBeFocused();
  await page.keyboard.press(platformTab('W'));
  await expect(page.locator('#home-add-item')).toBeVisible();
});

test('keeps shell input, composition, modes, and repeat separate from app shortcuts', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  for (const key of ['c', 'd', 'r', 'w']) await page.keyboard.press(`Control+${key}`);
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toEqual(
      ['\x03', '\x04', '\x12', '\x17'].map(data => ({ sessionId: expect.any(String), data })),
    );
  await terminal(page).dispatchEvent('keydown', {
    key: 'T',
    code: 'KeyT',
    metaKey: process.platform === 'darwin',
    ctrlKey: process.platform !== 'darwin',
    shiftKey: process.platform !== 'darwin',
    isComposing: true,
  });
  expect(await argsFor(page, 'local_open')).toHaveLength(0);
  await chooseCommand(page, 'Keyboard shortcuts');
  await page.keyboard.press(platformTab('T'));
  await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible();
  expect(await argsFor(page, 'local_open')).toHaveLength(0);
  await page.keyboard.press('Escape');
  await expect(paletteTrigger(page)).toBeFocused();

  await page.keyboard.down(process.platform === 'darwin' ? 'Meta' : 'Control');
  if (process.platform !== 'darwin') await page.keyboard.down('Shift');
  await page.keyboard.down('T');
  await page.keyboard.down('T');
  await page.keyboard.up('T');
  if (process.platform !== 'darwin') await page.keyboard.up('Shift');
  await page.keyboard.up(process.platform === 'darwin' ? 'Meta' : 'Control');
  await expect.poll(() => argsFor(page, 'local_open')).toHaveLength(1);
});

test('preserves upgraded overrides and edits, removes, and resets bindings from the reference', async ({
  page,
  browserName,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 620, height: 580 });
  await page.addInitScript(installDesktopFixture, {});
  await page.addInitScript(() => {
    if (!localStorage.getItem('app'))
      localStorage.setItem(
        'app',
        JSON.stringify({
          terminalShortcuts: { find: { code: 'KeyC', key: 'C', shift: true, alt: false } },
        }),
      );
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  // The global palette trigger exists before the workspace takes initial focus.
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  const help = paletteTrigger(page);
  await help.focus();
  await expect(help).toBeFocused();
  await page.keyboard.press('Space');
  await page.locator('#command-palette-query').fill('keyboard shortcuts');
  await page.keyboard.press('Enter');
  const reference = page.getByRole('dialog', { name: 'Keyboard shortcuts' });
  await expect(reference).toBeVisible();
  await expect(reference.locator('dl > div').filter({ hasText: 'Find in terminal' })).toContainText(
    'C',
  );
  if (process.platform !== 'darwin')
    await expect(
      reference.locator('dl > div').filter({ hasText: 'Copy terminal selection' }),
    ).toContainText('Unassigned');
  await page.keyboard.press('Escape');
  await expect(help).toBeFocused();

  await page.keyboard.press(primary('P'));
  const palette = page.getByRole('dialog', { name: 'Command palette' });
  await palette.getByRole('combobox').fill('keyboard shortcuts');
  await page.keyboard.press('Enter');
  await reference.getByRole('button', { name: 'Edit shortcuts' }).click();
  await expect(page.getByRole('heading', { name: 'Keyboard shortcuts' })).toBeFocused();
  const change = page.getByRole('button', { name: 'Change shortcut for Find in terminal' });
  await change.focus();
  await page.keyboard.press('Enter');
  await page.keyboard.press(primary('P'));
  await expect(page.getByRole('alert')).toContainText('Already assigned to Command palette');
  await page.keyboard.press(focusStep(browserName));
  await expect(
    page.getByRole('button', { name: 'Remove shortcut for Find in terminal' }),
  ).toBeFocused();
  await change.click();
  await page.keyboard.press(primary('G'));
  await expect(change.locator('../..')).toContainText('G');
  await page.getByRole('button', { name: 'Remove shortcut for Find in terminal' }).click();
  await expect(change.locator('../..')).toContainText('Unassigned');
  await page.reload();
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Terminal settings', exact: true }).click();
  await expect(change.locator('../..')).toContainText('Unassigned');
  await page.getByRole('button', { name: 'Restore default shortcut for Find in terminal' }).click();
  await expect(change.locator('../..')).toContainText('F');
  await page.getByRole('button', { name: 'Reset shortcuts' }).click();
  await expect(change.locator('../..')).toContainText('F');

  await page.getByRole('link', { name: 'General', exact: true }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '主机', exact: true }).click();
  await page.getByRole('button', { name: '连接 Example host' }).click();
  await chooseCommand(page, '键盘快捷键');
  await expect(page.getByRole('dialog', { name: '键盘快捷键' })).toContainText('粘贴到终端');
});

test('pastes once, confirms line breaks, and discards clipboard results after leaving the target', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);

  await page.keyboard.press(platformClipboard('C'));
  expect(await argsFor(page, 'write_terminal_clipboard')).toHaveLength(0);
  await page.keyboard.press(platformClipboard('V'));
  await expect.poll(() => argsFor(page, 'read_terminal_clipboard')).toHaveLength(1);
  expect(await argsFor(page, 'ssh_write')).toHaveLength(0);

  await page.evaluate(() => window.anytermFixture.setClipboard('single line'));
  await page.keyboard.press(platformClipboard('V'));
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toEqual([{ sessionId: expect.any(String), data: '\x1b[200~single line\x1b[201~' }]);
  await page.evaluate(() => window.anytermFixture.setClipboard('line with return\n'));
  await page.keyboard.press(platformClipboard('V'));
  const dialog = page.getByRole('dialog', { name: 'Paste multiline text?' });
  await expect(dialog).toContainText('Example host');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  expect(await argsFor(page, 'ssh_write')).toHaveLength(1);
  await page.keyboard.press('Escape');
  await expect(terminal(page)).toBeFocused();

  await page.evaluate(() => window.anytermFixture.defer('read_terminal_clipboard'));
  await page.keyboard.press(platformClipboard('V'));
  await page.keyboard.press(platformClipboard('V'));
  await expect.poll(() => argsFor(page, 'read_terminal_clipboard')).toHaveLength(4);
  await openLocal(page);
  await page.keyboard.press('Control+Shift+Tab');
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Example host');
  await page.evaluate(() => window.anytermFixture.settle('read_terminal_clipboard'));
  await expect(dialog).toBeHidden();
  expect(await argsFor(page, 'ssh_write')).toHaveLength(1);

  await page.evaluate(() => window.anytermFixture.defer('read_terminal_clipboard'));
  await page.keyboard.press(platformClipboard('V'));
  await page.evaluate(() => window.anytermFixture.settle('read_terminal_clipboard', 'unavailable'));
  await expect(page.getByText('Could not read text from the clipboard.')).toBeVisible();
  await page.keyboard.press(platformClipboard('V'));
  await dialog.getByRole('button', { name: 'Paste', exact: true }).click();
  await expect
    .poll(() => argsFor(page, 'ssh_write'))
    .toContainEqual({
      sessionId: expect.any(String),
      data: '\x1b[200~line with return\r\x1b[201~',
    });
  await expect(page.getByText('Could not read text from the clipboard.')).toBeHidden();
  await expect(dialog).toBeHidden();
  await expect(terminal(page)).toBeFocused();

  await page.evaluate(() => window.anytermFixture.defer('read_terminal_clipboard'));
  await page.keyboard.press(platformClipboard('V'));
  await expect.poll(() => argsFor(page, 'read_terminal_clipboard')).toHaveLength(7);
  await page.keyboard.press(platformTab('W'));
  await expect(page.locator('.session-tab[data-active="true"]')).toContainText('Default shell');
  await page.evaluate(() => window.anytermFixture.settle('read_terminal_clipboard'));
  await expect(terminal(page)).toBeFocused();
  await expect(dialog).toBeHidden();
  expect(await argsFor(page, 'local_write')).toHaveLength(0);
  expect(await argsFor(page, 'ssh_write')).toHaveLength(2);
});

test('copies retained text from a disconnected pane and reports clipboard write failures', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await openHost(page);
  const headerHeight = (await page.locator('.session-header').boundingBox())?.height;
  await page.evaluate(() => {
    window.anytermFixture.terminalOutput('\r\ncopymarker\r\n');
    window.anytermFixture.localExit(0);
  });
  await expect(page.getByRole('status').filter({ hasText: 'Disconnected' })).toBeVisible();
  expect((await page.locator('.session-header').boundingBox())?.height).toBe(headerHeight);
  const output = page.locator('.xterm-rows > div').filter({ hasText: 'copymarker' });
  // xterm 6 delegates pointer events to the screen. Hit the word at its rendered position.
  await expect(output).toBeVisible();
  const word = await output.evaluate(row => {
    const rect = row.getBoundingClientRect();
    return { x: rect.left + 12, y: rect.top + rect.height / 2 };
  });
  await page.mouse.dblclick(word.x, word.y);
  await expect(terminal(page)).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('write_terminal_clipboard'));
  await page.keyboard.press(platformClipboard('C'));
  await expect
    .poll(() => argsFor(page, 'write_terminal_clipboard'))
    .toEqual([{ text: 'copymarker' }]);
  await page.evaluate(() =>
    window.anytermFixture.settle('write_terminal_clipboard', 'unavailable'),
  );
  await expect(page.getByText('Could not copy terminal text.')).toBeVisible();
  await page.keyboard.press(platformClipboard('C'));
  await expect.poll(() => argsFor(page, 'write_terminal_clipboard')).toHaveLength(2);
  await expect(page.getByText('Could not copy terminal text.')).toBeHidden();
  await page.keyboard.press(platformClipboard('V'));
  expect(await argsFor(page, 'read_terminal_clipboard')).toHaveLength(0);
});

test('uses Windows and Linux combinations with a non-US key layout', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { get: () => 'Win32' });
  });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Command palette' })).toBeVisible();
  await page.keyboard.press('Control+Shift+T');
  await expect(terminal(page)).toBeFocused();
  await expect.poll(() => argsFor(page, 'local_open')).toHaveLength(1);
  await page.keyboard.press('Control+C');
  await expect
    .poll(() => argsFor(page, 'local_write'))
    .toEqual([{ data: '\x03', sessionId: expect.any(String) }]);

  await chooseCommand(page, 'Keyboard shortcuts');
  await page.getByRole('button', { name: 'Edit shortcuts' }).click();
  const change = page.getByRole('button', { name: 'Change shortcut for Find in terminal' });
  await change.click();
  await page
    .getByRole('button', { name: 'Press a shortcut for Find in terminal' })
    .dispatchEvent('keydown', {
      key: 'Z',
      code: 'KeyY',
      ctrlKey: true,
      shiftKey: true,
    });
  await expect(change.locator('../..')).toContainText('Ctrl+Shift+Z');
  await chooseCommand(page, /^Switch to /);
  await terminal(page).focus();
  await terminal(page).dispatchEvent('keydown', {
    key: 'Z',
    code: 'KeyY',
    ctrlKey: true,
    shiftKey: true,
  });
  await expect(page.getByRole('textbox', { name: 'Find in terminal' })).toBeFocused();
});
