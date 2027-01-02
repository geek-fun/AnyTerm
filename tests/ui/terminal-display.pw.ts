import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const connect = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const output = (page: Page, value: string) =>
  page.evaluate(text => window.anytermFixture.terminalOutput(text), value);
const writes = (page: Page) =>
  page.evaluate(() =>
    window.anytermFixture.arguments
      .filter(([name]) => name === 'ssh_write')
      .map(([, args]) => (args as { data: string }).data),
  );
const osc = (text: string) => '\x1b]633;' + text + '\x07';
const prompt = osc('A') + 'dev$ ' + osc('B');

test('cursor reports use cells for CJK, combining marks and streamed emoji clusters', async ({
  page,
}) => {
  await connect(page);
  for (const [text, columns] of [
    ['中文', 4],
    ['e\u0301', 1],
    ['🦀', 2],
    ['👩‍💻', 2],
    ['👨‍👩‍👧‍👦', 2],
    ['🇨🇳', 2],
    ['✈️', 2],
  ] as const) {
    await output(page, '\x1b[H\x1b[2K');
    for (const scalar of text) await output(page, scalar);
    const count = (await writes(page)).length;
    await output(page, '|\x1b[6n');
    await expect
      .poll(async () => (await writes(page))[count], { message: text })
      .toBe('\x1b[1;' + (columns + 2) + 'R');
  }
});

test('shell reports stay separate from SSH login and unverified hops discard stale identity', async ({
  page,
}) => {
  await connect(page);
  const nonce = await page.evaluate(
    () =>
      (
        window.anytermFixture.arguments.find(([key]) => key === 'ssh_connect')![1] as {
          args: { identityNonce: string };
        }
      ).args.identityNonce,
  );
  expect(nonce).toMatch(/^[0-9a-f]{32}$/);
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([key]) => key === 'ssh_connect')?.[1],
    ),
  ).toMatchObject({ args: { autoIntegration: true } });
  const endpoint = page.locator('.session-target-endpoint');
  const login = await endpoint.textContent();
  const shell = page.locator('.shell-context');
  await expect(shell).toContainText('Connection details');
  await output(
    page,
    osc('P;AnyTermIdentity=' + nonce + ';0;root') + osc('P;Cwd=/srv/项目') + prompt,
  );
  await expect(shell).toContainText('root');
  await expect(shell).toContainText('/srv/项目');
  await output(page, osc('P;AnyTermIdentity=1000;spoofed'));
  await expect(shell).toHaveClass(/elevated/);
  await shell.press('Enter');
  const details = page.getByRole('dialog', { name: 'Connection details' });
  await expect(details).toContainText('/srv/项目');
  await expect(details).toContainText(login!);
  await page.keyboard.press('Escape');
  await expect(shell).toBeFocused();
  await page.locator('.xterm-helper-textarea').focus();
  await page.keyboard.type('docker exec -it api bash');
  await output(page, 'docker exec -it api bash');
  await page.keyboard.press('Enter');
  await output(page, '\r\n' + osc('C'));
  await expect(shell).toContainText('container:api');
  await expect(shell).not.toContainText('root');
  await expect(shell).not.toContainText('/srv');
  await output(page, osc('P;Cwd=/tmp'));
  await output(page, osc('P;AnyTermIdentity=other;501;dev'));
  await expect(shell).toContainText('Unverified');
  await output(
    page,
    osc('D;0') + osc('P;AnyTermIdentity=' + nonce + ';501;dev') + osc('P;Cwd=/home/dev') + prompt,
  );
  await expect(shell).toContainText('dev');
  await expect(shell).not.toContainText('Unverified');
  await output(page, '\x1b[?1049h' + osc('P;User=root'));
  await expect(shell).not.toContainText('root');
  await output(page, '\x1b[?1049l' + osc('P;User=\u202eroot'));
  await expect(shell).toContainText('Connection details');
  await expect(endpoint).toHaveText(login!);
});

