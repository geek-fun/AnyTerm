import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const toggle = (page: Page) => page.getByRole('button', { name: 'Toggle Assistant panel' });
const chat = (page: Page) => page.getByRole('region', { name: 'Assistant', exact: true });
const message = (page: Page) => chat(page).getByRole('textbox', { name: 'Message' });
const target = (page: Page) => chat(page).getByRole('combobox', { name: 'Assistant target' });
const nav = (page: Page, name: string) => page.getByRole('link', { name, exact: true }).click();
const requests = (page: Page) =>
  page.evaluate(() =>
    window.anytermFixture.arguments
      .filter(([cmd]) => cmd === 'run_agent_loop')
      .map(([, args]) => (args as { request: Record<string, unknown> }).request),
  );

test('one assistant moves from Hosts to the window bar with drafts, searchable history and no automatic SSH', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  const button = toggle(page);
  await button.hover();
  await page.mouse.down();
  await expect
    .poll(() => button.evaluate(el => getComputedStyle(el, '::after').content))
    .toBe('""');
  await page.mouse.up();
  await expect(page.locator('.keychains-shell-header')).toBeHidden();
  await expect(target(page).locator('option:checked')).toHaveText('Select terminal');
  await message(page).fill('First question');
  await nav(page, 'Open Agents');
  await expect(button).toHaveCount(0);
  await expect(message(page)).toHaveValue('First question');
  await expect(page.getByRole('banner').getByRole('button', { name: 'New chat' })).toBeVisible();
  await expect(chat(page)).toBeVisible();
  expect((await chat(page).boundingBox())!.y).toBe(40);
  await page.evaluate(() => window.anytermFixture.defer('run_agent_loop'));
  await message(page).press('Enter');
  await expect(chat(page).getByRole('button', { name: 'Stop', exact: true })).toBeEnabled();
  await expect(message(page)).toBeDisabled();
  await expect(page.getByRole('button', { name: 'New chat' })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('run_agent_loop'));
  const row = page.getByRole('option', { name: /First question/ });
  await expect(row).toBeVisible();
  expect(await requests(page)).toEqual([
    {
      message: 'First question',
      connectionId: 'anyterm:workspace',
      sessionId: expect.stringMatching(/^chat-/),
    },
  ]);
  await expect(chat(page).getByRole('button', { name: 'Attach terminal output' })).toHaveCount(0);
  await expect(chat(page).getByRole('button', { name: 'Run', exact: true })).toHaveCount(0);
  const search = page.getByPlaceholder('Search chats…');
  await search.fill('Other');
  await expect(row).toBeHidden();
  await expect(page.getByText('No matching chats.')).toBeVisible();
  await search.clear();
  await page.getByRole('button', { name: 'New chat' }).click();
  await expect(chat(page).getByText('How can I help?')).toBeVisible();
  await expect(page.getByRole('listbox', { name: 'Chat history' }).getByRole('option')).toHaveCount(
    1,
  );
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'create_assistant_session',
  );
  await row.click();
  await expect(chat(page).getByText('First question')).toBeVisible();
  await nav(page, 'Monitoring');
  for (const name of ['Monitoring', 'Settings', 'Hosts']) {
    if (name !== 'Monitoring') await nav(page, name);
    await button.press('Enter');
    await expect(chat(page).getByText('First question')).toBeVisible();
    await message(page).press('Escape');
    await expect(button).toBeFocused();
    await expect(chat(page)).toBeHidden();
  }
  await expect(page.locator('.keychains-shell-header')).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('ssh_connect');
});

