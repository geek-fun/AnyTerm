import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('assistant binds IPC to a host ID and inserts a reviewed command without Enter', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  const panel = page.getByRole('region', { name: 'Assistant' });
  await expect(panel.getByRole('textbox', { name: 'Message' })).toBeEnabled();
  await panel.getByRole('button', { name: 'Attach terminal output' }).click();
  await expect(panel.getByText('API_TOKEN=[redacted]', { exact: false })).toBeVisible();
  await panel.getByRole('textbox', { name: 'Message' }).fill('How do I see my current directory?');
  await page.evaluate(() => window.anytermFixture.defer('run_agent_loop'));
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(panel.getByRole('button', { name: 'Sending…' })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('run_agent_loop'));
  await expect(panel.getByText('Show the current directory.')).toBeVisible();
  await expect(panel.getByText('Context 120 / 4000 tokens')).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('compact_agent_session'));
  await panel.getByRole('button', { name: 'Compact context' }).click();
  await expect(panel.getByRole('button', { name: 'Compacting context…' })).toBeDisabled();
  await expect(panel.getByRole('textbox', { name: 'Message' })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('compact_agent_session'));
  await expect(panel.getByText('Context 45 / 4000 tokens')).toBeVisible();
  await panel.getByRole('button', { name: 'Insert', exact: true }).click();
  await expect(panel.getByRole('status')).toContainText('Inserted');

  const calls = await page.evaluate(() => window.anytermFixture.arguments);
  const connect = calls.find(([command]) => command === 'ssh_connect')?.[1] as {
    args: Record<string, unknown>;
  };
  const agent = calls.find(([command]) => command === 'run_agent_loop')?.[1] as {
    request: Record<string, unknown>;
  };
  expect(Object.keys(connect.args).sort()).toEqual(['cols', 'connectionId', 'rows', 'sessionId']);
  expect(agent.request).toEqual({
    connectionId: 'host-1',
    sessionId: connect.args.sessionId,
    message: 'How do I see my current directory?',
    excerpt: 'API_TOKEN=[redacted]\nexample error',
  });
  expect(calls.filter(([command]) => command === 'compact_agent_session')).toEqual([
    ['compact_agent_session', { connectionId: 'host-1', sessionId: connect.args.sessionId }],
  ]);
  const writes = calls.filter(([command]) => command === 'ssh_write');
  expect(writes).toEqual([
    ['ssh_write', { sessionId: connect.args.sessionId, data: '\x1b[200~pwd\x1b[201~' }],
  ]);

  await page.getByRole('button', { name: 'Activity', exact: true }).click();
  await page.getByRole('button', { name: 'Assistant', exact: true }).click();
  await expect(panel.getByText('Show the current directory.')).toBeVisible();
});

test('MCP access starts off and grants each capability separately', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Client access' }).click();
  const enable = page.getByRole('checkbox', { name: 'Enable local MCP clients' });
  await expect(enable).not.toBeChecked();
  await enable.check();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await page.getByRole('checkbox', { name: 'Read terminal output' }).check();
  await expect(page.getByRole('checkbox', { name: 'Open terminal' })).not.toBeChecked();
  await expect(page.getByRole('checkbox', { name: 'Request SSH commands' })).not.toBeChecked();
  await enable.uncheck();
  await expect(page.getByText('Off', { exact: true })).toBeVisible();
});

test('MCP review keeps command approval explicit and bound to the requested terminal', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  const review = page.getByRole('region', { name: 'Request review' });
  await expect(review.getByRole('button', { name: 'Approve once' })).toBeHidden();
  await page.evaluate(() => window.anytermFixture.requestCommand());
  await expect(review.getByText('ssh.example.test:22', { exact: true })).toBeVisible();
  await expect(review.locator('pre')).toHaveText('pwd');
  await expect(review.getByText('Fixture MCP')).toBeVisible();
  const responses = () =>
    page.evaluate(() =>
      window.anytermFixture.arguments.filter(([command]) => command === 'resolve_mcp_request'),
    );
  expect(await responses()).toEqual([]);
  await review.getByRole('button', { name: 'Deny', exact: true }).click();
  await expect(review.getByRole('button', { name: 'Approve once' })).toBeHidden();
  const denied = page.getByRole('listitem').filter({ hasText: 'Denied' });
  await expect(denied).toContainText('Did not complete');

  await page.evaluate(() => window.anytermFixture.requestCommand());
  await review.getByRole('button', { name: 'Approve once' }).press('Enter');
  await expect(review.getByRole('button', { name: 'Approve once' })).toBeHidden();
  const approved = page.getByRole('listitem').filter({ hasText: 'Approved' });
  await expect(approved).toContainText('Did not complete');
  expect(await responses()).toEqual([
    ['resolve_mcp_request', { id: 'approval-1', approvedSessionId: null }],
    ['resolve_mcp_request', { id: 'approval-1', approvedSessionId: 'fixture-terminal' }],
  ]);
});

