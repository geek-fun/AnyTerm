import { defineStore } from 'pinia';
import { getVaultStatus, type VaultStatus } from '@/common/vault';

export const useVaultStore = defineStore('credentialVault', () => {
  const status = ref<VaultStatus>();
  const loading = ref(false);
  const error = ref<unknown>();
  let revision = 0;

  const apply = (value: VaultStatus) => {
    revision++;
    status.value = value;
    error.value = undefined;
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

  return { status, loading, error, apply, refresh };
});
