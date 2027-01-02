import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const pixel = (page: Page) =>
  page
    .locator('canvas[data-desktop-input]')
    .evaluate((canvas: HTMLCanvasElement) => [
      ...canvas.getContext('2d')!.getImageData(0, 0, 1, 1).data,
    ]);

const launch = async (page: Page, family: '2in1' | 'phone' | 'tablet') => {
  // Linux is the fallback seen in ArkWeb. The host marker must win before first render.
  await page.addInitScript(device => (window.__ANYTERM_OHOS__ = device), family);
  await page.addInitScript(installDesktopFixture, {
    platform: 'linux',
    echoTerminalInput: true,
    sshAuthentication: 'hostKey',
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Connect to Example host' })).toBeVisible();
  await expect(page.locator('.linux-resize-handle, .window-controls')).toHaveCount(0);
};

test('HarmonyOS PC uses desktop input and protects a suspended SSH session', async ({ page }) => {
  await launch(page, '2in1');
  await expect(page.locator('html')).not.toHaveAttribute('data-mobile', 'true');
  await page.setViewportSize({ width: 760, height: 600 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  const connect = page.getByRole('button', { name: 'Connect to Example host' });
  await connect.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('dialog').locator('code')).toHaveText('SHA256:fixture-key');
  await page.getByRole('button', { name: 'Trust and save' }).click();
  const terminal = page.locator('.xterm-helper-textarea');
  await expect(terminal).toBeFocused();
  await page.evaluate(() => window.anytermFixture.emitEvent('ohos-background', null));
  await expect(page.locator('.xterm-screen')).toBeHidden();
  await page.evaluate(() => window.anytermFixture.emitEvent('ohos-foreground', null));
  await expect(terminal).toBeFocused();
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls.filter(name => name === 'ssh_connect')).toHaveLength(1);
  expect(calls).not.toContain('check_app_update');
});

for (const family of ['phone', 'tablet'] as const) {
  test(`HarmonyOS ${family} selects touch controls and the initial SSH input mode`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: family === 'phone' ? 390 : 1000, height: 800 });
    await launch(page, family);
    await expect(page.locator('html')).toHaveAttribute('data-mobile', 'true');
    await page.getByRole('button', { name: 'Connect to Example host' }).click();
    await page.getByRole('button', { name: 'Trust and save' }).click();
    await expect(page.getByText('Connected', { exact: true })).toBeVisible();
    if (family === 'phone') {
      await expect(page.getByRole('textbox', { name: 'Command draft' })).toBeVisible();
    } else {
      await expect(page.locator('.terminal-keys')).toBeVisible();
    }
    const backEnabled = () =>
      page.evaluate(
        () =>
          window.anytermFixture.arguments
            .filter(([name]) => name === 'set_ohos_back_enabled')
            .at(-1)?.[1],
      );
    await expect.poll(backEnabled).toEqual({ enabled: true });
    await page.evaluate(() => window.anytermFixture.emitEvent('ohos-back', null));
    await expect(page.getByRole('button', { name: 'Open Example host' })).toBeVisible();
    await expect.poll(backEnabled).toEqual({ enabled: false });
    expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('ssh_disconnect');
  });
}

test('HarmonyOS tablet keeps the host input focused when ArkWeb opens the keyboard', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 893 });
  await launch(page, 'tablet');
  await page.getByRole('button', { name: 'Add or transfer hosts' }).click();
  await page.getByRole('menuitem', { name: 'Add host' }).click();
  const dialog = page.getByRole('dialog', { name: 'Add host' });
  const address = dialog.getByLabel('Host address');
  await address.click();
  await page.setViewportSize({ width: 1440, height: 518 });
  await expect(address).toBeFocused();
  await page.keyboard.type('127.0.0.1');
  await expect(address).toHaveValue('127.0.0.1');
  await page.setViewportSize({ width: 1440, height: 893 });
  await expect(address).toHaveValue('127.0.0.1');
});

