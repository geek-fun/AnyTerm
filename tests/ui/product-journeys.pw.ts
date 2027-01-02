import { expect, test, type Page } from '@playwright/test';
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
  await preset.selectOption('anthropic');
  await expect(key).toHaveValue('');
  await key.fill('second-synthetic-draft');
  await preset.selectOption('ollama');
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
  await page.getByRole('tab', { name: 'Behavior & Permissions' }).click();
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
