import { expect, test } from '@playwright/test';
import { installDesktopFixture } from './desktop-fixture';

test('keychain edits keep the stored credential without a plaintext response or local cache', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page
    .getByRole('button', { name: /Example keychain/ })
    .first()
    .click();
  const dialog = page.getByRole('dialog', { name: 'Edit keychain' });
  const password = dialog.getByLabel('Password', { exact: true });
  await expect(password).toHaveValue('');
  await expect(password).toHaveAttribute('placeholder', '••••••••');
  await expect(password).toHaveAccessibleDescription('Saved');
  await expect(password).not.toBeEditable();
  await dialog.getByRole('button', { name: 'Show saved password' }).click();
  await expect(dialog.getByText(/Set a master password in Settings/)).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'reveal_keychain_password',
  );
  const change = dialog.getByRole('button', { name: 'Change password' });
  await expect(change).toHaveText('');
  await expect(change.locator('svg')).toBeVisible();
  await change.hover();
  await expect(page.getByRole('tooltip')).toHaveText('Change password');
  const press = () => change.evaluate(el => getComputedStyle(el, '::after').opacity);
  const before = await press();
  await page.mouse.down();
  await expect.poll(press).not.toBe(before);
  await page.mouse.move(1, 1);
  await page.mouse.up();
  await expect(password).not.toBeEditable();
  await change.press('Enter');
  await expect(password).toBeFocused();
  await password.fill('discard this replacement');
  await dialog.getByRole('button', { name: 'Keep saved password' }).click();
  await expect(change).toBeFocused();
  await expect(password).toHaveValue('');
  await expect(password).not.toBeEditable();
  await dialog.getByLabel('Keychain name').fill('Renamed keychain');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toBeHidden();
  await expect(page.getByText('Renamed keychain', { exact: true })).toBeVisible();
  const saved = await page.evaluate(
    () => window.anytermFixture.arguments.find(([command]) => command === 'save_keychain')?.[1],
  );
  expect(saved).toMatchObject({ keychain: { id: 'key-1', name: 'Renamed keychain' } });
  expect(saved).not.toHaveProperty('keychain.material');
  expect(await page.evaluate(() => localStorage.getItem('secretStore'))).toBeNull();
  expect(await page.evaluate(() => localStorage.getItem('connectionStore'))).toBeNull();
});

test('a pending system keychain prompt does not imply that the vault has no master password', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    hasVaultPassword: true,
    deferVaultStatus: true,
  });
  await page.goto('/');
  await page
    .getByRole('button', { name: /^Example keychain/ })
    .first()
    .click();
  const dialog = page.getByRole('dialog', { name: 'Edit keychain' });
  await dialog.getByRole('button', { name: 'Show saved password' }).click();
  await expect(dialog.getByText('Loading…')).toBeVisible();
  await expect(dialog.getByText(/Set a master password in Settings/)).toHaveCount(0);
  await page.evaluate(() => window.anytermFixture.settle('vault_status'));
  await expect(dialog.getByLabel('Master password')).toBeVisible();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'reveal_keychain_password',
  );
});

test('showing a saved password requires a fresh proof and never submits the display', async ({
  page,
}) => {
  await page.clock.install();
  await page.addInitScript(installDesktopFixture, { hasVaultPassword: true });
  await page.goto('/');
  await page
    .getByRole('button', { name: /^Example keychain/ })
    .first()
    .click();
  const dialog = page.getByRole('dialog', { name: 'Edit keychain' });
  const field = dialog.getByLabel('Password', { exact: true });
  const show = dialog.getByRole('button', { name: 'Show saved password' });
  const proof = dialog.getByLabel('Master password');
  const verify = dialog.getByRole('button', { name: 'Show for 15 seconds' });
  await show.focus();
  await show.press('Enter');
  await expect(proof).toBeFocused();
  await proof.fill('incorrect fixture');
  await proof.press('Enter');
  await expect(dialog.getByRole('alert')).toHaveText(/Incorrect master password/);
  await expect(field).toHaveValue('');
  await expect(proof).toHaveValue('');
  await expect(proof).toBeFocused();
  await proof.fill('test fixture passphrase');
  await page.evaluate(() => window.anytermFixture.defer('reveal_keychain_password'));
  const bounds = await verify.boundingBox();
  await verify.click();
  const pending = dialog.getByRole('button', { name: 'Working…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(dialog.getByRole('button', { name: 'Save', exact: true })).toBeDisabled();
  await proof.press('Enter');
  await page.evaluate(() => window.anytermFixture.settle('reveal_keychain_password'));
  await expect(field).toHaveValue('fixture saved password');
  await expect(proof).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      window.anytermFixture.calls.filter(c => c === 'reveal_keychain_password'),
    ),
  ).toHaveLength(2);
  await page.clock.fastForward(15_001);
  await expect(field).toHaveValue('');
  await show.click();
  await expect(proof).toHaveValue('');
  await proof.fill('test fixture passphrase');
  await verify.click();
  await expect(field).toHaveValue('fixture saved password');
  await page.evaluate(() => window.dispatchEvent(new Event('blur')));
  await expect(field).toHaveValue('');
  await show.click();
  await proof.fill('test fixture passphrase');
  await proof.press('Enter');
  await expect(field).toHaveValue('fixture saved password');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toBeHidden();
  const saved = await page.evaluate(
    () => window.anytermFixture.arguments.find(([c]) => c === 'save_keychain')?.[1],
  );
  expect(saved).not.toHaveProperty('keychain.material');
  expect(JSON.stringify(saved)).not.toContain('fixture');
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    'fixture saved password',
  );
});

