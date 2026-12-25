<script setup lang="ts">
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { KeyRound, ShieldCheck } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { saveRecoveryKey, vaultErrorKey, type VaultMode } from '@/common/vault';
import { useVaultStore } from '@/store/vaultStore';
import VaultForm from './vault-form.vue';
import VaultGeneratedPassword from './vault-generated-password.vue';

const phone = usePhoneLayout();
const vault = useVaultStore();
const selectedMode = ref<VaultMode>('standard');
const step = ref<'setup' | 'generated' | 'recovery' | 'saved'>();
const error = ref('');
const primary = ref<HTMLElement>();
const headings = {
  setup: 'vault.setup',
  generated: 'vault.generatedTitle',
  recovery: 'vault.download',
  saved: 'vault.saved',
};
watch(
  () => vault.status?.needsSetup,
  needed => {
    if (needed) step.value = 'setup';
  },
  { immediate: true },
);

const focusButton = async () => {
  await nextTick();
  primary.value?.querySelector<HTMLElement>('button:not(:disabled)')?.focus();
};
watch(
  () => vault.status?.locked,
  locked => {
    if (locked && step.value === 'recovery') void focusButton();
  },
);
const created = async () => {
  step.value = 'recovery';
  await focusButton();
};
const download = async () => {
  error.value = '';
  try {
    if (await vault.run(saveRecoveryKey)) step.value = 'saved';
  } catch (cause) {
    error.value = vaultErrorKey(cause, 'vault.fileError');
  }
  await focusButton();
};
const finish = () => {
  if (!vault.busy && !vault.status?.needsSetup) step.value = undefined;
};
const focusPage = () => {
  document.querySelector<HTMLElement>('.sidebar a[aria-current="page"]')?.focus();
};
const generate = (mode: VaultMode) => {
  selectedMode.value = mode;
  step.value = 'generated';
};
const back = async () => {
  step.value = 'setup';
  await nextTick();
  document.getElementById('vault-passphrase')?.focus();
};
</script>

<template>
  <Dialog
    :open="!!step"
    @update:open="open => !open && (phone && step === 'generated' ? back() : finish())"
  >
    <DialogContent
      v-if="step"
      mobile="page"
      :mobile-root="step !== 'generated'"
      :show-close="phone && step === 'generated' && !vault.busy"
      class="vault-dialog vault-setup"
      @interact-outside.prevent
      @close-auto-focus.prevent="focusPage"
    >
      <DialogHeader>
        <DialogTitle class="flex items-center gap-2">
          <KeyRound
            v-if="step === 'recovery' || step === 'generated'"
            :size="18"
            aria-hidden="true"
          />
          <ShieldCheck v-else :size="18" aria-hidden="true" />
          {{ $t(headings[step]) }}
        </DialogTitle>
        <DialogDescription>{{ $t('vault.' + step + 'Description') }}</DialogDescription>
      </DialogHeader>
      <VaultForm
        v-if="step === 'setup'"
        action="setup"
        :initial-mode="selectedMode"
        @generate="generate"
        @done="created"
      />
      <VaultGeneratedPassword
        v-else-if="step === 'generated'"
        :mode="selectedMode"
        @cancel="back"
        @done="created"
      />
      <template v-else>
        <dl v-if="vault.status" class="vault-review">
          <dt>{{ $t('vault.currentMode') }}</dt>
          <dd>{{ $t('vault.' + vault.status.mode) }}</dd>
          <dt>{{ $t('vault.passphrase') }}</dt>
          <dd>{{ $t(vault.status.hasPassphrase ? 'vault.set' : 'vault.notSet') }}</dd>
          <dt>{{ $t('vault.recovery') }}</dt>
          <dd class="status" :data-tone="vault.status.recoveryAvailable ? 'success' : 'warning'">
            {{
              $t(
                !vault.status.recoveryAvailable
                  ? 'vault.noRecovery'
                  : vault.status.recoverySavedAt
                    ? 'vault.hasRecovery'
                    : 'vault.configured',
              )
            }}
          </dd>
        </dl>
        <p
          v-if="vault.status?.locked && step === 'recovery'"
          :role="error === 'vault.lockedHelp' ? 'alert' : 'status'"
          class="text-sm"
          :class="{ 'text-destructive-text': error === 'vault.lockedHelp' }"
        >
          {{ $t('vault.lockedHelp') }}
        </p>
        <p
          v-if="
            error && !(vault.status?.locked && step === 'recovery' && error === 'vault.lockedHelp')
          "
          role="alert"
          class="text-sm text-destructive-text"
        >
          {{ $t(error) }}
        </p>
        <div ref="primary" class="flex flex-wrap items-center gap-2">
          <template v-if="step === 'recovery'">
            <Button
              :disabled="vault.busy || vault.status?.locked"
              :pending="vault.busy"
              :pending-label="$t('vault.working')"
              @click="download"
              >{{ $t('vault.download') }}</Button
            >
            <Button variant="ghost" :disabled="vault.busy" @click="finish">{{
              $t('vault.later')
            }}</Button>
          </template>
          <Button v-else @click="finish">{{ $t('vault.finish') }}</Button>
        </div>
      </template>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
.vault-review {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 9px 16px;
  align-items: center;
  background: hsl(var(--surface));
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  padding: 12px;
  font-size: 13px;
}
.vault-review dt {
  color: hsl(var(--muted-foreground));
}
.vault-review dd {
  justify-self: end;
  font-weight: 550;
}
:global(.app-dialog.vault-dialog) {
  width: min(460px, calc(100vw - 24px));
  max-height: calc(100dvh - 36px - env(safe-area-inset-top) - env(safe-area-inset-bottom));
  overflow-y: auto;
  padding: clamp(16px, 4vw, 24px);
  gap: 18px;
}
</style>
