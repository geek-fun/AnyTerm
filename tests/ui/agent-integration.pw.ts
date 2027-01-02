import { chooseCommand } from './palette';
import { expect, test, type Page } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

const openSshAssistant = async (page: Page) => {
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect(page.getByText('Connected', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
};

test('assistant binds IPC to a host ID and inserts a reviewed command without Enter', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  await expect(panel.getByRole('textbox', { name: 'Message' })).toBeEnabled();
  await panel.getByRole('button', { name: 'Attach terminal output' }).click();
  await expect(panel.getByText('API_TOKEN=[redacted]', { exact: false })).toBeVisible();
  await panel.getByRole('textbox', { name: 'Message' }).fill('How do I see my current directory?');
  await page.evaluate(() => window.anytermFixture.defer('run_agent_loop'));
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(panel.getByRole('button', { name: 'Stop', exact: true })).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.settle('run_agent_loop'));
  await expect(panel.getByText('Show the current directory.')).toBeVisible();
  await expect(panel.locator('.context-ring-trigger')).toHaveAttribute(
    'title',
    'Context 120 / 4000 tokens',
  );
  await page.evaluate(() => window.anytermFixture.defer('compact_agent_session'));
  const context = panel.getByRole('button', { name: 'Context window details' });
  await context.click();
  await page.getByRole('button', { name: 'Compact context' }).click();
  await expect(page.getByRole('button', { name: 'Compacting context…' })).toBeDisabled();
  await expect(panel.getByRole('textbox', { name: 'Message' })).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('compact_agent_session'));
  await expect(panel.locator('.context-ring-trigger')).toHaveAttribute(
    'title',
    'Context 45 / 4000 tokens',
  );
  await page.keyboard.press('Escape');
  await expect(context).toBeFocused();
  await panel.getByRole('button', { name: 'Insert', exact: true }).click();
  await expect(panel.getByRole('status')).toContainText('Inserted');

  const calls = await page.evaluate(() => window.anytermFixture.arguments);
  const connect = calls.find(([command]) => command === 'ssh_connect')?.[1] as {
    args: Record<string, unknown>;
  };
  const agent = calls.find(([command]) => command === 'run_agent_loop')?.[1] as {
    request: Record<string, unknown>;
  };
  expect(Object.keys(connect.args).sort()).toEqual([
    'autoIntegration',
    'cols',
    'connectionId',
    'expectedRevisions',
    'identityNonce',
    'rows',
    'sessionId',
  ]);
  expect(connect.args.expectedRevisions).toEqual([expect.any(Number)]);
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

  await page.getByRole('button', { name: 'Monitor', exact: true }).click();
  await expect(panel).toBeHidden();
  await expect(page.locator('#terminal-monitor')).toBeVisible();
  await expect(page.locator('.terminal-dock:visible')).toHaveCount(1);
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  await expect(page.locator('#terminal-monitor')).toBeHidden();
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
  for (const name of [
    'List remote files',
    'Read remote file',
    'Write remote file',
    'Sample host resources',
    'List port forwarding',
  ]) {
    await expect(page.getByRole('checkbox', { name, exact: true })).not.toBeChecked();
  }
  await page.getByRole('checkbox', { name: 'Read remote file', exact: true }).check();
  await page.getByRole('checkbox', { name: 'Read terminal output' }).uncheck();
  await expect(page.getByRole('checkbox', { name: 'Read remote file', exact: true })).toBeChecked();
  await enable.uncheck();
  await expect(page.getByText('Off', { exact: true })).toBeVisible();
});

test('MCP review keeps command approval explicit and bound to the requested terminal', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: /^Activity/ }).click();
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
  await page.getByRole('button', { name: 'Audit log', exact: true }).click();
  await expect(denied).toContainText('Did not complete');

  await page.getByRole('button', { name: /^Activity/ }).click();
  await page.evaluate(() => window.anytermFixture.requestCommand());
  await review.getByRole('button', { name: 'Approve once' }).press('Enter');
  await expect(review.getByRole('button', { name: 'Approve once' })).toBeHidden();
  const approved = page.getByRole('listitem').filter({ hasText: 'Approved' });
  await page.getByRole('button', { name: 'Audit log', exact: true }).click();
  await expect(approved).toContainText('Did not complete');
  expect(await responses()).toEqual([
    ['resolve_mcp_request', { id: 'approval-1', approvedSessionId: null }],
    ['resolve_mcp_request', { id: 'approval-1', approvedSessionId: 'fixture-terminal' }],
  ]);
});