test('closing or backgrounding the keychain editor invalidates a pending reveal', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 630 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(installDesktopFixture, { hasVaultPassword: true });
  await page.goto('/');
  const opener = page.getByRole('button', { name: /^Example keychain/ }).first();
  await opener.click();
  const dialog = page.getByRole('dialog', { name: 'Edit keychain' });
  const show = dialog.getByRole('button', { name: 'Show saved password' });
  for (const close of [false, true]) {
    await show.click();
    const proof = dialog.getByLabel('Master password');
    await proof.fill('test fixture passphrase');
    await page.evaluate(() => window.anytermFixture.defer('reveal_keychain_password'));
    await proof.press('Enter');
    await expect(dialog.getByRole('button', { name: 'Working…' })).toBeDisabled();
    if (close) {
      await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
      await expect(dialog).toBeHidden();
      await opener.click();
    } else {
      await page.evaluate(() => document.dispatchEvent(new Event('visibilitychange')));
    }
    await page.evaluate(() => window.anytermFixture.settle('reveal_keychain_password'));
    await expect(show).toBeVisible();
    await expect(proof).toHaveCount(0);
    await expect(dialog.getByLabel('Password', { exact: true })).toHaveValue('');
  }
  await dialog.getByRole('button', { name: 'Change password' }).click();
  await dialog.getByLabel('Password', { exact: true }).fill('replacement');
  await dialog.getByRole('button', { name: 'Save', exact: true }).click();
  await expect(dialog).toBeHidden();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([c]) => c === 'save_keychain')?.[1],
    ),
  ).toMatchObject({
    keychain: { material: { kind: 'PASSWORD', password: 'replacement' } },
  });
});

test('the locked vault exposes a recovery path and serializes unlock attempts', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { hardenedVault: true });
  await page.goto('/');
  await page.getByRole('link', { name: 'Unlock vault' }).click();
  const field = page.locator('form').getByLabel('Master password');
  const unlock = page.getByRole('button', { name: 'Unlock vault' });
  await expect(field).toHaveValue('');
  await field.fill('incorrect fixture passphrase');
  await page.evaluate(() => window.anytermFixture.defer('vault_unlock'));
  const bounds = await unlock.boundingBox();
  await field.press('Enter');
  const pending = page.getByRole('button', { name: 'Working…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await field.evaluate(input => input.closest('form')?.requestSubmit());
  expect(
    await page.evaluate(
      () => window.anytermFixture.calls.filter(command => command === 'vault_unlock').length,
    ),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('vault_unlock'));
  await expect(page.getByRole('alert')).toHaveText(
    'Could not unlock the vault with this password.',
  );
  await expect(field).toBeFocused();
  await field.fill('test fixture passphrase');
  await field.press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeFocused();

  await page.getByRole('link', { name: 'Hosts', exact: true }).click();
  await page.evaluate(() => window.anytermFixture.lockVault());
  await expect(page.getByRole('link', { name: 'Unlock vault' })).toBeVisible();
});

