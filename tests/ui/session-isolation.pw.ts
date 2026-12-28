import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const calls = (page: Page, name: string) =>
  page.evaluate(
    cmd =>
      window.anytermFixture.arguments
        .filter(([command]) => command === cmd)
        .map(([, args]) => args),
    name,
  );
const sshIds = async (page: Page) =>
  ((await calls(page, 'ssh_connect')) as { args: { sessionId: string } }[]).map(
    c => c.args.sessionId,
  );
const focused = (page: Page) =>
  page.locator('.terminal-pane[data-focused=true] .xterm-helper-textarea');
const tabs = (page: Page) => page.locator('.session-tab-select');
const close = (page: Page) => page.locator('.session-tab-close');
const defer = (page: Page, command: string) =>
  page.evaluate(cmd => window.anytermFixture.defer(cmd), command);
const settle = (page: Page, command: string, error?: string) =>
  page.evaluate(([cmd, err]) => window.anytermFixture.settle(cmd, err), [command, error] as const);
const start = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, { echoTerminalInput: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const newSsh = async (page: Page) => {
  const count = (await sshIds(page)).length;
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: /Example host/ }).click();
  await expect.poll(() => sshIds(page)).toHaveLength(count + 1);
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const split = async (page: Page, name = 'Split right') => {
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name, exact: true }).click();
};
const paneAction = async (page: Page, pane: number, name: string | RegExp) => {
  await page
    .getByRole('region', { name: 'Pane ' + pane, exact: true })
    .locator('.pane-header-actions button[aria-haspopup=menu]')
    .click();
  await page.getByRole('menuitem', { name }).click();
};
const dependent = 'ssh_session_dependents';

test('a close waiting on SSH must not disconnect a pane added to that tab in the meantime', async ({
  page,
}) => {
  await start(page);
  await defer(page, dependent);
  await close(page).click();
  await expect(close(page)).toBeDisabled();
  await split(page);
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  await settle(page, dependent);
  await expect(close(page)).toBeEnabled();
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(2);
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
});

test('a failed dependency check leaves the tab connected and permits a retry', async ({ page }) => {
  await start(page);
  await defer(page, dependent);
  await close(page).click();
  await settle(page, dependent, 'CHECK_FAILED');
  await expect(close(page)).toBeEnabled();
  await expect(page.getByText(/Could not check/)).toBeVisible();
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
  await close(page).click();
  await expect.poll(() => calls(page, 'ssh_disconnect')).toHaveLength(1);
});

test('closing a background tab keeps keyboard input in the active SSH pane', async ({ page }) => {
  await start(page);
  await newSsh(page);
  const [first, second] = await sshIds(page);
  await close(page).first().click();
  await expect(tabs(page)).toHaveCount(1);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('z');
  await expect
    .poll(() => calls(page, 'ssh_write'))
    .toContainEqual({ sessionId: second, data: 'z' });
  expect(await calls(page, 'ssh_disconnect')).toEqual([{ sessionId: first }]);
});

