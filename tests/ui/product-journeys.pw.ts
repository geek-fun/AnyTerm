import { expect, test, type Locator, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';
import { installFileFixture } from './sftp-fixture';

const navigate = (page: Page, name: string) =>
  page.getByRole('link', { name, exact: true }).click();
const calls = (page: Page, command: string) =>
  page.evaluate(
    key => window.anytermFixture.arguments.filter(([cmd]) => cmd === key).map(([, args]) => args),
    command,
  );
const defer = (page: Page, command: string) =>
  page.evaluate(key => window.anytermFixture.defer(key), command);
const fail = async (page: Page, command: string, count = 1) => {
  await expect.poll(() => calls(page, command)).toHaveLength(count);
  await page.evaluate(key => window.anytermFixture.settle(key, 'UNAVAILABLE'), command);
};
const setup = async (page: Page) => {
  await navigate(page, 'Settings');
  await navigate(page, 'Assistant');
};

test('chat setup starts a fresh credential draft for each provider and returns to chat', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await navigate(page, 'Agents');
  await navigate(page, 'Set up assistant');
  await page.getByRole('button', { name: 'Add provider' }).click();
  const preset = page.locator('#provider-preset');
  const key = page.locator('#provider-api-key');
  await key.fill('synthetic-draft');
  await preset.click();
  await page.getByRole('option', { name: 'Anthropic', exact: true }).click();
  await expect(key).toHaveValue('');
  await key.fill('second-synthetic-draft');
  await preset.press('Enter');
  await page.getByRole('option', { name: 'Ollama', exact: true }).click();
  await expect(key).toHaveCount(0);
  await page.locator('#provider-model').fill('local-model');
  await page.getByRole('dialog').getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const saved = await calls(page, 'save_assistant_provider_profile');
  expect(saved).toMatchObject([
    { input: { kind: 'ollama', apiKey: null, selectedModel: 'local-model' } },
  ]);
  expect(JSON.stringify(saved)).not.toContain('synthetic-draft');
  await navigate(page, 'Return to chat');
  const message = page.getByRole('textbox', { name: 'Message' });
  await page.locator('.assistant-starters button').first().click();
  await expect(message).not.toHaveValue('');
  await expect(message).toBeFocused();
  await expect(page.locator('.assistant-starters')).toHaveCount(0);
  expect(await calls(page, 'run_agent_loop')).toHaveLength(0);
  await message.fill('Explain the command first');
  await message.press('Enter');
  await expect.poll(() => calls(page, 'run_agent_loop')).toHaveLength(1);
});

