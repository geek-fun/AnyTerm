import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture, replaceRemoteEditorText } from './sftp-fixture';

const connected = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: /Connect to Example host|连接 Example host/ }).click();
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
  await replaceRemoteEditorText(input, 'const answer = 42;');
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

test('an editor opened before a shell hop checks the current destination at save time', async ({
  page,
}) => {
  await connected(page);
  await page.evaluate(installFileFixture);
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  await page.getByRole('button', { name: 'example.js', exact: true }).press('Enter');
  const editor = page.getByRole('dialog', { name: 'Remote file editor' });
  await replaceRemoteEditorText(
    editor.getByRole('textbox', { name: 'Remote file editor' }),
    'updated',
  );
  await page.evaluate(() =>
    window.anytermFixture.terminalOutput('\x1b]7;file://other.example.test/tmp\x07'),
  );
  await expect(page.getByText('Terminal context differs from Files target').first()).toBeAttached();
  const save = editor.getByRole('button', { name: 'Save', exact: true });
  await save.click();
  const warning = page.getByRole('dialog', { name: 'Terminal context differs from Files target' });
  await expect(warning).toBeVisible();
  const saves = () =>
    page.evaluate(() => window.anytermFixture.calls.filter(cmd => cmd === 'sftp_save_text').length);
  expect(await saves()).toBe(0);
  await warning.getByRole('button', { name: 'Cancel' }).click();
  await save.click();
  await warning.getByRole('button', { name: /Confirm destination/ }).click();
  await expect.poll(saves).toBe(1);
});

test('a double click cannot approve an uncertain upload and closing clears confirmation', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    initialTransfers: [
      {
        id: 'upload',
        hostId: 'host-1',
        host: 'example.test',
        direction: 'upload',
        status: 'failed',
        local: '/local/note',
        remote: '/remote/note',
        bytes: 10,
        total: 10,
        uncertain: true,
        error: 'SFTP_RESULT_UNCERTAIN',
      },
    ],
  });
  await page.goto('/');
  const transfers = page.getByRole('button', { name: 'Transfers', exact: true });
  await transfers.click();
  const retry = page.getByRole('button', { name: 'Retry', exact: true });
  const confirm = page.getByRole('button', { name: /Confirm destination/ });
  await retry.dblclick();
  await expect(confirm).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('transfer_retry');
  await page.keyboard.press('Escape');
  await transfers.click();
  await expect(confirm).toHaveCount(0);
  await expect(retry).toBeEnabled();
  await retry.press('Enter');
  await expect(confirm).toBeFocused();
  await confirm.press('Enter');
  await expect
    .poll(() =>
      page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'transfer_retry').length),
    )
    .toBe(1);
});