test('the Assistant and local MCP work with platform accounts disabled before v1', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true, ultimate: false });
  await page.goto('/');
  await openSshAssistant(page);
  await expect(page.getByRole('status').filter({ hasText: 'Connected' })).toBeVisible();
  await expect(
    page.getByRole('region', { name: 'Assistant' }).getByRole('textbox', { name: 'Message' }),
  ).toBeEnabled();
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Client access' }).click();
  await expect(page.getByText(/Ultimate|Sign in with GEEKFUN/)).toHaveCount(0);
  const access = page.getByRole('checkbox', { name: 'Enable local MCP clients' });
  await expect(access).not.toBeChecked();
  await access.check();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  await expect(page.getByRole('checkbox', { name: 'Request SSH commands' })).not.toBeChecked();
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'General', exact: true })).toBeVisible();
  await expect(page.locator('.settings-sidebar a').filter({ hasText: 'Account' })).toHaveCount(0);
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls).not.toContain('get_anyterm_account');
  expect(calls).not.toContain('start_anyterm_sign_in');
  expect(calls).not.toContain('mobile_account');
});

test('a legacy saved session and foreground resume trigger no platform account requests', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true, signedIn: true });
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'General', exact: true })).toBeVisible();
  await expect(page.locator('.settings-sidebar a').filter({ hasText: 'Account' })).toHaveCount(0);
  await page.evaluate(() => {
    document.dispatchEvent(new Event('visibilitychange'));
  });
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await openSshAssistant(page);
  await expect(
    page.getByRole('region', { name: 'Assistant' }).getByRole('textbox', { name: 'Message' }),
  ).toBeEnabled();
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Client access' }).click();
  await page.getByRole('checkbox', { name: 'Enable local MCP clients' }).check();
  await expect(page.getByText('Listening', { exact: true })).toBeVisible();
  const calls = await page.evaluate(() => window.anytermFixture.calls);
  expect(calls).not.toContain('get_anyterm_account');
  expect(calls).not.toContain('start_anyterm_sign_in');
  expect(calls).not.toContain('sign_out_anyterm');
});

