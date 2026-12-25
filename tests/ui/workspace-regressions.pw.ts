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
  const toolbar = page.locator('.toolbar');
  await expect(toolbar).toContainText('RDP');
  await expect(toolbar).toContainText(/1280\s*×\s*800/);
  await expect(page.getByTestId('desktop-view-only-badge')).toBeVisible();
});
test('closing a desktop during setup allows a fresh launch', async ({ page }) => {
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
            secretId: null,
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

  const rdp = page.locator('button[data-protocol="rdp"]');
  await rdp.click();
  const tab = page.locator('.session-tab-close');
  await expect(tab).toBeVisible();
  await tab.click();
  await expect(tab).toHaveCount(0);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await rdp.click();
  await expect(tab).toBeVisible();
});