test('AI CLI receives one line break, menu navigation and interrupt without accidental submit', async ({
  page,
}) => {
  await connect(page);
  await output(
    page,
    '\x1b[?1049h\x1b[?1h\x1b[?2004h' +
      Array.from({ length: 160 }, (_, i) => '\r\x1b[KWorking ' + i).join('') +
      '\r\nReview 🦀',
  );
  await expect(page.locator('.xterm-rows')).toContainText('Working 159');
  await page.keyboard.type('first');
  await page.keyboard.press('Shift+Enter');
  await page.keyboard.insertText('第二行');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Control+c');
  await expect
    .poll(async () => (await writes(page)).join(''))
    .toBe('first\x1b[200~\n\x1b[201~第二行\x1bOB\x1b[Z\x03');
  await output(page, '\x1b[?2004l\x1b[?1l\x1b[?1049l' + prompt);
  await expect(page.locator('.xterm-rows')).not.toContainText('Working 159');
  await page.keyboard.press('ArrowUp');
  await expect.poll(async () => (await writes(page)).at(-1)).toBe('\x1b[A');
});

test('plain echoed commands get optional highlighting and native CLI colors survive', async ({
  page,
}) => {
  await page.addInitScript(() =>
    localStorage.setItem(
      'app',
      JSON.stringify({
        shellSettings: {
          'host-1': { mode: 'auto', highlight: true, discover: false, follow: true },
        },
      }),
    ),
  );
  await connect(page);
  await output(page, prompt);
  await expect(page.locator('.xterm-rows')).toContainText('dev$');
  const command = 'git commit -m "demo"';
  await page.keyboard.type(command);
  await output(page, command);
  const decorations = page.locator('.xterm-decoration');
  await expect(decorations).toHaveCount(3);
  await page.keyboard.press('Enter');
  await output(page, '\r\n' + osc('C') + osc('D;0') + prompt);
  await expect(decorations).toHaveCount(0);
  await page.keyboard.type('echo test');
  await output(page, '\x1b[32mecho\x1b[0m test');
  await expect(page.locator('.xterm-rows')).toContainText('echo test');
  await expect(decorations).toHaveCount(0);
});

test('terminal font controls persist, refit an existing pane and reset with keyboard', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 780, height: 640 });
  await connect(page);
  await output(page, 'steady output');
  const settings = async () => {
    await page.getByRole('link', { name: 'Settings', exact: true }).click();
    await page
      .getByRole('navigation', { name: 'Settings sections' })
      .getByRole('link', { name: 'Terminal settings' })
      .click();
  };
  await settings();
  await page.getByLabel('Font family').fill('Menlo');
  await page.getByLabel('Font size (px)').fill('18');
  await page.keyboard.press('Tab');
  await page.getByLabel('Character width').selectOption('6');
  await page.locator('#workspace-switcher').click();
  await page.locator('.picker-select').click();
  await expect(page.locator('.xterm-rows')).toContainText('steady output');
  await expect(page.locator('.xterm-rows > div').first()).toHaveCSS('font-size', '18px');
  await page.reload();
  await settings();
  await expect(page.getByLabel('Font size (px)')).toHaveValue('18');
  await expect(page.getByLabel('Character width')).toHaveValue('6');
  const reset = page.getByRole('button', { name: 'Reset text settings' });
  await reset.hover();
  await page.mouse.down();
  await expect.poll(() => reset.evaluate(el => getComputedStyle(el, '::after').content)).toBe('""');
  await page.mouse.move(0, 0);
  await page.mouse.up();
  await reset.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByLabel('Font size (px)')).toHaveValue('13');
});

test('an integrated CLI prompt in the normal screen is not command history', async ({ page }) => {
  await connect(page);
  await output(page, prompt + osc('C') + '\r\nQuestion> ');
  await expect(page.locator('.xterm-rows')).toContainText('Question>');
  await page.keyboard.type('sample answer');
  await output(page, 'sample answer');
  await page.keyboard.press('Enter');
  await output(page, '\r\n' + osc('D;0') + prompt);
  await expect.poll(async () => (await writes(page)).join('')).toBe('sample answer\r');
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'remember_terminal_command',
  );
});

test('touch newline is scoped to the requesting program and preserves live focus', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { value: 'MacIntel' });
    Object.defineProperty(navigator, 'maxTouchPoints', { value: 5 });
  });
  await page.setViewportSize({ width: 820, height: 580 });
  await connect(page);
  const key = page.getByRole('button', { name: 'Insert line break' });
  await expect(key).toBeVisible();
  await output(page, '\x1b[?2004l');
  await expect(key).toHaveCount(0);
  await output(page, '\x1b[?2004h');
  await key.click();
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
  await expect.poll(() => writes(page)).toEqual(['\x1b[200~\n\x1b[201~']);
  await output(page, '\x1b[?2004l');
  await expect(key).toHaveCount(0);
});

