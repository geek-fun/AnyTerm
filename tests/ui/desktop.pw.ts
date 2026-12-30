import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const controls = async (page: Page) => {
  const button = page.getByRole('button', { name: /^(Desktop controls|桌面操作)$/ });
  if ((await button.getAttribute('aria-expanded')) !== 'true') await button.click();
};
const defer = (page: Page) => page.evaluate(() => window.anytermFixture.defer('desktop_open'));
const reject = (page: Page, code: string) =>
  page.evaluate(value => window.anytermFixture.settle('desktop_open', value), code);
const packet = (page: Page, bytes: number[]) =>
  page.evaluate(data => {
    const calls = window.anytermFixture.arguments.filter(([cmd]) => cmd === 'desktop_open');
    const { output } = calls[calls.length - 1][1] as {
      output: { onmessage: (_bytes: ArrayBuffer) => void };
    };
    output.onmessage(new Uint8Array(data).buffer);
  }, bytes);
const calls = (page: Page, name: string) =>
  page.evaluate(
    cmd => window.anytermFixture.arguments.filter(([key]) => key === cmd).map(([, args]) => args),
    name,
  );
const events = (page: Page) =>
  page.evaluate(() =>
    window.anytermFixture.arguments
      .filter(([key]) => key === 'desktop_input')
      .flatMap(([, args]) => (args as { events: unknown[] }).events),
  );