test('assistant stays hidden when no model provider is configured', async ({ page }) => {
  await page.addInitScript(installDesktopFixture, { assistant: false, ultimate: true });
  await page.goto('/');
  await openSshAssistant(page);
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

  await page.getByRole('button', { name: 'Add provider' }).click();
  const dialog = page.getByRole('dialog');
  const apiKey = dialog.getByLabel('API key');
  const saveButton = dialog.getByRole('button', { name: 'Save', exact: true });
  await apiKey.fill('sk-fixture-secret-key');
  await page.evaluate(() => window.anytermFixture.defer('save_assistant_provider_profile'));
  const bounds = await saveButton.boundingBox();
  await saveButton.click();
  const pending = dialog.getByRole('button', { name: 'Saving…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await apiKey.evaluate(input => input.closest('form')?.requestSubmit());
  expect(
    await page.evaluate(
      () =>
        window.anytermFixture.calls.filter(command => command === 'save_assistant_provider_profile')
          .length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('save_assistant_provider_profile'));

  const alert = dialog.getByRole('alert');
  await expect(alert).toContainText('Unlock the credential vault in Settings and try again.');
  await alert.getByRole('link', { name: 'Unlock vault' }).click();
  await page.locator('form').getByLabel('Master password').fill('test fixture passphrase');
  await page.locator('form').getByLabel('Master password').press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeVisible();

  await page.getByRole('link', { name: 'Assistant', exact: true }).click();
  await page.getByRole('button', { name: 'Add provider' }).click();
  await dialog.getByLabel('API key').fill('sk-fixture-secret-key');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('OpenAI', { exact: true }).first()).toBeVisible();

  // Editing the provider preserves the vaulted API key when left blank.
  await page.getByRole('button', { name: 'Edit', exact: true }).click();
  await expect(dialog.getByLabel('API key')).toHaveValue('');
  await expect(dialog.getByText('Leave blank to keep the saved key.')).toBeVisible();
  await dialog.getByLabel('Default model').fill('gpt-4.1-mini');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(
    await page.evaluate(() => JSON.stringify(localStorage).includes('sk-fixture-secret-key')),
  ).toBe(false);

  // Locking the vault keeps context usage readable, preserves drafts, and recovers after unlock.
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  await expect(panel.locator('.context-ring-trigger')).toHaveAttribute(
    'title',
    'Context 30 / 4000 tokens',
  );
  await page.evaluate(() => window.anytermFixture.lockVault());
  await panel.getByRole('textbox', { name: 'Message' }).fill('Explain disk usage');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  const panelAlert = panel.getByRole('alert');
  await expect(panelAlert).toContainText('Unlock the credential vault in Settings and try again.');
  await expect(panel.getByRole('textbox', { name: 'Message' })).toHaveValue('Explain disk usage');

  await panelAlert.getByRole('link', { name: 'Unlock vault' }).click();
  await page.locator('form').getByLabel('Master password').fill('test fixture passphrase');
  await page.locator('form').getByLabel('Master password').press('Enter');
  await chooseCommand(page, /^Switch to /);
  await expect(panel.getByRole('alert')).toBeHidden();
  await expect(panel.getByRole('textbox', { name: 'Message' })).toHaveValue('Explain disk usage');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(panel.getByText('Show the current directory.')).toBeVisible();
});

test('unified model picker switches models, steps reasoning slider to Max, and renders thinking and risk badge', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });

  // Open unified Model + Reasoning popover and select GLM-5.3-Flash.
  await panel.getByRole('button', { name: 'Choose model' }).click();
  await page.getByRole('option', { name: 'glm-5.3-flash' }).click();

  // Reopen popover to step the reasoning slider to Max using keyboard End key.
  await panel.getByRole('button', { name: 'Choose model' }).click();
  const slider = page.getByRole('slider', { name: 'Reasoning' });
  await expect(slider).toBeVisible();
  await slider.focus();
  await slider.press('End');
  await expect(slider).toHaveAttribute('aria-valuetext', 'Max');
  await expect(panel.getByRole('button', { name: 'Choose model' })).toContainText('Max');
  await page.keyboard.press('Escape');

  await panel.getByRole('textbox', { name: 'Message' }).fill('Inspect working directory');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(panel.getByText('Thinking', { exact: true })).toBeVisible();
  await expect(panel.getByText('Safe', { exact: true })).toBeVisible();

  const agentCall = await page.evaluate(() =>
    window.anytermFixture.arguments.find(([cmd]) => cmd === 'run_agent_loop'),
  );
  const req = (agentCall?.[1] as { request: Record<string, unknown> }).request;
  expect(req.model).toBe('glm-5.3-flash');
  expect(req.reasoningEffort).toBe('max');
});