test('opening a hidden pane from Hosts restores the split and routes input to the requested instance', async ({
  page,
}) => {
  await start(page);
  await split(page);
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  const [first] = await sshIds(page);
  await paneAction(page, 2, 'Maximize pane');
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(1);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.getByRole('button', { name: 'Choose SSH connection for Example host' }).click();
  await page.getByRole('button', { name: /Open #1/ }).click();
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(2);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('a');
  await expect.poll(() => calls(page, 'ssh_write')).toContainEqual({ sessionId: first, data: 'a' });
  expect(await sshIds(page)).toHaveLength(2);
});

test('maximizing a pane disarms broadcast and never writes to hidden terminals', async ({
  page,
}) => {
  await start(page);
  await split(page);
  await page.getByRole('button', { name: 'Broadcast', exact: true }).click();
  const [, second] = await sshIds(page);
  await paneAction(page, 2, 'Maximize pane');
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(1);
  await focused(page).press('x');
  await expect
    .poll(() => calls(page, 'ssh_write'))
    .toContainEqual({ sessionId: second, data: 'x' });
  expect(await calls(page, 'ssh_write')).toEqual([{ sessionId: second, data: 'x' }]);
  await paneAction(page, 2, 'Restore split');
  await expect(page.locator('.broadcast-toggle')).toHaveAttribute('aria-pressed', 'false');
});

test('a late SFTP tab stays in the background and does not capture another terminal', async ({
  page,
}) => {
  await start(page);
  await page.evaluate(installFileFixture);
  await defer(page, 'sftp_attach');
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  await newSsh(page);
  const [first, second] = await sshIds(page);
  await expect(focused(page)).toBeFocused();
  await expect(page.getByRole('button', { name: 'Open SFTP' })).toBeEnabled();
  await settle(page, 'sftp_attach');
  await expect(tabs(page)).toHaveCount(3);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('b');
  await expect
    .poll(() => calls(page, 'ssh_write'))
    .toContainEqual({ sessionId: second, data: 'b' });
  expect(await calls(page, 'sftp_attach')).toEqual([{ tab: expect.any(String), sessionId: first }]);
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
});

test('an SSH exit followed by closing the failed tab only releases that transport once', async ({
  page,
}) => {
  await start(page);
  const [first] = await sshIds(page);
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
  await expect.poll(() => calls(page, 'ssh_disconnect')).toHaveLength(1);
  await close(page).click();
  await expect(page.locator('#home-add-item')).toBeFocused();
  expect(await calls(page, 'ssh_disconnect')).toEqual([{ sessionId: first }]);
});

test('swapping, moving, detaching and closing a split keep each PTY and keyboard target intact', async ({
  page,
}) => {
  await start(page);
  await newSsh(page);
  await split(page);
  await expect.poll(() => sshIds(page)).toHaveLength(3);
  const [first, second, third] = await sshIds(page);
  const input = await focused(page).elementHandle();
  await paneAction(page, 2, 'Swap panes');
  await expect(page.getByRole('region', { name: 'Pane 1', exact: true })).toHaveAttribute(
    'data-focused',
    'true',
  );
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('a');
  await paneAction(page, 1, /Move pane to tab.*Example host #1/);
  await expect(tabs(page)).toHaveCount(2);
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(2);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('b');
  await paneAction(page, 2, 'Return to separate tab');
  await expect(tabs(page)).toHaveCount(3);
  await expect(focused(page)).toBeFocused();
  expect(await input!.evaluate(el => el.isConnected && el === document.activeElement)).toBe(true);
  await page.keyboard.type('c');
  await expect
    .poll(() => calls(page, 'ssh_write'))
    .toEqual(['a', 'b', 'c'].map(data => ({ sessionId: third, data })));
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
  await close(page).last().click();
  await expect.poll(() => calls(page, 'ssh_disconnect')).toEqual([{ sessionId: third }]);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('d');
  await tabs(page).first().click();
  await page.keyboard.type('e');
  await expect
    .poll(() => calls(page, 'ssh_write'))
    .toEqual(
      expect.arrayContaining([
        { sessionId: first, data: 'e' },
        { sessionId: second, data: 'd' },
      ]),
    );
  expect(await sshIds(page)).toEqual([first, second, third]);
});

test('a cancelled connection that succeeds late cannot replace a newly opened SSH session', async ({
  page,
}) => {
  await start(page);
  await defer(page, 'ssh_connect');
  await split(page);
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  await page.getByRole('button', { name: 'Close pane 2' }).click();
  await newSsh(page);
  const ids = await sshIds(page);
  await settle(page, 'ssh_connect');
  await expect.poll(() => calls(page, 'ssh_disconnect')).toEqual([{ sessionId: ids[1] }]);
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('m');
  await expect.poll(() => calls(page, 'ssh_write')).toEqual([{ sessionId: ids[2], data: 'm' }]);
  await expect(tabs(page)).toHaveCount(2);
});

const machine = (id: string, tunnel = false) => ({
  id,
  name: id,
  address: id.toLowerCase() + '.example.test',
  tags: [],
  revision: 1,
  updatedAt: 0,
  connections: ['ssh', 'rdp'].map(protocol => ({
    id: id + '-' + protocol,
    hostId: id,
    label: '',
    protocol,
    port: protocol === 'ssh' ? 22 : 3389,
    username: 'ops',
    authMethod: 'password',
    secretId: 'key-1',
    effectiveHost: id.toLowerCase() + '.example.test',
    routeHops: [],
    sshOptions: [],
    desktopTls: true,
    desktopResolution: '1920x1080',
    desktopSshConnectionId: tunnel && protocol === 'rdp' ? id + '-ssh' : null,
    desktopPreferences: { rsa: 'off' },
    revision: 1,
    updatedAt: 0,
  })),
});
const launchHosts = async (page: Page, tunnel = false) => {
  await page.addInitScript(installDesktopFixture, {
    initialHostRecords: [machine('Studio', tunnel), machine('Lab')],
  });
  await page.goto('/');
};
const openDesktop = async (page: Page) => {
  await defer(page, 'desktop_open');
  await page.locator('#host-launch-Studio-rdp').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
};
test('a desktop split uses the SSH instance that requested its tunnel, even with duplicate logins', async ({
  page,
}) => {
  await launchHosts(page, true);
  await page.locator('#host-launch-Studio-ssh').click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await split(page);
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  const [first, second] = await sshIds(page);
  await defer(page, 'desktop_open');
  await split(page, 'Open Desktop alongside');
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { sshSession: second } }]);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  await page.getByRole('button', { name: 'Close pane 1', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_disconnect')).toEqual([{ sessionId: first }]);
  await page.getByRole('button', { name: 'Close pane 1', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Disconnect shared SSH transport?' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(1);
});

test('desktop monitoring and keyboard input stay on the intended session while cycling tabs', async ({
  page,
}) => {
  await launchHosts(page);
  await page.locator('#host-launch-Lab-ssh').click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.locator('#host-launch-Studio-ssh').click();
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  const [lab, studio] = await sshIds(page);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await openDesktop(page);
  await page.getByRole('button', { name: 'Desktop controls' }).click();
  await page.getByRole('button', { name: 'Monitoring', exact: true }).click();
  await expect
    .poll(() => calls(page, 'ssh_monitor_start'))
    .toMatchObject([{ target: { connectionId: 'Studio-ssh', sessionId: studio } }]);
  await tabs(page).first().click();
  await expect(focused(page)).toBeFocused();
  await expect(page.locator('#terminal-monitor')).toBeHidden();
  await page.locator('#terminal-monitor-toggle').click();
  await expect
    .poll(async () => (await calls(page, 'ssh_monitor_start')).at(-1))
    .toMatchObject({ target: { connectionId: 'Lab-ssh', sessionId: lab } });
  await page.keyboard.press('Control+Shift+Tab');
  await expect(tabs(page).last()).toBeFocused();
  await page.keyboard.press('Control+Tab');
  await expect(focused(page)).toBeFocused();
  await page.keyboard.press('Control+Shift+Tab');
  await expect(tabs(page).last()).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(page.locator('canvas[data-desktop-input]')).toBeFocused();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
});

test('a replacement SSH connection survives a pending close of its predecessor', async ({
  page,
}) => {
  await start(page);
  await defer(page, dependent);
  await close(page).click();
  await expect(close(page)).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
  await page.getByRole('button', { name: 'Reconnect', exact: true }).click();
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  const [previous, current] = await sshIds(page);
  await settle(page, dependent);
  await expect(close(page)).toBeEnabled();
  await expect(focused(page)).toBeFocused();
  await page.keyboard.type('r');
  await expect.poll(() => calls(page, 'ssh_write')).toEqual([{ sessionId: current, data: 'r' }]);
  expect(await calls(page, 'ssh_disconnect')).toEqual([{ sessionId: previous }]);
});

test('leaving a tab during a separator drag cancels resize of its hidden split', async ({
  page,
}) => {
  await start(page);
  await newSsh(page);
  await split(page);
  const sep = page.locator('.split-separator');
  await expect(sep).toHaveAttribute('aria-valuenow', '50');
  await expect(focused(page)).toBeFocused();
  await sep.hover();
  const rect = (await sep.boundingBox())!;
  const x = rect.x + rect.width / 2,
    y = rect.y + rect.height / 2;
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 42, y);
  await expect(sep).not.toHaveAttribute('aria-valuenow', '50');
  const current = await sep.getAttribute('aria-valuenow');
  await page.keyboard.press('Control+Tab');
  await expect(sep).toHaveCount(0);
  await page.mouse.move(x - 65, y);
  await page.mouse.up();
  await tabs(page).last().click();
  await expect(sep).toHaveAttribute('aria-valuenow', current!);
});

test('restore skips a desktop whose saved tunnel was removed and retains its SSH sibling', async ({
  page,
}) => {
  await launchHosts(page);
  await page.evaluate(() =>
    localStorage.setItem(
      'anyterm.workspaceLayout.v2',
      JSON.stringify({
        version: 2,
        activeId: 'd',
        tabs: [
          { tree: { direction: 'side', ratio: 0.5, first: 's', second: 'd' }, focusedId: 'd' },
        ],
        panes: [
          { id: 's', kind: 'ssh', connectionId: 'Studio-ssh' },
          { id: 'd', kind: 'rdp', connectionId: 'Studio-rdp', parentPaneId: 's' },
        ],
      }),
    ),
  );
  await page.reload();
  await defer(page, 'desktop_open');
  await page.getByRole('button', { name: 'Restore and connect' }).click();
  await expect(page.locator('.terminal-pane:visible')).toHaveCount(1);
  await expect(focused(page)).toBeFocused();
  await expect.poll(() => sshIds(page)).toHaveLength(1);
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
});

test('two pending splits of the same desktop keep separate tunnels, input and lifetime', async ({
  page,
}) => {
  await launchHosts(page, true);
  await page.locator('#host-launch-Studio-ssh').click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: /Studio.*ssh/i }).click();
  await expect.poll(() => sshIds(page)).toHaveLength(2);
  const [first, second] = await sshIds(page);
  await defer(page, 'desktop_open');
  await split(page, 'Open Desktop alongside');
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await tabs(page).first().click();
  await defer(page, 'desktop_open');
  await split(page, 'Open Desktop alongside');
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { sshSession: second } }, { target: { sshSession: first } }]);
  const [back, front] = (await calls(page, 'desktop_open')) as { id: string }[];
  expect(back.id).not.toBe(front.id);
  const canvas = page.locator('canvas[data-desktop-input]:visible');
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32], 1));
  await expect(canvas).toBeFocused();
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32], 0));
  await expect(canvas).toBeFocused();
  await page.keyboard.down('Shift');
  await tabs(page).last().click();
  await page.keyboard.up('Shift');
  await expect(canvas).toBeFocused();
  await page.keyboard.press('Escape');
  const keys = async () =>
    (
      (await calls(page, 'desktop_input')) as {
        id: string;
        events: { kind: string; down?: boolean }[];
      }[]
    ).flatMap(({ id, events }) => events.filter(e => e.kind === 'key').map(e => [id, e.down]));
  await expect.poll(keys).toEqual([
    [front.id, true],
    [front.id, false],
    [back.id, true],
    [back.id, false],
  ]);
  await page.getByRole('button', { name: 'Close pane 2' }).click();
  await expect.poll(() => calls(page, 'desktop_close')).toEqual([{ id: back.id }]);
  await tabs(page).first().click();
  await expect(canvas).toBeFocused();
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
});