const standalone = async (page: Page, ultimate = false) => {
  await page.addInitScript(installDesktopFixture, { ultimate });
  await page.goto('/');
  await page.getByRole('button', { name: 'New session', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Remote desktop', exact: true }).click();
};

for (const protocol of ['VNC', 'RDP']) {
  test(`opens ${protocol} without any account lookup and still verifies the remote identity`, async ({
    page,
  }) => {
    await standalone(page);
    await page.getByRole('button', { name: protocol, exact: true }).click();
    await expect(page.locator('.session-tab-select')).toHaveAttribute(
      'data-session-kind',
      protocol.toLowerCase(),
    );
    await expect(page.locator('.setup')).not.toContainText(/Ultimate|Sign in with GEEKFUN/);
    await page.getByLabel('Host', { exact: true }).fill('workstation.example.test');
    if (protocol === 'RDP') await page.getByLabel('Windows account').fill('demo');
    await page.getByLabel('Password', { exact: true }).fill('fixture');
    await defer(page);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
    expect((await calls(page, 'desktop_open'))[0]).toMatchObject({
      target: { protocol: protocol.toLowerCase(), host: 'workstation.example.test' },
    });
    const pin = 'CD'.repeat(32);
    await reject(page, 'VNC_TRUST:' + pin);
    await expect(page.getByText('SHA-256 ' + pin)).toBeVisible();
    expect(await calls(page, 'get_anyterm_account')).toHaveLength(0);
    expect(await calls(page, 'start_anyterm_sign_in')).toHaveLength(0);
  });
}

test('VNC presents one update per refresh and preserves unpresented CopyRect sources', async ({
  page,
}) => {
  await standalone(page);
  await page.getByLabel('Host', { exact: true }).fill('workstation.example.test');
  await page.getByLabel('Password', { exact: true }).fill('fixture');
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await packet(page, [1, 0, 80, 0, 64]);
  const canvas = page.locator('canvas[data-desktop-input]');
  await expect(canvas).toBeFocused();
  const result = await canvas.evaluate(async (el: HTMLCanvasElement) => {
    const calls = window.anytermFixture.arguments.filter(([cmd]) => cmd === 'desktop_open');
    const { output } = calls[calls.length - 1][1] as {
      output: { onmessage: (_bytes: ArrayBuffer) => void };
    };
    const send = (bytes: number[]) => output.onmessage(new Uint8Array(bytes).buffer);
    const ctx = el.getContext('2d')!;
    const read = (x: number, y: number) => ctx.getImageData(x, y, 1, 1).data[0];
    for (let y = 0; y < 64; y++) {
      send([0, 0, 0, 0, 0, y, 0, 1, 0, 1, y + 1, 5, 6, 255]);
    }
    send([0, 1, 0, 79, 0, 0, 0, 1, 0, 64, 0, 0, 0, 0]);
    send([0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 72, 0, 0, 255]);
    const before = [read(0, 0), read(79, 63)];
    await new Promise(requestAnimationFrame);
    const after = [read(0, 0), read(79, 0), read(79, 63)];
    send([0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 98, 0, 0, 255]);
    send([1, 0, 80, 0, 64]);
    await new Promise(requestAnimationFrame);
    return { before, after, reset: read(0, 0) };
  });
  expect(result).toEqual({ before: [0, 0], after: [72, 1, 64], reset: 0 });
});

const pendingVncInput = async (page: Page) => {
  await standalone(page);
  await page.getByLabel('Host', { exact: true }).fill('workstation.example.test');
  await page.getByLabel('Password', { exact: true }).fill('fixture');
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await packet(page, [1, 5, 0, 3, 32]);
  const canvas = page.locator('canvas[data-desktop-input]');
  await expect(canvas).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('desktop_input'));
  await page.keyboard.press('a');
  return canvas;
};

test('WebKit zero-button moves keep a drag held until release or lost capture', async ({
  page,
}) => {
  const canvas = await pendingVncInput(page);
  const box = (await canvas.boundingBox())!;
  const send = (type: string, offset: number, buttons = 0) =>
    canvas.dispatchEvent(type, {
      pointerId: 7,
      pointerType: 'mouse',
      clientX: box.x + offset * box.width,
      clientY: box.y + box.height / 2,
      button: type === 'pointermove' ? -1 : 0,
      buttons,
    });
  await send('pointerdown', 0.1);
  await send('pointermove', 0.4);
  await send('pointerup', 0.4);
  await send('pointerdown', 0.5);
  await send('pointermove', 0.6);
  await send('lostpointercapture', 0.6);
  await send('pointermove', 0.9, 1);
  await page.evaluate(() => window.anytermFixture.settle('desktop_input'));
  const points = (await events(page)).filter((e: any) => e.kind === 'pointer') as {
    x: number;
    mask: number;
  }[];
  expect(points.map(p => [p.mask, Math.round(p.x / 128)])).toEqual([
    [1, 1],
    [1, 4],
    [0, 4],
    [1, 5],
    [1, 6],
    [0, 6],
    [0, 9],
  ]);
});

test('a pending VNC write preserves drag origin and release before later motion', async ({
  page,
}) => {
  const canvas = await pendingVncInput(page);
  const box = (await canvas.boundingBox())!;
  const move = async (part: number) =>
    page.mouse.move(box.x + part * box.width, box.y + box.height / 2);
  await move(0.1);
  await page.mouse.down();
  await move(0.2);
  await move(0.4);
  await move(0.6);
  await page.mouse.up();
  await move(0.9);
  await page.evaluate(() => window.anytermFixture.settle('desktop_input'));
  const points = (await events(page)).filter((e: any) => e.kind === 'pointer') as {
    x: number;
    mask: number;
  }[];
  expect(points.map(p => [p.mask, Math.round(p.x / 128)])).toEqual([
    [0, 1],
    [1, 1],
    [1, 2],
    [1, 6],
    [0, 6],
    [0, 9],
  ]);
});

for (const failure of [undefined, 'DESKTOP_VIEW_ONLY']) {
  test(`a pending VNC write cannot replay queued keys after takeover (${failure ?? 'sent'})`, async ({
    page,
  }) => {
    const canvas = await pendingVncInput(page);
    await page.keyboard.press('b');
    await controls(page);
    await page.getByRole('button', { name: 'Switch to view only' }).click();
    await page.getByTestId('desktop-view-only-badge').click();
    await expect(canvas).toBeFocused();
    await page.keyboard.press('z');
    await page.evaluate(error => window.anytermFixture.settle('desktop_input', error), failure);
    const keys = (await events(page)).filter((e: any) => e.kind === 'key' && e.down) as {
      keysym: number;
    }[];
    expect(keys.map(k => k.keysym)).toEqual([97, 122]);
  });
}

test('signing out leaves an open desktop connected without a subscription', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { signedIn: true, ultimate: false });
  await page.goto('/');
  const account = async () => {
    await page.getByRole('link', { name: 'Settings', exact: true }).click();
    await page.locator('.settings-sidebar a').filter({ hasText: 'Account' }).click();
    await expect(page.getByText('Signed in with GEEKFUN.', { exact: true })).toBeVisible();
  };
  await account();
  await page.getByRole('button', { name: 'New session', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Remote desktop', exact: true }).click();
  await page.getByLabel('Host', { exact: true }).fill('workstation.example.test');
  await page.getByLabel('Password', { exact: true }).fill('fixture');
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await packet(page, [1, 5, 0, 3, 32]);
  const screen = page.locator('canvas[data-desktop-input]');
  await expect(screen).toBeVisible();
  await account();
  await page.getByRole('button', { name: 'Sign out', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Sign in with GEEKFUN' })).toBeVisible();
  await page.locator('.session-tab-select').click();
  await expect(screen).toBeVisible();
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
  expect(await calls(page, 'desktop_open')).toHaveLength(1);
  expect(await calls(page, 'start_anyterm_sign_in')).toHaveLength(0);
});

const readyToShare = async (page: Page) => {
  await standalone(page);
  await page.getByRole('button', { name: 'RDP', exact: true }).click();
  await page.getByLabel('Host', { exact: true }).fill('rdp.example.test');
  await page.getByLabel('Windows account').fill('demo');
  await page.getByLabel('Password', { exact: true }).fill('fixture');
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
  await packet(page, [1, 5, 0, 3, 32]);
  await packet(page, [4, 1]);
  await controls(page);
  return page.getByRole('button', { name: 'Share text' });
};

test('restarting clipboard sharing ignores a slow read from the previous grant', async ({
  page,
}) => {
  const share = await readyToShare(page);
  await page.evaluate(() => window.anytermFixture.defer('desktop_read_text'));
  await share.click();
  await expect.poll(() => calls(page, 'desktop_read_text')).toHaveLength(1);
  await share.click();
  await page.evaluate(() => window.anytermFixture.setClipboard('new grant'));
  await share.click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'clipboard', text: 'new grant' });
  await page.evaluate(() => window.anytermFixture.settle('desktop_read_text', 'stale failure'));
  await expect(share).toHaveAttribute('aria-pressed', 'true');
  await expect(page.getByRole('alert')).toHaveCount(0);
});

test('returning to RDP ignores background copies but sends the next foreground copy', async ({
  page,
}) => {
  const share = await readyToShare(page);
  await page.evaluate(() => window.anytermFixture.setClipboard('initial'));
  await share.click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'clipboard', text: 'initial' });
  await page.keyboard.press('Escape');
  await page.locator('#new-session').click();
  await page.getByRole('menuitem', { name: /Example host/ }).click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'sharing', enabled: false });
  await page.evaluate(() => {
    window.anytermFixture.setClipboard('background');
    window.anytermFixture.desktopPacket([3, ...new TextEncoder().encode('late server text')], 0);
  });
  const count = (await calls(page, 'desktop_read_text')).length;
  await page.locator('.session-tab-select').first().click();
  await expect
    .poll(async () => (await calls(page, 'desktop_read_text')).length)
    .toBeGreaterThan(count);
  await page.evaluate(() => window.anytermFixture.setClipboard('foreground'));
  await expect.poll(() => events(page)).toContainEqual({ kind: 'clipboard', text: 'foreground' });
  expect(await events(page)).not.toContainEqual({ kind: 'clipboard', text: 'background' });
  expect(await calls(page, 'write_terminal_clipboard')).toHaveLength(0);
  expect(await calls(page, 'desktop_open')).toHaveLength(1);
  expect(await calls(page, 'desktop_close')).toHaveLength(0);
});

