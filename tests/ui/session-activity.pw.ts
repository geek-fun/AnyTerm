import { chooseCommand, paletteTrigger } from './palette';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const output = (page: Page, text: string) =>
  page.evaluate(value => window.anytermFixture.terminalOutput(value), text);
const calls = (page: Page, key: string) =>
  page.evaluate(
    name => window.anytermFixture.arguments.filter(([k]) => k === name).map(([, args]) => args),
    key,
  );
const connect = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, {
    assistant: true,
    echoTerminalInput: true,
    backgroundJob: true,
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const prompt = '\x1b]633;P;Cwd=/work\x07\x1b]133;A\x07$ \x1b]133;B\x07';
test('command blocks are scoped to PTY output and only stage a redacted AI preview', async ({
  page,
}) => {
  await connect(page);
  await output(page, '\r\noutside the block\r\n' + prompt);
  await expect(page.locator('.xterm-rows')).toContainText('outside the block');
  await page.locator('.xterm-helper-textarea').pressSequentially('make test');
  await page.keyboard.press('Enter');
  await expect.poll(() => calls(page, 'remember_terminal_command')).toHaveLength(1);
  await output(page, '\r\n\x1b]133;C\x07failure token=hidden\r\n\x1b]133;D;2\x07' + prompt);
  await paletteTrigger(page).click();
  const activity = page.getByRole('option', { name: /^Session activity/ });
  await activity.hover();
  await page.mouse.down();
  await expect
    .poll(() => activity.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await expect(dialog).toContainText('make test');
  await expect(dialog).toContainText('Exit 2');
  await expect(dialog).not.toContainText('outside the block');
  await dialog.getByRole('button', { name: 'Review with AI…' }).click();
  const preview = page.locator('.assistant-excerpt-pre:visible');
  await expect(preview).toContainText('failure token=[redacted]');
  await expect(preview).not.toContainText('hidden');
  await expect(preview).not.toContainText('outside the block');
  await expect(calls(page, 'send_assistant_message')).resolves.toHaveLength(0);
});

test('host history completion inserts only the missing suffix and respects disabled integration', async ({
  page,
}) => {
  await connect(page);
  await output(page, '\r\n' + prompt);
  const input = page.locator('.xterm-helper-textarea');
  await expect(page.locator('.xterm-rows')).toContainText(/fixture\$\s*\$/);
  await input.pressSequentially('git status');
  await input.press('Enter');
  await expect.poll(() => calls(page, 'remember_terminal_command')).toHaveLength(1);
  await output(
    page,
    '\r\n\x1b]133;C\x07clean\r\n\x1b]133;D;0\x07' + prompt + '\x1b[40G[right]\x1b[3G',
  );
  await expect(page.locator('.xterm-rows')).toContainText('clean');
  await input.pressSequentially('git');
  await expect(page.locator('.history-completion')).toContainText('status');
  await expect(page.locator('.history-completion')).toHaveAccessibleName(
    /Insert suggestion.*status.*(Alt|⌥)/,
  );
  await input.press('Alt+ArrowRight');
  await expect
    .poll(async () => JSON.stringify((await calls(page, 'ssh_write')).at(-1)))
    .toContain(' status');
  await expect(page.locator('.history-completion')).toBeHidden();
  await chooseCommand(page, /^Session activity/);
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: 'Settings' }).click();
  await dialog.getByRole('combobox').selectOption('off');
  await dialog.getByRole('button', { name: 'Commands' }).click();
  await expect(dialog).toContainText('Shell integration is off');
  await page.keyboard.press('Escape');
  await expect(paletteTrigger(page)).toBeFocused();
});

test('tmux reconnect preserves identity and the restored split layout gets new PTYs', async ({
  page,
}) => {
  await connect(page);
  await expect.poll(() => calls(page, 'ssh_tmux_sessions')).toHaveLength(1);
  await chooseCommand(page, /^Session activity/);
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: /tmux/ }).click();
  await dialog.getByRole('button', { name: 'Attach', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(2);
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 1));
  await expect.poll(() => calls(page, 'ssh_connect'), { timeout: 7000 }).toHaveLength(3);
  const attempts = await calls(page, 'ssh_connect');
  expect(attempts[2]).toMatchObject({ args: { tmux: { id: 7, server: 123, created: 123456 } } });
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(4);
  const saved = await page.evaluate(() => localStorage.getItem('anyterm.workspaceLayout.v2'));
  expect(saved).not.toMatch(/ssh\.example\.test|build|broadcast|secret|command/);
  await page.goto('/');
  const restore = page.getByRole('button', { name: 'Restore and connect' });
  await expect(restore).toBeVisible();
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  await restore.click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(3);
  expect(await calls(page, 'ssh_connect')).toContainEqual(
    expect.objectContaining({
      args: expect.objectContaining({
        tmux: expect.objectContaining({ id: 7, server: 123, created: 123456 }),
      }),
    }),
  );
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(2);
});