test('a quick desktop follows the selected SSH route instead of the tab it was launched from', async ({
  page,
}) => {
  await start(page);
  await newSsh(page);
  const [selected, origin] = await sshIds(page);
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: 'Remote desktop', exact: true }).click();
  const setup = page.locator('.setup:visible');
  await setup.getByRole('combobox').first().selectOption(selected);
  await setup.getByRole('combobox').last().selectOption({ label: 'Example keychain' });
  await defer(page, 'desktop_open');
  await setup.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { sshSession: selected } }]);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  const canvas = page.locator('canvas[data-desktop-input]');
  await expect(canvas).toBeFocused();
  await page.getByRole('button', { name: 'Close Example host #2', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_disconnect')).toEqual([{ sessionId: origin }]);
  await expect(canvas).toBeFocused();
  await close(page).first().click();
  const dialog = page.getByRole('dialog', { name: 'Disconnect shared SSH transport?' });
  await expect(dialog).toBeVisible();
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
  expect(await calls(page, 'ssh_disconnect')).toHaveLength(1);
});

test.describe('phone workspace', () => {
  test.use({
    hasTouch: true,
    isMobile: true,
    userAgent: 'Mozilla/5.0 (Linux; Android 15)',
    viewport: { width: 360, height: 780 },
  });
  test('closing the first of two same-name logins from the sheet preserves the other draft', async ({
    page,
  }) => {
    await start(page);
    const draft = page.getByRole('textbox', { name: 'Command draft' });
    await draft.fill('echo first');
    await page.locator('#new-session').tap();
    await page.getByRole('menuitem', { name: /Example host/ }).tap();
    await expect.poll(() => sshIds(page)).toHaveLength(2);
    const [first] = await sshIds(page);
    await draft.fill('echo second');
    await defer(page, dependent);
    await page.locator('#workspace-switcher').tap();
    const sheet = page.locator('.tab-picker[data-mobile-surface="sheet"]');
    await sheet.getByRole('button', { name: 'Close Example host #1', exact: true }).tap();
    await expect(sheet).toBeHidden();
    await expect.poll(() => calls(page, dependent)).toEqual([{ sessionId: first }]);
    await draft.fill('echo still editing');
    await settle(page, dependent);
    await expect.poll(() => calls(page, 'ssh_disconnect')).toEqual([{ sessionId: first }]);
    await expect(page.locator('#workspace-switcher')).toHaveAccessibleName('Open tabs (1)');
    await expect(draft).toHaveValue('echo still editing');
    expect(await calls(page, 'ssh_write')).toHaveLength(0);
  });
});

