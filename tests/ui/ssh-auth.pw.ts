import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('keyboard-interactive keeps the full round together and submits a saved code only on request', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce', colorScheme: 'dark' });
  await page.setViewportSize({ width: 520, height: 530 });
  await page.addInitScript(installDesktopFixture, { sshAuthentication: 'keyboardInteractive' });
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const hostDialog = page.getByRole('dialog', { name: 'Edit host' });
  await hostDialog.getByLabel('Authentication').click();
  await page.getByRole('option', { name: 'Keyboard-interactive' }).click();
  await hostDialog.getByLabel('Username').fill('example');
  await hostDialog.getByRole('button', { name: 'Test SSH', exact: true }).click();

  const challenge = page.getByRole('dialog', { name: 'Verify your identity' });
  await expect(challenge.getByText('example@ssh.example.test:22')).toBeVisible();
  const password = challenge.getByLabel('Remote password');
  const otp = challenge.getByLabel('Verification code');
  await expect(password).toBeFocused();
  await expect(otp).toHaveAttribute('type', 'password');
  await password.fill('fixture password');

  const useCode = challenge.getByRole('button', { name: 'Use saved code' }).nth(1);
  await useCode.focus();
  await page.keyboard.press('Space');
  await expect(useCode).toHaveAttribute('aria-pressed', 'true');
  await expect(otp).toHaveAttribute('placeholder', 'Saved code selected');

  await page.evaluate(() => window.anytermFixture.defer('ssh_auth_answer'));
  const send = challenge.getByRole('button', { name: 'Continue' });
  const bounds = await send.boundingBox();
  await send.hover();
  await page.mouse.down();
  expect(await send.evaluate(button => getComputedStyle(button, '::after').content)).toBe('""');
  await page.mouse.up();
  const pending = challenge.getByRole('button', { name: 'Sending…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(challenge.getByRole('status')).toHaveText('Sending…');
  await page.keyboard.press('Enter');
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(call => call === 'ssh_auth_answer'),
    ),
  ).toHaveLength(1);

  await page.evaluate(() => window.anytermFixture.settle('ssh_auth_answer'));
  await expect(challenge).toBeHidden();
  await expect(hostDialog.getByText('Connection test succeeded.')).toBeVisible();
  await expect(hostDialog.getByRole('button', { name: 'Cancel', exact: true })).toBeFocused();
  const submitted = await page.evaluate(
    () => window.anytermFixture.arguments.find(([command]) => command === 'ssh_auth_answer')?.[1],
  );
  expect(submitted).toMatchObject({ answer: { values: ['fixture password', ''], otpIndex: 1 } });
});

test('an encrypted key can retry with a fresh field and reconnect after cancellation', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { sshAuthentication: 'passphrase' });
  await page.goto('/');
  const hosts = page.getByRole('button', { name: 'Connect to Example host' });
  await hosts.click();
  const challenge = page.getByRole('dialog', { name: 'Key passphrase' });
  const input = challenge.getByLabel('Key passphrase');
  await expect(input).toBeFocused();
  await input.fill('incorrect');
  await page.keyboard.press('Enter');
  await expect(challenge.getByRole('alert')).toHaveText(/did not unlock/);
  await expect(input).toBeFocused();
  await expect(input).toHaveValue('');
  await page.keyboard.press('Escape');
  await expect(challenge).toBeHidden();
  const reconnect = page.getByRole('button', { name: 'Reconnect' });
  await expect(reconnect).toBeVisible();
  await reconnect.click();
  await expect(input).toBeFocused();
  await input.fill('correct passphrase');
  await page.keyboard.press('Enter');
  await expect(challenge).toBeHidden();
  await expect(page.getByText('Connected', { exact: true }).last()).toBeVisible();
});

test('the host editor can choose an agent identity or pick a private key path', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const dialog = page.getByRole('dialog', { name: 'Edit host' });
  await expect(dialog.getByLabel('Authentication')).toHaveText('Password');
  await dialog.getByLabel('Authentication').click();
  await page.getByRole('option', { name: 'SSH agent' }).click();
  await dialog.getByLabel('Username').fill('example');
  await dialog.getByRole('button', { name: 'List keys' }).click();
  await dialog.getByLabel('Agent identity').click();
  await page.getByRole('option', { name: /Fixture agent key/ }).click();
  await dialog.getByRole('button', { name: 'Test SSH', exact: true }).click();
  await expect(dialog.getByRole('button', { name: 'Test SSH', exact: true })).toBeEnabled();
  const tests = () =>
    page.evaluate(() =>
      window.anytermFixture.arguments.filter(([command]) => command === 'ssh_test_connection'),
    );
  expect((await tests())[0][1]).toMatchObject({
    args: { authMethod: 'agent', agentIdentity: 'SHA256:fixture', secretId: null },
  });

  await dialog.getByLabel('Authentication').click();
  await page.getByRole('option', { name: 'Private key file' }).click();
  await dialog.getByRole('button', { name: 'Browse…' }).click();
  await expect(dialog.getByLabel('Private key file', { exact: true })).toHaveValue(
    '/fixtures/id_ed25519',
  );
  await dialog.getByRole('button', { name: 'Test SSH', exact: true }).click();
  await expect.poll(async () => (await tests()).length).toBe(2);
  expect((await tests())[1][1]).toMatchObject({
    args: { authMethod: 'keyFile', identityFile: '/fixtures/id_ed25519', secretId: null },
  });
});