test('vault mode controls work in a compact dark layout and in Simplified Chinese', async ({
  page,
}) => {
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.setViewportSize({ width: 590, height: 700 });
  await page.addInitScript(installDesktopFixture, {});
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Credential vault', exact: true }).click();
  const change = page.getByRole('button', { name: 'Change mode' });
  await expect(page.getByRole('region', { name: 'Current mode' })).toContainText('Standard mode');
  await expect(page.getByRole('region', { name: 'Master password' })).toContainText('Not set');
  await expect(page.getByRole('region', { name: 'Recovery Key' })).toContainText('Not downloaded');
  await change.focus();
  await change.press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('radio', { name: /Standard mode.*Current mode/ })).toBeChecked();
  await expect(dialog.getByRole('button', { name: 'Apply changes' })).toBeDisabled();
  await dialog.getByRole('radio', { name: /Hardened mode/ }).click();
  await page.keyboard.press('Escape');
  await expect(change).toBeFocused();
  await expect(page.getByRole('heading', { name: 'Standard mode' })).toBeVisible();
  await change.click();
  await dialog.getByRole('radio', { name: /Hardened mode/ }).click();
  const enable = dialog.getByRole('button', { name: 'Switch to Hardened mode' });
  const passphrase = dialog.getByLabel('Master password');
  const confirm = dialog.getByLabel('Confirm password');
  await passphrase.fill('test fixture passphrase');
  await confirm.fill('different fixture passphrase');
  await enable.click();
  await expect(confirm).toBeFocused();
  await expect(confirm).toHaveAccessibleDescription('The passwords do not match.');
  await confirm.fill('test fixture passphrase');
  await confirm.press('Enter');
  await expect(change).toBeFocused();
  await expect(page.getByRole('region', { name: 'Current mode' })).toContainText('Hardened mode');
  await expect(page.getByRole('region', { name: 'Master password' })).toContainText('Set');
  await expect(page.getByRole('region', { name: 'Auto-lock' })).toContainText('Always on');

  await page.getByRole('link', { name: 'General' }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '凭据保险库' }).click();
  await expect(page.getByRole('region', { name: '当前模式' })).toContainText('强化模式');
  await page.getByRole('button', { name: '更改模式' }).click();
  await dialog.getByRole('radio', { name: /标准模式/ }).click();
  await dialog.getByRole('button', { name: '切换到标准模式' }).press('Enter');
  await expect(page.getByRole('heading', { name: '标准模式' })).toBeVisible();
});

test('first run lets a free user choose a master password and save the Recovery Key', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const dialog = page.getByRole('dialog', { name: 'Set up your credential vault' });
  const standard = dialog.getByRole('radio', { name: /Standard mode/ });
  await expect(standard).toBeChecked();
  await expect(dialog.getByRole('button', { name: /restore from backup/i })).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  await standard.focus();
  await page.keyboard.press('ArrowDown');
  await expect(dialog.getByRole('radio', { name: /Hardened mode/ })).toBeFocused();
  await page.keyboard.press('Space');
  await expect(dialog.getByRole('radio', { name: /Hardened mode/ })).toBeChecked();
  const password = dialog.getByLabel('Master password', { exact: true });
  await password.fill('short');
  await password.press('Enter');
  await expect(password).toBeFocused();
  await expect(password).toHaveAttribute('aria-invalid', 'true');
  await password.fill('fixture master password');
  await dialog.getByLabel('Confirm password').fill('fixture master password');
  const create = dialog.getByRole('button', { name: 'Create vault' });
  await page.evaluate(() => window.anytermFixture.defer('vault_setup'));
  await create.hover();
  const color = await create.evaluate(el => getComputedStyle(el, '::after').opacity);
  await page.mouse.down();
  await expect
    .poll(() => create.evaluate(el => getComputedStyle(el, '::after').opacity))
    .not.toBe(color);
  await page.mouse.move(1, 1);
  await page.mouse.up();
  await expect(create).toBeEnabled();
  const rect = await create.boundingBox();
  await create.click();
  const pending = dialog.getByRole('button', { name: 'Working…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(rect);
  await pending.evaluate(el => el.closest('form')?.requestSubmit());
  expect(
    await page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'vault_setup').length),
  ).toBe(1);
  await page.evaluate(() => window.anytermFixture.settle('vault_setup'));
  const download = page.getByRole('button', { name: 'Download Recovery Key' });
  await expect(download).toBeFocused();
  await expect(page.getByRole('dialog')).toContainText('cannot restore lost vault data');
  await page.evaluate(() => window.anytermFixture.defer('vault_save_recovery'));
  await download.press('Enter');
  await expect(page.getByRole('button', { name: 'Download later' })).toBeDisabled();
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_save_recovery', 'VAULT_FILE_EXISTS'),
  );
  await expect(page.getByRole('alert')).toContainText('new filename');
  await download.click();
  const saved = page.getByRole('dialog', { name: 'Recovery Key saved' });
  await expect(saved).toContainText('Keep this file private');
  await expect(saved).not.toContainText(/export|backup/i);
  await page.getByRole('button', { name: 'Done' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  expect(await page.evaluate(() => JSON.stringify(localStorage))).not.toContain(
    'fixture master password',
  );
});

