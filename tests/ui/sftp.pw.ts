import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const connected = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: /Connect to Example host|连接 Example host/ }).click();
};

const installFileFixture = () => {
  type Args = { path?: string; hostId?: string; text?: string; dropped?: string[] };
  const desktop = window as unknown as {
    __TAURI_INTERNALS__: {
      metadata: unknown;
      invoke: (_command: string, _args: Args) => Promise<unknown>;
      transformCallback: (_fn: (_payload: unknown) => void) => number;
    };
    __sftpDrop: (_x: number, _y: number) => void;
  };
  const tauri = desktop.__TAURI_INTERNALS__;
  const invoke = tauri.invoke;
  tauri.metadata = { currentWebview: { label: 'main' }, currentWindow: { label: 'main' } };
  const drop = new Map<string, number>();
  const callbacks = new Map<number, (_payload: unknown) => void>();
  const transformCallback = tauri.transformCallback;
  tauri.transformCallback = fn => {
    const id = transformCallback(fn);
    callbacks.set(id, fn);
    return id;
  };
  let jobs: Record<string, unknown>[] = [];
  let bookmarked = false;
  let text = 'const answer = 41;\n';
  tauri.invoke = async (command, args) => {
    const result = await invoke(command, args).catch(error => {
      if (String(error).includes('Unexpected Tauri command')) return undefined;
      throw error;
    });
    switch (command) {
      case 'plugin:event|listen': {
        const event = args as { event: string; handler: number };
        if (event.event.startsWith('tauri://drag')) drop.set(event.event, event.handler);
        break;
      }
      case 'sftp_list':
        return {
          path: args.path ?? '/home/example',
          entries: args.path?.endsWith('/logs')
            ? []
            : [
                { name: 'logs', kind: 'directory', size: null, mode: 493, modified: 1733000000 },
                { name: 'example.js', kind: 'file', size: 18, mode: 416, modified: 1733000000 },
              ],
        };
      case 'sftp_bookmarks':
        return bookmarked ? ['/home/example'] : [];
      case 'sftp_set_bookmark':
        bookmarked = !bookmarked;
        return bookmarked ? ['/home/example'] : [];
      case 'sftp_read_text':
        return { text, revision: 'original' };
      case 'sftp_save_text':
        text = args.text!;
        return { text, revision: 'changed' };
      case 'transfer_list':
        return jobs;
      case 'transfer_upload':
        jobs = [
          {
            id: 'large',
            hostId: 'host-1',
            host: 'example@ssh.example.test:22',
            direction: 'upload',
            status: 'running',
            local: '/fixture/large.bin',
            remote: '/home/example/large.bin',
            bytes: 52428800,
            total: 135266304,
            error: null,
          },
        ];
        break;
      case 'transfer_cancel':
        jobs = jobs.map(job => ({ ...job, status: 'paused' }));
        break;
      case 'transfer_retry':
        jobs = jobs.map(job => ({ ...job, status: 'complete', bytes: job.total }));
        break;
    }
    return result;
  };
  desktop.__sftpDrop = (x, y) => {
    const handler = drop.get('tauri://drag-drop');
    if (handler !== undefined) {
      const callback = callbacks.get(handler);
      callback?.({
        event: 'tauri://drag-drop',
        id: handler,
        payload: { paths: ['/fixture/large.bin'], position: { x, y } },
      });
    }
  };
};

