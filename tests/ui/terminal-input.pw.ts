import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const button = (page: Page, name: string) => page.getByRole('button', { name, exact: true });
const draft = (page: Page) => page.getByRole('textbox', { name: 'Command draft' });
const live = (page: Page) =>
  page.locator('.terminal-pane[data-focused="true"] .xterm-helper-textarea');
const connect = async (page: Page) => {
  await page.addInitScript(installDesktopFixture, { assistant: true, echoTerminalInput: true });
  await page.goto('/');
  await button(page, 'Connect to Example host').click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
};
const output = (page: Page, data: string, pane = 0) =>
  page.evaluate(([message, index]) => window.anytermFixture.terminalOutput(message, index), [
    data,
    pane,
  ] as const);
const writes = (page: Page) =>
  page.evaluate(() =>
    window.anytermFixture.arguments
      .filter(([cmd]) => cmd === 'ssh_write')
      .map(([, args]) => (args as { data: string }).data),
  );
const prompt = '\r\n\x1b]133;A\x07lab$ \x1b]133;B\x07';

test('desktop draft owns IME, survives switches, keeps terminal reports and sends exactly once', async ({
  page,
}) => {
  await connect(page);
  await expect(live(page)).toBeFocused();
  const toggle = button(page, 'Command Mode');
  await toggle.hover();
  await page.mouse.down();
  await expect
    .poll(() => toggle.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  await expect(draft(page)).toBeFocused();
  await draft(page).fill('echo 中文');
  await expect(button(page, 'Run')).toBeDisabled();
  await toggle.click();
  await expect(live(page)).toBeFocused();
  await toggle.focus();
  await toggle.press('Enter');
  await expect(draft(page)).toHaveValue('echo 中文');
  await output(page, prompt);
  await expect(button(page, 'Run')).toBeEnabled();
  await page.clock.install();
  await draft(page).dispatchEvent('compositionstart');
  await draft(page).press('Control+Enter');
  await expect(button(page, 'Run')).toBeDisabled();
  await draft(page).evaluate(field => {
    field.dispatchEvent(new CompositionEvent('compositionend', { data: '中文', bubbles: true }));
    field.dispatchEvent(
      new KeyboardEvent('keydown', {
        key: 'Enter',
        ctrlKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
  });
  // A deliberate retry must fall outside the 100 ms IME commit guard.
  await page.clock.fastForward(101);
  expect(await writes(page)).toEqual([]);
  await output(page, '\x1b[6n');
  await expect
    .poll(async () => (await writes(page)).map(data => data.slice(0, 2)))
    .toEqual(['\x1b[']);
  expect((await writes(page))[0].slice(2)).toMatch(/^\d+;\d+R$/);
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  const run = button(page, 'Run');
  const rect = await run.boundingBox();
  await run.click();
  await expect(page.locator('.command-actions [aria-busy="true"]')).toBeVisible();
  await expect(toggle).toBeDisabled();
  await page.keyboard.press('Control+Enter');
  expect(await page.locator('.command-actions button').last().boundingBox()).toEqual(rect);
  await page.evaluate(() => window.anytermFixture.settle('ssh_write', 'failed'));
  await expect(page.getByText(/Could not confirm delivery/)).toBeVisible();
  await expect(draft(page)).toHaveValue('echo 中文');
  expect(await writes(page)).toHaveLength(2);
  await output(page, '\x1b]133;D;1\x07' + prompt);
  await expect(run).toBeEnabled();
  await draft(page).press('Control+Enter');
  await expect(draft(page)).toHaveValue('');
  expect((await writes(page)).slice(1)).toEqual(Array(2).fill('\x1b[200~echo 中文\x1b[201~\r'));
});

test('multiline edits require review and cannot execute over a partial line or in an alternate buffer', async ({
  page,
}) => {
  await connect(page);
  await output(page, prompt);
  await expect(page.locator('.xterm-rows')).toContainText('lab$');
  await live(page).press('a');
  await button(page, 'Command Mode').click();
  await draft(page).fill('echo one\necho two');
  await expect(button(page, 'Run')).toBeDisabled();
  await output(page, '\x1b[?1049h\x1b[?2004l');
  await expect(button(page, 'Insert')).toBeDisabled();
  await output(page, '\x1b[?1049l\x1b[?2004h');
  await button(page, 'Insert').click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('echo two');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(draft(page)).toBeFocused();
  await button(page, 'Insert').click();
  await dialog.getByRole('button', { name: 'Insert', exact: true }).click();
  await expect(live(page)).toBeFocused();
  expect(await writes(page)).toEqual(['a', '\x1b[200~echo one\recho two\x1b[201~']);
});

test('split drafts stay local even with broadcast enabled and cannot survive a disconnect as writes', async ({
  page,
}) => {
  await connect(page);
  await button(page, 'Split terminal').click();
  await page.getByRole('menuitem', { name: 'Split right' }).click();
  await button(page, 'Broadcast').click();
  await button(page, 'Pane 2').click();
  await button(page, 'Command Mode').click();
  await draft(page).fill('right');
  await button(page, 'Pane 1').click();
  await button(page, 'Command Mode').click();
  await page.locator('.terminal-pane[data-focused="true"] .command-editor textarea').fill('left');
  await page
    .locator('.terminal-pane[data-focused="true"]')
    .getByRole('button', { name: 'Insert', exact: true })
    .click();
  await expect.poll(() => writes(page)).toEqual(['\x1b[200~left\x1b[201~']);
  await button(page, 'Pane 2').click();
  await expect(draft(page)).toHaveValue('right');
  await page.evaluate(() => window.anytermFixture.localExit(1));
  await expect(draft(page)).toBeDisabled();
  await expect(button(page, 'Insert')).toBeDisabled();
  expect(await writes(page)).toHaveLength(1);
});

test('touch input uses one committed edit, virtual modifiers and application arrows', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'platform', { value: 'MacIntel' });
    Object.defineProperty(navigator, 'maxTouchPoints', { value: 5 });
  });
  await page.setViewportSize({ width: 820, height: 580 });
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
  await connect(page);
  await expect(draft(page)).toBeHidden();
  await expect(live(page)).toBeFocused();
  await button(page, 'Command Mode').click();
  await draft(page).fill('pwd');
  await draft(page).press('Enter');
  expect(await writes(page)).toEqual([]);
  await button(page, 'Terminal Mode').click();
  await expect(live(page)).toBeFocused();
  await live(page).pressSequentially('hello');
  await button(page, 'Ctrl').click();
  await expect(button(page, 'Ctrl')).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.type('d');
  await expect(button(page, 'Ctrl')).toHaveAttribute('aria-pressed', 'false');
  await live(page).evaluate(element => {
    const field = element as HTMLTextAreaElement;
    field.value = '\u00a0';
    field.dispatchEvent(new InputEvent('input', { data: field.value, bubbles: true }));
    field.dispatchEvent(new CompositionEvent('compositionstart', { bubbles: true }));
    field.value = 'zhong';
    field.dispatchEvent(
      new InputEvent('input', { data: field.value, isComposing: true, bubbles: true }),
    );
    field.value = '中文';
    field.dispatchEvent(
      new CompositionEvent('compositionend', { data: field.value, bubbles: true }),
    );
    field.dispatchEvent(new InputEvent('input', { data: field.value, bubbles: true }));
  });
  await output(page, '\x1b[?1h');
  await button(page, 'Up arrow').click();
  await button(page, 'Ctrl+C').click();
  await button(page, 'Alt').click();
  await button(page, 'Command Mode').click();
  await expect(draft(page)).toHaveValue('pwd\n');
  await button(page, 'Terminal Mode').click();
  await expect(button(page, 'Alt')).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(async () => (await writes(page)).join('')).toBe('hello\x04 中文\x1bOA\x03');
});

