import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const calls = (page: Page, key: string) =>
  page.evaluate(
    name => window.anytermFixture.arguments.filter(([k]) => k === name).map(([, args]) => args),
    key,
  );
const connect = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
test('reconnect and Files use the edited SSH endpoint', async ({ page }) => {
  await connect(page);
  await page.evaluate(() => window.anytermFixture.emitSessionEvent('ssh-closed', 0));
  await expect(page.getByRole('button', { name: 'Reconnect', exact: true })).toBeVisible();
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.getByRole('button', { name: 'Open details for Example host' }).click();
  const edit = page.getByRole('dialog', { name: 'Edit host' });
  await edit.locator('#host-address').fill('new.example.test');
  await edit.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(edit).toBeHidden();
  await page.locator('#workspace-switcher').click();
  await page.locator('.picker-select').click();
  await page.getByRole('button', { name: 'Reconnect', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(2);
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await expect(page.locator('.session-target-endpoint')).toContainText('new.example.test');
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP', exact: true }).click();
  await expect(page.locator('.file-target-bar')).toContainText('new.example.test');
});
test('restored Files waits for SSH and attaches before listing', async ({ page }) => {
  await connect(page);
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP', exact: true }).click();
  await expect(page.locator('.file-target-bar')).toBeVisible();
  await expect.poll(() => calls(page, 'sftp_attach')).toHaveLength(1);
  await page.goto('/');
  await page.evaluate(installFileFixture);
  await page.evaluate(() => {
    window.anytermFixture.defer('ssh_connect');
    window.anytermFixture.defer('sftp_attach');
  });
  await page.getByRole('button', { name: 'Restore and connect' }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(1);
  const [ssh] = (await calls(page, 'ssh_connect')) as { args: { sessionId: string } }[];
  expect(await calls(page, 'sftp_attach')).toHaveLength(0);
  expect(await calls(page, 'sftp_list')).toHaveLength(0);
  await page.evaluate(() => window.anytermFixture.settle('ssh_connect'));
  await expect
    .poll(() => calls(page, 'sftp_attach'))
    .toMatchObject([{ sessionId: ssh.args.sessionId, tab: expect.any(String) }]);
  expect(await calls(page, 'sftp_list')).toHaveLength(0);
  await page.evaluate(() => window.anytermFixture.settle('sftp_attach', 'SFTP_SESSION_CLOSED'));
  const retry = page.getByRole('button', { name: 'Retry', exact: true });
  await expect(retry).toBeVisible();
  expect(await calls(page, 'sftp_list')).toHaveLength(0);
  await retry.press('Enter');
  await expect.poll(() => calls(page, 'sftp_list')).toHaveLength(1);
  const [first, second] = await calls(page, 'sftp_attach');
  expect(second).toEqual(first);
  expect(await calls(page, 'ssh_connect')).toHaveLength(1);
});

test('v2 preview resolves secondary SSH routes and desktop tunnels by connection ID', async ({
  page,
}) => {
  const connection = { protocol: 'ssh', username: 'ops', port: 22 };
  await page.addInitScript(installDesktopFixture, {
    importArchive: {
      version: 2,
      hosts: [
        {
          id: '1',
          name: 'Gateway',
          host: 'jump.example',
          port: 22,
          username: 'ops',
          authMethod: 'agent',
          connections: [
            { id: 'c1', ...connection },
            { id: 'c2', ...connection, port: 2222 },
          ],
        },
        {
          id: '2',
          name: 'Server',
          host: 'app.example',
          port: 22,
          username: 'ops',
          authMethod: 'agent',
          connections: [{ id: 'c3', ...connection, routeHops: ['c2'] }],
        },
        {
          id: '3',
          name: 'Studio',
          host: 'studio.example',
          port: 3389,
          username: 'ops',
          authMethod: 'password',
          connections: [
            {
              id: 'c4',
              protocol: 'rdp',
              username: 'ops',
              port: 3389,
              desktopTls: true,
              hostOverride: '127.0.0.1',
              desktopSshConnectionId: 'c2',
            },
          ],
        },
      ],
    },
  });
  await page.goto('/');
  await page.locator('#home-add-item').click();
  await page.getByRole('menuitem', { name: 'Import hosts' }).click();
  const dialog = page.getByRole('dialog', { name: 'Import hosts' });
  await dialog.getByRole('button', { name: 'Choose file…' }).click();
  const submit = dialog.getByRole('button', { name: 'Import hosts' });
  const gateway = dialog.getByRole('checkbox', { name: /Gateway/ });
  const server = dialog.getByRole('checkbox', { name: /Server/ });
  await server.check();
  await expect(submit).toBeDisabled();
  await gateway.check();
  await expect(submit).toBeEnabled();
  await dialog.getByRole('checkbox', { name: /Studio/ }).check();
  await server.uncheck();
  await gateway.uncheck();
  await expect(submit).toBeDisabled();
  await gateway.check();
  await expect(submit).toBeEnabled();
});

test('a detached RDP window accepts the initial size and view-only state during attachment', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { ultimate: true });
  await page.goto(
    '/index.html?session=example&mode=window&protocol=rdp&security=tls#/desktop-window',
  );
  await expect.poll(() => calls(page, 'desktop_attach_view')).toHaveLength(1);
  await page.getByRole('button', { name: /Diagnostics · Latency/ }).click();
  const toolbar = page.getByRole('dialog', { name: 'Diagnostics' });
  await expect(toolbar).toContainText('RDP');
  await expect(toolbar).toContainText(/1280\s*×\s*800/);
  await expect(page.getByTestId('desktop-view-only-badge')).toBeVisible();
  expect(await calls(page, 'desktop_input')).not.toContainEqual(
    expect.objectContaining({ events: [{ kind: 'ack' }] }),
  );
});
const openSavedDesktop = async (
  page: Page,
  secretId: string | null = null,
  repairIssue: string | null = null,
) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: true,
    initialHostRecords: [
      {
        id: 'host-rdp-only',
        name: 'Studio Display',
        address: 'studio.example',
        environment: null,
        group: null,
        tags: [],
        color: null,
        icon: null,
        favorite: false,
        managedDeviceId: null,
        revision: 1,
        updatedAt: 1,
        connections: [
          {
            id: 'conn-studio-rdp',
            hostId: 'host-rdp-only',
            label: '',
            protocol: 'rdp',
            hostOverride: null,
            effectiveHost: 'studio.example',
            port: 3389,
            username: secretId && !repairIssue ? '' : 'artist',
            secretId,
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: true,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
    ],
  });
  await page.goto('/');

  await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
  return page.locator('button[data-protocol="rdp"]');
};

test('conflicting desktop accounts require confirmation and can retain the previous username', async ({
  page,
}) => {
  await openSavedDesktop(page, 'key-1', 'credential_account');
  await page.getByRole('button', { name: 'Open details for Studio Display' }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  await expect(editor.getByText(/connection lists.*artist.*keychain lists.*example/)).toBeVisible();
  await editor.getByRole('button', { name: 'Ask when connecting' }).click();
  await expect(editor.getByLabel('Windows account')).toHaveValue('artist');
  const save = editor.getByRole('button', { name: 'Save', exact: true });
  await save.click();
  expect(await calls(page, 'save_host_record')).toHaveLength(0);
  await editor.locator('input[id^=repair-]').check();
  await save.click();
  await expect
    .poll(() => calls(page, 'save_host_record'))
    .toMatchObject([
      {
        host: { connections: [{ secretId: null, username: 'artist' }] },
        confirmedRepairs: ['conn-studio-rdp'],
      },
    ]);
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
});

for (const code of ['RDP_AUTH', 'RDP_INTERRUPTED', 'VNC_CONNECT', 'DESKTOP_NETWORK_PERMISSION']) {
  test('saved desktop has a usable retry target after ' + code, async ({ page }) => {
    await (await openSavedDesktop(page, 'key-1')).click();
    await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
    await page.evaluate(error => window.anytermFixture.settle('desktop_open', error), code);
    await expect(page.getByRole('alert')).toBeVisible();
    const retry =
      code === 'RDP_AUTH'
        ? page.getByRole('combobox', { name: 'Keychain', exact: true })
        : page.getByRole('button', { name: 'Connect', exact: true });
    await expect(retry).toBeFocused();
    if (code === 'RDP_INTERRUPTED')
      await expect(page.getByRole('alert')).toContainText('closed during setup');
    if (code === 'DESKTOP_NETWORK_PERMISSION')
      await expect(page.getByRole('alert')).toContainText('Local Network');
  });
}

test('a matching keychain still requires explicit selection for an unlinked desktop', async ({
  page,
}) => {
  await (await openSavedDesktop(page)).click();
  const key = page.getByRole('combobox', { name: 'Keychain', exact: true });
  await expect(key).toHaveCount(0);
  const connect = page.getByRole('button', { name: 'Connect', exact: true });
  await connect.click();
  await expect(page.getByRole('alert')).toContainText('Windows password');
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
  await page.getByRole('button', { name: 'Use keychain' }).click();
  await expect(connect).toBeDisabled();
  await key.click();
  await page.getByRole('option', { name: /Example keychain/ }).click();
  await expect(page.getByLabel('Windows account', { exact: true })).toHaveCount(0);
  await connect.click();
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { keychainId: 'key-1', username: 'example', password: '' } }]);
  expect(await calls(page, 'save_host_record')).toHaveLength(0);
  expect(await calls(page, 'save_desktop_profile')).toHaveLength(0);
  // The pending session now belongs to another account. Opening the saved host
  // must keep the original prompt and must not reuse the pending login.
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.locator('button[data-protocol="rdp"]').click();
  await expect(page.locator('.session-tab-close')).toHaveCount(2);
  await expect(page.locator('.setup:visible').getByLabel('Windows account')).toHaveValue('artist');
});