test('the first text copied after an empty or file clipboard reaches the desktop', async ({
  page,
}) => {
  const share = await readyToShare(page);
  await page.evaluate(() => window.anytermFixture.setClipboard(null));
  await share.click();
  await expect.poll(() => calls(page, 'desktop_read_text')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.setClipboard('first copy'));
  await expect.poll(() => events(page)).toContainEqual({ kind: 'clipboard', text: 'first copy' });
  await page.evaluate(() => window.anytermFixture.setClipboard(null));
  const count = (await calls(page, 'desktop_read_text')).length;
  await expect
    .poll(async () => (await calls(page, 'desktop_read_text')).length)
    .toBeGreaterThan(count);
  await page.evaluate(() => window.anytermFixture.setClipboard('first copy'));
  await expect
    .poll(async () =>
      (await events(page)).filter(e => (e as { kind: string }).kind === 'clipboard'),
    )
    .toEqual(Array(2).fill({ kind: 'clipboard', text: 'first copy' }));
});

test('checks the certificate before connecting and preserves account, profile and recovery state', async ({
  page,
}) => {
  await standalone(page);
  await page.getByRole('button', { name: 'RDP', exact: true }).press('Enter');
  await expect(page.getByRole('spinbutton')).toHaveValue('3389');
  await page.getByLabel('Host', { exact: true }).fill('rdp.example.test');
  await page.getByLabel('Windows account').fill('EXAMPLE\\user');
  await page.getByLabel('Password', { exact: true }).fill('one-use');
  await page.getByRole('button', { name: 'Save to Hosts' }).click();
  await expect(page.getByRole('status')).toHaveText('Saved');
  const saved = await calls(page, 'save_desktop_profile');
  expect(saved).toHaveLength(1);
  expect(JSON.stringify(saved)).not.toContain('one-use');
  await defer(page);
  const connect = page.getByRole('button', { name: 'Connect', exact: true });
  const bounds = await connect.boundingBox();
  await connect.hover();
  await page.mouse.down();
  await expect
    .poll(() => connect.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  const pending = page.locator('form button[type=submit]');
  await expect(pending).toHaveAttribute('aria-busy', 'true');
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await page.keyboard.press('Enter');
  expect(await calls(page, 'desktop_open')).toHaveLength(1);
  const pin = 'AB'.repeat(32);
  await reject(page, 'VNC_TRUST:' + pin);
  const trust = page.getByRole('button', { name: 'Trust and connect' });
  await expect(trust).toBeFocused();
  await expect(page.getByText('SHA-256 ' + pin)).toBeVisible();
  await defer(page);
  const trustBounds = await trust.boundingBox();
  await trust.press('Enter');
  await expect(pending).toHaveAttribute('aria-busy', 'true');
  expect(await pending.boundingBox()).toEqual(trustBounds);
  await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(2);
  expect((await calls(page, 'desktop_open'))[1]).toMatchObject({
    target: { protocol: 'rdp', trust: pin, tls: true, username: 'EXAMPLE\\user' },
  });
  await reject(page, 'VNC_CHANGED');
  await expect(page.getByRole('alert')).toContainText('certificate changed');
  await expect(page.getByRole('button', { name: 'Trust and connect' })).toHaveCount(0);
  await expect(connect).toBeEnabled();
  await defer(page);
  await connect.click();
  await packet(page, [1, 5, 0, 3, 32]);
  const screen = page.locator('canvas[data-desktop-input]');
  await expect(screen).toBeFocused();
  await controls(page);
  const share = page.getByRole('button', { name: 'Share text' });
  await expect(share).toBeDisabled();
  await packet(page, [4, 1]);
  await expect(share).toBeEnabled();
  await share.click();
  await packet(page, [3, ...new TextEncoder().encode('Aé中文')]);
  await expect.poll(() => calls(page, 'write_terminal_clipboard')).toEqual([{ text: 'Aé中文' }]);
  await packet(page, [4, 0]);
  await expect(share).toBeDisabled();
  await expect(page.getByRole('alert')).toContainText('server has not enabled');
  await screen.click();
  await page.keyboard.press('a');
  await expect
    .poll(() => events(page))
    .toContainEqual({ kind: 'key', down: true, keysym: 97, scan: 30 });
  await controls(page);
  await page.getByRole('button', { name: 'Disconnect desktop' }).click();
  await expect(page.getByLabel('Password', { exact: true })).toHaveValue('');
  await expect(page.getByLabel('Windows account')).toHaveValue('EXAMPLE\\user');
});

for (const compact of [false, true]) {
  test(
    'shares SSH and renders desktop updates with isolated controls ' +
      (compact ? 'compact' : 'normal'),
    async ({ page }) => {
      if (compact) {
        await page.setViewportSize({ width: 760, height: 620 });
        await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
        await page.addInitScript(() => {
          localStorage.lang = 'zhCN';
          localStorage.setItem('theme-type', '1');
        });
      }
      await page.addInitScript(installDesktopFixture, {});
      await page.goto('/');
      await page
        .getByRole('button', { name: compact ? '连接 Example host' : 'Connect to Example host' })
        .click();
      const terminal = page.locator('.xterm-helper-textarea');
      await expect(terminal).toBeFocused();
      await page.getByRole('button', { name: compact ? '新建会话' : 'New session' }).click();
      await page.getByRole('menuitem', { name: compact ? '远程桌面' : 'Remote desktop' }).click();
      const setup = page.locator('.setup');
      await expect(setup.getByLabel(compact ? '主机' : 'Host', { exact: true })).toBeDisabled();
      await setup.getByRole('button', { name: compact ? '使用钥匙串' : 'Use keychain' }).click();
      await setup.getByRole('combobox', { name: compact ? '钥匙串' : 'Keychain' }).click();
      await page.getByRole('option', { name: /Example keychain/ }).click();
      await defer(page);
      await setup.getByRole('button', { name: compact ? '连接' : 'Connect', exact: true }).click();
      await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
      expect((await calls(page, 'desktop_open'))[0]).toMatchObject({
        target: {
          sshSession: expect.any(String),
          sshHostId: 'host-1',
          host: '127.0.0.1',
          tls: false,
          keychainId: 'key-1',
          password: '',
        },
      });
      await packet(page, [1, 5, 0, 3, 32]);
      const canvas = page.locator('[data-desktop-input]');
      await expect(canvas).toBeFocused();
      await packet(
        page,
        [
          0, 2, 0, 0, 0, 0, 6, 0, 4, 0, 0, 0, 0, 0, 0, 0, 1, 0, 1, 20, 40, 60, 255, 1, 0, 2, 0, 2,
          0, 1, 0, 1, 0, 0, 0, 0,
        ],
      );
      await expect(canvas).toHaveAttribute('width', '1536');
      await expect
        .poll(() =>
          canvas.evaluate((c: HTMLCanvasElement) => [
            ...c.getContext('2d')!.getImageData(2, 2, 1, 1).data,
          ]),
        )
        .toEqual([20, 40, 60, 255]);
      const fitted = (await canvas.boundingBox())!;
      expect(fitted.width).toBeLessThan(1536);
      await canvas.click();
      await page.keyboard.down('Shift');
      await page.keyboard.press('Control+Alt+g');
      await page.keyboard.up('Shift');
      await expect(canvas).not.toBeFocused();
      await expect(
        page.getByRole('button', { name: /^(Desktop controls|桌面操作)$/ }),
      ).toBeFocused();
      await expect
        .poll(() => events(page))
        .toContainEqual(expect.objectContaining({ kind: 'key', keysym: 65505, down: false }));
      expect(await events(page)).toContainEqual(
        expect.objectContaining({ kind: 'pointer', mask: 1 }),
      );
      await controls(page);
      await page.getByRole('button', { name: '1:1' }).click();
      await expect(canvas).toHaveCSS('width', '1536px');
      await page.getByRole('button', { name: compact ? '拖动平移' : 'Drag to pan' }).click();
      await expect(page.locator('.desktop-menu')).toBeHidden();
      await page.mouse.move(fitted.x + 240, fitted.y + 220);
      await page.mouse.down();
      await page.mouse.move(fitted.x + 140, fitted.y + 140, { steps: 3 });
      await page.mouse.up();
      await expect
        .poll(() => canvas.evaluate(el => el.closest('.viewport')!.scrollLeft))
        .toBeGreaterThan(0);
      await packet(page, [2, 65]);
      expect(await calls(page, 'write_terminal_clipboard')).toHaveLength(0);
      await page.evaluate(() => window.anytermFixture.setClipboard('local'));
      await controls(page);
      await page.getByRole('button', { name: compact ? '共享文本' : 'Share text' }).click();
      await expect.poll(() => events(page)).toContainEqual({ kind: 'clipboard', text: 'local' });
      await packet(page, [2, 65, 233]);
      await expect.poll(() => calls(page, 'write_terminal_clipboard')).toEqual([{ text: 'Aé' }]);
      await page.locator('[id^=session-tab-]').first().click();
      await expect(terminal).toBeFocused();
      await packet(page, [2, 66]);
      expect(await calls(page, 'write_terminal_clipboard')).toHaveLength(1);
      await page.keyboard.press('Control+Tab');
      await expect(page.locator('[id^=desktop-tab-]')).toBeFocused();
      await page.locator('.session-tab[data-active=true] .session-tab-close').click();
      await expect(terminal).toBeFocused();
      expect(await calls(page, 'desktop_close')).toHaveLength(1);
      expect(await calls(page, 'ssh_disconnect')).toHaveLength(0);
    },
  );
}

test('requires confirmation to remove the displayed certificate and restores keyboard focus', async ({
  page,
}) => {
  await standalone(page);
  const open = page.getByRole('button', { name: 'Certificates' });
  await open.press('Enter');
  const dialog = page.getByRole('dialog');
  const remove = dialog.getByRole('button', { name: 'Remove pin' });
  await remove.click();
  const confirm = page.getByRole('alertdialog');
  await expect(confirm).toContainText('rdp/direct/desktop.example.test/3389');
  await confirm.getByRole('button', { name: 'Cancel' }).click();
  expect(await calls(page, 'remove_desktop_certificate')).toHaveLength(0);
  await remove.click();
  await confirm.getByRole('button', { name: 'Remove pin' }).click();
  await expect(dialog).toContainText('No pinned desktop certificates');
  expect(await calls(page, 'remove_desktop_certificate')).toEqual([
    {
      certificate: {
        endpoint: 'rdp/direct/desktop.example.test/3389',
        fingerprint: 'AB'.repeat(32),
      },
    },
  ]);
  await page.keyboard.press('Escape');
  await expect(open).toBeFocused();
});

test('allows metadata-only profiles and cancels pending sessions without reviving late frames', async ({
  page,
}) => {
  await standalone(page);
  await page.getByRole('button', { name: 'RDP', exact: true }).click();
  await page.getByLabel('Host', { exact: true }).fill('host.example.test');
  await page.getByLabel('Windows account').fill('demo');
  await page.getByRole('button', { name: 'Save to Hosts' }).click();
  await expect(page.getByRole('status')).toHaveText('Saved');
  const connect = page.getByRole('button', { name: 'Connect', exact: true });
  await connect.click();
  await expect(page.getByRole('alert')).toContainText('Enter a Windows password');
  await page.getByLabel('Password', { exact: true }).fill('once');
  await defer(page);
  await connect.click();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await packet(page, [1, 5, 0, 3, 32]);
  await reject(page, 'VNC_CLOSED');
  await expect(page.locator('canvas[data-desktop-input]')).toBeHidden();
  await expect(connect).toBeEnabled();
  expect(await calls(page, 'desktop_close')).toHaveLength(1);
});

const update = (page: Page, kind: number, value: unknown) =>
  packet(page, [kind, ...new TextEncoder().encode(JSON.stringify(value))]);

test('keeps RDP device consent session-only and uses explicit clipboard actions', async ({
  page,
}) => {
  await standalone(page);
  await page.getByRole('button', { name: 'RDP', exact: true }).click();
  await page.getByLabel('Host', { exact: true }).fill('windows.test');
  await page.getByLabel('Windows account').fill('user');
  await page.getByLabel('Password', { exact: true }).fill('fixture');
  const resources = page.getByRole('button', { name: 'Displays, audio and folders' });
  await resources.press('Enter');
  const mic = page.getByRole('switch', { name: 'Share microphone' });
  await expect(mic).not.toBeChecked();
  await expect(page.getByText(String.raw`\\tsclient\Shared`)).toBeVisible();
  await mic.click();
  await page.getByRole('switch', { name: 'Play remote audio here' }).click();
  await page.getByRole('switch', { name: /Use all local/ }).click();
  await expect(page.getByLabel('Resolution')).toBeDisabled();
  await page.getByRole('button', { name: 'Choose folder' }).click();
  await expect(page.getByText('Reports')).toBeVisible();
  await page.getByRole('button', { name: 'Save to Hosts' }).click();
  const saved = await calls(page, 'save_desktop_profile');
  expect(saved[0]).toMatchObject({ profile: { preferences: { span: true, sound: true } } });
  expect(JSON.stringify(saved)).not.toMatch(/session-grant|Reports|microphone/);
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  expect((await calls(page, 'desktop_open'))[0]).toMatchObject({
    target: { folder: 'session-grant', microphone: true },
  });
  await packet(page, [1, 5, 0, 3, 32]);
  await packet(page, [4, 1]);
  await expect.poll(() => events(page)).toContainEqual({ kind: 'microphone', enabled: true });
  await page.getByRole('button', { name: 'Mute microphone' }).click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'microphone', enabled: false });
  await expect(page.getByText(/Shared folder ·/)).toBeVisible();
  const status = { state: 'idle', files: true, receive: true, bytes: 0 };
  await update(page, 6, status);
  await controls(page);
  await page.getByRole('button', { name: 'Files available' }).press('Enter');
  expect(await calls(page, 'desktop_offer')).toHaveLength(0);
  await page.getByRole('button', { name: 'Receive files' }).click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'receiveFiles' });
  await update(page, 6, { ...status, state: 'receiving', bytes: 1048576 });
  await expect(page.getByText('Receiving · 1.0 MiB')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Share text' })).toBeDisabled();
  await page.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect.poll(() => events(page)).toContainEqual({ kind: 'cancelTransfer' });
  await update(page, 6, { ...status, receive: false });
  await page.getByRole('button', { name: 'Transfer', exact: true }).click();
  await page.evaluate(() => window.anytermFixture.defer('desktop_offer'));
  const send = page.getByRole('button', { name: 'Send clipboard' });
  await send.hover();
  await send.evaluate(async el => {
    await Promise.all(
      el
        .closest('[role=dialog]')!
        .getAnimations()
        .map(animation => animation.finished),
    );
  });
  const box = await send.boundingBox();
  await send.click();
  const waiting = page.locator('[role=dialog] button[aria-busy=true]');
  await expect(waiting).toBeDisabled();
  expect(await waiting.boundingBox()).toEqual(box);
  await page.keyboard.press('Enter');
  expect(await calls(page, 'desktop_offer')).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.settle('desktop_offer', 'RDP_EMPTY'));
  await expect(page.getByRole('alert')).toContainText('Copy a file');
  await page.getByRole('button', { name: 'Choose files…' }).click();
  await expect.poll(() => calls(page, 'desktop_offer')).toHaveLength(2);
  await update(page, 6, { ...status, state: 'offered', receive: false });
  await expect(page.getByText(/Ready to paste on/)).toBeVisible();
  await controls(page);
  await page.getByRole('button', { name: 'Stop sharing' }).click();
  await controls(page);
  await page.getByRole('button', { name: 'Switch to view only' }).click();
  await expect(page.getByTestId('desktop-view-only-badge')).toBeVisible();
  await expect(page.getByText(/Shared folder ·/)).toHaveCount(0);
  await page.getByRole('button', { name: 'Take control' }).click();
  await expect(page.getByTestId('desktop-view-only-badge')).toHaveCount(0);
  await expect(page.getByText(/Shared folder ·/)).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Unmute microphone' })).toHaveCount(0);
  await controls(page);
  await page.getByRole('button', { name: 'Disconnect desktop' }).click();
  await expect(mic).not.toBeChecked();
  await expect(page.getByText('Reports')).toHaveCount(0);
});

