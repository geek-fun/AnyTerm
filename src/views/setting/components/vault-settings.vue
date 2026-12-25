<script setup lang="ts">
import {
  Clock3,
  FileKey2,
  KeyRound,
  LockKeyhole,
  LockKeyholeOpen,
  ShieldCheck,
} from 'lucide-vue-next';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { useI18n } from 'vue-i18n';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Switch } from '@/components/ui/switch';
import {
  lockVault,
  retryVaultDevice,
  retryVaultKeychainCleanup,
  saveRecoveryKey,
  setVaultAutoLock,
  vaultErrorKey,
  verifyRecoveryKey,
  type VaultStatus,
} from '@/common/vault';
import { useVaultStore } from '@/store/vaultStore';
import VaultForm from './vault-form.vue';

const phone = usePhoneLayout();
const { locale } = useI18n();
const vault = useVaultStore();
const status = computed(() => vault.status);
type Action = 'mode' | 'password' | 'recover' | 'replace';
const action = ref<Action>();
const pending = ref('');
const error = ref('');
const notice = ref('');
const feedback = ref('');
const retryError = computed(() => (feedback.value === 'device' ? error.value : ''));
const passwordAction = computed(() =>
  status.value?.hasPassphrase ? 'vault.changePassword' : 'vault.setPassword',
);
const recoveryState = computed(() => {
  if (!status.value?.recoveryAvailable) return 'vault.noRecovery';
  return status.value.recoverySavedAt ? 'vault.hasRecovery' : 'vault.configured';
});
const date = (seconds: number) =>
  new Intl.DateTimeFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en-US', {
    dateStyle: 'medium',
    timeStyle: 'short',
  }).format(seconds * 1000);
const titles = computed(() => ({
  mode: 'vault.changeMode',
  password: passwordAction.value,
  recover: 'vault.useRecovery',
  replace: 'vault.replaceTitle',
}));
const descriptions = {
  mode: 'vault.modeHelp',
  password: 'vault.passwordEditHelp',
  recover: 'vault.recoverHelp',
  replace: 'vault.replaceHelp',
};

const focus = async (id: string) => {
  await nextTick();
  document.getElementById('vault-' + id)?.focus();
};
const homeControl = () => (status.value?.autoLock ? 'lock' : 'mode');
let returnTo = '';
const select = (target: Action) => {
  error.value = notice.value = '';
  returnTo = target;
  action.value = target;
};
const close = () => {
  if (vault.busy) return;
  action.value = undefined;
  error.value = '';
};
const done = () => {
  const previous = action.value;
  close();
  feedback.value = previous ?? '';
  if (previous === 'password') notice.value = 'vault.passwordSaved';
  if (previous === 'recover') {
    notice.value = 'vault.recovered';
    returnTo = homeControl();
  }
};
// Unlock events can unmount the form before the command returns.
let shouldFocusAfterUnlock = false;
watch([() => status.value?.locked, () => vault.busy], ([locked, busy], [wasLocked]) => {
  if (locked && !wasLocked) {
    shouldFocusAfterUnlock = false;
    action.value = undefined;
    notice.value = error.value = '';
    returnTo = status.value?.hasPassphrase ? 'passphrase' : 'retry';
    void focus(returnTo);
  }
  if (wasLocked && locked === false && !action.value) shouldFocusAfterUnlock = true;
  if (shouldFocusAfterUnlock && !busy) {
    shouldFocusAfterUnlock = false;
    void focus(homeControl());
  }
});
const run = async (name: string, operation: () => Promise<VaultStatus | null>, success = '') => {
  if (vault.busy) return;
  pending.value = feedback.value = name;
  notice.value = error.value = '';
  try {
    if (await vault.run(operation)) {
      notice.value = success;
      action.value = undefined;
    }
  } catch (cause) {
    error.value = vaultErrorKey(cause, 'vault.unavailable');
  } finally {
    pending.value = '';
    if (action.value === 'replace') await focus('confirm-replace');
    else if (name === 'device') await focus(status.value?.locked ? 'retry' : homeControl());
    else if (name === 'cleanup')
      await focus(
        status.value?.keychainCleanupPending
          ? 'cleanup'
          : status.value?.locked
            ? status.value.hasPassphrase
              ? 'passphrase'
              : 'retry'
            : homeControl(),
      );
    else if (!status.value?.locked) await focus(name);
  }
};
const download = () =>
  run(
    'replace',
    saveRecoveryKey,
    status.value?.recoveryAvailable ? 'vault.afterRotation' : 'vault.saved',
  );