test('a failed Standard unlock waits for an explicit retry and keeps password unlock available', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    autoUnlockError: 'VAULT_KEYCHAIN_UNAVAILABLE',
    hasVaultPassword: true,
  });
  await page.goto('/');
  await page.getByRole('link', { name: 'Unlock vault' }).click();
  const mode = page.getByRole('region', { name: 'Current mode' });
  const password = mode.getByLabel('Master password');
  const retry = mode.getByRole('button', { name: 'Retry' });
  await expect(mode).toContainText('Could not access the system keychain');
  await expect(password).toBeFocused();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'vault_retry_device',
  );
  await page.evaluate(() => window.anytermFixture.defer('vault_retry_device'));
  await retry.hover();
  const opacity = () => retry.evaluate(el => getComputedStyle(el, '::after').opacity);
  const before = await opacity();
  const bounds = await retry.boundingBox();
  await page.mouse.down();
  await expect.poll(opacity).not.toBe(before);
  await page.mouse.up();
  const pending = mode.getByRole('button', { name: 'Working…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(password).toBeDisabled();
  await pending.evaluate(el => (el as HTMLButtonElement).click());
  const retries = () =>
    page.evaluate(() => window.anytermFixture.calls.filter(c => c === 'vault_retry_device').length);
  expect(await retries()).toBe(1);
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_retry_device', 'VAULT_KEYCHAIN_UNAVAILABLE'),
  );
  await expect(page.getByRole('alert')).toContainText('Could not access the system keychain');
  await expect(mode.getByText(/Could not access the system keychain/)).toHaveCount(1);
  await expect(retry).toBeFocused();
  await expect(password).toBeEnabled();
  await retry.press('Enter');
  await expect(mode.getByRole('button', { name: 'Change mode' })).toBeFocused();
  await expect(mode).toContainText('Unlocked');
  await expect(retry).toHaveCount(0);
  expect(await retries()).toBe(2);
});

test('a snapshot failure shows the vault error and accepts the master password without a device retry', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 700 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, {
    autoUnlockError: 'VAULT_UNAVAILABLE',
    hasVaultPassword: true,
  });
  await page.goto('/');
  await page.getByRole('link', { name: '解锁保险库' }).click();
  const mode = page.getByRole('region', { name: '当前模式' });
  await expect(mode).toContainText('无法访问凭据保险库');
  await expect(mode).not.toContainText('无法访问系统钥匙串');
  await expect(mode.getByRole('button', { name: '重试' })).toBeVisible();
  const password = mode.getByLabel('主密码');
  await password.fill('test fixture passphrase');
  await password.press('Enter');
  await expect(mode).toContainText('已解锁');
  await expect(mode).not.toContainText('无法访问凭据保险库');
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain(
    'vault_retry_device',
  );
});

test('a legacy vault without a password allows local recovery without a subscription', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    autoUnlockError: 'VAULT_KEYCHAIN_UNAVAILABLE',
    hasRecovery: true,
    ultimate: false,
  });
  await page.goto('/');
  await page.getByRole('link', { name: 'Unlock vault' }).click();
  await expect(page.locator('#vault-passphrase')).toHaveCount(0);
  const recover = page.getByRole('button', { name: 'Use Recovery Key' });
  await recover.click();
  await page.getByLabel('New master password').fill('new fixture passphrase');
  await page.getByLabel('Confirm password').fill('new fixture passphrase');
  const choose = page.getByRole('button', { name: 'Choose Recovery Key' });
  await page.evaluate(() => window.anytermFixture.defer('vault_recover'));
  await choose.click();
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_recover', 'VAULT_INVALID_RECOVERY'),
  );
  await expect(page.getByRole('alert')).toContainText('invalid');
  await expect(choose).toBeFocused();
  await choose.press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeFocused();
  await page.getByRole('button', { name: 'Replace key' }).click();
  await page.getByRole('button', { name: 'Cancel' }).click();
  await expect(page.getByRole('button', { name: 'Replace key' })).toBeFocused();
  await expect(page.getByRole('button', { name: 'Export backup' })).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      window.anytermFixture.arguments
        .filter(([cmd]) => cmd === 'vault_recover')
        .map(([, args]) => Object.keys(args as object)),
    ),
  ).toEqual([['passphrase'], ['passphrase']]);
});