test('SFTP keeps a transfer available after its tab closes and resumes it from the popover', async ({
  page,
}) => {
  await connected(page);
  await page.evaluate(installFileFixture);
  const open = page.getByRole('button', { name: 'Open SFTP' });
  await expect(open).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.defer('sftp_attach'));
  await open.hover();
  await page.mouse.down();
  await expect
    .poll(() => open.evaluate(element => getComputedStyle(element, '::after').content))
    .toBe('""');
  await page.mouse.up();
  await expect(open).toBeDisabled();
  await expect(open).toHaveAttribute('aria-busy', 'true');
  await page.evaluate(() => window.anytermFixture.settle('sftp_attach'));
  await expect(
    page.getByRole('button', { name: 'Files on Example host', exact: true }),
  ).toBeFocused();
  const list = page.getByRole('region', { name: 'Files on Example host' });
  await expect(list.getByRole('row', { name: /example\.js.*640/ })).toBeVisible();

  await expect
    .poll(async () =>
      page.evaluate(() =>
        window.anytermFixture.arguments.some(
          ([command, args]) =>
            command === 'plugin:event|listen' &&
            (args as { event: string }).event === 'tauri://drag-drop',
        ),
      ),
    )
    .toBe(true);
  const bounds = (await list.boundingBox())!;
  await page.evaluate(
    ({ x, y }) =>
      (
        window as unknown as {
          __sftpDrop: (_x: number, _y: number) => void;
        }
      ).__sftpDrop(x * devicePixelRatio, y * devicePixelRatio),
    { x: bounds.x + 20, y: bounds.y + 70 },
  );
  await expect
    .poll(() =>
      page.evaluate(() =>
        window.anytermFixture.arguments
          .filter(([command]) => command === 'transfer_upload')
          .map(([, args]) => args),
      ),
    )
    .toEqual([
      expect.objectContaining({ directory: '/home/example', dropped: ['/fixture/large.bin'] }),
    ]);
  await page.getByRole('button', { name: 'Close files on Example host' }).click();
  await page.getByRole('button', { name: 'Close Example host' }).click();
  await page.getByRole('button', { name: 'Transfers' }).click();
  const popover = page.getByRole('dialog', { name: 'Transfers' });
  await expect(popover.getByRole('progressbar')).toHaveAttribute('value', '52428800');
  await popover.getByRole('button', { name: 'Cancel', exact: true }).click();
  await expect(popover.getByText('Paused')).toBeVisible();
  await popover.getByRole('button', { name: 'Resume' }).click();
  await expect(popover.getByText('Complete', { exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Transfers' })).toBeFocused();
});

test('switching between Files and a split terminal restores the active pane', async ({ page }) => {
  await connected(page);
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Split terminal' }).click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  const pane = page.getByRole('region', { name: 'Pane 2', exact: true });
  const input = pane.getByRole('textbox', { name: 'Terminal input' });
  await expect(input).toBeFocused();
  await page.getByRole('button', { name: 'Find in terminal' }).click();
  await expect(pane.getByRole('textbox', { name: 'Find in terminal' })).toBeFocused();

  await page.getByRole('button', { name: 'Open SFTP' }).click();
  await expect(
    page.getByRole('button', { name: 'Files on Example host', exact: true }),
  ).toBeFocused();
  await expect(pane).toBeHidden();
  await page.evaluate(() =>
    window.anytermFixture.terminalOutput('\r\nOutput from pane two\r\n', 1),
  );

  await page.getByRole('button', { name: 'Example host', exact: true }).click();
  await expect(input).toBeFocused();
  await expect(pane.getByRole('search')).toBeHidden();
  await expect(pane.locator('.xterm-rows')).toHaveText(/Output from pane two/);
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(call => call === 'ssh_connect')),
  ).toHaveLength(2);
});

test('SFTP editor retains changes after a failed save and returns focus to the file', async ({
  page,
}) => {
  await connected(page);
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  const file = page.getByRole('button', { name: 'example.js', exact: true });
  await file.press('Enter');
  const editor = page.getByRole('dialog', { name: 'Remote file editor' });
  await expect(editor.getByRole('textbox', { name: 'Remote file editor' })).toBeFocused();
  await editor.getByRole('button', { name: 'Find and replace' }).click();
  await expect(editor.getByRole('textbox', { name: 'Find' })).toBeFocused();
  await editor.getByRole('textbox', { name: 'Find' }).press('Escape');
  const input = editor.getByRole('textbox', { name: 'Remote file editor' });
  await input.fill('const answer = 42;');
  const save = editor.getByRole('button', { name: /^(Save|Saving…)$/ });
  await page.evaluate(() => window.anytermFixture.defer('sftp_save_text'));
  const bounds = await save.boundingBox();
  await save.click();
  await expect(save).toBeDisabled();
  expect(await save.boundingBox()).toEqual(bounds);
  await page.evaluate(() => window.anytermFixture.settle('sftp_save_text', 'SFTP_SOURCE_CHANGED'));
  await expect(editor.getByRole('alert')).toContainText('The source changed');
  await expect(input).toHaveText('const answer = 42;');
  await save.click();
  await expect(save).toBeDisabled();
  await editor.getByRole('button', { name: 'Close' }).click();
  await expect(file).toBeFocused();
});

test('Files works in a compact dark window with Chinese labels and reduced motion', async ({
  page,
}) => {
  await page.setViewportSize({ width: 570, height: 650 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await connected(page);
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: '打开 SFTP' }).click();
  const files = page.getByRole('region', { name: 'Example host 的文件' });
  await expect(files.getByRole('columnheader', { name: '权限' })).toBeVisible();
  await files.getByRole('button', { name: '书签' }).press('Enter');
  await page.getByRole('menuitem', { name: '收藏此文件夹' }).click();
  await files.getByRole('button', { name: 'logs', exact: true }).click();
  await expect(files.getByText('此文件夹为空。')).toBeVisible();
  await files.getByRole('button', { name: '书签' }).click();
  await page.getByRole('menuitem', { name: '/home/example' }).click();
  await expect(files.getByRole('button', { name: 'example.js', exact: true })).toBeVisible();
});
