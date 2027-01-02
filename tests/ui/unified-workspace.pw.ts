import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { chooseCommand } from './palette';
import { installFileFixture } from './sftp-fixture';

const calls = (page: Page, cmd: string) =>
  page.evaluate(
    name => window.anytermFixture.arguments.filter(([c]) => c === name).map(([, a]) => a),
    cmd,
  );

const desktopEvents = (page: Page) =>
  page.evaluate(() =>
    window.anytermFixture.arguments
      .filter(([c]) => c === 'desktop_input')
      .flatMap(([, a]) => (a as { events: { kind: string }[] }).events),
  );

const sendDesktopJson = (page: Page, kind: number, value: unknown) =>
  page.evaluate(
    ({ packetKind, payload }) => {
      const encoded = new TextEncoder().encode(JSON.stringify(payload));
      window.anytermFixture.desktopPacket([packetKind, ...encoded]);
    },
    { packetKind: kind, payload: value },
  );

test('end-to-end opening workflow: unified host, mixed desktop+SSH+Files, second SSH + VNC, and safe restore', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
    assistant: true,
    initialHostRecords: [
      {
        id: 'host-staging',
        name: 'API Staging',
        address: '10.0.0.10',
        environment: 'staging',
        group: null,
        tags: ['api'],
        color: null,
        icon: null,
        favorite: false,
        managedDeviceId: null,
        revision: 1,
        updatedAt: 1,
        connections: [
          {
            id: 'conn-staging-ssh',
            hostId: 'host-staging',
            label: 'ops',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: '10.0.0.10',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: ['conn-jump-stg'],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
      {
        id: 'host-prod',
        name: 'API Production',
        address: '10.0.0.10',
        environment: 'production',
        group: null,
        tags: ['api'],
        color: null,
        icon: null,
        favorite: false,
        managedDeviceId: null,
        revision: 1,
        updatedAt: 1,
        connections: [
          {
            id: 'conn-prod-ssh',
            hostId: 'host-prod',
            label: 'ops',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: '10.0.0.10',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: ['conn-jump-prod'],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
      {
        id: 'host-jump-stg',
        name: 'Staging Jump',
        address: 'jump-stg.example',
        environment: 'staging',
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
            id: 'conn-jump-stg',
            hostId: 'host-jump-stg',
            label: '',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'jump-stg.example',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
      {
        id: 'host-jump-prod',
        name: 'Prod Jump',
        address: 'jump-prod.example',
        environment: 'production',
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
            id: 'conn-jump-prod',
            hostId: 'host-jump-prod',
            label: '',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'jump-prod.example',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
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

  // Verify no implicit ~/.ssh/config read occurred on startup.
  expect(await calls(page, 'preview_host_import')).toHaveLength(0);

  // Step 1: Create Design workstation with SSH (ops:22) + RDP (keychain:3389) in the same form.
  await page.getByRole('button', { name: 'Add or transfer hosts' }).click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const editor = page.getByRole('dialog', { name: 'Add host' });
  await editor.getByLabel('Display name', { exact: true }).fill('Design workstation');
  await editor.getByLabel('Host address', { exact: true }).fill('ws-03.example');
  await editor.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: /SSH/ }).click();
  await editor.getByLabel('Username', { exact: true }).fill('ops');
  await editor.getByRole('tab', { name: 'Options' }).click();
  await editor.getByLabel('Connection name (optional)').fill('Ops');
  await editor.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: /RDP/ }).click();
  await editor.getByLabel('Windows account', { exact: true }).fill('designer');
  await editor.getByRole('button', { name: 'Use keychain' }).click();
  await expect(editor.getByLabel('Windows account')).toHaveCount(0);
  await editor.getByRole('combobox', { name: 'Keychain' }).click();
  await page.getByRole('option', { name: 'Example keychain' }).click();
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editor).toBeHidden();

  // Opening/saving host editor must never implicitly scan ~/.ssh/config.
  expect(await calls(page, 'preview_host_import')).toHaveLength(0);

  // Step 2: Single card in Hosts with SSH and RDP actions; clicking host name opens details without connecting.
  const row = page.locator('.host-card', { hasText: 'Design workstation' });
  await expect(row).toHaveCount(1);
  await expect(row.getByText('ws-03.example')).toBeVisible();
  await row.getByRole('button', { name: 'Open details for Design workstation' }).click();
  await expect(page.getByRole('dialog', { name: 'Edit host' })).toBeVisible();
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
  await page.keyboard.press('Escape');

  // Launch RDP directly from the card.
  await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
  await row.locator('button[data-protocol="rdp"]').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();

  await page.getByRole('button', { name: 'Desktop controls' }).click();
  // Open SSH alongside the still-connected RDP desktop via same-host menu shortcut!
  await page.getByRole('button', { name: 'SSH', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(1);
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);

  // Open Files alongside over the connected SSH session while desktop stays connected!
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Open Files alongside' }).click();
  await expect(page.getByText(/Actual file target:/)).toBeVisible();
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);

  const [ssh] = (await calls(page, 'ssh_connect')) as { args: { sessionId: string } }[];
  const filesAssistant = page.getByRole('button', { name: 'Toggle Assistant panel' });
  await filesAssistant.click();
  await expect(page.getByRole('combobox', { name: 'Assistant target' })).toHaveValue(
    ssh.args.sessionId,
  );
  await filesAssistant.click();

  // Step 3: Add second SSH account (diagnostics) + VNC without disturbing open sessions.
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await row.getByRole('button', { name: 'Open details for Design workstation' }).click();
  const editDialog = page.getByRole('dialog', { name: 'Edit host' });
  const addConnection = editDialog.getByRole('button', { name: 'Add connection' });
  await addConnection.click();
  await page.getByRole('menuitem', { name: /SSH/ }).click();
  await editDialog.getByLabel('Username', { exact: true }).fill('diagnostics');
  await editDialog.getByRole('tab', { name: 'Options' }).click();
  await editDialog.getByLabel('Connection name (optional)').fill('Diagnostics');
  await addConnection.click();
  await page.getByRole('menuitem', { name: /VNC/ }).click();
  await editDialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(editDialog).toBeHidden();

  // Only the connected SSH and RDP sessions count, even with an open Files pane.
  await expect(row.locator('.host-status')).toHaveText('2 connected');
  for (const protocol of ['rdp', 'ssh']) {
    await expect(row.locator(`button[data-protocol="${protocol}"]`)).toHaveAttribute(
      'data-session-status',
      'connected',
    );
  }
  await expect(row.locator('[data-protocol="vnc"]')).toHaveAttribute('data-session-status', 'idle');
  // The SSH picker distinguishes saved configurations from connected sessions.
  await expect(row.locator('button[data-protocol="ssh"]')).toContainText('SSH (2)');
  await expect(row.locator('button[data-protocol="rdp"]')).toBeVisible();
  await expect(row.locator('button[data-protocol="vnc"]')).toBeVisible();
  // Protocols keep the same distinct silhouettes in the editor, cards and tabs.
  const rdp = row.locator('[data-protocol="rdp"] .protocol-symbol');
  await expect(rdp.locator('svg[fill="currentColor"]')).toBeVisible();
  await expect(rdp.locator('.proto-dot')).toHaveCount(0);
  const statusColor = await row.locator('.host-status').evaluate(el => getComputedStyle(el).color);
  for (const protocol of ['ssh', 'rdp']) {
    const symbol = row.locator('[data-protocol="' + protocol + '"] .protocol-symbol svg');
    await expect(symbol).toBeVisible();
    await expect(symbol).toHaveCSS('color', statusColor);
  }
  await expect(row.locator('[data-protocol="vnc"] .lucide-screen-share')).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);

  await row.locator('button[data-protocol="ssh"]').click();
  await expect(page.getByText('2 saved')).toBeVisible();
  await expect(page.getByText('1 running')).toBeVisible();
  await page.keyboard.press('Escape');

  // Step 4: Compare staging vs production with identical endpoint text (10.0.0.10:22) and different routes.
  await expect(page.locator('.host-card', { hasText: 'API Staging' })).toContainText('Staging');
  await expect(page.locator('.host-card', { hasText: 'API Production' })).toContainText(
    'Production',
  );
  await page.getByRole('button', { name: 'Connect to API Staging' }).click();
  await expect(page.locator('.session-header')).toContainText('staging');
  await expect(page.locator('.session-header')).toContainText('Staging Jump');

  // Step 5: The desktop reclaims the assistant panel without changing the terminal preference.
  const assistantToggle = page.getByRole('button', { name: 'Toggle Assistant panel' });
  if ((await assistantToggle.getAttribute('aria-pressed')) !== 'true') {
    await assistantToggle.click();
  }
  const assistantTarget = page.getByRole('combobox', { name: 'Assistant target' });
  await expect(assistantTarget.locator('option:checked')).toContainText('Staging');

  // Switch back to the mixed Design workstation tab and focus RDP desktop pane.
  await page.locator('.session-tab-select').first().click();
  await page.locator('canvas[data-desktop-input]').click();
  await expect(assistantToggle).toBeVisible();
  await expect(page.locator('.terminal-dock:visible')).toHaveCount(0);
  await expect(page.locator('.terminal-pane[data-kind=rdp] .desktop-actions')).toBeVisible();
  await expect(page.locator('#app-main-bar-actions .desktop-actions')).toHaveCount(0);

  await assistantToggle.click();
  await expect(assistantTarget.locator('option:checked')).toHaveText('Select terminal');
  await assistantToggle.click();

  // Step 6: Layout snapshot v2 excludes secrets and sensitive payloads and restores deliberately.
  const layoutRaw = await page.evaluate(() => localStorage.getItem('anyterm.workspaceLayout.v2'));
  expect(layoutRaw).toBeTruthy();
  expect(layoutRaw).not.toMatch(/password|secret|clipboard|broadcast|microphone|folder/i);
  const parsed = JSON.parse(layoutRaw!);
  expect(parsed.version).toBe(2);
  expect(parsed.panes.length).toBeGreaterThanOrEqual(2);
});

test('regression 1: same endpoint with different routes, repair block, and tunneled desktop without direct fallback', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
    initialHostRecords: [
      {
        id: 'host-broken',
        name: 'Broken Route Server',
        address: 'app.internal',
        environment: 'production',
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
            id: 'conn-broken-ssh',
            hostId: 'host-broken',
            label: 'Broken jump',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'app.internal',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: 'MISSING_JUMP_HOP',
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
      {
        id: 'host-tunneled',
        name: 'Tunneled Workstation',
        address: 'workstation.internal',
        environment: 'staging',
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
            id: 'conn-tunnel-ssh',
            hostId: 'host-tunneled',
            label: 'Bastion',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'workstation.internal',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
          {
            id: 'conn-tunnel-rdp',
            hostId: 'host-tunneled',
            label: 'Loopback RDP',
            protocol: 'rdp',
            hostOverride: '127.0.0.1',
            effectiveHost: '127.0.0.1',
            port: 3389,
            username: 'designer',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: true,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: 'conn-tunnel-ssh',
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
    ],
  });
  await page.addInitScript(() =>
    localStorage.setItem('monitoring-watched-hosts', '["conn-broken-ssh"]'),
  );
  await page.goto('/');
  await page.getByRole('link', { name: 'Monitoring', exact: true }).click();
  await expect(page.locator('.fleet-status')).toHaveText('Needs repair');
  await expect(page.locator('#monitoring-run')).toBeDisabled();
  await expect(page.locator('.row-actions button').first()).toBeDisabled();
  await page.locator('.detail-error').getByRole('link', { name: 'Edit' }).click();
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
  await expect(page.locator('.fleet-status')).toHaveText('Needs repair');
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.locator('#host-actions-host-broken').click();
  await expect(page.getByRole('menuitem', { name: 'Monitor', exact: true })).toHaveAttribute(
    'aria-disabled',
    'true',
  );
  await page.keyboard.press('Escape');
  expect(await calls(page, 'ssh_monitor_start')).toHaveLength(0);

  // Broken route shows Needs repair and refuses direct fallback.
  const brokenRow = page.locator('.host-card', { hasText: 'Broken Route Server' });
  await expect(brokenRow.getByText('Needs repair')).toBeVisible();
  await brokenRow.locator('button[data-protocol="ssh"]').click();
  await expect(page.getByRole('dialog', { name: 'Edit host' })).toBeVisible();
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  const edit = page.getByRole('dialog', { name: 'Edit host' });
  const approval = edit.getByRole('checkbox', { name: /I reviewed this connection/ });
  await expect(approval).not.toBeChecked();
  await edit.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(edit).toBeHidden();
  await expect(brokenRow.getByText('Needs repair')).toBeVisible();
  await brokenRow.locator('button[data-protocol="ssh"]').click();
  await approval.check();
  await edit.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(edit).toBeHidden();
  await expect(brokenRow.getByText('Needs repair')).toBeHidden();
  expect(await calls(page, 'save_host_record')).toMatchObject([
    { confirmedRepairs: [] },
    { confirmedRepairs: ['conn-broken-ssh'] },
  ]);

  // Tunneled desktop with offline SSH prerequisite prompts user and NEVER falls back to direct.
  const tunnelRow = page.locator('.host-card', { hasText: 'Tunneled Workstation' });
  await tunnelRow.locator('button[data-protocol="rdp"]').click();
  const prompt = page.getByRole('dialog', { name: 'SSH tunnel session required' });
  await expect(prompt).toBeVisible();
  await expect(prompt).toContainText('Direct fallback is disabled');
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
  await prompt.getByRole('button', { name: 'Cancel' }).click();
  expect(await calls(page, 'desktop_open')).toHaveLength(0);

  await page.evaluate(() => {
    window.anytermFixture.defer('ssh_connect');
    window.anytermFixture.defer('desktop_open');
  });
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await chooseCommand(page, /^Open .*Tunneled Workstation.*RDP/i);
  await prompt.getByRole('button', { name: 'Connect SSH and open desktop' }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(1);
  const [ssh] = (await calls(page, 'ssh_connect')) as { args: { sessionId: string } }[];
  expect(ssh.args).toMatchObject({ connectionId: 'conn-tunnel-ssh' });
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
  await page.evaluate(() => window.anytermFixture.settle('ssh_connect'));
  await expect
    .poll(() => calls(page, 'desktop_open'))
    .toMatchObject([{ target: { sshSession: ssh.args.sessionId } }]);
});

test('regression 2: gateway shell hopping to another host warns in Files, pauses auto-follow, and confirms destination before writes', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await page.evaluate(installFileFixture);

  // Open Files alongside SSH.
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Open Files alongside' }).click();
  await expect(page.getByText(/Actual file target:/)).toBeVisible();

  // Shell emits OSC 7 reporting a different host (operator manually ssh'd into db-prod).
  await page.evaluate(() =>
    window.anytermFixture.terminalOutput('\x1b]7;file://db-prod.internal/var/lib/pg\x07', 0),
  );

  // Mismatch banner appears, auto-follow does NOT list /var/lib/pg, and Add connection button appears.
  await expect(page.getByText('Terminal context differs from Files target')).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Add connection for db-prod.internal' }),
  ).toBeVisible();

  // Attempting mkdir must open destination confirmation before proceeding.
  await page.getByRole('button', { name: 'New folder' }).click();
  const confirm = page.getByRole('dialog', { name: 'Terminal context differs from Files target' });
  await expect(confirm).toBeVisible();
  await confirm.getByRole('button', { name: 'Cancel' }).click();
  expect(await calls(page, 'sftp_change')).toHaveLength(0);
});

test('regression 3: view-only desktop beside terminal blocks all remote input, clipboard, and broadcast', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
    initialHostRecords: [
      {
        id: 'host-mixed',
        name: 'ViewOnly Workstation',
        address: 'ws-vo.example',
        environment: 'production',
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
            id: 'conn-vo-ssh',
            hostId: 'host-mixed',
            label: 'Ops',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'ws-vo.example',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
          {
            id: 'conn-vo-rdp',
            hostId: 'host-mixed',
            label: 'Console',
            protocol: 'rdp',
            hostOverride: null,
            effectiveHost: 'ws-vo.example',
            port: 3389,
            username: 'designer',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: true,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: true },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
        ],
      },
    ],
  });
  await page.goto('/');

  // Both connections share a credential on one logical host.
  await expect(page.getByRole('button', { name: /^Example keychain/ })).toContainText('1 host');

  // Open view-only RDP desktop, then open SSH alongside it.
  await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
  await page.locator('button[data-protocol="rdp"]').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  await page.evaluate(() => window.anytermFixture.desktopPacket([4, 1]));

  await expect(page.locator('.session-tab').getByTestId('desktop-view-only-badge')).toBeVisible();
  await page.getByRole('button', { name: 'Desktop controls' }).click();
  await expect(page.getByRole('button', { name: 'Share text' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Send Ctrl + Alt + Delete' })).toBeDisabled();

  // Open SSH alongside desktop.
  await page.getByRole('button', { name: 'SSH', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(1);

  // Broadcast toggle must NOT appear for 1 terminal + 1 desktop!
  await expect(page.getByRole('button', { name: /Broadcast/ })).toHaveCount(0);

  // Attempt typing and clicking on the view-only canvas -> zero key/pointer/clipboard events reach desktop_input.
  const canvas = page.locator('canvas[data-desktop-input]');
  await canvas.click();
  await page.keyboard.down('Shift');
  await page.keyboard.press('a');
  await page.keyboard.up('Shift');
  const sent = await desktopEvents(page);
  expect(sent.filter(e => ['key', 'pointer', 'clipboard'].includes(e.kind))).toHaveLength(0);

  // Typing in the terminal pane goes ONLY to ssh_write.
  const terminalInput = page.locator('.xterm-helper-textarea');
  await terminalInput.focus();
  await page.keyboard.type('ls');
  await expect.poll(() => calls(page, 'ssh_write')).not.toHaveLength(0);
  expect((await desktopEvents(page)).filter(e => e.kind === 'key')).toHaveLength(0);

  // Explicitly take control -> invokes desktop_set_view_only(false) and hides badge.
  await page.getByRole('button', { name: 'Take control' }).click();
  await expect
    .poll(() => calls(page, 'desktop_set_view_only'))
    .toEqual([{ id: expect.any(String), enabled: false }]);
  await expect(page.getByTestId('desktop-view-only-badge')).toHaveCount(0);
  await expect(canvas).toBeFocused();
  await sendDesktopJson(page, 9, { latencyMs: 7, bytesPerSec: 3000, fps: 8 });
  await canvas.click({ button: 'right' });
  await canvas.dblclick();
  await page.keyboard.press('Escape');
  await expect
    .poll(() => desktopEvents(page))
    .toEqual(
      expect.arrayContaining([
        expect.objectContaining({ kind: 'pointer', mask: 4 }),
        expect.objectContaining({ kind: 'key', down: true, keysym: 0xff1b }),
        expect.objectContaining({ kind: 'key', down: false, keysym: 0xff1b }),
      ]),
    );
  const clicks = (await desktopEvents(page))
    .filter(e => e.kind === 'pointer')
    .map(e => (e as { mask: number }).mask);
  expect(clicks.filter(mask => mask === 1)).toHaveLength(2);
  expect(clicks.at(-1)).toBe(0);
});

test('regression 4: local user takeover keeps local user in control across wait and layout restore', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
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
            secretId: 'key-1',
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
  await page.locator('button[data-protocol="rdp"]').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));

  await page.getByRole('button', { name: 'Desktop controls' }).click();
  // Desktop-only host offers Add SSH right from the desktop menu without interrupting the desktop!
  await expect(page.getByRole('button', { name: 'Add SSH' })).toBeVisible();
  await page.getByRole('button', { name: 'Add SSH' }).click();
  await expect(page.getByRole('dialog', { name: 'Edit host' })).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
  await page.keyboard.press('Escape');

  // Server sends structured localTakeover termination packet (8).
  await sendDesktopJson(page, 8, {
    reason: 'localTakeover',
    retryable: false,
    detail: 'localTakeover',
  });
  await expect(
    page.getByText('Ended because another user signed in locally. The local user keeps control.'),
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reconnect deliberately' })).toBeVisible();
  // Must NOT auto-reconnect!
  expect(await calls(page, 'desktop_open')).toHaveLength(1);

  // Reload and restore layout -> local user STILL keeps control (zero automatic desktop_open!).
  await page.reload();
  await page.getByRole('button', { name: 'Restore and connect' }).click();
  await expect(
    page.getByText('Ended because another user signed in locally. The local user keeps control.'),
  ).toBeVisible();
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
});

test('regression 5 & 6: uncertain transfer confirmation, desktop windows & diagnostics, MCP revocation, and compact zhCN dark reduced-motion', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    ultimate: false,
    initialHostRecords: [
      {
        id: 'host-diag',
        name: 'Lab Desktop',
        address: 'lab.example',
        environment: 'development',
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
            id: 'conn-lab-ssh',
            hostId: 'host-diag',
            label: 'Ops',
            protocol: 'ssh',
            hostOverride: null,
            effectiveHost: 'lab.example',
            port: 22,
            username: 'ops',
            secretId: 'key-1',
            authMethod: 'password',
            routeHops: [],
            useSystemProxy: false,
            sshOptions: [],
            desktopTls: false,
            desktopResolution: '1920x1080',
            desktopSshConnectionId: null,
            desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
            repairIssue: null,
            revision: 1,
            updatedAt: 1,
          },
          {
            id: 'conn-lab-rdp',
            hostId: 'host-diag',
            label: 'Desktop',
            protocol: 'rdp',
            hostOverride: null,
            effectiveHost: 'lab.example',
            port: 3389,
            username: 'ops',
            secretId: 'key-1',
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

  // Launch desktop and test diagnostics (Unavailable -> measured), Mini window, Separate display, Return to workspace, Recover windows.
  await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
  await page.locator('button[data-protocol="rdp"]').click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]));
  const screen = page.locator('canvas[data-desktop-input]');
  await expect(screen).toBeFocused();
  await expect(
    page.locator('.terminal-dock:visible, .desktop footer, .desktop .toolbar'),
  ).toHaveCount(0);
  // Navigation can still be animating. Measure all three rectangles in one layout pass.
  const { viewport, pane, bar } = await screen.evaluate(canvas => {
    const pane = canvas.closest('.terminal-pane')!;
    return {
      pane: pane.getBoundingClientRect().toJSON(),
      viewport: pane.querySelector('.desktop .viewport')!.getBoundingClientRect().toJSON(),
      bar: pane.querySelector('.desktop .desktop-actions')!.getBoundingClientRect().toJSON(),
    };
  });
  expect(bar.height).toBe(24);
  expect(viewport.height + bar.height).toBe(pane.height);
  expect(viewport.bottom).toBe(bar.top);
  expect(viewport.width).toBe(pane.width);
  expect(bar.width).toBe(pane.width);
  const diagnostics = page.getByRole('button', { name: /Diagnostics · Latency/ });
  await diagnostics.press('Enter');
  await expect(page.getByText(/Latency: Unavailable/)).toBeVisible();

  const acknowledgements = async () =>
    (await desktopEvents(page)).filter(event => event.kind === 'ack').length;
  const before = await acknowledgements();
  for (const latencyMs of [null, 14]) {
    await sendDesktopJson(page, 9, { latencyMs, bytesPerSec: 12288, fps: 24 });
  }
  await expect.poll(acknowledgements).toBe(before + 2);
  await expect(diagnostics).toHaveText('14 ms');
  await expect(page.getByText(/Latency: 14 ms/)).toBeVisible();
  await expect(page.getByText(/FPS: 24/)).toBeVisible();

  await sendDesktopJson(page, 5, [
    { id: 0, x: 0, y: 0, width: 640, height: 800 },
    { id: 1, x: 640, y: 0, width: 640, height: 800 },
  ]);
  await page.keyboard.press('Escape');
  await expect(diagnostics).toBeFocused();
  await page.getByRole('button', { name: 'Desktop controls' }).click();
  await page.getByRole('button', { name: 'Move to window' }).click();
  await expect(page.getByRole('menuitem', { name: 'Open display 2 in window' })).toBeVisible();
  await page.getByRole('menuitem', { name: 'Mini window' }).click();
  await expect
    .poll(() => calls(page, 'desktop_open_window'))
    .toEqual([expect.objectContaining({ mode: 'mini', displayId: null })]);
  await expect(page.getByRole('button', { name: 'Return to workspace' })).toBeVisible();
  await expect(screen).toBeHidden();
  await expect(diagnostics).toHaveCount(0);
  await page.getByRole('button', { name: 'Recover off-screen windows' }).click();
  await expect.poll(() => calls(page, 'desktop_recover_windows')).toHaveLength(1);
  await page.getByRole('button', { name: 'Return to workspace' }).click();
  await expect.poll(() => calls(page, 'desktop_return_to_workspace')).toHaveLength(1);
  await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);

  await page.getByRole('button', { name: 'Desktop controls' }).click();
  // Open SSH alongside, verify split separator keyboard resize, detach to separate tab, and MCP share revocation!
  await page.getByRole('button', { name: 'SSH', exact: true }).click();
  await expect.poll(() => calls(page, 'ssh_connect')).toHaveLength(1);
  const sep = page.getByRole('separator', { name: 'Resize split panes' });
  await expect(sep).toBeVisible();
  await sep.focus();
  await page.keyboard.press('ArrowRight');
  await expect(sep).toHaveAttribute('aria-valuenow', '55');

  // Share active SSH session over MCP, then revoke from the session header with the dock closed.
  const sshSessionId = await page.evaluate(() => {
    const connectCall = window.anytermFixture.arguments.find(([c]) => c === 'ssh_connect');
    return (connectCall?.[1] as { args: { sessionId: string } }).args.sessionId;
  });
  await page.evaluate(id => window.anytermFixture.setMcpShared([id]), sshSessionId);
  const revoke = page.getByRole('button', { name: 'Revoke sharing' });
  await page.evaluate(() => window.anytermFixture.defer('share_mcp_terminal'));
  await revoke.press('Enter');
  await expect(revoke).toBeDisabled();
  await page.keyboard.press('Enter');
  const request = { connectionId: 'conn-lab-ssh', sessionId: sshSessionId, shared: false };
  expect(await calls(page, 'share_mcp_terminal')).toEqual([request]);
  await page.evaluate(() => window.anytermFixture.settle('share_mcp_terminal', 'SAVE_FAILED'));
  await expect(revoke).toBeEnabled();
  await revoke.click();
  await expect(revoke).toBeHidden();
  expect(await calls(page, 'share_mcp_terminal')).toEqual([request, request]);

  // Verify compact dark Simplified Chinese + reduced motion.
  await page.setViewportSize({ width: 520, height: 640 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.goto('/');
  await expect(page.getByRole('heading', { name: '主机', exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: '会话', exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '新建会话' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: '命令面板' })).toBeVisible();
});