test('free Standard setup supports a custom password in compact Chinese dark mode', async ({
  page,
}) => {
  await page.setViewportSize({ width: 390, height: 610 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => localStorage.setItem('lang', 'zhCN'));
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  const field = dialog.getByLabel('主密码', { exact: true });
  await expect(field).toBeVisible();
  await expect(field).toHaveAccessibleDescription(/至少 12 个字符.*中文.*英文.*数字.*符号.*空格/);
  await expect(dialog.getByText(/至少 12 个字符/)).toBeInViewport({ ratio: 1 });
  await expect(dialog.getByRole('button', { name: '生成主密码' })).toBeVisible();
  await expect(dialog.getByLabel('确认密码')).toHaveCount(0);
  await expect(dialog).not.toContainText('从备份恢复');
  await expect(dialog).not.toContainText('字节');
  await field.fill('测试中文');
  await field.press('Tab');
  await expect(dialog.getByLabel('确认密码')).toBeFocused();
  await expect(dialog.getByRole('alert')).toHaveText('还需输入 8 个字符');
  await field.fill(' '.repeat(12));
  await expect(dialog.getByRole('alert')).toHaveText('不能全为空格');
  await field.fill('测'.repeat(341) + '😀');
  await expect(dialog.getByRole('alert')).toHaveText('请删除末尾 1 个字符');
  const phrase = '测'.repeat(12);
  await field.fill(phrase);
  await expect(dialog.getByText('符合要求')).toBeVisible();
  await dialog.getByLabel('确认密码').fill(phrase);
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  expect(await dialog.evaluate(el => getComputedStyle(el).animationName)).toBe('none');
  await dialog.getByRole('button', { name: '创建保险库' }).click();
  await expect(dialog).toContainText('无法恢复已丢失的保险库数据');
  await expect(dialog.getByRole('button', { name: '下载恢复密钥' })).toBeFocused();
  await page.getByRole('button', { name: '稍后下载' }).click();
  await expect(dialog).toBeHidden();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.find(([cmd]) => cmd === 'vault_setup')?.[1],
    ),
  ).toMatchObject({ mode: 'standard', passphrase: phrase });
});

test('a configured key without a local save receipt is never labeled downloaded', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    hasRecovery: true,
    recoveryDownloaded: false,
  });
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Credential vault' }).click();
  const key = page.getByRole('region', { name: 'Recovery Key' });
  await expect(key.getByText('Configured', { exact: true })).toBeVisible();
  await expect(key).toContainText('No download recorded');
  await key.getByRole('button', { name: 'Verify file' }).press('Enter');
  await expect(key.getByRole('status')).toContainText('matches');
  await expect(key.getByText('Downloaded', { exact: true })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Export backup' })).toHaveCount(0);
});