test('HarmonyOS About uses system links and keeps a failed launch retryable', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await launch(page, 'phone');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('link', { name: 'Account' })).toHaveCount(0);
  await page.getByRole('link', { name: 'About', exact: true }).press('Enter');
  await expect(page.getByRole('button', { name: 'Check now' })).toHaveCount(0);
  const privacy = page.getByRole('button', { name: 'Privacy Policy' });
  await page.evaluate(() => window.anytermFixture.defer('open_ohos_link'));
  await privacy.hover();
  const initial = await privacy.boundingBox();
  await page.mouse.down();
  await expect
    .poll(() => privacy.evaluate(el => getComputedStyle(el, '::after').opacity))
    .not.toBe('0');
  await page.mouse.up();
  await expect(privacy).toHaveAttribute('aria-busy', 'true');
  await expect(privacy).toBeDisabled();
  expect(await privacy.boundingBox()).toEqual(initial);
  await expect(privacy.locator('svg')).toHaveCSS('animation-name', 'none');
  await page.keyboard.press('Enter');
  await page.evaluate(() => window.anytermFixture.settle('open_ohos_link', 'unavailable'));
  await expect(page.getByRole('alert')).toHaveText('Could not open this link.');
  await expect(privacy).toBeFocused();
  await privacy.press('Enter');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await page.getByRole('link', { name: 'General' }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '关于' }).click();
  await expect(page.getByRole('button', { name: '隐私政策' })).toBeVisible();
  await page.getByRole('button', { name: '服务条款' }).click();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments.filter(([name]) => name === 'open_ohos_link'),
    ),
  ).toEqual([
    ['open_ohos_link', { target: 'privacy' }],
    ['open_ohos_link', { target: 'privacy' }],
    ['open_ohos_link', { target: 'terms' }],
  ]);
});

test('SSH fingerprint follows the edited endpoint and ignores a late read', async ({ page }) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  const clear = editor.getByRole('button', { name: 'Clear fingerprint' });
  await expect(clear).toBeVisible();
  const port = editor.locator('input[id^=conn-port-]');
  await page.evaluate(() => window.anytermFixture.defer('ssh_host_fingerprint'));
  await port.fill('2222');
  await expect(clear).toBeHidden();
  await port.fill('2223');
  await expect(clear).toBeVisible();
  await page.evaluate(() => window.anytermFixture.settle('ssh_host_fingerprint', 'stale read'));
  await clear.click();
  const confirm = page.getByRole('alertdialog');
  await expect(confirm).toContainText('ssh.example.test:2223');
  await confirm.getByRole('button', { name: 'Clear fingerprint' }).click();
  await expect(clear).toBeHidden();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments.filter(([cmd]) => cmd === 'unpin_ssh_host'),
    ),
  ).toEqual([['unpin_ssh_host', { host: 'ssh.example.test', port: 2223 }]]);
});

test('HarmonyOS quick SSH opens SFTP without persisting the host or bookmarks', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 893 });
  await launch(page, 'tablet');
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: /Quick connect/ }).click();
  const dialog = page.getByRole('dialog', { name: /Quick connect/ });
  await dialog.getByLabel('Host', { exact: true }).fill('test.example');
  await dialog.getByLabel('Username').fill('ops');
  await dialog.getByRole('button', { name: 'Connect', exact: true }).click();
  await page.getByRole('button', { name: 'Trust and save' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.evaluate(installFileFixture);
  const tools = page.getByRole('button', { name: 'Session tools' });
  await tools.click();
  await page.getByRole('menuitem', { name: 'Open SFTP' }).click();
  const files = page.getByRole('region', { name: 'Files on test.example' });
  await expect(files.getByRole('row', { name: /example\.js/ })).toBeVisible();
  const bookmarks = files.getByRole('button', { name: 'Bookmarks' });
  await bookmarks.click();
  await page.getByRole('menuitem', { name: 'Bookmark this folder' }).click();
  await bookmarks.click();
  await expect(page.getByRole('menuitem', { name: '/home/example' })).toBeVisible();
  const commands = await page.evaluate(() => window.anytermFixture.calls);
  expect(commands).toContain('sftp_attach');
  expect(commands).not.toContain('save_host_record');
  expect(commands).not.toContain('sftp_bookmarks');
  expect(commands).not.toContain('sftp_set_bookmark');
});

test('HarmonyOS SFTP only accepts native drop tickets over the active file pane', async ({
  page,
}) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await page.getByRole('button', { name: 'Trust and save' }).click();
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  const files = page.getByRole('region', { name: 'Files on Example host' });
  await expect(files.getByRole('row', { name: /example\.js/ })).toBeVisible();
  const point = await files.evaluate(node => {
    const rect = node.getBoundingClientRect();
    return { x: rect.x + 20, y: rect.y + 70 };
  });
  const drag = (data: object) =>
    page.evaluate(payload => window.anytermFixture.emitEvent('ohos-file-drag', payload), data);
  await drag({ x: 0, y: 0, action: 'drop', ticket: 'outside' });
  await drag({ ...point, action: 'drop', paths: ['/untrusted'] });
  await drag({ ...point, action: 'move' });
  await expect(files).toHaveAttribute('data-drop', 'true');
  await drag({ ...point, action: 'drop', ticket: 'native-ticket' });
  await expect(files).toHaveAttribute('data-drop', 'false');
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'transfer_upload')
          .map(([, args]) => args),
      ),
    )
    .toEqual([expect.objectContaining({ directory: '/home/example', dropped: ['native-ticket'] })]);
});