test('mouse reporting and approval cancellation remain local to the full-screen program', async ({
  page,
}) => {
  await connect(page);
  await output(page, '\x1b[?1049h\x1b[?1000h\x1b[?1006h\x1b[HApprove test action? [y/N]');
  const screen = page.locator('.xterm-screen');
  await expect(screen).toContainText('Approve test action?');
  await screen.click({ position: { x: 64, y: 65 } });
  await expect
    .poll(async () => (await writes(page)).join(''))
    // eslint-disable-next-line no-control-regex -- SGR mouse press and release each start with ESC.
    .toMatch(/\x1b\[<0;\d+;\d+M\x1b\[<0;\d+;\d+m/);
  await page.keyboard.press('Escape');
  await expect.poll(async () => (await writes(page)).at(-1)).toBe('\x1b');
  expect((await writes(page)).join('')).not.toMatch(/[\ry]/);
  await output(page, '\x1b[?1006l\x1b[?1000l\x1b[?1049l' + prompt);
  await expect(screen).not.toContainText('Approve test action?');
});

test('compact Chinese terminal details expose a long directory and close without sending text', async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.lang = 'zhCN';
  });
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 740, height: 580 });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: /连接 Example host/ }).click();
  await expect(page.locator('.xterm-rows')).toBeVisible();
  await output(page, osc('P;User=root') + osc('P;Cwd=/srv/long/path/to/项目/目录'));
  const detail = page.getByRole('button', { name: '连接详情' });
  await expect(detail).toContainText('root');
  await detail.click();
  await expect(page.getByRole('dialog', { name: '连接详情' })).toContainText(
    '/srv/long/path/to/项目/目录',
  );
  await page.keyboard.press('Escape');
  await expect(detail).toBeFocused();
  expect(await writes(page)).toEqual([]);
});

test('shrinking a live terminal keeps an approval prompt visible without pulling history to the bottom', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1180, height: 820 });
  await connect(page);
  const text = page.locator('.xterm-rows');
  const rows = page.locator('.xterm-rows > div');
  const size = await rows.count();
  await output(
    page,
    Array.from({ length: size - 5 }, (_, i) => 'task ' + i + '\r\n').join('') + 'Working',
  );
  await expect(text).toContainText('Working');
  await page.setViewportSize({ width: 1180, height: 410 });
  await expect.poll(() => rows.count()).toBeLessThan(size - 6);
  await output(page, '\r\nApprove this command?\r\nPress Enter to confirm');
  await expect(text).toContainText('Press Enter to confirm');
  const bounds = await page.locator('.terminal-container').evaluate(container => {
    const screen = container.querySelector('.xterm-screen')!.getBoundingClientRect();
    const area = container.getBoundingClientRect();
    return screen.bottom <= area.bottom - 7.5 && screen.right <= area.right - 9.5;
  });
  expect(bounds).toBe(true);
  const box = await text.boundingBox();
  if (!box) throw Error('Missing terminal rows');
  await page.mouse.move(box.x + 30, box.y + 35);
  await page.mouse.wheel(0, -600);
  await expect(text).not.toContainText('Press Enter to confirm');
  await page.setViewportSize({ width: 1000, height: 390 });
  await output(page, '\r\nWaiting for a decision');
  await expect(text).toContainText('task ');
  await expect(text).not.toContainText('Waiting for a decision');
});

for (const mode of ['off', 'passive']) {
  test('the ' + mode + ' setting leaves the SSH login shell alone', async ({ page }) => {
    await page.addInitScript(
      value =>
        localStorage.setItem(
          'app',
          JSON.stringify({ shellSettings: { 'host-1': { mode: value } } }),
        ),
      mode,
    );
    await connect(page);
    const args = await page.evaluate(
      () =>
        (
          window.anytermFixture.arguments.find(([cmd]) => cmd === 'ssh_connect')![1] as {
            args: Record<string, unknown>;
          }
        ).args,
    );
    for (const key of ['integration', 'autoIntegration', 'identityNonce'])
      expect(args).not.toHaveProperty(key);
    await output(page, osc('P;Cwd=/srv/demo'));
    if (mode === 'passive') await expect(page.locator('.shell-context')).toContainText('/srv/demo');
    else await expect(page.locator('.shell-context')).not.toContainText('/srv/demo');
  });
}
