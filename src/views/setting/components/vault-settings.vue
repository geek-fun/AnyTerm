<template>
  <div
    v-if="vault.loading && !vault.status && !vault.error"
    class="vault-row text-sm"
    role="status"
  >
    {{ $t('common.loading') }}
  </div>
  <div v-else-if="!vault.status || vault.error" class="vault-row">
    <p class="text-sm text-destructive-text" role="alert">
      {{ $t(vaultErrorKey(vault.error, 'vault.unavailable')) }}
    </p>
    <Button
      variant="outline"
      :disabled="vault.loading"
      :pending="vault.loading"
      :pending-label="$t('common.loading')"
      @click="vault.refresh()"
    >
      {{ $t('common.retry') }}
    </Button>
  </div>
  <template v-else>
    <div class="vault-row">
      <div class="vault-summary">
        <h3>{{ $t(vault.status.mode === 'standard' ? 'vault.standard' : 'vault.hardened') }}</h3>
        <p>
          {{ $t(vault.status.mode === 'standard' ? 'vault.standardHelp' : 'vault.hardenedHelp') }}
        </p>
        <p v-if="vault.status.mode === 'hardened'" role="status">
          {{ $t(vault.status.locked ? 'vault.locked' : 'vault.unlocked') }}
        </p>
      </div>

      <div v-if="!vault.status.locked && !targetMode" class="vault-actions">
        <Button
          v-if="vault.status.mode === 'standard'"
          id="vault-enable-hardened"
          variant="outline"
          :disabled="!!pending"
          @click="selectMode('hardened')"
        >
          {{ $t('vault.enableHardened') }}
        </Button>
        <template v-else>
          <Button
            id="vault-lock"
            variant="outline"
            :disabled="!!pending"
            :pending="pending === 'lock'"
            :pending-label="$t('vault.working')"
            @click="lock"
          >
            {{ $t('vault.lock') }}
          </Button>
          <Button
            id="vault-enable-standard"
            variant="ghost"
            :disabled="!!pending"
            @click="selectMode('standard')"
          >
            {{ $t('vault.enableStandard') }}
          </Button>
        </template>
      </div>
    </div>

    <form
      v-if="vault.status.locked || targetMode"
      ref="form"
      :key="targetMode || 'unlock'"
      class="vault-row vault-form"
      @submit.prevent="submit"
      @input="clearError"
    >
      <template v-if="targetMode !== 'standard'">
        <div class="vault-field">
          <Label for="vault-passphrase">{{ $t('vault.passphrase') }}</Label>
          <input
            id="vault-passphrase"
            name="passphrase"
            type="password"
            class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
            autocomplete="off"
            :disabled="!!pending"
            :aria-invalid="invalidField === 'vault-passphrase' || undefined"
            :aria-describedby="
              invalidField === 'vault-passphrase'
                ? 'vault-error'
                : targetMode
                  ? 'vault-passphrase-help'
                  : undefined
            "
          />
          <p v-if="targetMode" id="vault-passphrase-help">{{ $t('vault.passphraseHelp') }}</p>
        </div>
        <div v-if="targetMode" class="vault-field">
          <Label for="vault-confirm">{{ $t('vault.confirmPassphrase') }}</Label>
          <input
            id="vault-confirm"
            name="confirmation"
            type="password"
            class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
            autocomplete="off"
            :disabled="!!pending"
            :aria-invalid="invalidField === 'vault-confirm' || undefined"
            :aria-describedby="invalidField === 'vault-confirm' ? 'vault-error' : undefined"
          />
        </div>
      </template>
      <p v-else>{{ $t('vault.switchStandardHelp') }}</p>

      <div class="vault-actions">
        <Button
          type="submit"
          :disabled="!!pending"
          :pending="pending === 'submit'"
          :pending-label="$t('vault.working')"
        >
          {{
            $t(
              targetMode === 'standard'
                ? 'vault.enableStandard'
                : targetMode === 'hardened'
                  ? 'vault.enableHardened'
                  : 'vault.unlock',
            )
          }}
        </Button>
        <Button v-if="targetMode" variant="outline" :disabled="!!pending" @click="cancel">
          {{ $t('dialogOps.cancel') }}
        </Button>
      </div>
    </form>

    <p v-if="error" id="vault-error" class="mt-3 text-sm text-destructive-text" role="alert">
      {{ $t(error) }}
    </p>

    <div v-if="vault.status.keychainCleanupPending" class="vault-row">
      <p class="vault-summary" role="status">{{ $t('vault.keychainCleanup') }}</p>
      <Button
        variant="outline"
        :disabled="!!pending"
        :pending="pending === 'cleanup'"
        :pending-label="$t('vault.working')"
        @click="perform('cleanup', retryVaultKeychainCleanup)"
      >
        {{ $t('common.retry') }}
      </Button>
    </div>
  </template>