test('HarmonyOS paste requires an explicit user paste and stays bound to its terminal', async ({
  page,
}) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await page.getByRole('button', { name: 'Trust and save' }).click();
  const terminal = page.locator('.xterm-helper-textarea');
  await expect(terminal).toBeFocused();
  await page.keyboard.press('Control+Shift+v');
  const field = page.locator('#terminal-paste-input');
  await expect(field).toBeFocused();
  const paste = page.getByRole('button', { name: 'Paste', exact: true });
  await expect(paste).toBeDisabled();
  await field.fill('echo one\necho two');
  await page.keyboard.press('Escape');
  await expect(terminal).toBeFocused();
  await page.keyboard.press('Control+Shift+v');
  await expect(field).toHaveValue('');
  await field.fill('echo confirmed');
  await paste.click();
  await expect(page.locator('.xterm-rows')).toContainText('echo confirmed');
  await expect(page.locator('.xterm-rows')).not.toContainText('echo one');
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'read_terminal_clipboard',
  );
});

for (const [family, protocol, width] of [
  ['phone', 'VNC', 390],
  ['tablet', 'RDP', 768],
  ['tablet', 'VNC', 768],
  ['2in1', 'RDP', 1100],
] as const) {
  test(`HarmonyOS ${family} verifies ${protocol} and sends remote keyboard events`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: 720 });
    await launch(page, family);
    await page.getByRole('button', { name: 'New session', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Remote desktop', exact: true }).click();
    await page.getByRole('button', { name: protocol, exact: true }).click();
    await page.getByLabel('Host', { exact: true }).fill('desktop.test');
    if (protocol === 'RDP') {
      await page.getByLabel('Windows account').fill('demo');
      const resources = page.getByRole('button', { name: 'Displays, audio and folders' });
      await resources.click();
      await expect(page.getByRole('switch', { name: 'Share microphone' })).toBeEnabled();
      await expect(page.getByRole('switch', { name: 'Play remote audio here' })).toBeEnabled();
      await resources.click();
    }
    await page.getByLabel('Password', { exact: true }).fill('fixture');
    await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.locator('form button[type=submit]')).toBeDisabled();
    const pin = 'EF'.repeat(32);
    await page.evaluate(
      value => window.anytermFixture.settle('desktop_open', 'VNC_TRUST:' + value),
      pin,
    );
    await expect(page.getByText('SHA-256 ' + pin)).toBeVisible();
    await page.evaluate(() => window.anytermFixture.defer('desktop_open'));
    await page.getByRole('button', { name: 'Trust and connect' }).press('Enter');
    await expect
      .poll(() =>
        page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'desktop_open').length),
      )
      .toBe(2);
    await page.evaluate(() => {
      window.anytermFixture.desktopPacket([1, 5, 0, 3, 32]);
      window.anytermFixture.desktopPacket([4, 1]);
    });
    const keyboard = page.getByRole('button', { name: 'Remote keyboard' });
    await page.evaluate(() => window.dispatchEvent(new Event('blur')));
    await expect(keyboard).toBeDisabled();
    await page.evaluate(() => window.dispatchEvent(new Event('focus')));
    await keyboard.press('Enter');
    await page.getByRole('textbox', { name: 'Remote keyboard' }).fill('中');
    await page.getByRole('button', { name: 'Send text' }).click();
    await expect(page.getByRole('textbox', { name: 'Remote keyboard' })).toBeFocused();
    await page.getByRole('button', { name: 'Enter', exact: true }).click();
    const events = () =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([cmd]) => cmd === 'desktop_input')
          .flatMap(([, args]) => (args as { events: unknown[] }).events),
      );
    await expect
      .poll(events)
      .toEqual(
        expect.arrayContaining([
          expect.objectContaining({ kind: 'key', keysym: 0x01004e2d, down: true }),
          expect.objectContaining({ kind: 'key', keysym: 0x01004e2d, down: false }),
          expect.objectContaining({ kind: 'key', scan: 28, down: false }),
        ]),
      );
    await page.keyboard.press('Escape');
    await expect(page.getByRole('textbox', { name: 'Remote keyboard' })).toBeHidden();
    if (family !== 'phone') {
      await page.evaluate(() =>
        window.anytermFixture.desktopPacket([0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 27, 133, 119, 255]),
      );
      await expect.poll(() => pixel(page)).toEqual([27, 133, 119, 255]);
      for (const mode of ['Move to window', 'Mini window']) {
        const red = mode === 'Move to window' ? 81 : 120;
        await page.evaluate(value => {
          // Deliver a delta during the DOM move, before any nextTick snapshot can overwrite it.
          const canvas = document.querySelector('canvas[data-desktop-input]')!;
          const observer = new MutationObserver(() => {
            if (document.contains(canvas)) return;
            observer.disconnect();
            window.anytermFixture.desktopPacket([
              0,
              0,
              0,
              0,
              0,
              0,
              0,
              1,
              0,
              1,
              value,
              133,
              119,
              255,
            ]);
          });
          observer.observe(document.body, { childList: true, subtree: true });
        }, red);
        await page.getByRole('button', { name: 'Desktop controls' }).click();
        const pending = page.waitForEvent('popup');
        await page.getByRole('button', { name: mode, exact: true }).click();
        const child = await pending;
        const surface = child.locator('canvas[data-desktop-input]');
        await expect(surface).toBeVisible();
        await expect.poll(() => pixel(child)).toEqual([red, 133, 119, 255]);
        await expect(keyboard).toHaveCount(0);
        if (protocol === 'VNC') {
          // CopyRect must still see the previous framebuffer after rebinding the canvas.
          await page.evaluate(() =>
            window.anytermFixture.desktopPacket([0, 1, 0, 1, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0]),
          );
          await expect
            .poll(() =>
              surface.evaluate((canvas: HTMLCanvasElement) => [
                ...canvas.getContext('2d')!.getImageData(1, 0, 1, 1).data,
              ]),
            )
            .toEqual([red, 133, 119, 255]);
        }
        await surface.press('b');
        await expect
          .poll(events)
          .toContainEqual(expect.objectContaining({ kind: 'key', keysym: 98, down: true }));
        if (mode === 'Mini window') await child.close();
        else await child.getByRole('button', { name: 'Return to workspace' }).click();
        await expect(page.locator('canvas[data-desktop-input]')).toBeVisible();
        await expect.poll(() => pixel(page)).toEqual([red, 133, 119, 255]);
        await page.bringToFront();
        await expect(keyboard).toBeEnabled();
        // The restored surface must keep rendering after the child stops its animation clock.
        await page.evaluate(() =>
          window.anytermFixture.desktopPacket([0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 52, 87, 190, 255]),
        );
        await expect.poll(() => pixel(page)).toEqual([52, 87, 190, 255]);
      }
    }
    const fullscreen = page.getByRole('button', { name: 'Full screen', exact: true });
    await fullscreen.click();
    await expect(page.getByRole('button', { name: 'Exit full screen' })).toBeVisible();
    if (family !== '2in1') {
      await page.evaluate(() => window.anytermFixture.emitEvent('ohos-back', null));
      await expect(fullscreen).toBeVisible();
      await fullscreen.click();
    }
    await page.evaluate(() => window.anytermFixture.emitEvent('ohos-background', null));
    await expect(page.locator('canvas[data-desktop-input]')).toBeHidden();
    await page.evaluate(() => window.anytermFixture.emitEvent('ohos-foreground', null));
    await expect(fullscreen).toBeVisible();
    const calls = await page.evaluate(() => window.anytermFixture.calls);
    expect(calls).not.toContain('desktop_read_text');
    expect(calls).not.toContain('desktop_recover_windows');
    if (family === '2in1') {
      await expect
        .poll(() =>
          page.evaluate(() =>
            window.anytermFixture.arguments
              .filter(([cmd]) => cmd === 'set_ohos_presentation')
              .map(([, args]) => args),
          ),
        )
        .toEqual([
          { full: true, span: false },
          { full: false, span: false },
        ]);
    }
    if (protocol === 'RDP') {
      await page.getByRole('button', { name: 'Desktop controls' }).click();
      await page.getByRole('button', { name: 'Transfer', exact: true }).click();
      await expect(page.getByRole('button', { name: 'Send clipboard' })).toHaveCount(0);
      await expect(page.getByRole('button', { name: /Choose files/ })).toBeDisabled();
      await page.evaluate(() => {
        const status = { state: 'idle', files: true, receive: true, bytes: 0 };
        window.anytermFixture.desktopPacket([
          6,
          ...new TextEncoder().encode(JSON.stringify(status)),
        ]);
      });
      await expect(page.getByRole('button', { name: /Choose files/ })).toBeEnabled();
      await expect(
        page.getByText('Choose a save location for each file you receive.'),
      ).toBeVisible();
      await page.evaluate(() => window.anytermFixture.defer('desktop_offer'));
      const image = page.getByRole('button', { name: /Choose PNG/ });
      await image.click();
      await expect(page.getByRole('button', { name: 'Preparing…' })).toBeDisabled();
      await page.evaluate(() => window.anytermFixture.settle('desktop_offer', 'RDP_TRANSFER'));
      await expect(image).toBeEnabled();
      await expect(page.getByText(/Transfer failed/)).toBeVisible();
    }
  });
}