test('vault settings separate current state from edits and only report completed file saves', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { ultimate: false });
  await page.goto('/');
  await page.getByRole('link', { name: 'Settings', exact: true }).click();
  await page.getByRole('link', { name: 'Credential vault' }).click();
  const mode = page.getByRole('region', { name: 'Current mode' });
  const key = page.getByRole('region', { name: 'Recovery Key' });
  const password = page.getByRole('region', { name: 'Master password' });
  const backup = page.getByRole('region', { name: 'Encrypted SSH backup' });
  await expect(mode).toContainText('Unlocked');
  await expect(key).toContainText('Not downloaded');
  await expect(backup).toHaveCount(0);
  await password.getByRole('button', { name: 'Set master password' }).click();
  const editor = page.getByRole('dialog');
  const fresh = editor.getByLabel('New master password');
  await expect(fresh).toHaveAttribute('placeholder', 'Enter a new master password');
  await fresh.fill('short');
  await editor.getByLabel('Confirm password').click();
  await expect(editor.getByRole('alert')).toHaveText('Add 7 more characters.');
  await expect(editor.getByLabel('Confirm password')).toBeFocused();
  await fresh.fill('fixture master password');
  await editor.getByLabel('Confirm password').fill('fixture master password');
  await editor.getByRole('button', { name: 'Save password' }).click();
  await expect(password.getByText('Set', { exact: true })).toBeVisible();
  await expect(password.getByRole('button', { name: 'Change master password' })).toBeFocused();
  await password.getByRole('button', { name: 'Change master password' }).click();
  const current = editor.getByLabel('Current master password');
  await expect(current).toBeFocused();
  await editor.getByLabel('New master password').fill('new fixture password');
  await editor.getByLabel('Confirm password').fill('new fixture password');
  await editor.getByRole('button', { name: 'Save password' }).click();
  await expect(current).toHaveAttribute('aria-invalid', 'true');
  await current.fill('fixture master password');
  await current.press('Enter');
  await expect(editor).toBeHidden();
  expect(
    await page.evaluate(
      () => window.anytermFixture.arguments.filter(([c]) => c === 'vault_change_mode').at(-1)?.[1],
    ),
  ).toMatchObject({
    currentPassphrase: 'fixture master password',
    passphrase: 'new fixture password',
  });
  await expect(mode).toContainText('Standard mode');
  const auto = page.getByRole('switch', { name: 'Auto-lock' });
  await auto.click();
  await expect(auto).toBeChecked();
  await expect(auto).toBeFocused();
  const change = mode.getByRole('button', { name: 'Change mode' });
  await change.click();
  await editor.getByRole('radio', { name: /Hardened mode/ }).click();
  await expect(editor.getByText('Current mode')).toBeVisible();
  await expect(editor.getByLabel('Confirm password')).toHaveCount(0);
  await expect(editor.getByText(/Enter your existing master password/)).toBeVisible();
  await editor.getByRole('button', { name: 'Cancel' }).click();
  await expect(change).toBeFocused();
  await expect(mode).toContainText('Standard mode');
  const download = key.getByRole('button', { name: 'Download Recovery Key' });
  await page.evaluate(() => window.anytermFixture.defer('vault_save_recovery'));
  const rect = await download.boundingBox();
  await download.click();
  const busy = key.getByRole('button', { name: 'Working…' });
  await expect(busy).toBeDisabled();
  expect(await busy.boundingBox()).toEqual(rect);
  await expect(key).toContainText('Not downloaded');
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_save_recovery', 'VAULT_FILE_ERROR'),
  );
  await expect(key.getByRole('alert')).toBeVisible();
  await expect(key).toContainText('Not downloaded');
  await expect(backup).toHaveCount(0);
  await expect(download).toBeFocused();
  await download.press('Enter');
  await expect(key.getByText('Downloaded', { exact: true })).toBeVisible();
  await expect(key).toContainText('Downloaded on this device');
  await expect(backup).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Export backup' })).toHaveCount(0);
  const verify = key.getByRole('button', { name: 'Verify file' });
  await page.evaluate(() => window.anytermFixture.defer('vault_verify_recovery'));
  await verify.click();
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_verify_recovery', 'VAULT_INVALID_RECOVERY'),
  );
  await expect(key.getByRole('alert')).toContainText('invalid');
  await expect(verify).toBeFocused();
  await verify.press('Enter');
  await expect(key.getByRole('status')).toContainText('matches');
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('vault_recover');
  await key.getByRole('button', { name: 'Replace key' }).click();
  await expect(editor).toContainText('old key will stop working');
  await expect(editor.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('vault_save_recovery'));
  await editor.getByRole('button', { name: 'Save new key' }).click();
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_save_recovery', 'VAULT_FILE_ERROR'),
  );
  await expect(editor.getByRole('alert')).toBeVisible();
  await editor.getByRole('button', { name: 'Cancel' }).click();
  await expect(key.getByText('Downloaded', { exact: true })).toBeVisible();
  await key.getByRole('button', { name: 'Replace key' }).click();
  await editor.getByRole('button', { name: 'Save new key' }).click();
  await expect(key).toContainText('New key saved');
  await expect(key).not.toContainText(/backup|export/i);
  await expect(backup).toHaveCount(0);
  await mode.getByRole('button', { name: 'Lock vault' }).click();
  await expect(mode.getByText('Locked', { exact: true })).toBeVisible();
  await expect(password.getByText('Set', { exact: true })).toBeVisible();
  await expect(key.getByText('Downloaded', { exact: true })).toBeVisible();
  await mode.getByRole('button', { name: 'Use Recovery Key' }).click();
  await expect(editor.getByLabel('New master password')).toBeFocused();
  await editor.getByRole('button', { name: 'Cancel' }).click();
  await expect(mode.getByRole('button', { name: 'Use Recovery Key' })).toBeFocused();
});