</template>

<script setup lang="ts">
import {
  changeVaultMode,
  lockVault,
  retryVaultKeychainCleanup,
  unlockVault,
  vaultErrorKey,
  type VaultMode,
  type VaultStatus,
} from '@/common/vault';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { useVaultStore } from '@/store/vaultStore';

const vault = useVaultStore();
const form = ref<HTMLFormElement>();
const targetMode = ref<VaultMode>();
const pending = ref<'submit' | 'lock' | 'cleanup'>();
const invalidField = ref('');
const error = ref('');

const focus = async (id: string) => {
  await nextTick();
  document.getElementById(id)?.focus();
};

onMounted(() => {
  if (vault.status?.locked) void focus('vault-passphrase');
});

const clearError = () => {
  error.value = '';
  invalidField.value = '';
};

const selectMode = (mode: VaultMode) => {
  clearError();
  targetMode.value = mode;
  if (mode === 'hardened') void focus('vault-passphrase');
  else void nextTick(() => form.value?.querySelector('button')?.focus());
};

const cancel = () => {
  const mode = targetMode.value;
  form.value?.reset();
  targetMode.value = undefined;
  clearError();
  void focus(mode === 'hardened' ? 'vault-enable-hardened' : 'vault-enable-standard');
};

watch(
  () => vault.status?.locked,
  locked => {
    if (locked && targetMode.value) {
      form.value?.reset();
      targetMode.value = undefined;
    }
  },
);

const perform = async (
  action: NonNullable<typeof pending.value>,
  operation: () => Promise<VaultStatus>,
) => {
  if (pending.value) return false;
  pending.value = action;
  clearError();
  const before = vault.status;
  try {
    const result = await operation();
    if (vault.status === before) vault.apply(result);
    return true;
  } catch (failure) {
    error.value = vaultErrorKey(failure, 'vault.unavailable');
    if (error.value === 'vault.invalidPassphrase') {
      invalidField.value = 'vault-passphrase';
    }
    return false;
  } finally {
    pending.value = undefined;
  }
};

const lock = async () => {
  if (await perform('lock', lockVault)) await focus('vault-passphrase');
};

const submit = async () => {
  if (pending.value || !form.value) return;
  const element = form.value;
  const fields = new FormData(element);
  const passphrase = String(fields.get('passphrase') ?? '');
  const mode = targetMode.value;
  clearError();
  if (
    mode !== 'standard' &&
    (!passphrase || (mode === 'hardened' && [...passphrase].length < 12))
  ) {
    error.value = mode ? 'vault.passphraseHelp' : 'vault.passphraseRequired';
    invalidField.value = 'vault-passphrase';
  } else if (mode === 'hardened' && passphrase !== fields.get('confirmation')) {
    error.value = 'vault.passphraseMismatch';
    invalidField.value = 'vault-confirm';
  }
  if (invalidField.value) {
    await focus(invalidField.value);
    return;
  }

  const ok = await perform('submit', () =>
    mode
      ? changeVaultMode(mode, mode === 'hardened' ? passphrase : undefined)
      : unlockVault(passphrase),
  );
  if (ok) {
    element.reset();
    targetMode.value = undefined;
    await focus(mode === 'standard' ? 'vault-enable-hardened' : 'vault-lock');
  } else if (invalidField.value) {
    await focus(invalidField.value);
  }
};
</script>

<style scoped>
.vault-row {
  display: flex;
  min-height: 64px;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 12px 20px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 14px;
}

.vault-row h3 {
  font-weight: 600;
}

.vault-row p {
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}

.vault-row p[role='alert'] {
  color: hsl(var(--destructive-text));
}

.vault-summary {
  display: grid;
  flex: 1 1 220px;
  gap: 4px;
}

.vault-form {
  display: grid;
  justify-content: stretch;
}

.vault-field {
  display: grid;
  max-width: 360px;
  gap: 6px;
}

.vault-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