test('reasoning slider supports pointer click and reset, settings behavior saves config, and host AI tab configures overrides', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');

  // Settings -> Assistant: model row reasoning popover (pointer click + reset to Auto) and Behavior tab.
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Assistant', exact: true }).click();
  const reasoningTrigger = page.getByRole('button', {
    name: 'Configure reasoning for glm-5.3-flash',
    exact: true,
  });
  await reasoningTrigger.click();
  const slider = page.getByRole('slider', { name: 'Configure reasoning for glm-5.3-flash' });
  await expect(slider).toBeVisible();
  const box = await slider.boundingBox();
  expect(box).not.toBeNull();
  // Hold pointer near the right edge to snap to Max and confirm reduced-motion transitions stay instant.
  await page.mouse.move(box!.x + box!.width - 10, box!.y + box!.height / 2);
  await page.mouse.down();
  await expect(slider).toHaveAttribute('aria-valuetext', 'Max');
  await page.mouse.up();
  await expect(reasoningTrigger).toContainText('Max');
  await page.getByRole('button', { name: 'Reset to Auto (provider default)' }).click();
  await expect(slider).toHaveAttribute('aria-valuetext', 'Auto (provider default)');
  await page.keyboard.press('Escape');

  await expect(page.getByRole('heading', { name: 'Default AI permissions' })).toBeVisible();
  await page.getByRole('button', { name: 'Add prompt', exact: true }).click();
  const promptDialog = page.getByRole('dialog');
  await promptDialog.getByRole('textbox').fill('Always explain before suggesting changes.');
  await promptDialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(page.getByText('Always explain before suggesting changes.')).toBeVisible();
  await page.getByRole('radio', { name: /Read-only/ }).click();
  await page.getByRole('switch', { name: 'Auto-compact long conversations' }).click();
  const savedConfigs = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([cmd]) => cmd === 'save_assistant_config'),
  );
  const lastConfig = (
    savedConfigs[savedConfigs.length - 1]?.[1] as {
      config: {
        systemPrompt: string;
        autoCompact: boolean;
        permissionDefaults: { accessLevel: string };
      };
    }
  ).config;
  expect(lastConfig.systemPrompt).toBe('Always explain before suggesting changes.');
  expect(lastConfig.permissionDefaults.accessLevel).toBe('read_only');
  expect(lastConfig.autoCompact).toBe(false);

  // Host Edit Dialog -> AI tab: per-host permission override + Host AI Prompt (L3).
  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.getByRole('button', { name: 'Open details for Example host' }).click();
  const hostDialog = page.getByRole('dialog');
  await hostDialog.getByRole('tab', { name: 'AI', exact: true }).click();
  await expect(hostDialog.getByText('Inherits global default (Read-only)')).toBeVisible();
  const inheritSwitch = hostDialog.getByRole('switch', { name: 'Use system default' });
  await expect(inheritSwitch).toBeChecked();
  await inheritSwitch.click();
  await hostDialog.getByRole('radio', { name: /Custom/ }).click();
  const readFile = hostDialog.getByRole('switch', { name: 'Read remote file' });
  await expect(readFile).not.toBeChecked();
  await readFile.click();
  await expect(readFile).toBeChecked();
  await expect(hostDialog.getByRole('switch', { name: 'Write remote file' })).not.toBeChecked();
  await hostDialog.getByRole('radio', { name: /Full access/ }).click();
  await hostDialog.getByLabel('Host AI prompt').fill('Production Ubuntu 24.04 with systemd.');
  await hostDialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(hostDialog).toBeHidden();
  const saveHostCall = await page.evaluate(() =>
    window.anytermFixture.arguments.find(([cmd]) => cmd === 'save_host_record'),
  );
  const savedHostPayload = (
    saveHostCall?.[1] as { host: { connections: Record<string, unknown>[] } }
  ).host.connections[0];
  expect(savedHostPayload.aiPrompt).toBe('Production Ubuntu 24.04 with systemd.');
  expect(JSON.parse(String(savedHostPayload.aiPermissions)).accessLevel).toBe('full_access');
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