test('blank Standard setup shows one password and requires acknowledgement before creating the vault', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.addInitScript(() => {
    let copies = 0;
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async (value: string) => {
          if (++copies === 1 || value !== document.querySelector('.vault-setup code')?.textContent)
            throw new Error('Clipboard unavailable');
        },
      },
    });
  });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  const master = dialog.getByLabel('Master password', { exact: true });
  await master.fill('              ');
  await master.press('Enter');
  await expect(master).toHaveAttribute('aria-invalid', 'true');
  await master.clear();
  await master.press('Enter');
  await expect(dialog).toHaveAccessibleName('Save your master password');
  const generated = dialog.locator('code');
  const displayed = await generated.innerText();
  expect(/^[A-HJ-NP-Z2-9]{4}(-[A-HJ-NP-Z2-9]{4}){6}$/.test(displayed)).toBe(true);
  const submit = dialog.getByRole('button', { name: 'Create vault' });
  await expect(submit).toBeDisabled();
  await submit.evaluate(node => node.closest('form')?.requestSubmit());
  await page.keyboard.press('Escape');
  await expect(dialog).toBeVisible();
  const copy = dialog.getByRole('button', { name: 'Copy password' });
  await expect(copy).toBeFocused();
  const icon = await copy.locator('svg').boundingBox();
  const boundsBeforeCopy = await copy.boundingBox();
  expect(icon!.y).toBeGreaterThanOrEqual(boundsBeforeCopy!.y);
  await copy.press('Enter');
  await expect(dialog.getByRole('alert')).toContainText('Could not copy');
  await copy.click();
  await expect(dialog.getByRole('button', { name: 'Password copied' })).toBeVisible();
  await expect(submit).toBeDisabled();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('vault_setup');
  const saved = dialog.getByRole('checkbox', { name: 'I have saved my master password' });
  await saved.focus();
  await saved.press('Space');
  await expect(submit).toBeEnabled();
  await page.evaluate(() => window.anytermFixture.defer('vault_setup'));
  const bounds = await submit.boundingBox();
  await submit.click();
  const pending = dialog.getByRole('button', { name: 'Working…' });
  await expect(pending).toBeDisabled();
  expect(await pending.boundingBox()).toEqual(bounds);
  await expect(saved).toBeDisabled();
  await expect(dialog.getByRole('button', { name: 'Set my own password' })).toBeDisabled();
  await pending.evaluate(node => node.closest('form')?.requestSubmit());
  await page.evaluate(() =>
    window.anytermFixture.settle('vault_setup', 'VAULT_KEYCHAIN_UNAVAILABLE'),
  );
  await expect(dialog.getByRole('alert')).toContainText('keychain');
  expect((await generated.innerText()) === displayed).toBe(true);
  await expect(submit).toBeFocused();
  await submit.press('Enter');
  await expect(dialog.getByRole('button', { name: 'Download Recovery Key' })).toBeFocused();
  await expect(dialog.getByText('Set', { exact: true })).toBeVisible();
  await expect(generated).toHaveCount(0);
  expect(
    await page.evaluate(pw => {
      const attempts = window.anytermFixture.arguments.filter(
        ([command]) => command === 'vault_setup',
      );
      return (
        attempts.length === 2 &&
        attempts.every(([, args]) => {
          const setup = args as { mode: string; passphrase: string };
          return setup.mode === 'standard' && setup.passphrase === pw;
        }) &&
        ![
          document.body.innerText,
          JSON.stringify(localStorage),
          JSON.stringify(sessionStorage),
        ].some(value => value.includes(pw))
      );
    }, displayed),
  ).toBe(true);
});

test('generated password can be discarded before Hardened setup and is never automatically copied', async ({
  page,
}) => {
  await page.setViewportSize({ width: 360, height: 550 });
  await page.emulateMedia({ colorScheme: 'dark', reducedMotion: 'reduce' });
  await page.addInitScript(() => {
    localStorage.setItem('lang', 'zhCN');
    Object.defineProperty(navigator, 'clipboard', {
      value: {
        writeText: async () => document.body.setAttribute('data-clipboard-used', 'true'),
      },
    });
  });
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  const hardened = dialog.getByRole('radio', { name: /强化模式/ });
  await hardened.click();
  const generate = dialog.getByRole('button', { name: '生成主密码' });
  await generate.click();
  const first = await dialog.locator('code').innerText();
  await dialog.getByRole('checkbox').click();
  await dialog.getByRole('button', { name: '改为自行设置' }).click();
  await expect(hardened).toBeChecked();
  await expect(dialog.getByLabel('主密码', { exact: true })).toBeFocused();
  await expect(dialog.locator('code')).toHaveCount(0);
  await generate.click();
  expect((await dialog.locator('code').innerText()) !== first).toBe(true);
  const saved = dialog.getByRole('checkbox', { name: '我已妥善保存主密码' });
  await expect(saved).not.toBeChecked();
  await expect(dialog.getByRole('button', { name: '创建保险库' })).toBeDisabled();
  expect(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth)).toBe(true);
  await saved.click();
  await dialog.getByRole('button', { name: '创建保险库' }).click();
  await expect(dialog.getByRole('button', { name: '下载恢复密钥' })).toBeVisible();
  await expect(page.locator('body')).not.toHaveAttribute('data-clipboard-used', 'true');
  expect(
    await page.evaluate(() => window.anytermFixture.calls.includes('write_terminal_clipboard')),
  ).toBe(false);
  expect(
    await page.evaluate(
      () =>
        (
          window.anytermFixture.arguments.find(([cmd]) => cmd === 'vault_setup')?.[1] as {
            mode: string;
          }
        )?.mode,
    ),
  ).toBe('hardened');
});