test('restoring a mixed workspace enforces the terminal limit and ignores unreferenced panes', async ({
  page,
}) => {
  await launchHosts(page);
  await page.evaluate(() => {
    const panes = Array.from({ length: 12 }, (_, i) => ({
      id: 'ssh-' + i,
      kind: 'ssh',
      connectionId: 'Studio-ssh',
    }));
    localStorage.setItem(
      'anyterm.workspaceLayout.v2',
      JSON.stringify({
        version: 2,
        activeId: 'ssh-1',
        panes,
        tabs: panes.slice(1).map(p => ({ tree: p.id, focusedId: p.id })),
      }),
    );
  });
  await page.reload();
  await page.getByRole('button', { name: 'Restore and connect' }).click();
  await expect.poll(() => sshIds(page)).toHaveLength(10);
  await expect(page.locator('.terminal-pane')).toHaveCount(10);
});

test('closing a pending desktop before native registration releases the late session', async ({
  page,
}) => {
  await launchHosts(page);
  await defer(page, 'desktop_open');
  await page.locator('#host-launch-Studio-rdp').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await close(page).click();
  await expect.poll(() => calls(page, 'desktop_close')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([11, 0, 0, 0, 0]));
  await expect.poll(() => calls(page, 'desktop_close')).toHaveLength(2);
});