test('assistant dock collapses, resizes by keyboard, and works on local terminals with Enter-to-send', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await chooseCommand(page, 'Open zsh');
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();

  const panel = page.getByRole('region', { name: 'Assistant' });
  await expect(panel).toBeVisible();
  await expect(panel.getByText('Explain recent output')).toBeVisible();

  // Keyboard resize splitter widens the dock cleanly.
  const splitter = page.getByRole('separator', { name: 'Resize Assistant panel' });
  const beforeWidth = Number(await splitter.getAttribute('aria-valuenow'));
  await splitter.focus();
  await splitter.press('ArrowLeft');
  const afterWidth = Number(await splitter.getAttribute('aria-valuenow'));
  expect(afterWidth).toBeGreaterThan(beforeWidth);

  // Collapse and reopen the dock via the toolbar toggle.
  await page.getByRole('button', { name: 'Hide Assistant panel' }).click();
  await expect(panel).toBeHidden();
  await page.getByRole('button', { name: 'Toggle Assistant panel' }).click();
  await expect(panel).toBeVisible();

  // Enter sends message to the local terminal scope.
  const box = panel.getByRole('textbox', { name: 'Message' });
  await box.fill('Check local node version');
  await page.setViewportSize({ width: 790, height: 800 });
  await expect(page.locator('.terminal-dock--compact')).toHaveCount(1);
  await expect(page.locator('.terminal-dock')).toHaveCount(1);
  await expect(box).toHaveValue('Check local node version');
  await page.setViewportSize({ width: 1280, height: 800 });
  await expect(splitter).toBeVisible();
  await expect(box).toHaveValue('Check local node version');
  await box.press('Enter');
  await expect(panel.getByText('Here is a suggestion.')).toBeVisible();

  const agentCall = await page.evaluate(() =>
    window.anytermFixture.arguments.find(([cmd]) => cmd === 'run_agent_loop'),
  );
  const req = (agentCall?.[1] as { request: Record<string, unknown> }).request;
  expect(req.connectionId).toBe('local');
  expect(req.message).toBe('Check local node version');
});

test('docked confirmation card gates elevated and destructive runs, supports Markdown code actions, thread history, and unified audit log', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);

  const panel = page.getByRole('region', { name: 'Assistant' });
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      confirmTool: {
        toolName: 'anyterm__run_command',
        command: 'systemctl reload nginx',
        riskLevel: 'elevated',
        explanation: 'Reload Nginx configuration safely.',
      },
      markdown: 'Reload complete.\n\n```bash\nnginx -t\n```',
    }),
  );

  await panel.getByRole('textbox', { name: 'Message' }).fill('Reload nginx');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();

  // Docked confirmation card appears for Elevated command in Ask mode.
  const confirmCard = panel.getByRole('region', { name: 'Approval required' });
  await expect(confirmCard).toBeVisible();
  await expect(confirmCard.getByText('ops@ssh.example.test:22')).toBeVisible();
  await expect(confirmCard.getByText('systemctl reload nginx')).toBeVisible();
  await expect(confirmCard.getByRole('button', { name: 'Allow always (session)' })).toBeVisible();
  await confirmCard.getByRole('button', { name: 'Allow once' }).click();

  await expect(confirmCard).toBeHidden();
  await expect(panel.getByText('exit 0')).toBeVisible();
  await expect(panel.getByText('Reload complete.')).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Run command from code block' })).toBeVisible();
  await expect(
    panel.getByRole('button', { name: 'Insert code block into terminal' }),
  ).toBeVisible();

  // Switch to Auto mode and verify Destructive still requires Allow once (never Allow always).
  await panel.getByRole('button', { name: /Approval mode: Ask/ }).click();
  await expect(panel.getByRole('button', { name: /Approval mode: Auto/ })).toHaveAttribute(
    'aria-pressed',
    'true',
  );
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      confirmTool: {
        toolName: 'anyterm__run_command',
        command: 'rm /tmp/stale.log',
        riskLevel: 'destructive',
        explanation: 'Remove stale temporary log.',
      },
    }),
  );
  await panel.getByRole('textbox', { name: 'Message' }).fill('Clean stale log');
  await panel.getByRole('button', { name: 'Send', exact: true }).click();
  await expect(confirmCard).toBeVisible();
  await expect(confirmCard.getByRole('button', { name: 'Allow always (session)' })).toBeHidden();
  await confirmCard.getByRole('button', { name: 'Insert instead' }).click();
  await expect(confirmCard).toBeHidden();

  // Thread history switcher & New chat.
  await page.getByRole('button', { name: 'New chat', exact: true }).click();
  await expect(panel.getByText('Explain recent output')).toBeVisible();
  await page.getByRole('button', { name: 'Chat history', exact: true }).click();
  await page.getByRole('option', { name: /Reload nginx/ }).click();
  await expect(panel.getByText('Reload complete.')).toBeVisible();

  // Unified AI & MCP Activity log shows the Assistant executions and exports cleanly.
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Audit log', exact: true }).click();
  await page.getByRole('button', { name: 'Assistant', exact: true }).click();
  await expect(page.getByText('systemctl reload nginx')).toBeVisible();
  const csv = page.getByRole('button', { name: 'Export CSV' });
  const json = page.getByRole('button', { name: 'Export JSON' });
  const clipboardWrites = () =>
    page.evaluate(
      () => window.anytermFixture.calls.filter(name => name === 'write_terminal_clipboard').length,
    );
  const before = await clipboardWrites();
  await page.evaluate(() => window.anytermFixture.defer('export_ai_audit_log'));
  await json.click();
  await expect(csv).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('export_ai_audit_log', 'WRITE_FAILED'));
  await expect(page.getByText(/Could not save the audit log/)).toBeVisible();
  await csv.click();
  await expect(page.getByText('Audit log saved to the selected file.')).toBeVisible();
  expect(await clipboardWrites()).toBe(before);
  expect(
    await page.evaluate(
      () =>
        window.anytermFixture.arguments
          .filter(([command]) => command === 'export_ai_audit_log')
          .at(-1)?.[1],
    ),
  ).toMatchObject({
    format: 'csv',
    entries: expect.arrayContaining([
      expect.objectContaining({
        actorKind: 'assistant',
        commandOrSummary: 'systemctl reload nginx',
      }),
    ]),
  });
});