test('failed generation leaves the vault uncreated and lets the user set a password', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await page.evaluate(() => {
    Object.defineProperty(crypto, 'getRandomValues', {
      configurable: true,
      value: () => {
        throw new Error('Randomness unavailable');
      },
    });
  });
  await dialog.getByRole('button', { name: 'Generate master password' }).click();
  await expect(dialog.getByRole('alert')).toContainText('Could not generate');
  await expect(dialog.getByRole('button', { name: 'Create vault' })).toHaveCount(0);
  await expect(dialog.locator('code')).toBeHidden();
  expect(await page.evaluate(() => window.anytermFixture.calls)).not.toContain('vault_setup');
  await page.evaluate(() => Reflect.deleteProperty(crypto, 'getRandomValues'));
  const back = dialog.getByRole('button', { name: 'Set my own password' });
  await expect(back).toBeFocused();
  await back.press('Enter');
  const master = dialog.getByLabel('Master password', { exact: true });
  await expect(master).toBeFocused();
  await master.evaluate(input => {
    (input as HTMLInputElement).value = 'fixture custom password';
  });
  await master.press('Enter');
  const confirm = dialog.getByLabel('Confirm password');
  await expect(confirm).toBeFocused();
  await confirm.fill('fixture custom password');
  await confirm.press('Enter');
  await expect(dialog.getByRole('button', { name: 'Download Recovery Key' })).toBeVisible();
});

test('recovery dialog keeps unique error ids, setup lock avoids duplicates, and cleanup restores focus', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, {
    hardenedVault: true,
    hasRecovery: true,
    keychainCleanupPending: true,
  });
  await page.goto('/');
  await page.getByRole('link', { name: 'Unlock vault' }).click();

  // Trigger an inline unlock error, then open Recovery and trigger a dialog validation error.
  const unlockInput = page.locator('#vault-passphrase');
  await unlockInput.fill('incorrect fixture passphrase');
  await unlockInput.press('Enter');
  await expect(page.locator('#vault-unlock-error')).toHaveText(
    'Could not unlock the vault with this password.',
  );

  await page.getByRole('button', { name: 'Use Recovery Key' }).click();
  const dialog = page.getByRole('dialog', { name: 'Use Recovery Key' });
  const newPassword = dialog.getByLabel('New master password');
  await newPassword.fill('short');
  await newPassword.press('Enter');
  await expect(newPassword).toHaveAccessibleDescription(/Add 7 more characters/);
  await dialog.getByRole('button', { name: 'Cancel' }).click();

  // Unlock and verify keychain cleanup retry restores focus after the cleanup button unmounts.
  await unlockInput.fill('test fixture passphrase');
  await unlockInput.press('Enter');
  const cleanup = page.locator('#vault-cleanup');
  await expect(cleanup).toBeVisible();
  await cleanup.click();
  await expect(cleanup).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeFocused();
});

test('locking during setup recovery step shows one locked notice and focuses Download later', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { freshVault: true, ultimate: false });
  await page.goto('/');
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('radio', { name: /Hardened mode/ }).click();
  await dialog.getByLabel('Master password', { exact: true }).fill('fixture master password');
  await dialog.getByLabel('Confirm password').fill('fixture master password');
  await dialog.getByRole('button', { name: 'Create vault' }).click();

  const download = dialog.getByRole('button', { name: 'Download Recovery Key' });
  await expect(download).toBeFocused();
  await page.evaluate(() => window.anytermFixture.defer('vault_save_recovery'));
  await download.click();
  await page.evaluate(() => {
    window.anytermFixture.lockVault();
    window.anytermFixture.settle('vault_save_recovery', 'VAULT_LOCKED');
  });
  await expect(
    dialog.getByText('Unlock the credential vault in Settings and try again.'),
  ).toHaveCount(1);
  await expect(download).toBeDisabled();
  await expect(dialog.getByRole('button', { name: 'Download later' })).toBeFocused();
});