test('a pending SSH approval moves to Agents and its original thread remains readable after the terminal closes', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await nav(page, 'Agents');
  await target(page).selectOption('connect:host-1');
  await expect(message(page)).toBeEnabled();
  await expect(target(page).locator('option:checked')).toContainText('Example host');
  const id = await target(page).inputValue();
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      confirmTool: {
        toolName: 'anyterm__run_command',
        command: 'pwd',
        riskLevel: 'elevated',
        explanation: 'Inspect path.',
      },
      markdown: 'Directory inspected.',
    }),
  );
  await message(page).fill('Inspect path');
  await message(page).press('Enter');
  const approval = chat(page).getByRole('region', { name: 'Approval required' });
  await expect(approval).toBeVisible();
  await nav(page, 'Open Agents');
  await expect(approval.getByText('pwd')).toBeVisible();
  await approval.getByRole('button', { name: 'Allow once' }).click();
  await expect(chat(page).getByText('Directory inspected.')).toBeVisible();
  await expect(page.getByRole('option', { name: /Inspect path/ })).toBeVisible();
  expect(await requests(page)).toEqual([
    { connectionId: 'host-1', sessionId: id, message: 'Inspect path' },
  ]);
  await page.getByRole('button', { name: 'New chat' }).click();
  await message(page).fill('Later question');
  await message(page).press('Enter');
  await expect(page.getByRole('option', { name: /Later question/ })).toBeVisible();
  await page.locator('#workspace-switcher').click();
  await page.locator('.picker-select').click();
  await page.getByRole('button', { name: 'Close Example host', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Hosts', exact: true })).toBeVisible();
  await nav(page, 'Agents');
  await page.getByRole('option', { name: /Inspect path/ }).click();
  await expect(chat(page).getByText('Inspect path', { exact: true })).toBeVisible();
  await expect(chat(page).getByText(/Read-only history/)).toBeVisible();
  await expect(message(page)).toHaveCount(0);
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_connect')),
  ).toHaveLength(1);
  await target(page).selectOption('connect:host-1');
  await expect(message(page)).toBeEnabled();
  await expect(target(page)).not.toHaveValue(id);
  await expect(chat(page).getByText('Inspect path', { exact: true })).toBeVisible();
  await expect(chat(page).getByText('Later question', { exact: true })).toHaveCount(0);
  expect(await requests(page)).toHaveLength(2);
});

test('a monitored host supplies its live terminal and switching away never redirects the draft', async ({
  page,
}) => {
  await page.addInitScript(() => localStorage.setItem('monitoring-watched-hosts', '["host-1"]'));
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await nav(page, 'Monitoring');
  await toggle(page).click();
  await expect(target(page).locator('option:checked')).toContainText('Example host');
  await message(page).fill('Only here');
  await nav(page, 'Settings');
  await expect(message(page)).toHaveValue('');
  await expect(target(page).locator('option:checked')).toHaveText('Select terminal');
  await nav(page, 'Monitoring');
  await expect(message(page)).toHaveValue('Only here');
});

test('the narrow terminal composer grows with the draft and waits for IME confirmation', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1190, height: 730 });
  await page.addInitScript(() => localStorage.setItem('anyterm.terminalDock.width', '280'));
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await toggle(page).click();
  await expect(target(page).locator('option:checked')).toContainText('Example host');
  const input = message(page);
  await input.click();
  await page.keyboard.insertText('检查');
  const height = () => input.evaluate(el => el.clientHeight);
  const short = await height();
  await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
  await input.press('Shift+Enter');
  await expect(input).toHaveValue('检查\n');
  await input.fill('检查\n内存\n磁盘\n负载');
  await expect.poll(height).toBeGreaterThan(short);
  await input.fill('检查负载');
  await expect.poll(height).toBe(short);
  expect(await requests(page)).toHaveLength(0);
  const bar = chat(page).locator('.assistant-composer-bar');
  const positions = await bar.evaluate(el => {
    const rects = Array.from(el.children, c => c.getBoundingClientRect()).filter(r => r.height);
    const centers = rects.map(r => r.top + r.height / 2);
    return {
      overflow: el.scrollWidth - el.clientWidth,
      shift: Math.max(...centers) - Math.min(...centers),
    };
  });
  expect(positions.overflow).toBe(0);
  expect(positions.shift).toBeLessThanOrEqual(1);
  await input.press('Enter');
  await expect.poll(() => requests(page)).toHaveLength(1);
});

