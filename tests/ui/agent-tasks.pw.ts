import { chooseCommand } from './palette';
import { test, expect, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const task = (id: string, phase: string, sessionId = 'ssh-lab') => ({
  id,
  taskId: id,
  phase,
  requestId: 'request-' + id,
  attemptId: null,
  callerId: 'owner-' + id,
  caller: 'Diagnostics ' + id,
  source: 'mcp',
  capability: 'anyterm__run_command',
  startedAt: Date.now(),
  events: [{ sequence: 1, phase, at: Date.now(), cause: 'operator' }],
  target: {
    hostId: 'example',
    connectionId: 'host-1',
    sessionId,
    environment: 'staging',
    label: 'ops@server.example:22',
    route: ['gateway.example:22'],
    revisions: [1, 3],
  },
});
const show = async (page: Page, entries: ReturnType<typeof task>[]) => {
  await page.evaluate(rows => window.anytermFixture.setTasks(rows), entries);
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: /^Activity/ }).click();
};
const controls = (page: Page) =>
  page.evaluate(() => window.anytermFixture.arguments.filter(([k]) => k === 'control_agent'));
test.beforeEach(async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
});

test('activity isolates requests, errors, filters and caller revocation', async ({ page }) => {
  await show(page, [task('A', 'unknown'), task('B', 'succeeded')]);
  const activity = page.getByRole('region', { name: 'Agent tasks' });
  const filter = activity.getByRole('searchbox');
  await filter.fill('Diagnostics B');
  await expect(activity.getByText('Diagnostics A', { exact: false })).toHaveCount(0);
  await filter.clear();
  await activity.getByRole('button', { name: /Needs attention/ }).click();
  await expect(activity.getByText('Diagnostics B', { exact: false })).toHaveCount(0);
  const row = activity.getByRole('button', { name: /Diagnostics A/ });
  await row.focus();
  await row.press('Enter');
  await expect(row).toBeFocused();
  await expect(activity).toContainText('Inspect the original target');
  await expect(activity).toContainText('gateway.example:22');
  await expect(activity).toContainText('original session is unavailable');
  const revoke = activity.getByRole('button', { name: 'Revoke caller' });
  await page.evaluate(() => window.anytermFixture.defer('control_agent'));
  const rect = await revoke.boundingBox();
  await revoke.focus();
  await expect(revoke).toBeFocused();
  await revoke.hover();
  await page.mouse.down();
  await expect.poll(() => revoke.evaluate(el => getComputedStyle(el, '::after').opacity)).toBe('1');
  await page.mouse.up();
  await expect(revoke).toBeDisabled();
  await expect(activity.getByRole('status')).toContainText('Updating');
  expect(await revoke.boundingBox()).toEqual(rect);
  await expect
    .poll(() => controls(page))
    .toEqual([['control_agent', { id: 'A', action: 'revoke' }]]);
  await page.evaluate(() => window.anytermFixture.settle('control_agent', 'offline'));
  await expect(activity.getByRole('alert')).toBeVisible();
  await revoke.press('Enter');
  await expect(activity.getByRole('button', { name: 'Allow caller again' })).toBeVisible();
  await activity.getByRole('button', { name: 'Revoke all access' }).click();
  await expect(activity).toContainText('Manual sessions remain available');
  await activity.getByRole('button', { name: 'Resume agent access' }).click();
  await expect(activity.getByRole('button', { name: 'Revoke all access' })).toBeEnabled();
});
test('a stale click cannot decide the next identical request', async ({ page }) => {
  await show(page, []);
  const request = {
    name: 'anyterm__run_command',
    client: 'Diagnostics',
    connectionId: 'host-1',
    hostLabel: 'server.example',
    sessionId: 'ssh-lab',
    command: 'pwd',
  };
  await page.evaluate(r => window.anytermFixture.setReview([r]), { ...request, id: 'A' });
  const approve = page.getByRole('button', { name: 'Approve once' });
  await approve.hover();
  await page.mouse.down();
  await page.evaluate(r => window.anytermFixture.setReview([r]), { ...request, id: 'B' });
  await expect(page.locator('[data-request="B"]')).toBeVisible();
  await page.mouse.up();
  expect(
    await page.evaluate(() => window.anytermFixture.calls.includes('resolve_mcp_request')),
  ).toBe(false);
  await approve.press('Enter');
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments.filter(([k]) => k === 'resolve_mcp_request'),
    ),
  ).toEqual([['resolve_mcp_request', { id: 'B', approvedSessionId: 'ssh-lab' }]]);
});
test('operator returns to the exact original pane without another connection', async ({ page }) => {
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('ssh_connect')))
    .toBe(true);
  const sessionId = await page.evaluate(
    () =>
      (
        window.anytermFixture.arguments.find(([k]) => k === 'ssh_connect')?.[1] as {
          args: { sessionId: string };
        }
      ).args.sessionId,
  );
  await show(page, [task('A', 'running', sessionId)]);
  await page.getByRole('button', { name: /Diagnostics A/ }).click();
  await page.getByRole('button', { name: 'Take over', exact: true }).press('Enter');
  await expect(page.locator('.terminal-page')).toBeVisible();
  expect(await controls(page)).toEqual([['control_agent', { id: 'A', action: 'takeOver' }]]);
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(x => ['ssh_connect', 'ssh_disconnect'].includes(x)),
    ),
  ).toEqual(['ssh_connect']);
});
test('a short diagnostic grant stays on its own approval', async ({ page }) => {
  await show(page, []);
  await page.evaluate(() =>
    window.anytermFixture.setReview([
      {
        name: 'anyterm__host_resources',
        id: 'check',
        client: 'Health',
        connectionId: 'host-1',
        hostLabel: 'staging',
        sessionId: 'one',
      },
    ]),
  );
  await page.getByRole('button', { name: 'Allow for 5 min' }).click();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments.filter(([k]) => k === 'resolve_mcp_request'),
    ),
  ).toEqual([
    ['resolve_mcp_request', { id: 'check', approvedSessionId: 'one', allowDiagnostics: true }],
  ]);
});