test('HarmonyOS hides platform account settings and skips account IPC on a touch device', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 800 });
  await launch(page, 'phone');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'General', exact: true })).toBeVisible();
  await expect(page.getByRole('link', { name: 'Account', exact: true })).toHaveCount(0);
  await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls).not.toContain('get_anyterm_account');
  expect(calls).not.toContain('start_anyterm_sign_in');
  expect(calls).not.toContain('mobile_account');
});

test('HarmonyOS requests a private key at login without accepting an arbitrary path', async ({
  page,
}) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit host' });
  await dialog.getByLabel('Authentication').click();
  await expect(page.getByRole('option', { name: 'SSH agent' })).toBeVisible();
  await page.getByRole('option', { name: 'Private key file' }).click();
  await expect(dialog.getByText(/system picker at each login/)).toBeVisible();
  await expect(dialog.locator('#conn-key-file')).toHaveCount(0);
  await dialog.getByLabel('Username').fill('example');
  await dialog.getByRole('button', { name: 'Test SSH', exact: true }).click();
  await expect(page.getByRole('dialog').locator('code')).toHaveText('SHA256:fixture-key');
  const request = await page.evaluate(
    () => window.anytermFixture.arguments.find(([name]) => name === 'ssh_test_connection')?.[1],
  );
  expect(request).toMatchObject({ args: { authMethod: 'keyFile', secretId: null } });
});

