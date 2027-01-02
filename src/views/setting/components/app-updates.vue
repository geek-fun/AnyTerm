<template>
  <section class="updates" aria-labelledby="app-version">
    <div class="version-row">
      <div class="version-info">
        <h3 id="app-version">{{ $t('setting.version') }}</h3>
        <span>{{ version }}</span>
      </div>
      <div v-if="updater.supported && !updater.installed" class="check-row">
        <span v-if="updater.status === 'unavailable'" role="status">{{
          $t('updates.unavailable')
        }}</span>
        <template v-else>
          <span v-if="updater.status === 'upToDate'" role="status">{{
            $t('updates.upToDate')
          }}</span>
          <Button
            variant="outline"
            :pending="updater.checking"
            :pending-label="$t('updates.checking')"
            :disabled="updater.checking || updater.installing"
            @click="updater.check"
          >
            {{ $t('updates.check') }}
          </Button>
        </template>
      </div>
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
          :disabled="updater.installing || updater.checking"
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
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { Button } from '@/components/ui/button';
import { useUpdateStore } from '@/store/updateStore';

defineProps<{ version: string }>();
const { t } = useI18n();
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

.version-row,
.version-info,
.check-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px 12px;
}

.version-row {
  min-height: 35px;
  justify-content: space-between;
}

.updates h3,
.updates h4 {
  font-weight: 600;
}

.updates p,
.version-info span,
.check-row > span {
  color: hsl(var(--muted-foreground));
  font-size: 13px;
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
