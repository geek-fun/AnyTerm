import { invoke, isTauri } from '@tauri-apps/api/core';
import { PLATFORM_ACCOUNT_ENABLED, accountStatus, refreshAccount } from '../src/common/account';

jest.mock('@tauri-apps/api/core', () => ({
  invoke: jest.fn(),
  isTauri: jest.fn(() => true),
}));

test('platform account integration stays disabled before v1 and avoids IPC requests', async () => {
  expect(PLATFORM_ACCOUNT_ENABLED).toBe(false);
  accountStatus.value = undefined;
  await refreshAccount();
  await refreshAccount(true);
  expect(isTauri).not.toHaveBeenCalled();
  expect(invoke).not.toHaveBeenCalled();
  expect(accountStatus.value).toBeUndefined();
});
