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
  await expect(dialog.getByLabel('Password', { exact: true })).toHaveValue('');
  await dialog.getByLabel('Key Name').fill('Renamed keychain');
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

test('the locked vault exposes a recovery path and serializes unlock attempts', async ({
  page,
}) => {
  await page.addInitScript(installDesktopFixture, { hardenedVault: true });
  await page.goto('/');
  await page.getByRole('link', { name: 'Unlock vault' }).click();
  const field = page.getByLabel('Vault passphrase');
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
    'Could not unlock the vault with this passphrase.',
  );
  await expect(field).toBeFocused();
  await field.fill('test fixture passphrase');
  await field.press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeFocused();

  await page.getByRole('link', { name: 'Home', exact: true }).click();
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
  const enable = page.getByRole('button', { name: 'Enable Hardened mode' });
  await enable.focus();
  await enable.press('Enter');
  const passphrase = page.getByLabel('Vault passphrase');
  const confirm = page.getByLabel('Confirm passphrase');
  await expect(passphrase).toBeFocused();
  await passphrase.fill('test fixture passphrase');
  await confirm.fill('different fixture passphrase');
  await enable.click();
  await expect(confirm).toBeFocused();
  await expect(confirm).toHaveAccessibleDescription('The passphrases do not match.');
  await confirm.fill('test fixture passphrase');
  await confirm.press('Enter');
  await expect(page.getByRole('button', { name: 'Lock vault' })).toBeFocused();

  await page.getByRole('link', { name: 'General' }).click();
  await page.getByRole('combobox', { name: 'Language' }).click();
  await page.getByRole('option', { name: '简体中文' }).click();
  await page.getByRole('link', { name: '凭据保险库' }).click();
  await page.getByRole('button', { name: '使用标准模式' }).click();
  await page.getByRole('button', { name: '使用标准模式' }).press('Enter');
  await expect(page.getByRole('heading', { name: '标准模式' })).toBeVisible();
});