test('HarmonyOS launches the default PTY from the session menu', async ({ page }) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'New session', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Default shell' }).press('Enter');
  const input = page.locator('.xterm-helper-textarea');
  await expect(input).toBeFocused();
  await input.press('a');
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls))
    .toContain('local_write');
  const opens = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([name]) => name === 'local_open'),
  );
  expect(opens).toHaveLength(1);
  expect(opens[0][1]).toMatchObject({ args: { shellId: 'default' } });
});

test('HarmonyOS loads an in-memory agent identity without exposing a socket or key', async ({
  page,
}) => {
  await launch(page, '2in1');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit host' });
  await dialog.getByLabel('Authentication').click();
  await page.getByRole('option', { name: 'SSH agent' }).click();
  await dialog.getByLabel('Username').fill('demo');
  await expect(dialog.locator('#conn-agent-socket')).toHaveCount(0);
  const load = dialog.getByRole('button', { name: 'Load key' });
  await page.evaluate(() => window.anytermFixture.defer('load_ssh_agent_key'));
  const height = await load.evaluate(node => node.clientHeight);
  await load.press('Enter');
  await expect(load).toBeDisabled();
  expect(await load.evaluate(node => node.clientHeight)).toBe(height);
  await expect(dialog.getByRole('button', { name: 'Test SSH', exact: true })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('load_ssh_agent_key', 'SSH_KEY_INVALID'));
  await expect(dialog.getByText(/Could not read this private key/)).toBeVisible();
  await load.click();
  await expect(dialog.getByText(/SHA256:fixture/).first()).toBeVisible();
  await dialog.getByRole('button', { name: 'Test SSH', exact: true }).click();
  await expect(page.getByRole('dialog').locator('code')).toHaveText('SHA256:fixture-key');
  const request = await page.evaluate(
    () => window.anytermFixture.arguments.find(([name]) => name === 'ssh_test_connection')?.[1],
  );
  expect(request).toMatchObject({
    args: { authMethod: 'agent', agentIdentity: 'SHA256:fixture', secretId: null },
  });
});

