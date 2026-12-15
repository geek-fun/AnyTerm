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

  await page.getByRole('button', { name: 'Add provider' }).first().click();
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
  await page.getByLabel('Vault passphrase').fill('test fixture passphrase');
  await page.getByLabel('Vault passphrase').press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeVisible();

  await page.getByRole('link', { name: 'Assistant', exact: true }).click();
  await page.getByRole('button', { name: 'Add provider' }).first().click();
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

test('unified model picker switches models, steps reasoning slider to Max, and renders thinking and risk badge', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { assistant: true });
  await page.goto('/');
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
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

  await page.getByRole('tab', { name: 'Behavior & Permissions', exact: true }).click();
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
  await page.getByRole('link', { name: 'Home', exact: true }).click();
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const hostDialog = page.getByRole('dialog');
  await hostDialog.getByRole('tab', { name: 'AI', exact: true }).click();
  await expect(hostDialog.getByText('Inherits global default (Read-only)')).toBeVisible();
  const inheritSwitch = hostDialog.getByRole('switch', { name: 'Use system default' });
  await expect(inheritSwitch).toBeChecked();
  await inheritSwitch.click();
  await hostDialog.getByRole('radio', { name: /Full access/ }).click();
  await hostDialog.getByLabel('Host AI prompt').fill('Production Ubuntu 24.04 with systemd.');
  await hostDialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(hostDialog).toBeHidden();
  const saveHostCall = await page.evaluate(() =>
    window.anytermFixture.arguments.find(([cmd]) => cmd === 'save_host'),
  );
  const savedHostPayload = (saveHostCall?.[1] as { host: Record<string, unknown> }).host;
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
  await page.getByRole('button', { name: 'Local terminal', exact: true }).click();
  await page.getByRole('menuitem', { name: 'zsh', exact: true }).click();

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
  await page.getByRole('button', { name: 'Connect to Example host' }).click();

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
  await panel.getByRole('button', { name: 'New chat' }).click();
  await expect(panel.getByText('Explain recent output')).toBeVisible();
  await panel.getByRole('button', { name: 'Chat history' }).click();
  await page.getByRole('option', { name: /Reload nginx/ }).click();
  await expect(panel.getByText('Reload complete.')).toBeVisible();

  // Unified AI & MCP Activity log shows the Assistant executions and exports cleanly.
  await page.getByRole('link', { name: 'Agents', exact: true }).click();
  await page.getByRole('button', { name: 'Assistant', exact: true }).click();
  await expect(page.getByText('systemctl reload nginx')).toBeVisible();
  await page.getByRole('button', { name: 'Export CSV' }).click();
  expect(await page.evaluate(() => window.anytermFixture.calls)).toContain('export_ai_audit_log');
});
