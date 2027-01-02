import { chooseCommand, paletteTrigger } from './palette';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const argsFor = (page: Page, name: string) =>
  page.evaluate(
    command =>
      window.anytermFixture.arguments.filter(([key]) => key === command).map(([, args]) => args),
    name,
  );
const shortcut = (key: string) => `ControlOrMeta+Shift+${key}`;
const focusedTerminal = (page: Page) =>
  page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea');

test('refreshes shell discovery and launches a newly installed WSL distribution', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const launcher = paletteTrigger(page);
  await expect(launcher).toHaveAccessibleName('Command palette');
  await launcher.focus();
  await launcher.press('Enter');
  await expect(page.getByRole('option', { name: 'Open zsh', exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(launcher).toBeFocused();

  await page.evaluate(() => window.anytermFixture.defer('list_local_shells'));
  await launcher.hover();
  await page.mouse.down();
  await expect
    .poll(() => launcher.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  const refresh = page.getByRole('option', { name: 'Refreshing shells…' });
  await expect(refresh).toHaveAttribute('aria-busy', 'true');
  await page
    .getByRole('dialog', { name: 'Command palette' })
    .evaluate(menu => Promise.all(menu.getAnimations().map(animation => animation.finished)));
  const bounds = await refresh.boundingBox();
  await expect(refresh).toBeDisabled();
  await refresh.dispatchEvent('click');
  await expect(page.locator('#command-palette-query')).toBeFocused();
  expect(await refresh.boundingBox()).toEqual(bounds);
  expect(await argsFor(page, 'list_local_shells')).toHaveLength(2);
  await page.evaluate(() => window.anytermFixture.settle('list_local_shells', 'Unavailable'));
  await expect(page.getByRole('dialog', { name: 'Command palette' }).getByRole('alert')).toHaveText(
    /Could not discover/,
  );
  const distro =
    'Work Debian Development Distribution With A Long Name for Testing Terminal Options in the Palette';
  await page.evaluate(
    name => window.anytermFixture.setLocalShells([{ id: `wsl:${name}`, name, wsl: true }]),
    distro,
  );
  const retry = page.getByRole('option', { name: 'Refresh shells' });
  await expect(page.locator('#command-palette-query')).toBeFocused();
  await retry.click();
  await expect(
    page.getByRole('dialog', { name: 'Command palette' }).getByRole('alert'),
  ).toBeHidden();
  const name = `Open WSL · ${distro}`;
  const menu = page.getByRole('dialog', { name: 'Command palette' });
  const shell = menu.getByRole('option', { name, exact: true });
  const label = shell.getByText(name, { exact: true });
  await expect(label).toHaveAttribute('title', name);
  await expect(label).toHaveCSS('text-overflow', 'ellipsis');
  expect(await label.evaluate(el => el.scrollWidth > el.clientWidth)).toBe(true);
  expect(await menu.evaluate(el => el.scrollWidth)).toBe(await menu.evaluate(el => el.clientWidth));
  await shell.click();
  await expect(page.getByRole('status')).toHaveText('Running');
  await expect(focusedTerminal(page)).toBeFocused();
  expect(await argsFor(page, 'local_open')).toEqual([
    expect.objectContaining({
      args: {
        sessionId: expect.any(String),
        shellId: `wsl:${distro}`,
        cols: expect.any(Number),
        rows: expect.any(Number),
      },
    }),
  ]);
});

test('can open and refresh the shell list in a standalone browser preview', async ({ page }) => {
  await page.goto('/');
  const launcher = paletteTrigger(page);
  await launcher.click();
  const menu = page.getByRole('dialog', { name: 'Command palette' });
  await menu.getByRole('option', { name: 'Refresh shells', exact: true }).click();
  await expect(menu.getByRole('alert')).toBeHidden();
  await page.keyboard.press('Escape');
  await expect(launcher).toBeFocused();
});

test('keeps local shell options disabled at the session limit', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  for (let count = 0; count < 10; count++) {
    await chooseCommand(page, 'Open local terminal');
  }
  await paletteTrigger(page).click();
  await expect(page.getByRole('option', { name: 'Open local terminal' })).toBeDisabled();
  await expect(page.getByRole('option', { name: 'Open zsh' })).toBeDisabled();
  await expect(page.getByRole('option', { name: /Quick connect/ })).toBeDisabled();
  await page.keyboard.press('Escape');
  await page.keyboard.press(process.platform === 'darwin' ? 'Meta+T' : 'Control+Shift+T');
  await expect(page.getByText('Close a session before opening another.')).toBeVisible();
  await expect.poll(() => argsFor(page, 'local_open')).toHaveLength(10);
});

test('pauses SSH monitoring when switching to a local shell and resumes on return', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  const monitor = page.getByRole('button', { name: 'Monitor', exact: true });
  await monitor.click();
  const panel = page.locator('#terminal-monitor');
  await expect(panel.getByRole('status')).toHaveText('Live');

  await chooseCommand(page, 'Open local terminal');
  await expect(focusedTerminal(page)).toBeFocused();
  await expect(monitor).toBeHidden();
  await expect(panel).toBeHidden();
  await expect.poll(() => argsFor(page, 'ssh_monitor_stop')).toHaveLength(1);

  await page
    .getByRole('group', { name: 'Active sessions' })
    .getByRole('button', { name: 'Example host', exact: true })
    .click();
  await expect(monitor).toHaveAttribute('aria-expanded', 'true');
  await expect(panel.getByRole('status')).toHaveText('Live');
});

test('answers a PTY cursor query that arrives while the local shell is starting', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { localCursorReport: true });
  await page.goto('/');
  await page.evaluate(() => window.anytermFixture.defer('local_open'));
  await chooseCommand(page, 'Open local terminal');
  await expect(page.getByRole('status')).toHaveText('Starting');
  expect(await argsFor(page, 'local_write')).toHaveLength(0);
  await page.evaluate(() => window.anytermFixture.settle('local_open'));
  await expect(page.getByRole('status')).toHaveText('Running');
  await expect
    .poll(() => argsFor(page, 'local_write'))
    .toEqual([{ sessionId: expect.any(String), data: '\x1b[1;1R' }]);
});