test('live regenerate rewinds exactly once and retains attachments across reopen and edit', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  const input = panel.getByRole('textbox', { name: 'Message' });
  await panel.getByRole('button', { name: 'Attach terminal output' }).click();
  await expect(panel.getByText('API_TOKEN=[redacted]', { exact: false })).toBeVisible();
  await input.fill('Review these logs');
  await input.press('Enter');
  const regen = panel.getByRole('button', { name: 'Regenerate' });
  await regen.click();
  await expect(regen).toBeEnabled();
  const calls = await page.evaluate(() =>
    window.anytermFixture.arguments.filter(([cmd]) =>
      ['run_agent_loop', 'rewind_assistant_session'].includes(cmd),
    ),
  );
  expect(calls.map(([cmd]) => cmd)).toEqual([
    'run_agent_loop',
    'rewind_assistant_session',
    'run_agent_loop',
  ]);
  expect(calls[1][1]).toMatchObject({ scopeId: 'host-1', messageId: expect.stringMatching(/^u-/) });
  expect(calls[2][1]).toMatchObject({
    request: { excerpt: 'API_TOKEN=[redacted]\nexample error' },
  });
  await page.getByRole('button', { name: 'New chat', exact: true }).click();
  await page.getByRole('button', { name: 'Chat history', exact: true }).click();
  await page.getByRole('option', { name: /Review these logs/ }).click();
  await expect(
    panel.locator('.assistant-turn').getByText('Review these logs', { exact: true }),
  ).toHaveCount(1);
  await expect(panel.getByText('Here is a suggestion.', { exact: true })).toBeVisible();
  await page.evaluate(() => window.anytermFixture.defer('rewind_assistant_session'));
  await regen.click();
  await expect(input).toBeDisabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('rewind_assistant_session', 'Unavailable'),
  );
  await expect(panel.getByText(/Could not rewind/)).toBeVisible();
  await expect(
    panel.locator('.assistant-turn').getByText('Review these logs', { exact: true }),
  ).toBeVisible();
  await panel.getByRole('button', { name: 'Edit & resend' }).click();
  await expect(input).toHaveValue('Review these logs');
  await expect(input).toBeFocused();
  await expect(panel.getByText('API_TOKEN=[redacted]', { exact: false })).toBeVisible();
  await expect(panel.locator('.assistant-turn')).toHaveCount(0);
});