test('switches displays and selects a fallback region without leaking drag events', async ({
  page,
}) => {
  await standalone(page);
  await page.getByLabel('Host', { exact: true }).fill('vnc.test');
  await page.getByRole('combobox', { name: 'VNC security' }).selectOption('encrypted');
  await page.getByLabel('VNC username').fill('test');
  await page.getByLabel('Password', { exact: true }).fill('fixture-long-password');
  await defer(page);
  await page.getByRole('button', { name: 'Connect', exact: true }).click();
  expect((await calls(page, 'desktop_open'))[0]).toMatchObject({
    target: { tls: false, username: 'test', preferences: { rsa: 'encrypted' } },
  });
  await packet(page, [1, 5, 0, 3, 32]);
  await update(page, 5, [
    { id: 0, x: 0, y: 0, width: 640, height: 800 },
    { id: 1, x: 640, y: 0, width: 640, height: 800 },
  ]);
  const select = page.getByRole('combobox', { name: 'Remote display' });
  const canvas = page.locator('canvas[data-desktop-input]');
  await controls(page);
  await select.selectOption('1');
  await expect(canvas).toBeFocused();
  const crop = page.locator('.crop');
  await crop.click();
  const pointer = (await events(page)).find((event: any) => event.kind === 'pointer') as {
    x: number;
  };
  expect(pointer.x).toBeGreaterThan(900);
  await controls(page);
  await select.selectOption('select');
  const bounds = (await crop.boundingBox())!;
  const count = async () =>
    (await events(page)).filter((event: any) => event.kind === 'pointer').length;
  const before = await count();
  await page.mouse.move(bounds.x + 20, bounds.y + 20);
  await page.mouse.down();
  await page.mouse.move(bounds.x + 180, bounds.y + 180);
  await expect(page.locator('.selection')).toBeVisible();
  await page.mouse.up();
  await controls(page);
  await expect(select).toHaveValue('custom');
  expect(await count()).toBe(before);
  await controls(page);
  await select.selectOption('select');
  await page.keyboard.press('Escape');
  await controls(page);
  await expect(select).toHaveValue('all');
  await page.keyboard.press('Escape');
  await canvas.focus();
  await page.evaluate(() =>
    Object.assign(Reflect.get(window, '__TAURI_INTERNALS__'), {
      metadata: { currentWindow: { label: 'main' } },
    }),
  );
  await page.keyboard.press('Control+Alt+Enter');
  await expect(page.locator('.desktop.full')).toBeVisible();
  await page.keyboard.press('Control+Alt+Enter');
  await expect(page.locator('.desktop.full')).toHaveCount(0);
  expect(await calls(page, 'plugin:window|set_fullscreen')).toHaveLength(2);
});