test('history, selected text replacement and reviewed AI suggestions stay in the draft', async ({
  page,
}) => {
  await page.addInitScript(() =>
    sessionStorage.setItem(
      'fixture-history',
      JSON.stringify([
        { id: 1, hostId: 'host-1', hostName: 'Example host', command: 'echo history' },
      ]),
    ),
  );
  await connect(page);
  await button(page, 'Command Mode').click();
  await draft(page).fill('echo');
  await expect(page.locator('.draft-suggestion')).toContainText('history');
  await draft(page).press('Alt+ArrowRight');
  await expect(draft(page)).toHaveValue('echo history');
  await draft(page).evaluate(el => (el as HTMLTextAreaElement).setSelectionRange(5, 12));
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  const panel = page.getByRole('region', { name: 'Assistant' });
  await panel.getByRole('textbox', { name: 'Message' }).fill('How do I see my current directory?');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await panel.getByRole('button', { name: 'Insert', exact: true }).click();
  await expect(draft(page)).toHaveValue('echo pwd');
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(key => key === 'validate_assistant_suggestion'),
    ),
  ).toHaveLength(1);
  expect(await writes(page)).toEqual([]);
});

test('compact Chinese touch layout keeps the draft in view and respects reduced motion', async ({
  page,
}) => {
  await page.addInitScript(() => {
    localStorage.lang = 'zhCN';
    Object.defineProperty(navigator, 'userAgent', { value: 'iPhone' });
  });
  await page.setViewportSize({ width: 390, height: 480 });
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'light' });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: /连接 Example host/ }).click();
  const editor = page.getByRole('textbox', { name: '命令草稿' });
  await expect(editor).toBeEnabled();
  await editor.fill('中文');
  for (const item of [
    editor,
    button(page, '插入'),
    button(page, '执行'),
    button(page, '终端模式'),
  ]) {
    await expect(item).toBeInViewport({ ratio: 1 });
  }
  await button(page, '终端模式').click();
  await expect(button(page, '向上')).toBeVisible();
  await button(page, '命令模式').click();
  await expect(editor).toHaveValue('中文');
  expect(await writes(page)).toEqual([]);
});