const startReviewedCodeBlock = async (page: import('@playwright/test').Page, ttl = 300000) => {
  await page.addInitScript(installDesktopFixture, { assistant: true, directReviewTtl: ttl });
  await page.goto('/');
  await openSshAssistant(page);
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      markdown: '```bash\nsystemctl reload nginx\n```',
    }),
  );
  const panel = page.getByRole('region', { name: 'Assistant' });
  const input = panel.getByRole('textbox', { name: 'Message' });
  await input.fill('Show the command');
  await input.press('Enter');
  await panel.getByRole('button', { name: 'Run command from code block' }).click();
  const review = panel.getByRole('region', { name: 'Approval required' });
  await expect(review).toBeVisible();
  return { review, input };
};

test('an expired direct approval releases the composer without submitting the command', async ({
  page,
}) => {
  const { review, input } = await startReviewedCodeBlock(page, 1100);
  await expect(input).toBeDisabled();
  await expect(review).toBeHidden();
  await expect(input).toBeEnabled();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(c => c === 'run_assistant_command_direct'),
    ),
  ).toHaveLength(1);
});

test('revoking while reviewing elsewhere dismisses the old direct approval on return', async ({
  page,
}) => {
  const { review, input } = await startReviewedCodeBlock(page);
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: /^Activity/ }).click();
  await page.evaluate(() => window.anytermFixture.setTasks([]));
  await page.getByRole('button', { name: 'Revoke all access' }).click();
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('control_agent')))
    .toBe(true);
  await chooseCommand(page, /^Switch to /);
  await expect(input).toBeEnabled();
  await expect(review).toBeHidden();
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(c => c === 'run_assistant_command_direct'),
    ),
  ).toHaveLength(1);
});

test('insert instead waits for the original decision and never pastes after revocation', async ({
  page,
}) => {
  const { review, input } = await startReviewedCodeBlock(page);
  await page.evaluate(() => window.anytermFixture.defer('run_assistant_command_direct'));
  const writes = () =>
    page.evaluate(() => window.anytermFixture.arguments.filter(([key]) => key === 'ssh_write'));
  const before = await writes();
  await review.getByRole('button', { name: 'Insert instead' }).press('Enter');
  await expect(input).toBeDisabled();
  expect(await writes()).toEqual(before);
  await page.evaluate(() =>
    window.anytermFixture.settle('run_assistant_command_direct', 'ASSISTANT_CONFIRMATION_EXPIRED'),
  );
  await expect(input).toBeEnabled();
  expect(await writes()).toEqual(before);
});

test('direct command stays on the originating turn and blocks duplicate requests until settled', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  const input = panel.getByRole('textbox', { name: 'Message' });
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      markdown: '```bash\nsystemctl reload nginx\n```',
    }),
  );
  for (const text of ['First', 'Second']) {
    await input.fill(text);
    await input.press('Enter');
    await expect(panel.getByRole('button', { name: 'Regenerate' })).toBeEnabled();
  }
  const rows = panel.locator('.assistant-turn');
  const run = rows.first().getByRole('button', { name: 'Run', exact: true });
  await page.evaluate(() => window.anytermFixture.defer('run_assistant_command_direct'));
  await run.hover();
  await page.mouse.down();
  await expect(run).toHaveJSProperty('disabled', false);
  expect(await run.evaluate(el => el.matches(':active'))).toBe(true);
  await page.mouse.up();
  await expect(run).toBeDisabled();
  await expect(input).toBeDisabled();
  await expect(page.getByRole('button', { name: 'New chat', exact: true })).toBeDisabled();
  await run.evaluate(el => el.click());
  expect(
    await page.evaluate(
      () =>
        window.anytermFixture.calls.filter(cmd => cmd === 'run_assistant_command_direct').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('run_assistant_command_direct'));
  await expect(rows.first().getByText('exit 0')).toBeVisible();
  await expect(rows.last().getByText('exit 0')).toHaveCount(0);
  await expect(run).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.defer('run_assistant_command_direct'));
  await run.focus();
  await run.press('Enter');
  await expect(run).toBeDisabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('run_assistant_command_direct', 'Unavailable'),
  );
  await expect(run).toBeEnabled();
  const codeRun = rows.first().getByRole('button', { name: 'Run command from code block' });
  await codeRun.click();
  const review = panel.getByRole('region', { name: 'Approval required' });
  await expect(review.getByText('systemctl reload nginx')).toBeVisible();
  await expect(run).toBeDisabled();
  await expect(codeRun).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.defer('run_assistant_command_direct'));
  await review.getByRole('button', { name: 'Allow once' }).click();
  await expect(run).toBeDisabled();
  await expect(input).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('run_assistant_command_direct'));
  await expect(rows.first().getByText('exit 0')).toHaveCount(2);
  await expect(rows.last().getByText('exit 0')).toHaveCount(0);
  await expect(codeRun).toBeEnabled();
});