test('restores a spanned desktop and reports microphone access in a compact Chinese workspace', async ({
  page,
}) => {
  await page.setViewportSize({ width: 760, height: 620 });
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
  await page.addInitScript(() => {
    localStorage.lang = 'zhCN';
    localStorage.setItem('theme-type', '1');
  });
  await page.addInitScript(installDesktopFixture, { ultimate: true });
  await page.goto('/');
  await page.evaluate(() =>
    Object.assign(Reflect.get(window, '__TAURI_INTERNALS__'), {
      metadata: { currentWindow: { label: 'main' } },
    }),
  );
  await page.getByRole('button', { name: '新建会话' }).click();
  const button = (name: string) => page.getByRole('button', { name, exact: true });
  await page.getByRole('menuitem', { name: '远程桌面' }).click();
  await button('RDP').click();
  await page.locator('.setup').getByLabel('主机', { exact: true }).fill('windows.test');
  await page.getByLabel('Windows 账户').fill('user');
  await page.getByLabel('密码', { exact: true }).fill('fixture');
  const expand = button('显示器、音频与文件夹');
  await expand.press('Enter');
  await expand.press('Enter');
  await expand.press('Space');
  await expect(expand).toHaveAttribute('aria-expanded', 'true');
  await page.getByRole('switch', { name: '全屏时使用所有本地显示器' }).click();
  await page.getByRole('switch', { name: '共享麦克风' }).click();
  const settings = (await page.locator('.setup .fields').boundingBox())!;
  const connect = button('连接');
  await expect(connect).toBeInViewport({ ratio: 1 });
  expect((await connect.boundingBox())!.y).toBeGreaterThanOrEqual(settings.y + settings.height);
  await defer(page);
  await button('连接').click();
  await packet(page, [1, 10, 0, 3, 32]);
  await packet(page, [7, 2]);
  await expect(page.getByText(/麦克风不可用/)).toBeVisible();
  await button('静音麦克风').press('Enter');
  await expect(page.getByText('麦克风已静音')).toBeVisible();
  await packet(page, [4, 1]);
  await controls(page);
  await button('剪贴板传输').press('Enter');
  await expect(button('接收文件')).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(button('剪贴板传输')).toBeFocused();
  await page.keyboard.press('Escape');
  await button('全屏').click();
  await expect(page.locator('.desktop.full')).toBeVisible();
  await button('桌面操作').click();
  await expect(button('桌面操作')).toHaveAttribute('aria-expanded', 'true');
  await button('断开桌面连接').click();
  await expect.poll(() => calls(page, 'plugin:window|set_position')).toHaveLength(2);
  expect(await calls(page, 'plugin:window|set_decorations')).toMatchObject([
    { value: false },
    { value: true },
  ]);
  expect(await calls(page, 'plugin:window|set_size')).toHaveLength(2);
  await expect(page.getByRole('switch', { name: '共享麦克风' })).not.toBeChecked();
});