test('turning off a model keeps the draft and blocks sending until it is available again', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    assistantConfig: { kind: 'ollama', model: 'local-model' },
  });
  await page.goto('/');
  await navigate(page, 'Agents');
  const message = page.getByRole('textbox', { name: 'Message' });
  await message.fill('Draft to keep');
  await setup(page);
  await expect(page.getByRole('button', { name: 'Models — ollama' })).toContainText(/1 model\b/);
  const enabled = page.getByRole('switch', { name: 'Enable or disable local-model' });
  await enabled.click();
  await expect(enabled).not.toBeChecked();
  await expect(page.getByRole('button', { name: 'Test all' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Test model local-model' })).toBeDisabled();
  await navigate(page, 'Agents');
  await expect(message).toHaveValue('Draft to keep');
  await expect(page.locator('.assistant-composer .composer-submit')).toBeDisabled();
  await message.press('Enter');
  await expect(
    page.getByText('Select or add a model before sending.', { exact: false }),
  ).toBeVisible();
  expect(await calls(page, 'run_agent_loop')).toHaveLength(0);
  await navigate(page, 'Set up assistant');
  await enabled.click();
  await expect(enabled).toBeChecked();
  await navigate(page, 'Return to chat');
  await expect(message).toHaveValue('Draft to keep');
  await expect(page.locator('.assistant-composer .composer-submit')).toBeEnabled();
});

test('model icons identify the selected provider even for identical model names', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await setup(page);
  const settings = page.locator('.assistant-settings');
  const logo = (parent: Locator) => parent.locator('img.provider-icon');
  const ollama = (await logo(settings.locator('.provider-card')).getAttribute('src')) ?? '';
  expect(ollama).toBeTruthy();
  await settings.getByRole('button', { name: 'Add provider' }).click();
  const preset = page.locator('#provider-preset');
  await preset.click();
  const studio = page.getByRole('option', { name: 'LM Studio' });
  const studioLogo = (await logo(studio).getAttribute('src')) ?? '';
  expect(studioLogo).toBeTruthy();
  expect(studioLogo).not.toEqual(ollama);
  await studio.click();
  await expect(logo(preset)).toHaveAttribute('src', studioLogo);
  await page.locator('#provider-model').fill('fixture');
  await page.getByRole('dialog').getByRole('button', { name: 'Save', exact: true }).click();
  const row = settings.locator('.model-row');
  await expect(logo(row)).toHaveAttribute('src', studioLogo);
  const active = row.getByText('Active', { exact: true });
  const star = row.getByRole('button', { name: 'Set fixture as active model' });
  await expect(active).toHaveCount(0);
  await star.click();
  await expect(star).toBeDisabled();
  await expect(active).toBeVisible();
  await navigate(page, 'Agents');
  const trigger = page.getByRole('button', { name: 'Choose model' });
  await expect(logo(trigger)).toHaveAttribute('src', studioLogo);
  await expect(trigger).toHaveAccessibleDescription('LM Studio · fixture');
  await trigger.press('Enter');
  const options = page.getByRole('option', { name: 'fixture', exact: true });
  await expect(options).toHaveCount(2);
  await expect(options.first()).toHaveAccessibleDescription('Ollama');
  await expect(options.last()).toHaveAccessibleDescription('LM Studio');
  await expect(logo(options.first())).toHaveAttribute('src', ollama);
  await expect(logo(options.last())).toHaveAttribute('src', studioLogo);
  await options.first().click();
  await expect(logo(trigger)).toHaveAttribute('src', ollama);
  await expect(trigger).toHaveAccessibleDescription('Ollama · fixture');
  await trigger.click();
  await page.getByRole('option', { name: 'glm-5.3-flash' }).click();
  await expect(logo(trigger)).toHaveAttribute('src', ollama);
  await trigger.click();
  await expect(logo(page.getByRole('option', { name: /fixture.*LM Studio/ }))).toHaveAttribute(
    'src',
    studioLogo,
  );
  await page.locator('.model-popover__search-input').fill('LM Studio');
  await expect(options).toHaveCount(1);
  await expect(logo(options)).toHaveAttribute('src', studioLogo);
});

test('all built-in provider logos load locally in the narrow dark provider selector', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 720 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.addInitScript(() => {
    localStorage.setItem('lang', 'zhCN');
    window.__ANYTERM_OHOS__ = 'phone';
  });
  await page.goto('/');
  await navigate(page, '设置');
  await navigate(page, '助手');
  await page.getByRole('button', { name: '添加服务商' }).click();
  const preset = page.locator('#provider-preset');
  await preset.press('Enter');
  const menu = page.getByRole('listbox');
  const icons = menu.locator('img.provider-icon');
  await expect(icons).toHaveCount(14);
  const urls = await icons.evaluateAll(async images =>
    Promise.all(
      images.map(async node => {
        const img = node as HTMLImageElement;
        await img.decode();
        return img.src.startsWith('data:') || new URL(img.src).origin === location.origin
          ? img.src
          : '';
      }),
    ),
  );
  expect(urls).not.toContain('');
  expect(new Set(urls).size).toBe(14);
  const gateway = menu.getByRole('option', { name: 'Custom Anthropic-Compatible' });
  await page.keyboard.press('End');
  await expect(gateway).toBeFocused();
  await expect(gateway.locator('svg.provider-icon')).toBeInViewport();
  await gateway.press('Enter');
  await expect(preset).toBeFocused();
  await expect(preset.locator('svg.provider-icon')).toBeVisible();
  await expect(preset).toContainText('Custom Anthropic-Compatible');
  expect(await preset.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(1);
});