test('Send becomes Stop in place and stays disabled while cancellation is pending', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await nav(page, 'Agents');
  await message(page).fill('Check uptime');
  await page.evaluate(() => window.anytermFixture.defer('run_agent_loop'));
  const send = chat(page).getByRole('button', { name: 'Send', exact: true });
  await send.hover();
  const rect = (await send.boundingBox())!;
  expect(rect.width).toBe(rect.height);
  await page.mouse.down();
  await expect.poll(() => send.evaluate(el => getComputedStyle(el, '::after').content)).toBe('""');
  await page.mouse.up();
  const stop = chat(page).getByRole('button', { name: 'Stop', exact: true });
  await expect(stop).toBeEnabled();
  expect(await stop.boundingBox()).toEqual(rect);
  await stop.click();
  await expect(chat(page).getByRole('button', { name: 'Stopping…' })).toBeDisabled();
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'cancel_agent_loop')),
  ).toHaveLength(1);
  await page.evaluate(() => window.anytermFixture.settle('run_agent_loop', 'cancelled'));
  await expect(message(page)).toBeEnabled();
  await expect(send).toBeVisible();
});

test('compact Chinese chat uses the window bar for history and keeps a single composer', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 780 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => {
    localStorage.setItem('lang', 'zhCN');
    window.__ANYTERM_OHOS__ = 'phone';
  });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await page.locator('#terminal-assistant-toggle').click();
  const input = page.locator('.assistant-textarea:visible');
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      confirmTool: {
        toolName: 'anyterm__list_connections',
        command: '',
        arguments: {},
        riskLevel: 'safe',
        explanation: '',
      },
    }),
  );
  await input.fill('查找主机');
  await page.locator('.terminal-dock-header a').click();
  await expect(input).toHaveValue('查找主机');
  await input.press('Enter');
  await expect(page.getByText('列出已授权主机', { exact: true })).toBeVisible();
  await expect(page.getByText(/允许向模型提供已授权的 SSH 连接名称和 ID/)).toBeVisible();
  await expect(page.getByText('{}', { exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: '允许一次', exact: true }).click();
  await expect(input).toBeEnabled();
  const history = page.getByRole('banner').getByRole('button', { name: '聊天记录' });
  await history.click();
  await expect(page.getByRole('option', { name: /查找主机/ })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(history).toBeFocused();
  await page.setViewportSize({ width: 320, height: 660 });
  await expect(input).toBeInViewport();
  expect(
    await page
      .locator('.assistant-composer-bar:visible')
      .evaluate(el => el.scrollWidth - el.clientWidth),
  ).toBe(0);
  expect(await page.getByRole('banner').evaluate(el => el.scrollWidth - el.clientWidth)).toBe(0);
});

test('history actions persist across the sidebar and full page', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await nav(page, 'Agents');
  await message(page).fill('Check uptime');
  await message(page).press('Enter');
  const actions = (title: string) => page.getByRole('button', { name: 'Actions for ' + title });
  const choose = async (name: string) => {
    await actions('Server notes').click();
    await page.getByRole('menuitem', { name, exact: true }).click();
  };
  await actions('Check uptime').click();
  await page.getByRole('menuitem', { name: 'Rename thread' }).click();
  const rename = page.getByRole('textbox', { name: 'Rename thread' });
  await rename.fill('Server notes');
  await rename.press('Enter');
  await choose('Pin thread');
  await expect(page.getByRole('option', { name: /Server notes/ }).locator('svg')).toBeVisible();
  await choose('Archive thread');
  await expect(actions('Server notes')).toBeHidden();
  await nav(page, 'Hosts');
  await toggle(page).click();
  await page.getByRole('button', { name: 'Chat history' }).click();
  await page.getByRole('checkbox', { name: 'Show archived' }).check();
  await choose('Unarchive thread');
  await choose('Delete thread');
  await page.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(actions('Server notes')).toBeHidden();
  await page.keyboard.press('Escape');
  await nav(page, 'Open Agents');
  await expect(chat(page).getByText('Check uptime')).toHaveCount(0);
  await expect(actions('Server notes')).toHaveCount(0);
});
