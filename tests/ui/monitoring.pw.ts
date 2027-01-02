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
    await page.clock.install();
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
    await expect(page.locator('.terminal-dock')).toBeHidden();
    const terminalWidth = (await page.locator('.terminal-session').boundingBox())!.width;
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
    expect((await page.locator('.terminal-session').boundingBox())!.width).toBeGreaterThan(
      terminalWidth * 0.6,
    );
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

    await page
      .getByRole('button', { name: compact ? '隐藏监控' : 'Hide monitor', exact: true })
      .focus();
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

    await panel.getByRole('combobox').selectOption('5');
    const before = await monitorCalls(page);
    await page.getByRole('link', { name: compact ? '监控' : 'Monitoring', exact: true }).click();
    await page.clock.fastForward(5200);
    await expect.poll(async () => (await monitorCalls(page)).length).toBeGreaterThan(before.length);
    expect(await monitorCalls(page, 'ssh_monitor_stop')).toHaveLength(1);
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
  const start = page.getByRole('button', { name: 'Start monitoring', exact: true });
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
  expect(await monitorCalls(page, 'ssh_monitor_stop')).toHaveLength(0);
  const hiddenCount = (await monitorCalls(page)).length;
  await page.clock.fastForward(30_000);
  await expect
    .poll(async () => (await monitorCalls(page)).length)
    .toBeGreaterThanOrEqual(hiddenCount + 5);
  await page.evaluate(() => {
    Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'visible' });
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await expect(page.getByText('Live', { exact: true })).toHaveCount(5);
  await pause.click();
  await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(5);

  await healthy.getByRole('button', { name: 'Open terminal for Worker 4' }).click();
  await expect(page.locator('.session-tab[data-active=true]')).toContainText('Worker 4');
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
  await page.getByRole('button', { name: 'Start monitoring', exact: true }).click();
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

test('pick multiple hosts in Monitoring, keep the same runs across pages and pause independently', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { monitoringHosts: 2 });
  await page.goto('/');
  await page.clock.install();
  const monitor = page.getByRole('link', { name: 'Monitoring', exact: true });
  await monitor.click();
  const add = page.getByRole('button', { name: 'Add hosts' });
  await add.press('Enter');
  const picker = page.getByRole('dialog', { name: 'Add hosts' });
  const search = picker.getByRole('searchbox');
  await search.fill('monitor-2');
  await expect(picker.getByRole('checkbox')).toHaveCount(1);
  await picker.getByRole('checkbox').press('Space');
  await search.fill('Worker 1');
  await picker.getByRole('checkbox').check();
  await picker.getByRole('button', { name: 'Start monitoring (2)' }).click();
  await expect(page.getByText('Live', { exact: true })).toHaveCount(2);
  const selected = page.locator('#monitored-host');
  await expect(selected).toHaveText('Worker 2');
  await page.getByRole('row').filter({ hasText: 'Worker 1' }).getByText('Live').click();
  await expect(selected).toHaveText('Worker 1');
  await page.getByRole('combobox', { name: 'Chart metric' }).selectOption('txBytesPerSecond');
  await expect(page.getByRole('figure')).toContainText('3 KiB/s');
  const runs = await monitorCalls(page, 'ssh_monitor_start');
  expect(runs).toHaveLength(2);
  for (const name of ['Hosts', 'Agents', 'Settings']) {
    await page.getByRole('link', { name, exact: true }).click();
    const count = (await monitorCalls(page)).length;
    await page.clock.fastForward(10_100);
    await expect.poll(async () => (await monitorCalls(page)).length).toBe(count + 2);
  }
  await monitor.click();
  expect(await monitorCalls(page, 'ssh_monitor_start')).toEqual(runs);
  expect(await monitorCalls(page, 'ssh_monitor_stop')).toHaveLength(0);
  await expect(selected).toHaveText('Worker 1');
  await expect(page.locator('figure .chart-line').first()).toHaveAttribute('d', /L.*L.*L/);
  await page.getByRole('button', { name: 'Pause monitoring Worker 1' }).click();
  await expect(page.getByText('Paused', { exact: true })).toBeVisible();
  const count = (await monitorCalls(page)).length;
  await page.clock.fastForward(10_100);
  await expect
    .poll(async () => (await monitorCalls(page)).slice(count).map(call => call.target.connectionId))
    .toEqual(['monitor-2']);
  await page.getByRole('button', { name: 'Stop watching Worker 1' }).click();
  await expect(selected).toHaveText('Worker 2');
  await page.evaluate(() => window.anytermFixture.lockVault());
  await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(2);
  await page.clock.fastForward(60_000);
  expect(await monitorCalls(page)).toHaveLength(count + 1);
});