test('a compact Simplified Chinese keychain form saves a HOTP setup key without refilling it', async ({
  page,
}) => {
  await page.setViewportSize({ width: 510, height: 640 });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('button', { name: /^Example keychain/ }).click();
  const dialog = page.getByRole('dialog', { name: '编辑钥匙串' });
  await expect(dialog.getByRole('combobox', { name: '凭据类型' })).toHaveText('用户名和密码');
  await expect(dialog.getByLabel('密码', { exact: true })).toHaveAccessibleDescription('已保存');
  await expect(dialog.getByRole('button', { name: '更换密码' })).toBeVisible();
  await dialog.getByRole('checkbox', { name: '随此密码保存一次性验证码设置' }).check();
  await dialog.getByLabel('验证码类型').click();
  await page.getByRole('option', { name: '基于计数器（HOTP）' }).click();
  const seed = dialog.getByLabel('Base32 设置密钥');
  await expect(seed).toHaveAttribute('type', 'password');
  await seed.fill('JBSWY3DPEHPK3PXP');
  await dialog.getByLabel('下一个 HOTP 计数值').fill('5');
  await dialog.getByRole('button', { name: '保存', exact: true }).click();
  await expect(dialog).toBeHidden();

  const saved = await page.evaluate(
    () => window.anytermFixture.arguments.find(([command]) => command === 'save_keychain')?.[1],
  );
  expect(saved).toMatchObject({
    keychain: { otp: { kind: 'hotp', seed: 'JBSWY3DPEHPK3PXP', counter: 5 } },
  });
  await page.getByRole('button', { name: /^Example keychain/ }).click();
  await expect(seed).toHaveValue('');
  await expect(seed).toHaveAttribute('placeholder', '留空以保留已保存的设置密钥');
});

const unreachableHost = 'SSH_CONNECT_FAILED: No route to host (os error 65)';

test('macOS explains a failed SSH test and keeps authentication errors distinct', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { platform: 'macos' });
  await page.goto('/');
  await page.getByRole('button', { name: 'Actions for host Example host' }).click();
  await page.getByRole('menuitem', { name: 'Edit', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Edit host' });
  const run = editor.getByRole('button', { name: 'Test SSH', exact: true });
  const alert = editor.getByRole('alert');
  for (const [error, expected] of [
    [unreachableHost, 'Privacy & Security'],
    ['AUTH_FAILED', 'Authorization failed'],
  ]) {
    await page.evaluate(() => window.anytermFixture.defer('ssh_test_connection'));
    await run.click();
    await expect(editor.getByRole('button', { name: /Testing/ })).toBeDisabled();
    await page.evaluate(
      reason => window.anytermFixture.settle('ssh_test_connection', reason),
      error,
    );
    await expect(alert).toContainText(expected);
    await expect(run).toBeEnabled();
  }
  await expect(alert).not.toContainText('Local Network');
  await run.press('Enter');
  await expect(editor.getByText('Connection test succeeded.')).toBeVisible();
  await expect(alert).toHaveCount(0);
});

test('macOS reports local network guidance in the failed tab and retries only on request', async ({
  page,
}) => {
  await page.setViewportSize({ width: 920, height: 610 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, { platform: 'macos' });
  await page.goto('/');
  await page.evaluate(() => window.anytermFixture.defer('ssh_connect'));
  await page.getByRole('button', { name: '连接 Example host' }).click();
  const attempts = () =>
    page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'ssh_connect').length);
  await expect.poll(attempts).toBe(1);
  await page.evaluate(
    reason => window.anytermFixture.settle('ssh_connect', reason),
    unreachableHost,
  );
  const alert = page.getByRole('alert');
  await expect(alert).toContainText('本地网络');
  await expect(alert).not.toContainText('os error');
  expect(await attempts()).toBe(1);
  await page.getByRole('button', { name: '重新连接', exact: true }).press('Enter');
  await expect.poll(attempts).toBe(2);
  await expect(alert).toHaveCount(0);
  await expect(page.locator('.session-tab-select')).toHaveCount(1);
  await expect(page.locator('.xterm-helper-textarea')).toBeFocused();
});

test('non-Apple platforms preserve the native error for the same error number', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { platform: 'linux' });
  await page.goto('/');
  await page.evaluate(() => window.anytermFixture.defer('ssh_connect'));
  await page.getByRole('button', { name: 'Connect to Example host' }).click();
  await expect
    .poll(() => page.evaluate(() => window.anytermFixture.calls.includes('ssh_connect')))
    .toBe(true);
  await page.evaluate(
    reason => window.anytermFixture.settle('ssh_connect', reason),
    unreachableHost,
  );
  await expect(page.getByRole('alert')).toContainText('No route to host (os error 65)');
});
