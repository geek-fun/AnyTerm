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
  const activity = page.locator('#session-activity');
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
  await output(page, '\r\n\x1b]133;C\x07clean\r\n\x1b]133;D;0\x07' + prompt);
  await expect(page.locator('.xterm-rows')).toContainText('clean');
  await input.pressSequentially('git');
  await expect(page.locator('.history-completion')).toContainText('status');
  await input.press('Alt+ArrowRight');
  await expect
    .poll(async () => JSON.stringify((await calls(page, 'ssh_write')).at(-1)))
    .toContain(' status');
  await expect(page.locator('.history-completion')).toBeHidden();
  await page.locator('#session-activity').click();
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: 'Settings' }).click();
  await dialog.getByRole('combobox').selectOption('off');
  await dialog.getByRole('button', { name: 'Commands' }).click();
  await expect(dialog).toContainText('Shell integration is off');
  await page.keyboard.press('Escape');
  await expect(page.locator('#session-activity')).toBeFocused();
});

test('tmux reconnect preserves identity and the restored split layout gets new PTYs', async ({
  page,
}) => {
  await connect(page);
  await expect.poll(() => calls(page, 'ssh_tmux_sessions')).toHaveLength(1);
  await page.locator('#session-activity').click();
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
  const saved = await page.evaluate(() => localStorage.getItem('anyterm.terminalLayout.v1'));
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

test('SFTP follows the reporting pane and opens a clicked file in its editor', async ({ page }) => {
  await connect(page);
  await page.evaluate(installFileFixture);
  await output(page, '\r\n' + prompt + '\r\n./example.js:12:9\r\n');
  const screen = page.locator('.xterm-screen');
  await expect(screen.locator('.xterm-rows')).toContainText('example.js');
  const point = await screen.evaluate(el => {
    const rows = Array.from(el.querySelectorAll('.xterm-rows > div'));
    const row = rows.find(r => r.textContent?.includes('example.js'))!;
    const rect = row.getBoundingClientRect();
    return { x: rect.left + 45, y: rect.top + rect.height / 2 };
  });
  await page.mouse.move(point.x, point.y);
  await page.mouse.click(point.x, point.y);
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
  await page.locator('#session-activity').press('Enter');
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
  await page.locator('#session-activity').click();
  const dialog = page.getByRole('dialog', { name: '会话活动' });
  await dialog.getByRole('button', { name: '设置', exact: true }).click();
  await dialog.getByRole('checkbox', { name: /桌面通知/ }).check();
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
  await page.locator('#session-activity').click();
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
