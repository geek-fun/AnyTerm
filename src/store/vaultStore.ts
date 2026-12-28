import { isTauri } from '@tauri-apps/api/core';
import { defineStore } from 'pinia';
import { touchTerminal } from '@/composables/usePlatform';
import { getVaultStatus, type VaultStatus } from '@/common/vault';

export const useVaultStore = defineStore('credentialVault', () => {
  const status = ref<VaultStatus>();
  const loading = ref(false);
  const error = ref<unknown>();
  const suspended = ref(false);
  const workspaceLocked = computed(
    () =>
      touchTerminal &&
      (suspended.value ||
        !!error.value ||
        (!status.value && isTauri()) ||
        (!!status.value?.locked && !status.value.needsSetup)),
  );
  let revision = 0;
  let readId = 0;

  const suspend = () => {
    // A read started before backgrounding cannot clear the foreground privacy screen.
    readId++;
    revision++;
    loading.value = false;
    suspended.value = true;
  };

  const apply = (value: VaultStatus) => {
    revision++;
    status.value = value;
    error.value = undefined;
  };

  const busy = ref(false);
  const run = async (operation: () => Promise<VaultStatus | null>) => {
    if (busy.value) return false;
    busy.value = true;
    const before = revision;
    try {
      const result = await operation();
      if (!result) return false;
      // A screen lock or other native state change wins over a late response.
      if (revision === before) apply(result);
      return true;
    } finally {
      busy.value = false;
    }
  };

  const refresh = async () => {
    if (loading.value || (touchTerminal && document.hidden)) return;
    const request = ++readId;
    loading.value = true;
    const before = revision;
    try {
      const value = await getVaultStatus();
      if (revision === before) apply(value);
    } catch (failure) {
      if (revision === before) error.value = failure || 'VAULT_UNAVAILABLE';
    } finally {
      if (request === readId) {
        loading.value = false;
        suspended.value = false;
      }
    }
  };

  return { status, workspaceLocked, suspended, loading, error, apply, suspend, refresh, run, busy };
});
