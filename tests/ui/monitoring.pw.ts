import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

type MonitorCall = { target: { connectionId: string; sessionId?: string; runId: string } };
const monitorCalls = (page: Page, command = 'ssh_sample_resources') =>
  page.evaluate(
    key =>
      window.anytermFixture.arguments
        .filter(([command]) => command === key)
        .map(([, args]) => args as MonitorCall),
    command,
  );

for (const compact of [false, true]) {
  test(`terminal monitoring cancels a pending probe across a fast reversal (${compact ? 'compact' : 'desktop'})`, async ({
    page,
  }) => {
    if (compact) {
      await page.setViewportSize({ width: 760, height: 630 });
      await page.emulateMedia({ reducedMotion: 'reduce' });
      await page.addInitScript(() => {
        localStorage.setItem('lang', 'zhCN');
        localStorage.setItem('theme-type', '1');
      });
    }
    await page.addInitScript(installDesktopFixture, { echoTerminalInput: true });
    await page.goto('/');
    await page
      .getByRole('button', { name: compact ? '连接 Example host' : 'Connect to Example host' })
      .click();
    const toggle = page.getByRole('button', { name: compact ? '监控' : 'Monitor', exact: true });
    await expect(toggle).toBeEnabled();
    if (compact) await expect(page.locator('html')).toHaveClass(/dark/);

    const terminal = page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea');
    await expect(terminal).toBeFocused();
    await page.evaluate(() => {
      window.anytermFixture.terminalOutput('\r\nmonitoring-fixture-marker\r\n');
      window.anytermFixture.defer('ssh_sample_resources');
    });
    const bounds = await toggle.boundingBox();
    await toggle.hover();
    await page.mouse.down();
    await expect
      .poll(() => toggle.evaluate(el => getComputedStyle(el, '::after').content))
      .toBe('""');
    await page.mouse.up();

    const panel = page.locator('#terminal-monitor');
    await expect(panel.getByRole('status')).toHaveText(compact ? '等待采样' : 'Waiting for sample');
    await expect(panel.getByRole('combobox')).toHaveValue('5');
    await expect(toggle).toHaveAttribute('aria-expanded', 'true');
    expect(await toggle.boundingBox()).toEqual(bounds);
    const duration = await page
      .locator('.terminal-workspace')
      .evaluate(el => getComputedStyle(el).transitionDuration);
    if (compact) expect(duration).toBe('0s');
    await expect
      .poll(() => monitorCalls(page))
      .toEqual([
        {
          target: {
            connectionId: 'host-1',
            sessionId: expect.any(String),
            runId: expect.any(String),
          },
          onAuth: expect.anything(),
        },
      ]);

    await panel.getByRole('button', { name: compact ? '关闭' : 'Close', exact: true }).focus();
    await page.keyboard.press('Enter');
    await expect(panel).toBeHidden();
    await expect(toggle).toBeFocused();
    await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(1);
    await toggle.press('Space');
    await expect(panel).toBeVisible();
    expect(await monitorCalls(page)).toHaveLength(1);
    await page.evaluate(() => window.anytermFixture.settle('ssh_sample_resources'));
    await expect(panel.getByRole('status')).toHaveText(compact ? '实时' : 'Live');
    await expect(panel.getByText('31%', { exact: true })).toBeVisible();
    await expect(panel.getByText('30%', { exact: true })).toHaveCount(0);
    await expect(panel.getByText('3 KiB/s')).toBeVisible();
    await panel.getByRole('combobox').selectOption('30');
    await expect(panel.getByRole('combobox')).toHaveValue('30');

    await terminal.focus();
    await page.keyboard.press('ControlOrMeta+Shift+F');
    await page
      .getByRole('textbox', { name: compact ? '在终端中查找' : 'Find in terminal' })
      .fill('monitoring-fixture-marker');
    await expect(page.getByRole('search').getByRole('status')).toHaveText(/1.*1/);

    await page.getByRole('link', { name: compact ? '监控' : 'Monitoring', exact: true }).click();
    await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(2);
    expect(
      await page.evaluate(() =>
        window.anytermFixture.calls.filter(command => command === 'ssh_connect'),
      ),
    ).toHaveLength(1);
  });
}