test('opens local tabs from the palette, shares terminal controls, and restarts an exited pane', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Command palette' })).toBeVisible();
  await page.keyboard.press(shortcut('P'));
  const query = page.getByRole('combobox');
  await query.fill('open local terminal');
  await query.press('Enter');
  await expect(page.getByRole('status')).toHaveText('Running');
  await expect(page.getByRole('button', { name: 'Monitor', exact: true })).toBeHidden();
  await expect(page.getByRole('button', { name: 'Port Forwarding', exact: false })).toBeHidden();
  await expect(page.getByRole('button', { name: 'Terminal file transfer' })).toBeHidden();

  await page.evaluate(() => window.anytermFixture.terminalOutput('\r\nlocal-marker\r\n'));
  await page.keyboard.press(shortcut('F'));
  const find = page.getByRole('textbox', { name: 'Find in terminal' });
  await find.fill('local-marker');
  await expect(page.getByRole('search').getByRole('status')).toHaveText('1 of 1');
  await find.press('Escape');
  await expect(focusedTerminal(page)).toBeFocused();

  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  await expect(page.getByRole('region', { name: 'Pane 2', exact: true })).toBeVisible();
  await expect(focusedTerminal(page)).toBeFocused();
  const opens = (await argsFor(page, 'local_open')) as {
    args: { sessionId: string; shellId: string };
  }[];
  expect(opens.map(({ args }) => args.shellId)).toEqual(['default', 'default']);
  await expect
    .poll(() => argsFor(page, 'local_resize'))
    .toContainEqual(expect.objectContaining({ sessionId: opens[1].args.sessionId }));
  await page.keyboard.press('Control+c');
  await page.keyboard.press('Control+d');
  await expect
    .poll(() => argsFor(page, 'local_write'))
    .toEqual([
      { sessionId: opens[1].args.sessionId, data: '\x03' },
      { sessionId: opens[1].args.sessionId, data: '\x04' },
    ]);
  await page.evaluate(() => window.anytermFixture.localExit(1));
  await expect(page.getByRole('status')).toHaveText('Exited');
  await page.getByRole('button', { name: 'Restart shell' }).click();
  await expect(page.getByRole('status')).toHaveText('Running');
  await expect.poll(() => argsFor(page, 'local_open')).toHaveLength(3);
  await page.getByRole('button', { name: 'Close Default shell' }).click();
  await expect.poll(() => argsFor(page, 'local_disconnect')).toHaveLength(3);
  expect(await argsFor(page, 'ssh_connect')).toHaveLength(0);
});

test('keeps command palette selection steady when shell discovery finishes', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Command palette' })).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('list_local_shells'));
  await page.keyboard.press(shortcut('P'));
  const query = page.getByRole('combobox');
  await query.press('ArrowDown');
  await query.press('ArrowDown');
  const selected = page.locator('[role="option"][aria-selected="true"]');
  const initialLabel = await selected.innerText();
  await page.evaluate(() => window.anytermFixture.settle('list_local_shells'));
  await expect(page.getByRole('option', { name: 'Open zsh' })).toBeVisible();
  await expect(selected).toHaveText(initialLabel, { useInnerText: true });
  await query.fill('open zsh');
  await expect(selected).toHaveText('Open zsh');
});

test('keeps the palette usable in a compact dark window with reduced motion', async ({ page }) => {
  await page.setViewportSize({ width: 580, height: 650 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  const launcher = page.getByRole('button', { name: '命令面板', exact: true });
  await expect(page.locator('html')).toHaveClass(/dark/);
  await launcher.focus();
  await launcher.press('Enter');
  const option = page.getByRole('option', { name: /^打开本地终端/ });
  await expect(option).toBeInViewport();
  await page.locator('#command-palette-query').fill('打开本地终端');
  await page.keyboard.press('Enter');
  await expect(page.getByRole('status')).toHaveText('运行中');
  await expect(focusedTerminal(page)).toBeFocused();
});