test('mobile submission keeps the keyboard target and protects later non-cancellable edits', async ({
  page,
}) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'userAgent', { value: 'iPad' }));
  await connect(page);
  await output(page, prompt);
  await button(page, 'Command Mode').click();
  await draft(page).fill('pwd');
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  await button(page, 'Run').click();
  await expect(draft(page)).toBeFocused();
  await expect(draft(page)).toHaveAttribute('aria-busy', 'true');
  await expect(draft(page)).toHaveJSProperty('readOnly', false);
  await page.keyboard.type('x');
  await expect(draft(page)).toHaveValue('pwd');
  await draft(page).evaluate(element => {
    const field = element as HTMLTextAreaElement;
    field.value = '新输入';
    field.dispatchEvent(
      new InputEvent('input', { data: field.value, bubbles: true, cancelable: false }),
    );
  });
  await page.evaluate(() => window.anytermFixture.settle('ssh_write'));
  await expect(draft(page)).toHaveAttribute('aria-busy', 'false');
  await expect(draft(page)).toHaveValue('新输入');
  expect(await writes(page)).toEqual(['\x1b[200~pwd\x1b[201~\r']);
});

test('queued drafts never follow a tab change or an intervening change in paste mode', async ({
  page,
}) => {
  await connect(page);
  await button(page, 'Command Mode').click();
  await output(page, prompt);
  await draft(page).fill('pwd');
  await expect(button(page, 'Run')).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  await output(page, '\x1b[6n');
  await expect.poll(() => writes(page)).toHaveLength(1);
  await button(page, 'Run').click();
  await output(page, '\x1b[?2004l\r\nchanged');
  await expect(page.locator('.xterm-rows')).toContainText('changed');
  await page.evaluate(() => window.anytermFixture.settle('ssh_write'));
  await expect(page.getByText(/Could not confirm delivery/)).toBeVisible();
  await expect(draft(page)).toHaveValue('pwd');
  expect(await writes(page)).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.defer('ssh_write'));
  await output(page, '\x1b[6n');
  await expect.poll(() => writes(page)).toHaveLength(2);
  await button(page, 'Insert').click();
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.evaluate(() => window.anytermFixture.settle('ssh_write'));
  await page.locator('#workspace-switcher').click();
  await page.locator('.picker-select').click();
  await expect(draft(page)).toHaveValue('pwd');
  expect(await writes(page)).toHaveLength(2);
});