test('the host menu picks a specific account and never defaults to the first SSH connection', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 720 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {
    initialHostRecords: [
      {
        id: 'group',
        name: 'Server',
        address: 'worker.example.test',
        tags: [],
        favorite: false,
        revision: 1,
        updatedAt: 0,
        connections: ['dev', 'ops'].map(username => ({
          id: username,
          hostId: 'group',
          label: '',
          protocol: 'ssh',
          effectiveHost: 'worker.example.test',
          port: 22,
          username,
          authMethod: 'agent',
          routeHops: [],
          sshOptions: [],
          secretId: null,
          useSystemProxy: false,
          revision: 1,
          updatedAt: 0,
        })),
      },
    ],
  });
  await page.goto('/');
  await page.locator('#host-actions-group').click();
  await page.getByRole('menuitem', { name: '监控', exact: true }).click();
  const picker = page.getByRole('dialog');
  await expect(picker.getByRole('checkbox')).toHaveCount(2);
  expect(await monitorCalls(page)).toHaveLength(0);
  await picker.getByRole('checkbox', { name: /ops@/ }).check();
  await picker.getByRole('button', { name: /开始监控/ }).click();
  await expect(page.locator('.monitor-detail')).toContainText('ops@worker.example.test:22');
  await expect(page.locator('.fleet-status')).toContainText('实时');
  expect((await monitorCalls(page)).map(call => call.target.connectionId)).toEqual(['ops']);
  await expect(page.locator('.session-tabs')).toHaveCount(0);
  expect(
    await page.locator('.monitoring-page').evaluate(el => el.scrollWidth <= el.clientWidth + 1),
  ).toBe(true);
});

test('terminal and dashboard share a watched SSH sampling run without double polling', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.locator('.card-actions button').click();
  await page.getByRole('menuitem', { name: 'Monitor', exact: true }).click();
  await expect(page.locator('.fleet-status')).toContainText('Live');
  await expect(page.locator('#monitoring-run')).toHaveText('Pause');
  await expect(page.getByRole('button', { name: 'Pause monitoring Example host' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Open terminal for Example host' }).click();
  await page.locator('#terminal-monitor-toggle').click();
  await expect(page.locator('#terminal-monitor')).toContainText('Live');
  await page.locator('#terminal-monitor-toggle').click();
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  await expect(page.locator('.fleet-status')).toContainText('Live');
  expect(await monitorCalls(page, 'ssh_monitor_start')).toHaveLength(1);
  expect(await monitorCalls(page, 'ssh_monitor_stop')).toHaveLength(0);
});

for (const viaJump of [false, true]) {
  test(`an edited ${viaJump ? 'jump host' : 'SSH endpoint'} stops the run and discards previous samples`, async ({
    page,
  }) => {
    await page.addInitScript(installDesktopFixture, {
      initialHostRecords: ['Server', 'Gateway'].map(name => ({
        id: name,
        name,
        address: name.toLowerCase() + '.example.test',
        tags: [],
        favorite: false,
        revision: 1,
        updatedAt: 0,
        connections: [
          {
            id: 'ssh-' + name,
            hostId: name,
            label: '',
            protocol: 'ssh',
            effectiveHost: name.toLowerCase() + '.example.test',
            port: 22,
            username: 'ops',
            authMethod: 'agent',
            routeHops: viaJump && name === 'Server' ? ['ssh-Gateway'] : [],
            sshOptions: [],
            secretId: null,
            useSystemProxy: false,
            revision: 1,
            updatedAt: 0,
          },
        ],
      })),
    });
    await page.goto('/');
    await page.locator('#host-actions-Server').click();
    await page.getByRole('menuitem', { name: 'Monitor', exact: true }).click();
    await expect(page.locator('.fleet-status')).toContainText('Live');
    await page.getByRole('link', { name: 'Hosts', exact: true }).click();
    await page
      .getByRole('button', {
        name: viaJump ? 'Open details for Gateway' : 'Open details for Server',
      })
      .click();
    const dialog = page.getByRole('dialog', { name: 'Edit host' });
    await dialog.locator('#host-address').fill('changed.example.test');
    await dialog.getByRole('button', { name: 'Save', exact: true }).click();
    await expect(dialog).toBeHidden();
    await expect.poll(async () => (await monitorCalls(page, 'ssh_monitor_stop')).length).toBe(1);
    await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
    if (!viaJump)
      await expect(page.locator('.monitor-detail')).toContainText('changed.example.test');
    await expect(page.locator('.fleet-status')).toHaveText('Paused');
    await expect(page.locator('.fleet-table')).not.toContainText('30%');
    expect(await monitorCalls(page, 'ssh_monitor_start')).toHaveLength(1);
  });
}