const clickFile = async (page: Page) => {
  await output(page, '\r\n' + prompt + '\r\n./example.js:12:9\r\n');
  const screen = page.locator('.xterm-screen').first();
  await expect(screen.locator('.xterm-rows')).toContainText('example.js');
  const point = await screen.evaluate(el => {
    const rows = Array.from(el.querySelectorAll('.xterm-rows > div'));
    const row = rows.find(r => r.textContent?.includes('example.js'))!;
    const rect = row.getBoundingClientRect();
    return { x: rect.left + 45, y: rect.top + rect.height / 2 };
  });
  await page.mouse.move(point.x, point.y);
  await page.mouse.click(point.x, point.y);
};

test('SFTP follows the reporting pane and opens a clicked file in its editor', async ({ page }) => {
  await connect(page);
  await page.evaluate(installFileFixture);
  await clickFile(page);
  await expect(page.getByRole('dialog', { name: 'Remote file editor' })).toBeVisible();
  expect(await calls(page, 'sftp_list')).toContainEqual(expect.objectContaining({ path: '/work' }));
  expect(await calls(page, 'sftp_read_text')).toContainEqual(
    expect.objectContaining({ path: '/work/example.js' }),
  );
  await page
    .getByRole('dialog', { name: 'Remote file editor' })
    .getByRole('button', { name: 'Close' })
    .click();
  await output(page, '\x1b]7;file://example/tmp/new%20dir\x07');
  await expect
    .poll(() => calls(page, 'sftp_list'))
    .toContainEqual(expect.objectContaining({ path: '/tmp/new dir' }));
});

test('background task progress and cancellation stay usable in a compact workspace', async ({
  page,
}) => {
  await page.setViewportSize({ width: 760, height: 560 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await connect(page);
  await expect(page.locator('.activity-count')).toContainText('1 running job');
  await paletteTrigger(page).press('Enter');
  await expect(page.getByRole('option', { name: /^Session activity/ })).toHaveAccessibleName(
    /1 running job.*1 tmux session/,
  );
  await page.locator('#command-palette-query').fill('session activity');
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: /Agent jobs/ }).click();
  await expect(dialog).toContainText('Running tests');
  await page.evaluate(() => window.anytermFixture.defer('cancel_terminal_job'));
  await dialog.getByRole('button', { name: 'Cancel job' }).click();
  await expect(dialog.getByRole('button', { name: 'Stopping…' })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('cancel_terminal_job'));
  await expect(dialog).toContainText('No background jobs yet');
  expect(await calls(page, 'cancel_terminal_job')).toEqual([{ jobId: 'job1' }]);
});

test('Chinese shell settings, redrawn input, generic notifications and per-host discovery', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.addInitScript(() => {
    localStorage.setItem('lang', 'zhCN');
  });
  await page.setViewportSize({ width: 900, height: 600 });
  await page.goto('/');
  await page.getByRole('button', { name: /连接 Example host/ }).click();
  await expect.poll(() => calls(page, 'ssh_tmux_sessions')).toHaveLength(1);
  await chooseCommand(page, /^会话活动/);
  const dialog = page.getByRole('dialog', { name: '会话活动' });
  await dialog.getByRole('button', { name: '设置', exact: true }).click();
  await dialog.getByRole('checkbox', { name: /桌面通知/ }).check();
  expect(await calls(page, 'request_terminal_notifications')).toHaveLength(1);
  await dialog.getByRole('checkbox', { name: /自动发现 tmux/ }).uncheck();
  await dialog.getByRole('combobox').selectOption('bash');
  await page.keyboard.press('Escape');
  await output(page, '\r\n' + prompt + 'echo private-build-name\r\n\x1b]133;C\x07');
  await expect(page.locator('.xterm-rows')).toContainText('private-build-name');
  await page.clock.setFixedTime(new Date(Date.now() + 20000));
  await output(page, 'done\r\n\x1b]133;D;0\x07' + prompt);
  await expect
    .poll(() => calls(page, 'notify_terminal_completion'))
    .toEqual([{ title: '长命令已结束' }]);
  await chooseCommand(page, /^会话活动/);
  await dialog.getByRole('button', { name: '命令', exact: true }).click();
  await expect(dialog).toContainText('echo private-build-name');
  expect(await calls(page, 'remember_terminal_command')).toHaveLength(0);
  await page.goto('/');
  await page.getByRole('button', { name: '恢复并连接' }).click();
  await expect
    .poll(() => calls(page, 'ssh_connect'))
    .toContainEqual(
      expect.objectContaining({ args: expect.objectContaining({ integration: 'bash' }) }),
    );
  expect(await calls(page, 'ssh_tmux_sessions')).toHaveLength(0);
});