</script>

<template>
  <div v-if="vault.loading && !status && !vault.error" class="vault-row text-sm" role="status">
    {{ $t('common.loading') }}
  </div>
  <div v-else-if="!status || vault.error" class="vault-row">
    <p class="text-sm text-destructive-text" role="alert">
      {{ $t(vaultErrorKey(vault.error, 'vault.unavailable')) }}
    </p>
    <Button
      variant="outline"
      :disabled="vault.loading"
      :pending="vault.loading"
      :pending-label="$t('common.loading')"
      @click="vault.refresh()"
      >{{ $t('common.retry') }}</Button
    >
  </div>
  <div v-else-if="!status.needsSetup" class="vault-settings">
    <section class="vault-mode" aria-labelledby="current-mode">
      <div class="mode-header">
        <div class="flex items-center gap-2">
          <ShieldCheck :size="19" aria-hidden="true" />
          <h3 id="current-mode">{{ $t('vault.currentMode') }}</h3>
        </div>
        <span class="lock-state" :data-locked="status.locked" role="status">
          <LockKeyhole v-if="status.locked" :size="14" aria-hidden="true" />
          <LockKeyholeOpen v-else :size="14" aria-hidden="true" />
          {{ $t(status.locked ? 'vault.isLocked' : 'vault.isUnlocked') }}
        </span>
      </div>
      <div class="vault-row mode-body">
        <div class="vault-summary">
          <h4>{{ $t('vault.' + status.mode) }}</h4>
          <p>{{ $t(status.mode === 'standard' ? 'vault.standardHelp' : 'vault.manualUnlock') }}</p>
        </div>
        <div v-if="!status.locked" class="vault-actions">
          <Button id="vault-mode" variant="outline" :disabled="vault.busy" @click="select('mode')">
            {{ $t('vault.changeMode') }}
          </Button>
          <Button
            v-if="status.autoLock"
            id="vault-lock"
            variant="outline"
            :disabled="vault.busy"
            :pending="pending === 'lock'"
            :pending-label="$t('vault.working')"
            @click="run('lock', lockVault)"
          >
            {{ $t('vault.lock') }}
          </Button>
        </div>
      </div>
      <div v-if="status.autoUnlockError" class="vault-row">
        <p class="vault-summary text-sm" :role="retryError ? 'alert' : 'status'">
          {{ $t(retryError || vaultErrorKey(status.autoUnlockError, 'vault.unavailable')) }}
        </p>
        <Button
          id="vault-retry"
          variant="outline"
          :disabled="vault.busy"
          :pending="pending === 'device'"
          :pending-label="$t('vault.working')"
          @click="run('device', retryVaultDevice)"
        >
          {{ $t('common.retry') }}
        </Button>
      </div>
      <div v-if="status.locked && status.hasPassphrase" class="vault-row">
        <VaultForm action="unlock" @recover="select('recover')" />
      </div>
      <p v-if="feedback === 'recover' && notice" class="feedback" role="status">{{ $t(notice) }}</p>
    </section>

    <section class="vault-row" aria-labelledby="password-label">
      <KeyRound class="row-icon" :size="17" aria-hidden="true" />
      <div class="vault-summary">
        <div class="vault-label">
          <h3 id="password-label">{{ $t('vault.passphrase') }}</h3>
          <span class="status" :data-tone="status.hasPassphrase ? 'success' : undefined">
            {{ $t(status.hasPassphrase ? 'vault.set' : 'vault.notSet') }}
          </span>
        </div>
        <p>
          {{
            $t(
              status.mode === 'hardened'
                ? 'vault.passwordRequired'
                : status.hasPassphrase
                  ? 'vault.passwordHelp'
                  : 'vault.fallbackHelp',
            )
          }}
        </p>
        <p v-if="feedback === 'password' && notice" class="feedback" role="status">
          {{ $t(notice) }}
        </p>
      </div>
      <Button
        v-if="!status.locked"
        id="vault-password"
        variant="outline"
        :disabled="vault.busy"
        @click="select('password')"
        >{{ $t(passwordAction) }}</Button
      >
    </section>

    <section class="vault-row" aria-labelledby="vault-auto-label">
      <Clock3 class="row-icon" :size="17" aria-hidden="true" />
      <div class="vault-summary">
        <div class="vault-label">
          <h3 id="vault-auto-label">{{ $t('vault.autoLock') }}</h3>
          <span class="status" :data-tone="status.autoLock ? 'success' : undefined" role="status">
            {{
              $t(
                pending === 'auto'
                  ? 'vault.working'
                  : status.mode === 'hardened'
                    ? 'vault.autoRequired'
                    : status.autoLock
                      ? 'vault.autoOn'
                      : 'vault.autoOff',
              )
            }}
          </span>
        </div>
        <p>
          {{
            $t(
              status.mode === 'hardened'
                ? 'vault.autoInfo'
                : status.hasPassphrase
                  ? 'vault.autoLockHelp'
                  : 'vault.autoNeedsPassword',
            )
          }}
        </p>
      </div>
      <Switch
        v-if="status.mode === 'standard' && status.hasPassphrase && !status.locked"
        id="vault-auto"
        aria-labelledby="vault-auto-label"
        :checked="status.autoLock"
        :disabled="vault.busy"
        @update:checked="value => run('auto', () => setVaultAutoLock(value))"
      />
    </section>

    <section class="vault-row" aria-labelledby="recovery-label">
      <FileKey2 class="row-icon" :size="17" aria-hidden="true" />
      <div class="vault-summary">
        <div class="vault-label">
          <h3 id="recovery-label">{{ $t('vault.recovery') }}</h3>
          <span class="status" :data-tone="status.recoveryAvailable ? 'success' : 'warning'">
            {{ $t(recoveryState) }}
          </span>
        </div>
        <p v-if="status.recoverySavedAt">
          {{ $t('vault.downloadDate', { date: date(status.recoverySavedAt) }) }}
        </p>
        <p>
          {{
            $t(
              !status.recoveryAvailable
                ? 'vault.saveKeyHelp'
                : status.recoverySavedAt
                  ? 'vault.recoveryReady'
                  : 'vault.noDownloadRecord',
            )
          }}
        </p>
        <p v-if="['verify', 'replace'].includes(feedback) && notice" class="feedback" role="status">
          {{ $t(notice) }}
        </p>
        <p
          v-if="!action && ['verify', 'replace'].includes(feedback) && error"
          class="text-destructive-text"
          role="alert"
        >
          {{ $t(error) }}
        </p>
      </div>
      <div v-if="!status.locked" class="vault-actions">
        <Button
          v-if="status.recoveryAvailable"
          id="vault-verify"
          variant="outline"
          :disabled="vault.busy"
          :pending="pending === 'verify'"
          :pending-label="$t('vault.working')"
          @click="run('verify', verifyRecoveryKey, 'vault.verified')"
          >{{ $t('vault.verify') }}</Button
        >
        <Button
          v-if="status.recoveryAvailable"
          id="vault-replace"
          variant="ghost"
          :disabled="vault.busy"
          @click="select('replace')"
          >{{ $t('vault.rotate') }}</Button
        >
        <Button
          v-else
          id="vault-replace"
          :disabled="vault.busy"
          :pending="pending === 'replace'"
          :pending-label="$t('vault.working')"
          @click="download"
          >{{ $t('vault.download') }}</Button
        >
      </div>
      <Button
        v-else-if="status.recoveryAvailable && !status.hasPassphrase"
        id="vault-recover"
        :disabled="vault.busy"
        @click="select('recover')"
        >{{ $t('vault.useRecovery') }}</Button
      >
    </section>

    <div v-if="status.keychainCleanupPending" class="vault-row">
      <p class="vault-summary text-sm" role="status">{{ $t('vault.keychainCleanup') }}</p>
      <Button
        id="vault-cleanup"
        variant="outline"
        :disabled="vault.busy"
        :pending="pending === 'cleanup'"
        :pending-label="$t('vault.working')"
        @click="run('cleanup', retryVaultKeychainCleanup)"
      >
        {{ $t('common.retry') }}
      </Button>
    </div>
    <p
      v-if="error && !['verify', 'replace', 'device'].includes(feedback)"
      class="text-sm text-destructive-text"
      role="alert"
    >
      {{ $t(error) }}
    </p>
    <Dialog :open="!!action" @update:open="open => !open && close()">
      <DialogContent
        v-if="action"
        :mobile="action === 'replace' ? 'dialog' : 'page'"
        class="vault-dialog"
        :show-close="phone && action !== 'replace' && !vault.busy"
        track-edits
        @close-auto-focus.prevent="focus(returnTo)"
        @interact-outside.prevent
      >
        <DialogHeader>
          <DialogTitle>{{ $t(titles[action]) }}</DialogTitle>
          <DialogDescription>{{ $t(descriptions[action]) }}</DialogDescription>
        </DialogHeader>
        <template v-if="action === 'replace'">
          <p v-if="error" class="text-sm text-destructive-text" role="alert">{{ $t(error) }}</p>
          <div class="vault-actions">
            <Button variant="outline" :disabled="vault.busy" @click="close">{{
              $t('dialogOps.cancel')
            }}</Button>
            <Button
              id="vault-confirm-replace"
              :pending="pending === 'replace'"
              :pending-label="$t('vault.working')"
              :disabled="vault.busy"
              @click="download"
              >{{ $t('vault.replace') }}</Button
            >
          </div>
        </template>
        <VaultForm v-else :key="action" :action="action" @cancel="close" @done="done" />
      </DialogContent>
    </Dialog>
  </div>
