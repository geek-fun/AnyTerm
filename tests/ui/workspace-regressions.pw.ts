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
  await page.getByRole('link', { name: 'Sessions', exact: true }).click();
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
const openSavedDesktop = async (page: Page, secretId: string | null = null) => {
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
            username: 'artist',
            secretId,
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: true,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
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

for (const code of ['RDP_AUTH', 'VNC_CONNECT', 'DESKTOP_NETWORK_PERMISSION']) {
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
    if (code === 'DESKTOP_NETWORK_PERMISSION')
      await expect(page.getByRole('alert')).toContainText('Local Network');
  });
}

test('a matching keychain still requires explicit selection for an unlinked desktop', async ({
  page,
}) => {
  await (await openSavedDesktop(page)).click();
  const key = page.getByRole('combobox', { name: 'Keychain', exact: true });
  await expect(key).toBeVisible();
  const connect = page.getByRole('button', { name: 'Connect', exact: true });
  await connect.click();
  await expect(page.getByRole('alert')).toContainText('Windows password');
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
  await key.selectOption({ index: 1 });
  await connect.click();
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { keychainId: 'key-1' } }]);
  expect(await calls(page, 'save_host_record')).toHaveLength(0);
  expect(await calls(page, 'save_desktop_profile')).toHaveLength(0);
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
