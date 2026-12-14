<template>
  <section v-if="updater.supported" class="updates" aria-labelledby="updates-heading">
    <div class="update-row">
      <div>
        <h3 id="updates-heading">{{ $t('updates.heading') }}</h3>
        <p id="updates-check-help" class="sr-only">{{ $t('updates.checkHelp') }}</p>
      </div>
      <SwitchRoot
        class="update-switch ui-pressable"
        :checked="app.updateChecksEnabled"
        :disabled="updater.installing || updater.restarting"
        aria-labelledby="updates-heading"
        aria-describedby="updates-check-help"
        @update:checked="app.setUpdateChecksEnabled"
      >
        <SwitchThumb class="update-switch-thumb" />
      </SwitchRoot>
    </div>

    <div class="update-row">
      <div>
        <h4 id="updates-diagnostics">{{ $t('updates.diagnostics') }}</h4>
        <p id="updates-diagnostics-help" class="sr-only">{{ $t('updates.diagnosticsHelp') }}</p>
      </div>
      <SwitchRoot
        class="update-switch ui-pressable"
        :checked="app.updateDiagnosticsEnabled"
        aria-labelledby="updates-diagnostics"
        aria-describedby="updates-diagnostics-help"
        @update:checked="app.setUpdateDiagnosticsEnabled"
      >
        <SwitchThumb class="update-switch-thumb" />
      </SwitchRoot>
    </div>

    <div class="check-row">
      <Button
        variant="outline"
        :pending="updater.status === 'checking'"
        :pending-label="$t('updates.checking')"
        :disabled="
          !app.updateChecksEnabled ||
          updater.status === 'checking' ||
          updater.installing ||
          updater.installed
        "
        @click="updater.check"
      >
        {{ $t('updates.check') }}
      </Button>
      <p role="status">
        <span v-if="updater.status === 'checking'" class="sr-only">{{
          $t('updates.checking')
        }}</span>
        <span v-else-if="updater.status === 'upToDate'">{{ $t('updates.upToDate') }}</span>
      </p>
    </div>

    <div v-if="updater.update" class="update-detail">
      <h4>{{ $t('updates.available', { version: updater.update.version }) }}</h4>
      <div class="notes" role="region" :aria-label="$t('updates.notes')" tabindex="0">
        <p>{{ updater.update.notes?.trim() || $t('updates.noNotes') }}</p>
      </div>
      <p>{{ $t('updates.restartNotice') }}</p>
      <div class="check-row">
        <Button
          :pending="updater.installing"
          :pending-label="$t('updates.working')"
          :disabled="updater.installing || updater.status === 'checking'"
          @click="updater.install"
        >
          {{ $t('updates.install') }}
        </Button>
        <p role="status">{{ progressMessage }}</p>
      </div>
    </div>

    <div v-if="updater.installed" class="check-row update-detail">
      <Button
        :pending="updater.restarting"
        :pending-label="$t('updates.restarting')"
        :disabled="updater.restarting"
        @click="updater.restart"
      >
        {{ $t('updates.restart') }}
      </Button>
      <p role="status">{{ $t('updates.installed') }}</p>
    </div>

    <p v-if="errorMessage" class="update-error" role="alert">{{ errorMessage }}</p>
  </section>
</template>

<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'radix-vue';
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { Button } from '@/components/ui/button';
import { useAppStore } from '@/store';
import { useUpdateStore } from '@/store/updateStore';

const { t } = useI18n();
const app = useAppStore();
const updater = useUpdateStore();
const progressMessage = computed(() => {
  const progress = updater.progress;
  if (!progress) return '';
  if (progress.phase === 'installing') return t('updates.installing');
  return progress.percent === null
    ? t('updates.downloading')
    : t('updates.downloadPercent', { percent: progress.percent });
});
const errors = {
  checkFailed: 'updates.checkFailed',
  unavailable: 'updates.unavailable',
  installFailed: 'updates.installFailed',
  restartFailed: 'updates.restartFailed',
} as const;
const errorMessage = computed(() =>
  updater.status in errors ? t(errors[updater.status as keyof typeof errors]) : '',
);
</script>

<style scoped>
.updates {
  display: grid;
  gap: 12px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 14px;
}

.update-row,
.check-row {
  display: flex;
  align-items: center;
  gap: 8px 16px;
}

.update-row {
  justify-content: space-between;
}

.check-row {
  flex-wrap: wrap;
}

.updates h3,
.updates h4 {
  font-weight: 600;
}

.updates p {
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}

.update-row :deep(.update-switch) {
  display: inline-flex;
  width: 40px;
  height: 24px;
  flex-shrink: 0;
  align-items: center;
  border: 1px solid hsl(var(--muted-foreground));
  border-radius: 999px;
  background: hsl(var(--muted));
  padding: 3px;
}

.update-row :deep(.update-switch[data-state='checked']) {
  background: hsl(var(--foreground));
}

.update-row :deep(.update-switch:disabled) {
  opacity: 0.55;
}

.update-switch-thumb {
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: hsl(var(--muted-foreground));
}

.update-switch-thumb[data-state='checked'] {
  transform: translateX(16px);
  background: hsl(var(--background));
}

@media (prefers-reduced-motion: no-preference) {
  .update-row :deep(.update-switch) {
    transition: background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
  }

  .update-switch-thumb {
    transition:
      transform var(--motion-fast, 150ms) var(--motion-ease-out, ease-out),
      background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
  }
}

.update-detail {
  display: grid;
  min-width: 0;
  gap: 8px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block-start: 12px;
}

.notes {
  max-height: 14rem;
  overflow: auto;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.updates .update-error {
  color: hsl(var(--destructive-text));
}
</style>