test('the account gate leaves SSH available and sends agent setup to GEEKFUN sign-in', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true, ultimate: false });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Connected' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Assistant', exact: true })).toBeHidden();
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Client access' }).click();
  await expect(page.getByText('An active Ultimate subscription is required.')).toBeVisible();
  await expect(page.getByRole('checkbox', { name: 'Enable local MCP clients' })).toBeHidden();
  await page.getByRole('link', { name: 'Account', exact: true }).click();
  await page.getByRole('button', { name: 'Sign in with GEEKFUN' }).click();
  await expect(
    page.getByText('Finish signing in in your browser, then return to AnyTerm.'),
  ).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).toContain('start_anyterm_sign_in');
});

test('assistant stays hidden when no model provider is configured', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { assistant: false, ultimate: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Connected' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Assistant', exact: true })).toBeHidden();
  await expect(page.getByRole('link', { name: 'Set up assistant' })).toBeVisible();
});

test('assistant provider uses the credential vault with unlock recovery and stable controls', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { hardenedVault: true, ultimate: true });
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Assistant', exact: true }).click();
  await expect(page.getByText('encrypted credential vault', { exact: false })).toBeVisible();

  const apiKey = page.getByLabel('API key');
  const saveButton = page.getByRole('button', { name: 'Save provider' });
  await apiKey.fill('sk-fixture-secret-key');
  await page.evaluate(() => window.anytermFixture.defer('save_assistant_provider'));
  const bounds = await saveButton.boundingBox();
  await saveButton.click();
  const pending = page.getByRole('button', { name: 'Saving…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await apiKey.evaluate(input => input.closest('form')?.requestSubmit());
  expect(
    await page.evaluate(
      () =>
        window.anytermFixture.calls.filter(command => command === 'save_assistant_provider').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('save_assistant_provider'));

  const alert = page.getByRole('alert');
  await expect(alert).toContainText('Unlock the credential vault in Settings and try again.');
  await alert.getByRole('link', { name: 'Unlock vault' }).click();
  await page.getByLabel('Vault passphrase').fill('test fixture passphrase');
  await page.getByLabel('Vault passphrase').press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeVisible();

  await page.getByRole('link', { name: 'Assistant', exact: true }).click();
  await page.getByLabel('API key').fill('sk-fixture-secret-key');
  await page.getByRole('button', { name: 'Save provider' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Provider saved.' })).toBeVisible();
  await expect(page.getByLabel('API key')).toHaveValue('');
  await expect(page.getByText('Leave blank to keep the saved key.')).toBeVisible();

  // Updating the model ID without re-entering the API key keeps the vaulted key.
  await page.getByLabel('Model ID').fill('gpt-4.1-mini');
  await page.getByRole('button', { name: 'Save provider' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'Provider saved.' })).toBeVisible();
  const savedArgs = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([command]) => command === 'save_assistant_provider'),
  );
  expect(savedArgs.at(-1)?.[1]).toEqual({ kind: 'openai', model: 'gpt-4.1-mini', apiKey: '' });
  expect(
    await page.evaluate(() => JSON.stringify(localStorage).includes('sk-fixture-secret-key')),
  ).toBe(false);

  // Locking the vault keeps context usage readable, preserves drafts, and recovers after unlock.
  await page.getByRole('link', { name: 'Home', exact: true }).click();
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  const panel = page.getByRole('region', { name: 'Assistant' });
  await expect(panel.getByText('Context 30 / 4000 tokens')).toBeVisible();
  await page.evaluate(() => window.anytermFixture.lockVault());
  await panel.getByRole('textbox', { name: 'Message' }).fill('Explain disk usage');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  const panelAlert = panel.getByRole('alert');
  await expect(panelAlert).toContainText('Unlock the credential vault in Settings and try again.');
  await expect(panel.getByRole('textbox', { name: 'Message' })).toHaveValue('Explain disk usage');

  await panelAlert.getByRole('link', { name: 'Unlock vault' }).click();
  await page.getByLabel('Vault passphrase').fill('test fixture passphrase');
  await page.getByLabel('Vault passphrase').press('Enter');
  await page.getByRole('link', { name: 'Terminal', exact: true }).click();
  await expect(panel.getByRole('alert')).toBeHidden();
  await expect(panel.getByRole('textbox', { name: 'Message' })).toHaveValue('Explain disk usage');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(panel.getByText('Show the current directory.')).toBeVisible();
});

test('legacy assistant keychain cleanup retry works in compact dark Simplified Chinese UI', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 590, height: 700 });
  await page.addInitScript(installDesktopFixture, {
    assistantConfig: {
      kind: 'openai',
      model: 'gpt-4o-mini',
      hasKey: true,
      legacyKeychainCleanupPending: true,
    },
  });
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '助手', exact: true }).click();
  await expect(page.getByText('API 密钥保存在加密的凭据保险库中', { exact: false })).toBeVisible();
  await expect(page.getByText('未能从系统钥匙串移除旧副本', { exact: false })).toBeVisible();
  await page.getByRole('button', { name: '重试' }).click();
  await expect(page.getByText('未能从系统钥匙串移除旧副本', { exact: false })).toBeHidden();
  expect(await page.evaluate(() => window.anytermFixture.calls)).toContain(
    'vault_retry_keychain_cleanup',
  );
});