test('standalone denials retain policy review and reopened tool-only replies hide internal JSON', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({ standaloneDenial: true }),
  );
  const input = panel.getByRole('textbox', { name: 'Message' });
  await input.fill('Save the file');
  await input.press('Enter');
  await expect(panel.getByText('File writes are disabled for this host.')).toBeVisible();
  await expect(panel.getByText('/fixture')).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Review permissions' })).toBeVisible();
  await page.getByRole('button', { name: 'New chat', exact: true }).click();
  await page.getByRole('button', { name: 'Chat history', exact: true }).click();
  await page.getByRole('option', { name: /Save the file/ }).click();
  await expect(panel.getByText('Risk unknown')).toBeVisible();
  await expect(panel.getByText(/private tool argument|tool_calls/)).toHaveCount(0);
});

test('file approval previews distinguish create from empty replacement in Assistant and MCP', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 950, height: 690 });
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await openSshAssistant(page);
  const panel = page.getByRole('region', { name: 'Assistant' });
  await page.evaluate(() =>
    window.anytermFixture.configureAssistantTurn({
      confirmTool: {
        toolName: 'anyterm__sftp_write',
        command: '',
        riskLevel: 'elevated',
        explanation: 'Create text',
        arguments: { path: '/fixture', content: '<example>\nsecond line' },
      },
    }),
  );
  const input = panel.getByRole('textbox', { name: 'Message' });
  await input.fill('Write a test file');
  await input.press('Enter');
  const card = panel.getByRole('region', { name: 'Approval required' });
  await expect(card.getByText('Create file')).toBeVisible();
  await expect(card.locator('pre')).toHaveText('<example>\nsecond line');
  await card.getByRole('button', { name: 'Deny', exact: true }).click();
  await expect(card).toBeHidden();
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Agents views' }).click();
  await page.getByRole('menuitem', { name: /^Activity/ }).click();
  await page.evaluate(() =>
    window.anytermFixture.requestCommand({ path: '/fixture', content: '', revision: 'version-1' }),
  );
  const review = page.getByRole('region', { name: 'Request review' });
  await expect(review.getByText('Replace file')).toBeVisible();
  await expect(review.getByText('Expected revision version-1')).toBeVisible();
  await expect(review.getByText('The file will be empty.')).toBeVisible();
  await review.getByRole('button', { name: 'Deny', exact: true }).click();
  await expect(review.getByText('Replace file')).toBeHidden();
});

test('MCP grants work by keyboard in compact Simplified Chinese and recover after failure', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 640, height: 720 });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '智能体', exact: true }).click();
  await page.getByRole('button', { name: '智能体视图' }).click();
  await page.getByRole('menuitem', { name: '客户端权限' }).click();
  await page.getByRole('checkbox', { name: '启用本地 MCP 客户端' }).check();
  const write = page.getByRole('checkbox', { name: '写入远程文件' });
  await expect(write).not.toBeChecked();
  await page.evaluate(() => window.anytermFixture.defer('save_mcp_access'));
  await write.focus();
  await expect(write).toBeFocused();
  await write.press('Space');
  await expect(write).toBeDisabled();
  await page.evaluate(() => window.anytermFixture.settle('save_mcp_access', 'unavailable'));
  await expect(write).toBeEnabled();
  await expect(write).not.toBeChecked();
  await write.press('Space');
  await expect(write).toBeChecked();
  await expect(page.getByRole('checkbox', { name: '读取远程文件' })).not.toBeChecked();
});