test('closing a desktop during setup allows a fresh launch', async ({ page }) => {
  const rdp = await openSavedDesktop(page);
  await rdp.click();
  const tab = page.locator('.session-tab-close');
  await expect(tab).toBeVisible();
  await tab.click();
  await expect(tab).toHaveCount(0);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await rdp.click();
  await expect(tab).toBeVisible();
});

test('a failed window move leaves the desktop usable and a failed return can be retried', async ({
  page,
}) => {
  await (await openSavedDesktop(page, 'key-1')).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  const canvas = page.locator('canvas[data-desktop-input]');
  const controls = page.getByRole('button', { name: 'Desktop controls' });
  const openMini = async () => {
    if (!(await page.locator('.desktop-menu').isVisible())) await controls.click();
    await page.getByRole('button', { name: 'Move to window' }).click();
    await page.getByRole('menuitem', { name: 'Mini window' }).click();
  };
  await page.evaluate(() => window.anytermFixture.defer('desktop_open_window'));
  await openMini();
  await expect.poll(() => calls(page, 'desktop_open_window')).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('desktop_open_window', 'DESKTOP_WINDOW_FAILED'),
  );
  await expect(page.getByRole('alert')).toContainText('Could not change');
  await expect(canvas).toBeVisible();
  await openMini();
  const back = page.getByRole('button', { name: 'Return to workspace' });
  await expect(back).toBeVisible();
  await expect(canvas).toBeHidden();
  await page.evaluate(() => window.anytermFixture.defer('desktop_return_to_workspace'));
  const before = await back.boundingBox();
  await back.press('Enter');
  await expect(back).toBeDisabled();
  await expect(back).toHaveAttribute('aria-busy', 'true');
  expect(await back.boundingBox()).toEqual(before);
  await page.evaluate(() =>
    window.anytermFixture.settle('desktop_return_to_workspace', 'DESKTOP_WINDOW_FAILED'),
  );
  await expect(back).toBeEnabled();
  await expect(page.getByRole('alert')).toContainText('Could not change');
  await back.click();
  await expect(canvas).toBeFocused();
  await expect(page.getByRole('alert')).toHaveCount(0);

  // Closing the native window does not invoke the placeholder's Return action.
  await openMini();
  await expect(back).toBeVisible();
  const [{ sessionId }] = (await calls(page, 'desktop_open_window')) as { sessionId: string }[];
  await page.evaluate(id => {
    window.anytermFixture.emitEvent('desktop-window-closed', {
      sessionId: id,
      windowLabel: `desktop-${id}-d2`,
    });
  }, sessionId);
  await expect(back).toBeVisible();
  await page.evaluate(id => {
    window.anytermFixture.emitEvent('desktop-window-closed', {
      sessionId: id,
      windowLabel: `desktop-${id}`,
    });
  }, sessionId);
  await expect(canvas).toBeFocused();
  expect(await calls(page, 'desktop_open')).toHaveLength(1);
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
});