test('restore waits for startup shell discovery and retains its snapshot on failure', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.addInitScript(() => {
    localStorage.setItem(
      'anyterm.terminalLayout.v1',
      JSON.stringify({
        tabs: [{ tree: 'one', focusedId: 'one' }],
        panes: [{ id: 'one', shell: 'zsh' }],
        activeId: 'one',
      }),
    );
  });
  await page.goto('/');
  await expect(page.getByText('Previous workspace · 1 pane', { exact: true })).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('list_local_shells'));
  const launcher = paletteTrigger(page);
  await launcher.click();
  await expect(page.getByRole('option', { name: 'Refreshing shells…' })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(launcher).toBeFocused();
  const restore = page.getByRole('button', { name: 'Restore and connect' });
  const before = await restore.boundingBox();
  await restore.press('Enter');
  const busy = page.locator('button[data-pending="true"]');
  await expect(busy).toBeDisabled();
  expect(await busy.boundingBox()).toEqual(before);
  expect(await calls(page, 'local_open')).toHaveLength(0);
  expect(await calls(page, 'list_local_shells')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.settle('list_local_shells', 'Unavailable'));
  await expect(restore).toBeEnabled();
  await expect(page.getByText(/Could not discover local shells/).first()).toBeVisible();
  await restore.click();
  await expect
    .poll(() => calls(page, 'local_open'))
    .toEqual([expect.objectContaining({ args: expect.objectContaining({ shellId: 'zsh' }) })]);
});

test('leaving Files drops the path request while its initial listing is pending', async ({
  page,
}) => {
  await connect(page);
  await page.evaluate(installFileFixture);
  await page.evaluate(() => window.anytermFixture.defer('sftp_list'));
  await clickFile(page);
  await expect.poll(() => calls(page, 'sftp_list')).toHaveLength(1);
  await page.getByRole('button', { name: 'Example host', exact: true }).click();
  await page.evaluate(() => window.anytermFixture.settle('sftp_list'));
  await page.getByRole('button', { name: 'Files on Example host', exact: true }).click();
  await expect(page.getByRole('region', { name: 'Files on Example host' })).toContainText(
    'example.js',
  );
  await expect(page.getByRole('dialog', { name: 'Remote file editor' })).toHaveCount(0);
  expect(await calls(page, 'sftp_read_text')).toHaveLength(0);
});

test('a click to focus a split ignores file links and enabling broadcast clears suggestions', async ({
  page,
}) => {
  await connect(page);
  await page.evaluate(installFileFixture);
  await output(page, '\r\n' + prompt);
  const input = page.locator('.xterm-helper-textarea').first();
  await expect(page.locator('.xterm-rows')).toContainText(/fixture\$\s*\$/);
  await input.pressSequentially('git status');
  await input.press('Enter');
  await expect.poll(() => calls(page, 'remember_terminal_command')).toHaveLength(1);
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  const broadcast = page.getByRole('button', { name: 'Broadcast', exact: true });
  await expect(broadcast).toBeEnabled();
  await clickFile(page);
  await expect(input).toBeFocused();
  expect(await calls(page, 'sftp_attach')).toHaveLength(0);
  await output(page, '\r\n' + prompt);
  await expect(page.locator('.xterm-rows').first()).toContainText(/example.js:12:9\s*\$/);
  await input.pressSequentially('git');
  await expect(page.locator('.history-completion')).toBeVisible();
  await broadcast.click();
  await expect(page.locator('.history-completion')).toHaveCount(0);
});

test('notification denial rolls back opt-in and permits retry', async ({ page }) => {
  await connect(page);
  await chooseCommand(page, /^Session activity/);
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: 'Settings' }).click();
  const notifications = dialog.getByRole('checkbox', { name: /Desktop notifications/ });
  await page.evaluate(() => window.anytermFixture.defer('request_terminal_notifications'));
  await notifications.press('Space');
  await expect(notifications).toBeDisabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('request_terminal_notifications', 'Denied'),
  );
  await expect(notifications).not.toBeChecked();
  await expect(dialog.getByRole('alert')).toContainText('Check system permissions');
  await notifications.check();
  await expect(notifications).toBeEnabled();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await notifications.uncheck();
  expect(await calls(page, 'request_terminal_notifications')).toHaveLength(2);
});