test('Assistant settings keeps the active model and permissions on one page', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await setup(page);
  const settings = page.locator('.assistant-settings');
  for (const name of [
    'Model providers',
    'Global system prompt',
    'Default AI permissions',
    'Context & privacy',
  ]) {
    await expect(settings.getByRole('heading', { name })).toBeVisible();
  }
  await expect(settings.getByRole('tablist')).toHaveCount(0);
  await settings.getByRole('button', { name: 'Sync', exact: true }).click();
  const rows = settings.locator('.model-row');
  const show = settings.getByRole('button', { name: 'Show all (4)' });
  await expect(show).toHaveAttribute('aria-expanded', 'false');
  await expect(rows).toHaveCount(3);
  await show.press('Enter');
  await expect(rows).toHaveCount(4);
  const fewer = settings.getByRole('button', { name: 'Show fewer' });
  await expect(fewer).toHaveAttribute('aria-expanded', 'true');
  await expect(fewer).toBeFocused();
  await expect(fewer).toBeInViewport();
  const activate = settings.getByRole('button', { name: 'Set gpt-4.1-mini as active model' });
  await activate.click();
  await expect(activate).toBeDisabled();
  await fewer.click();
  await expect(rows).toHaveCount(3);
  await expect(activate).toBeVisible();
  const search = settings.getByRole('searchbox');
  await search.fill('glm-5.3');
  await expect(rows).toHaveCount(1);
  await settings.getByRole('button', { name: 'Add prompt', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
  await expect(search).toHaveValue('glm-5.3');
  await settings.getByRole('button', { name: 'Add model', exact: true }).click();
  const newModel = settings.locator('#assistant-new-model');
  await newModel.fill('local-model');
  await newModel.press('Enter');
  await expect(rows).toHaveCount(3);
  await expect(settings.getByText('local-model', { exact: true })).toBeVisible();
  await expect(activate).toBeVisible();
  await expect(search).toHaveValue('');
});

test('the narrow Chinese Assistant page scrolls from providers to privacy without overflow', async ({
  page,
}) => {
  await page.setViewportSize({ width: 320, height: 720 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.addInitScript(() => {
    localStorage.setItem('lang', 'zhCN');
    window.__ANYTERM_OHOS__ = 'phone';
  });
  await page.goto('/');
  await navigate(page, '设置');
  await navigate(page, '助手');
  const settings = page.locator('.assistant-settings');
  await expect(settings.getByRole('heading', { name: '模型服务商' })).toBeInViewport();
  await settings.getByRole('button', { name: '同步', exact: true }).click();
  const expand = settings.getByRole('button', { name: '显示全部（4）' });
  await expand.click();
  await settings.getByRole('button', { name: '收起模型列表' }).press('Space');
  await expect(expand).toBeFocused();
  const privacy = settings.getByRole('heading', { name: '上下文与隐私' });
  await privacy.scrollIntoViewIfNeeded();
  await expect(privacy).toBeInViewport();
  expect(
    await page.locator('.settings-panel').evaluate(el => el.scrollWidth - el.clientWidth),
  ).toBeLessThanOrEqual(1);
});

test('failed assistant and safety reads cannot overwrite settings and failed changes roll back', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await defer(page, 'list_assistant_providers');
  await navigate(page, 'Agents');
  await fail(page, 'list_assistant_providers');
  await expect(page.getByRole('link', { name: 'Set up assistant' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(page.getByRole('textbox', { name: 'Message' })).toBeVisible();
  const configReads = (await calls(page, 'get_assistant_config')).length;
  await defer(page, 'get_assistant_config');
  await defer(page, 'get_assistant_command_rules');
  await setup(page);
  await fail(page, 'get_assistant_config', configReads + 1);
  await fail(page, 'get_assistant_command_rules');
  await expect(page.getByRole('button', { name: 'Add provider' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Model providers' })).toBeVisible();
  await page.getByText('Custom blocked patterns (Regex)', { exact: true }).click();
  await expect(page.locator('#assistant-command-rules')).toBeDisabled();
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(page.locator('#assistant-command-rules')).toBeEnabled();
  expect(await calls(page, 'save_assistant_command_rules')).toHaveLength(0);
  await page.getByText('Execution limits', { exact: true }).click();
  const iterations = page.locator('#limit-iterations');
  await expect(iterations).toHaveValue('8');
  await defer(page, 'save_assistant_config');
  await iterations.fill('25');
  await iterations.press('Tab');
  await fail(page, 'save_assistant_config');
  await expect(iterations).toHaveValue('8');
  await expect(iterations).toBeEnabled();
  await expect(page.locator('.assistant-settings [role=alert]')).toBeInViewport();
});

test('a failed client access change restores the confirmed checkbox', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await navigate(page, 'Agents');
  await page.getByRole('button', { name: 'Client access' }).click();
  const enabled = page.getByRole('checkbox', { name: 'Enable local MCP clients' });
  await defer(page, 'save_mcp_access');
  await enabled.click();
  await fail(page, 'save_mcp_access');
  await expect(enabled).not.toBeChecked();
  await expect(page.getByText('Could not save client access. Try again.')).toBeVisible();
});

test('an empty monitor adds the first SSH target and returns without silently connecting', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { initialHostRecords: [] });
  await page.goto('/');
  await navigate(page, 'Monitoring');
  await navigate(page, 'Add SSH host');
  const editor = page.getByRole('dialog', { name: 'Add host' });
  await editor.getByLabel('Display name', { exact: true }).fill('First target');
  await editor.getByLabel('Host address', { exact: true }).fill('first.example.test');
  await editor.getByLabel('Username', { exact: true }).fill('ops');
  await editor.getByRole('button', { name: 'Save', exact: true }).click();
  await page.getByRole('button', { name: 'Add hosts' }).click();
  await expect(page.getByRole('dialog')).toContainText('First target');
  expect(await calls(page, 'ssh_connect')).toHaveLength(0);
  expect(await calls(page, 'ssh_monitor_start')).toHaveLength(0);
});

test('a host without a connection can add a specific protocol in one step', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {
    initialHostRecords: [
      {
        id: 'empty',
        name: 'Empty',
        address: 'empty.example.test',
        tags: [],
        favorite: false,
        revision: 1,
        updatedAt: 1,
        connections: [],
      },
    ],
  });
  await page.goto('/');
  await page.getByRole('button', { name: 'Add connection' }).click();
  await page.getByRole('menuitem', { name: 'RDP' }).click();
  await expect(page.getByRole('dialog').getByLabel('Windows account')).toBeVisible();
  expect(await calls(page, 'desktop_open')).toHaveLength(0);
});

test('SFTP retries bookmark loading and current directory refresh independently', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await page.evaluate(installFileFixture);
  await defer(page, 'sftp_bookmarks');
  await page.getByRole('button', { name: 'Open SFTP' }).click();
  const list = page.getByRole('region', { name: 'Files on Example host' });
  await fail(page, 'sftp_bookmarks');
  await expect(list.getByText('Could not load bookmarks.', { exact: false })).toBeVisible();
  await list.getByRole('button', { name: 'Retry' }).click();
  await expect.poll(() => calls(page, 'sftp_bookmarks')).toHaveLength(2);
  expect(await calls(page, 'sftp_list')).toHaveLength(1);
  await defer(page, 'sftp_list');
  await list.getByRole('button', { name: 'Refresh folder' }).click();
  await fail(page, 'sftp_list', 2);
  await list.getByRole('button', { name: 'Retry' }).click();
  await expect(list.getByRole('alert')).toHaveCount(0);
  const reads = await calls(page, 'sftp_list');
  expect(reads).toHaveLength(3);
  expect(reads[2]).toEqual(reads[1]);
});

test('monitoring distinguishes a failed refresh from an empty host list', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await expect(page.locator('.host-card')).toBeVisible();
  const reads = (await calls(page, 'list_host_records')).length;
  await defer(page, 'list_host_records');
  await navigate(page, 'Monitoring');
  await fail(page, 'list_host_records', reads + 1);
  await expect(page.getByText(/Could not load saved hosts/)).toBeVisible();
  await expect(page.getByText('No watched hosts')).toHaveCount(0);
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Add hosts' })).toBeEnabled();
});
test('failed audit read with no rows has an explicit retry and cannot export', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await navigate(page, 'Agents');
  await defer(page, 'list_ai_audit_log');
  await page.getByRole('button', { name: 'Audit log', exact: true }).click();
  await fail(page, 'list_ai_audit_log');
  await expect(page.getByText(/Could not refresh the audit log/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Export JSON' })).toBeDisabled();
  await page.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect.poll(() => calls(page, 'list_ai_audit_log')).toHaveLength(2);
  await expect(page.getByText(/Could not refresh the audit log/)).toHaveCount(0);
  expect(await calls(page, 'export_ai_audit_log')).toHaveLength(0);
});