test('HarmonyOS keeps MCP setup unavailable until the listener has a port', async ({ page }) => {
  await page.addInitScript(() => (window.__ANYTERM_OHOS__ = '2in1'));
  await page.addInitScript(installDesktopFixture, { mcpListening: false });
  await page.goto('/');
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Client access' }).click();
  await page.getByRole('checkbox', { name: 'Enable local MCP clients' }).check();
  await expect(page.getByRole('button', { name: 'Copy bearer token' })).toBeDisabled();
  await expect(page.getByText(/http:\/\/127\.0\.0\.1:/)).toHaveCount(0);
});

for (const family of ['2in1', 'tablet', 'phone'] as const) {
  test(
    'HarmonyOS ' + family + ' exposes the local HTTP MCP endpoint only after opt-in',
    async ({ page }) => {
      await page.setViewportSize({
        width: family === 'phone' ? 390 : family === 'tablet' ? 768 : 1100,
        height: 820,
      });
      await launch(page, family);
      await page.getByRole('link', { name: 'Agents', exact: true }).click();
      if (family !== '2in1') await page.getByRole('button', { name: 'Agents views' }).click();
      await page
        .getByRole(family === '2in1' ? 'button' : 'menuitem', { name: 'Client access' })
        .click();
      const enable = page.getByRole('checkbox', { name: 'Enable local MCP clients' });
      const copy = page.getByRole('button', { name: 'Copy bearer token' });
      await expect(copy).toHaveCount(0);
      await enable.check();
      await expect(page.getByText('http://127.0.0.1:9122/mcp')).toBeVisible();
      await expect(page.getByText('AnyTerm mcp-serve')).toHaveCount(0);
      await copy.press('Enter');
      await expect(page.getByRole('status').filter({ hasText: 'Token copied' })).toBeVisible();
      await enable.uncheck();
      await expect(copy).toHaveCount(0);
    },
  );
}

test('HarmonyOS PC keeps native title buttons clear on the active top row', async ({ page }) => {
  await page.addInitScript(() => (window.__ANYTERM_OHOS__ = '2in1'));
  await page.addInitScript(installDesktopFixture, { platform: 'linux', assistant: true });
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'light' });
  await page.goto('/');
  const bar = page.locator('.app-main-bar');
  const setButtons = (width: number, height: number) =>
    page.evaluate(
      ([w, h]) => window.anytermFixture.emitEvent('ohos-title-buttons', [w, h]),
      [width, height],
    );
  const checkRow = async (selector: string, inset: number) => {
    const row = page.locator(selector);
    await expect(row).toBeVisible();
    await expect
      .poll(() =>
        row.evaluate((el, space) => {
          const rect = el.getBoundingClientRect();
          return (
            rect.top === 0 &&
            Math.abs(rect.right - innerWidth) < 1 &&
            [...el.querySelectorAll('button, a')].every(
              control => control.getBoundingClientRect().right <= innerWidth - space,
            )
          );
        }, inset),
      )
      .toBe(true);
  };
  await expect(page.getByRole('banner')).toHaveCount(1);
  await expect(page.locator('.keychains-shell-header')).toHaveCSS('padding-inline-end', '142px');
  await checkRow('.keychains-shell-header', 132);
  await expect(bar).toHaveCSS('padding-inline-end', '10px');
  const closeKeys = page.getByRole('button', { name: 'Close keychains', exact: true });
  await closeKeys.focus();
  await page.keyboard.press('Enter');
  await checkRow('.app-main-bar', 132);
  await expect(bar).toHaveCSS('height', '40px');
  await setButtons(150, 44);
  await expect(bar).toHaveCSS('height', '44px');
  await checkRow('.app-main-bar', 150);
  await setButtons(0, 0);
  await expect(bar).toHaveCSS('padding-inline-end', '10px');
  await expect(bar).toHaveCSS('height', '40px');
  await setButtons(132, 40);
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  await checkRow('.terminal-dock-header', 132);
  await page.setViewportSize({ width: 900, height: 650 });
  await checkRow('.terminal-dock-header', 132);
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.setViewportSize({ width: 760, height: 600 });
  await checkRow('.sidebar', 132);
  await expect(bar).toHaveCSS('padding-inline-end', '10px');
  await expect(page.locator('.window-controls, .linux-resize-handle')).toHaveCount(0);
});