test('disconnect reason survives a native command finishing before the channel and clears on retry', async ({
  page,
}) => {
  await (await openSavedDesktop(page, 'key-1')).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  await page.evaluate(() =>
    window.anytermFixture.settle('desktop_open', 'DESKTOP_TERMINATED:networkLoss'),
  );
  await expect(page.getByRole('alert')).toContainText('Network connection lost');
  await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(2);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32], 1));
  await expect(page.locator('canvas[data-desktop-input]')).toBeFocused();
  await page.evaluate(() =>
    window.anytermFixture.desktopPacket(
      [
        8,
        ...new TextEncoder().encode(
          JSON.stringify({ reason: 'localTakeover', retryable: false, detail: 'localTakeover' }),
        ),
      ],
      0,
    ),
  );
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  await expect(page.getByText('Network connection lost.')).toHaveCount(0);
});

test('a detached session recovers from a failed switch to mini mode without losing its display', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto(
    '/index.html?session=example&mode=window&protocol=vnc&security=tls#/desktop-window',
  );
  await expect.poll(() => calls(page, 'desktop_attach_view')).toHaveLength(1);
  await page.getByRole('button', { name: 'Desktop controls' }).click();
  const mini = page.getByRole('button', { name: 'Mini window' });
  await page.evaluate(() => window.anytermFixture.defer('desktop_update_window_mode'));
  await mini.press('Enter');
  await expect(mini).toBeDisabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('desktop_update_window_mode', 'DESKTOP_WINDOW_FAILED'),
  );
  await expect(mini).toBeEnabled();
  await expect(page.getByRole('alert')).toContainText('Could not change');
  await mini.click();
  await expect(page.getByRole('button', { name: 'Move to window' })).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Desktop controls' })).toBeFocused();
  expect(await calls(page, 'desktop_attach_view')).toHaveLength(1);
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
});

test('macOS Close Window returns a captured desktop to its tab without disconnecting', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { value: 'MacIntel' });
  });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto(
    '/index.html?session=example&mode=mini&protocol=vnc&security=tls#/desktop-window',
  );
  const canvas = page.locator('canvas[data-desktop-input]');
  await canvas.focus();
  await expect(canvas).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('desktop_return_to_workspace'));
  await page.keyboard.press('Meta+Shift+w');
  await page.keyboard.press('Meta+Shift+w');
  await expect.poll(() => calls(page, 'desktop_return_to_workspace')).toHaveLength(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('desktop_return_to_workspace', 'DESKTOP_WINDOW_FAILED'),
  );
  await expect(page.getByRole('alert')).toBeVisible();
  await canvas.press('Meta+Shift+w');
  await expect.poll(() => calls(page, 'desktop_return_to_workspace')).toHaveLength(2);
  await expect(page.getByRole('alert')).toHaveCount(0);
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
});
