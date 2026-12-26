import { defineStore } from 'pinia';
import { touchTerminal } from '@/composables/usePlatform';
import { getVaultStatus, type VaultStatus } from '@/common/vault';

export const useVaultStore = defineStore('credentialVault', () => {
  const status = ref<VaultStatus>();
  const workspaceLocked = computed(
    () => touchTerminal && !!status.value?.locked && !status.value.needsSetup,
  );
  const loading = ref(false);
  const error = ref<unknown>();
  let revision = 0;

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
    if (loading.value) return;
    loading.value = true;
    const before = revision;
    try {
      const value = await getVaultStatus();
      if (revision === before) apply(value);
    } catch (failure) {
      if (revision === before) error.value = failure;
    } finally {
      loading.value = false;
    }
  };

  return { status, workspaceLocked, loading, error, apply, refresh, run, busy };
});