</template>

<style scoped>
.vault-settings {
  container-type: inline-size;
}
.vault-mode {
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
  background: hsl(var(--surface));
  margin-bottom: 8px;
  padding-inline: 16px;
}
.mode-header,
.vault-row,
.vault-label,
.vault-actions,
.lock-state {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
}
.mode-header {
  justify-content: space-between;
  padding-top: 14px;
}
.mode-header h3 {
  font-size: 13px;
  font-weight: 550;
  color: hsl(var(--muted-foreground));
}
.lock-state {
  gap: 5px;
  color: hsl(var(--status-success));
  font-size: 13px;
  font-weight: 550;
}
.lock-state[data-locked='true'] {
  color: hsl(var(--status-warning));
}
.vault-row {
  min-height: 68px;
  gap: 12px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 16px;
}
.vault-mode + .vault-row,
.mode-body {
  border: none;
}
.mode-body {
  padding-top: 6px;
}
.mode-body h4 {
  font-size: 18px;
  font-weight: 640;
  letter-spacing: -0.02em;
}
.vault-row h3 {
  font-weight: 600;
}
.row-icon {
  align-self: flex-start;
  margin-top: 2px;
  color: hsl(var(--muted-foreground));
}
.vault-summary {
  display: grid;
  flex: 1 1 218px;
  gap: 4px;
  min-width: 0;
}
.vault-summary p,
.feedback {
  font-size: 13px;
  line-height: 1.45;
}
.vault-summary p:not(.feedback, [role='alert']) {
  color: hsl(var(--muted-foreground));
}
.feedback {
  color: hsl(var(--status-success));
}
.vault-mode .feedback {
  padding-bottom: 12px;
}
.vault-actions {
  gap: 8px;
}
.vault-row :deep(.vault-form) {
  width: min(100%, 400px);
}
@container (max-width: 470px) {
  .vault-settings > section.vault-row {
    display: grid;
    grid-template-columns: 17px minmax(0, 1fr);
    align-items: start;
    justify-items: start;
  }
  .vault-row > :nth-child(3) {
    grid-column: 2;
  }
  .mode-body .vault-summary {
    flex-basis: 100%;
  }
}
</style>