test('review distinguishes related operations and handles a missing event safely', async ({
  page,
}) => {
  const a = task('A', 'running');
  const poll = { ...task('poll', 'succeeded'), taskId: 'A' };
  await show(page, [a, poll, task('B', 'expired')]);
  const panel = page.getByRole('region', { name: 'Agent tasks' });
  await panel.getByRole('button', { name: /Diagnostics A/ }).press('Enter');
  await panel.getByRole('button', { name: /Related actions/ }).click();
  await expect(panel.getByText(/Diagnostics B/)).toHaveCount(0);
  await expect(panel.getByText(/Diagnostics poll/)).toBeVisible();
  await panel.getByRole('button', { name: 'All tasks' }).click();
  await expect(panel.getByText(/Diagnostics B/)).toBeVisible();
  a.events[0].sequence = 2;
  await page.evaluate(item => window.anytermFixture.setTasks([item]), a);
  await expect(panel.getByRole('alert')).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Take over', exact: true })).toHaveCount(0);
  await page.evaluate(item => window.anytermFixture.setTasks([item]), task('B', 'cancelled'));
  await panel.getByRole('button', { name: 'Retry' }).click();
  await expect(panel.getByText(/Diagnostics B/)).toBeVisible();
});
test('a reviewed file shows the redacted change with the original revision', async ({ page }) => {
  await show(page, []);
  await page.evaluate(() =>
    window.anytermFixture.setReview([
      {
        name: 'anyterm__sftp_write',
        client: 'Diagnostics',
        id: 'write',
        connectionId: 'host-1',
        hostLabel: 'server.example',
        sessionId: 'one',
        fileWrite: {
          path: '/settings',
          revision: 'r1',
          previous: 'token=[redacted]\nport=21\n',
          content: 'token=[redacted]\nport=22\n',
        },
      },
    ]),
  );
  const panel = page.getByRole('region', { name: 'Request review' });
  await expect(panel.locator('pre')).toHaveText('@@ -2,1 +2,1 @@\n- port=21\n+ port=22');
  await expect(panel).toContainText('Expected revision r1');
  await panel.getByRole('button', { name: 'Deny', exact: true }).press('Enter');
});
test('compact Chinese dark mode keeps the original task and controls reachable by keyboard', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 640, height: 720 });
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.evaluate(
    rows => window.anytermFixture.setTasks(rows),
    [task('A', 'waitingInput'), task('B', 'failed')],
  );
  await page.getByRole('link', { name: '智能体', exact: true }).click();
  await page.getByRole('button', { name: '智能体视图' }).click();
  await page.getByRole('menuitem', { name: /^活动/ }).click();
  const panel = page.getByRole('region', { name: '代理任务' });
  await panel.getByRole('button', { name: /待处理/ }).press('Enter');
  const row = panel.getByRole('button', { name: /Diagnostics A/ });
  await row.focus();
  await row.press('Space');
  await expect(row).toHaveAttribute('aria-expanded', 'true');
  await expect(panel).toContainText('等待输入');
  await expect(panel.getByRole('button', { name: '撤销此调用方授权' })).toBeEnabled();
  expect(await panel.evaluate(e => e.scrollWidth <= e.clientWidth + 1)).toBe(true);
});

test('the session activity view shows only this SSH session and Agents lists both', async ({
  page,
}) => {
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  const id = await page.evaluate(
    () =>
      (
        window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_connect')![1] as {
          args: { sessionId: string };
        }
      ).args.sessionId,
  );
  await page.evaluate(
    entries => window.anytermFixture.setTasks(entries),
    [task('A', 'running', id), task('B', 'succeeded', 'elsewhere')],
  );
  await chooseCommand(page, /^Session activity/);
  const dialog = page.getByRole('dialog', { name: 'Session activity' });
  await dialog.getByRole('button', { name: 'Agent jobs' }).click();
  await expect(dialog).toContainText('Diagnostics A');
  await expect(dialog).not.toContainText('Diagnostics B');
  await page.keyboard.press('Escape');
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: /^Activity/ }).click();
  const activity = page.getByRole('region', { name: 'Agent tasks' });
  await expect(activity).toContainText('Diagnostics A');
  await expect(activity).toContainText('Diagnostics B');
});