test('two desktops keep address, latency, controls and input with their own session', async ({
  page,
}) => {
  await standalone(page);
  await page.evaluate(() =>
    Object.assign(Reflect.get(window, '__TAURI_INTERNALS__'), {
      metadata: { currentWindow: { label: 'main' } },
    }),
  );
  const connect = async (name: string, host: string, protocol: string) => {
    const form = page.locator('.setup:visible');
    await form.getByRole('button', { name: protocol, exact: true }).click();
    await form.getByLabel('Profile name').fill(name);
    await form.getByLabel('Host', { exact: true }).fill(host);
    if (protocol === 'RDP') await form.getByLabel('Windows account').fill('demo');
    await form.getByLabel('Password', { exact: true }).fill('fixture');
    await defer(page);
    await form.getByRole('button', { name: 'Connect', exact: true }).click();
    await packet(page, [1, 5, 0, 3, 32]);
    await expect(page.locator('canvas[data-desktop-input]:visible')).toBeFocused();
  };
  await connect('Studio', '192.0.2.14', 'RDP');
  const studio = page.locator('.session-tab').filter({ hasText: 'Studio' });
  const studioBar = page.locator('.desktop-actions:visible').filter({ hasText: '192.0.2.14:3389' });
  await expect(studioBar).toContainText('RDP');
  await expect(studio).not.toContainText('192.0.2.14');
  await page.getByRole('button', { name: 'New session' }).click();
  await page.getByRole('menuitem', { name: 'Remote desktop' }).click();
  await connect('Lab', 'lab.example', 'VNC');
  const lab = page.locator('.session-tab').filter({ hasText: 'Lab' });
  const labBar = page.locator('.desktop-actions:visible').filter({ hasText: 'lab.example:5900' });
  await expect(labBar).toContainText('VNC');
  await expect(studioBar).toHaveCount(0);
  await page.evaluate(() => {
    const send = (index: number, latencyMs: number) =>
      window.anytermFixture.desktopPacket(
        [9, ...new TextEncoder().encode(JSON.stringify({ latencyMs, bytesPerSec: 200, fps: 8 }))],
        index,
      );
    send(1, 38);
    send(0, 6);
    send(1, 41);
  });
  await expect(labBar).toContainText('41 ms');
  await expect(
    page.locator('.session-tab .desktop-actions, #app-main-bar-actions .desktop-actions'),
  ).toHaveCount(0);
  await expect(labBar.getByRole('button', { name: 'Full screen' })).toBeVisible();
  await studio.locator('.session-tab-select').click();
  await expect(labBar).toHaveCount(0);
  await expect(studioBar).toContainText('6 ms');
  const reading = studioBar.getByRole('button', { name: /Diagnostics · Latency 6 ms/ });
  const expand = studioBar.getByRole('button', { name: 'Full screen' });
  const original = await expand.boundingBox();
  await page.evaluate(() => {
    const send = (ms: number) =>
      window.anytermFixture.desktopPacket(
        [
          9,
          ...new TextEncoder().encode(
            JSON.stringify({ latencyMs: ms, bytesPerSec: 1234, fps: 24 }),
          ),
        ],
        0,
      );
    send(235);
  });
  await expect(studioBar).toContainText('235 ms');
  expect(await expand.boundingBox()).toEqual(original);
  await page.evaluate(() =>
    window.anytermFixture.desktopPacket(
      [
        9,
        ...new TextEncoder().encode(JSON.stringify({ latencyMs: 6, bytesPerSec: 1234, fps: 24 })),
      ],
      0,
    ),
  );
  const box = (await reading.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await expect
    .poll(() => reading.evaluate(el => getComputedStyle(el, '::after').opacity))
    .toBe('1');
  await page.mouse.up();
  await expect(page.getByRole('dialog', { name: 'Diagnostics' })).toContainText('192.0.2.14:3389');
  await page.keyboard.press('Escape');
  await expect(reading).toBeFocused();
  await expand.click();
  const full = page.locator('.desktop.full');
  await expect(full.getByRole('button', { name: /Diagnostics · Latency 6 ms/ })).toBeVisible();
  const canvas = full.locator('canvas');
  expect((await full.locator('.viewport').boundingBox())!.height).toBe(page.viewportSize()!.height);
  await expect(canvas).toBeFocused();
  await canvas.dispatchEvent('keydown', { code: 'Escape', key: 'Escape', ctrlKey: true });
  await canvas.dispatchEvent('keyup', { code: 'Escape', key: 'Escape', ctrlKey: true });
  await expect
    .poll(async () => (await events(page)).filter((e: any) => e.kind === 'key'))
    .toMatchObject([
      { scan: 29, down: true },
      { scan: 1, down: true },
      { scan: 1, down: false },
      { scan: 29, down: false },
    ]);
  await full.getByRole('button', { name: 'Exit full screen' }).click();
  await controls(page);
  await page.getByRole('button', { name: 'Switch to view only' }).click();
  await expect(studio.getByTestId('desktop-view-only-badge')).toBeVisible();
  const [first] = (await calls(page, 'desktop_open')) as { id: string }[];
  expect(await calls(page, 'desktop_set_view_only')).toEqual([{ id: first.id, enabled: true }]);
  await lab.locator('.session-tab-select').click();
  await expect(lab.getByTestId('desktop-view-only-badge')).toHaveCount(0);
  await expect(studio.getByRole('img', { name: 'View only' })).toBeVisible();
  await expect(labBar).toContainText('41 ms');
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await expect(page.locator('.sidebar')).toHaveCSS('width', '178px');
  await lab.locator('.session-tab-select').click();
  await expect(page.locator('.sidebar')).toHaveCSS('width', '52px');
  await expect(labBar.getByRole('button', { name: 'Full screen' })).toBeVisible();
});

test.describe('iPad remote workspace', () => {
  test.use({
    viewport: { width: 1180, height: 820 },
    hasTouch: true,
    userAgent: 'Mozilla/5.0 (iPad; CPU OS 18_0 like Mac OS X)',
  });

  test('explains a local network permission error without starting a second connection', async ({
    page,
  }) => {
    await standalone(page);
    await page.getByLabel('Host', { exact: true }).fill('lab.example.test');
    await page.getByLabel('Password', { exact: true }).fill('fixture');
    await defer(page);
    await page.getByRole('button', { name: 'Connect', exact: true }).tap();
    await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
    await reject(page, 'DESKTOP_NETWORK_PERMISSION');
    await expect(page.getByText(/Local Network access/)).toBeVisible();
    expect(await calls(page, 'desktop_open')).toHaveLength(1);
  });

  for (const protocol of ['VNC', 'RDP']) {
    test(
      protocol +
        ' supports touch, software keys, mouse and local zoom without sending pinch clicks',
      async ({ page }) => {
        await page.emulateMedia({
          colorScheme: protocol === 'VNC' ? 'dark' : 'light',
          reducedMotion: 'reduce',
        });
        await standalone(page);
        await page.getByRole('button', { name: protocol, exact: true }).tap();
        await page.getByLabel('Host', { exact: true }).fill('lab.example.test');
        if (protocol === 'RDP') await page.getByLabel('Windows account').fill('example');
        await expect(page.getByText('Play remote audio here')).toHaveCount(0);
        await page.getByLabel('Password', { exact: true }).fill('fixture');
        await defer(page);
        await page.getByRole('button', { name: 'Connect', exact: true }).tap();
        await expect.poll(() => calls(page, 'desktop_open')).toHaveLength(1);
        await packet(page, [1, 5, 0, 3, 32]);
        const canvas = page.locator('canvas[data-desktop-input]');
        await expect(canvas).toBeVisible();
        const masks = async () =>
          ((await events(page)) as { kind: string; mask: number }[])
            .filter(e => e.kind === 'pointer')
            .map(e => e.mask)
            // WebKit can send an unpressed mouse hover when the canvas resizes.
            .filter((mask, i, all) => mask !== 0 || (i > 0 && all[i - 1] !== 0));
        await canvas.tap();
        await expect.poll(masks).toEqual([1, 0]);
        const width = await canvas.evaluate(c => c.getBoundingClientRect().width);
        const touch = async (type: string, pointerId: number, x: number, y = 250) =>
          canvas.dispatchEvent(type, {
            pointerId,
            pointerType: 'touch',
            clientX: x,
            clientY: y,
            buttons: type === 'pointerup' ? 0 : 1,
          });
        await touch('pointerdown', 1, 450);
        await touch('pointerdown', 2, 650);
        await touch('pointermove', 2, 800);
        await touch('pointerup', 2, 800);
        await touch('pointerup', 1, 450);
        await expect
          .poll(() => canvas.evaluate(c => c.getBoundingClientRect().width))
          .toBeGreaterThan(width * 1.5);
        expect(await masks()).toEqual([1, 0]);
        await page.getByRole('button', { name: 'Fit to screen' }).tap();
        await touch('pointerdown', 3, 480);
        await touch('pointermove', 3, 510);
        await touch('pointercancel', 3, 510);
        await expect.poll(masks).toEqual([1, 0, 1, 1, 0]);
        await touch('pointerdown', 7, 500);
        await touch('pointermove', 7, 550);
        await touch('lostpointercapture', 7, 550);
        await touch('pointerup', 7, 550);
        await expect.poll(masks).toEqual([1, 0, 1, 1, 0, 1, 1, 0]);
        await touch('pointerdown', 4, 510);
        await page.waitForTimeout(540);
        await touch('pointerup', 4, 510);
        await expect.poll(async () => (await masks()).slice(-2)).toEqual([4, 0]);
        await touch('pointerdown', 5, 450);
        await touch('pointerdown', 6, 550);
        await touch('pointermove', 5, 450, 185);
        await touch('pointermove', 6, 550, 185);
        await touch('pointerup', 5, 450, 185);
        await touch('pointerup', 6, 550, 185);
        await expect.poll(async () => (await masks()).slice(-2)).toEqual([16, 0]);
        await canvas.click({ button: 'right' });
        await expect.poll(async () => (await masks()).slice(-2)).toEqual([4, 0]);
        await page.keyboard.press('a');
        const keyboard = page.getByRole('button', { name: 'Remote keyboard', exact: true });
        await keyboard.tap();
        const input = page.getByRole('textbox', { name: 'Remote keyboard' });
        await expect(input).toBeFocused();
        await page.keyboard.insertText('中b');
        await page.keyboard.press('Backspace');
        await page.keyboard.press('Enter');
        const down = async () =>
          ((await events(page)) as { kind: string; down: boolean; keysym: number }[])
            .filter(e => e.kind === 'key' && e.down)
            .map(e => e.keysym);
        await expect.poll(down).toEqual([97, 0x1004e2d, 98, 0xff08, 0xff0d]);
        await input.evaluate(el => {
          el.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
          el.dispatchEvent(new CompositionEvent('compositionend', { data: '文', bubbles: true }));
          (el as HTMLTextAreaElement).value = ' 文';
          el.dispatchEvent(
            new InputEvent('input', {
              inputType: 'insertFromComposition',
              data: '文',
              bubbles: true,
            }),
          );
        });
        await page.keyboard.press('Control+a');
        await page.getByRole('button', { name: 'Alt', exact: true }).tap();
        await page.getByRole('button', { name: 'Tab', exact: true }).tap();
        await expect(input).toBeFocused();
        await expect
          .poll(down)
          .toEqual([97, 0x1004e2d, 98, 0xff08, 0xff0d, 0x1006587, 0xffe3, 97, 0xffe9, 0xff09]);
        const hide = page.getByRole('button', { name: 'Hide remote keyboard', exact: true });
        // WKWebView may dismiss the keyboard before delivering the activating click.
        await hide.evaluate(el => {
          el.dispatchEvent(
            new PointerEvent('pointerdown', { bubbles: true, pointerType: 'touch' }),
          );
          (document.activeElement as HTMLElement)?.blur();
          el.dispatchEvent(new MouseEvent('click', { bubbles: true, detail: 1 }));
        });
        await expect(input).toBeHidden();
        await keyboard.tap();
        await expect(input).toBeFocused();
        await hide.tap();
        await expect(input).toBeHidden();
        await page.setViewportSize({ width: 820, height: 1180 });
        await page.evaluate(() =>
          Object.defineProperty(window.visualViewport!, 'height', {
            configurable: true,
            value: 1180,
          }),
        );
        await page.setViewportSize({ width: 1180, height: 820 });
        const full = page.getByRole('button', { name: 'Full screen', exact: true });
        await expect(full).toBeInViewport({ ratio: 1 });
        await full.tap();
        await expect(page.locator('.desktop.full')).toBeVisible();
        await expect(page.locator('.desktop.full')).toHaveCSS('height', '820px');
        await page.getByRole('button', { name: 'Exit full screen' }).tap();
        await controls(page);
        // Focusing the first select opens the native iPad picker and consumes the next tap.
        await expect(page.locator('.desktop-menu')).toBeFocused();
        await expect(page.getByRole('button', { name: 'Switch to view only' })).toHaveCSS(
          'min-height',
          '44px',
        );
        await expect(page.getByRole('button', { name: 'Move to window' })).toHaveCount(0);
        await page.getByRole('button', { name: 'Switch to view only' }).tap();
        await expect(page.getByTestId('desktop-view-only-badge')).toBeVisible();
        await expect(keyboard).toHaveCount(0);
        const old = await masks();
        await canvas.tap();
        expect(await masks()).toEqual(old);
        expect(await calls(page, 'desktop_open')).toHaveLength(1);
      },
    );
  }
});