test('a persistent watchlist refreshes five hosts independently and opens the chosen terminal', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { monitoringHosts: 4 });
  await page.goto('/');
  for (const name of ['Example host', 'Worker 1', 'Worker 2', 'Worker 3', 'Worker 4']) {
    const actions = page.getByRole('button', { name: `Actions for host ${name}`, exact: true });
    await actions.click();
    await page.getByRole('menuitem', { name: 'Watch host' }).click();
    await expect(actions).toBeFocused();
  }

  await page.reload();
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  const rows = page.getByRole('table').getByRole('row');
  await expect(rows).toHaveCount(6);
  await expect(page.getByRole('combobox', { name: 'Refresh interval' })).toHaveValue('10');
  await expect.poll(() => monitorCalls(page)).toHaveLength(0);

  await page.clock.install();
  const start = page.getByRole('button', { name: 'Start monitoring' });
  const startBounds = await start.boundingBox();
  await start.click();
  const pause = page.getByRole('button', { name: 'Pause', exact: true });
  expect(await pause.boundingBox()).toEqual(startBounds);
  await expect(page.getByText('Live', { exact: true })).toHaveCount(5);
  expect((await monitorCalls(page)).map(call => call.target.sessionId)).toEqual(
    Array(5).fill(undefined),
  );
  expect(await page.evaluate(() => window.anytermFixture.calls.includes('ssh_connect'))).toBe(
    false,
  );

  const blocked = rows.filter({ hasText: 'Example host' });
  const healthy = rows.filter({ hasText: 'Worker 4' });
  const oldTime = await blocked.locator('time').textContent();
  const rowHeight = (await healthy.boundingBox())?.height;
  await page.evaluate(() => window.anytermFixture.defer('ssh_sample_resources:host-1'));
  await page.clock.fastForward(10_100);
  await expect(healthy.getByText('31%', { exact: true })).toBeVisible();
  await expect(blocked.getByText('30%', { exact: true })).toBeVisible();
  expect((await healthy.boundingBox())?.height).toBe(rowHeight);
  await page.evaluate(() =>
    window.anytermFixture.settle('ssh_sample_resources:host-1', 'MONITOR_TIMEOUT'),
  );
  await expect(blocked.getByText('Stale · retrying')).toBeVisible();
  await expect(blocked.locator('time')).toHaveText(oldTime!);
  await blocked.getByRole('button', { name: 'Retry monitoring Example host' }).click();
  await expect(blocked.getByText('31%', { exact: true })).toBeVisible();

  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(5);
  const hiddenCount = (await monitorCalls(page)).length;
  await page.clock.fastForward(30_000);
  expect(await monitorCalls(page)).toHaveLength(hiddenCount);
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'visible' });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect(page.getByText('Live', { exact: true })).toHaveCount(5);
  await pause.click();
  await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(10);

  await healthy.getByRole('button', { name: 'Open terminal for Worker 4' }).click();
  await expect(page.getByRole('heading', { name: 'Terminal', exact: true })).toBeVisible();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments
        .filter(([command]) => command === 'ssh_connect')
        .map(([, value]) => (value as { args: { connectionId: string } }).args.connectionId),
    ),
  ).toEqual(['monitor-4']);
});

test('a cancelled monitoring authentication prompts again only on explicit retry', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { sshAuthentication: 'passphrase' });
  await page.addInitScript(() => localStorage.setItem('monitoring-watched-hosts', '["host-1"]'));
  await page.goto('/');
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  await page.clock.install();
  await page.getByRole('button', { name: 'Start monitoring' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(page.getByText('Authentication required', { exact: true })).toBeVisible();
  await page.clock.fastForward(120_000);
  expect(await monitorCalls(page)).toHaveLength(1);
  await page.getByRole('button', { name: 'Retry monitoring Example host' }).click();
  const prompt = page.getByRole('dialog');
  await expect(prompt).toBeVisible();
  await prompt.locator('input[type=password]').fill('correct passphrase');
  await prompt.getByRole('button', { name: 'Continue', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Example host', exact: true })).toBeFocused();
  await expect(page.getByText('Live', { exact: true })).toBeVisible();
});
