<script setup lang="ts">
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { ArrowDownUp } from 'lucide-vue-next';
import { PopoverContent, PopoverPortal, PopoverRoot, PopoverTrigger } from 'radix-vue';
import { Button } from '@/components/ui/button';
import { formatBytes, sftpError, transferActive, useTransfers, type Transfer } from '@/common/sftp';
import { useLang } from '@/lang';
import { useSessionStore } from '@/store';

const phone = usePhoneLayout();
const { t, te, locale } = useLang();
const sessions = useSessionStore();
const { transfers, transferError, load } = useTransfers();
const opened = ref(false);
const pending = reactive(new Set<string>());
const errors = reactive(new Map<string, string>());
const confirmedUncertain = reactive(new Set<string>());
const loading = ref(true);
const activeCount = computed(() => transfers.value.filter(transferActive).length);
const attentionCount = computed(
  () =>
    transfers.value.filter(
      job => job.status === 'failed' || (!transferActive(job) && job.uncertain),
    ).length,
);
let timer: ReturnType<typeof setInterval> | undefined;

const update = async () => {
  if (!isTauri()) {
    loading.value = false;
    return;
  }
  await load();
  loading.value = false;
};
const start = () => {
  if (timer) return;
  void update();
  timer = setInterval(() => {
    if (opened.value || activeCount.value) void update();
  }, 400);
};
const stop = () => {
  clearInterval(timer);
  timer = undefined;
  opened.value = false;
};
onMounted(start);
onActivated(start);
onDeactivated(stop);
onUnmounted(stop);
watch(opened, value => {
  if (value) void update();
  else confirmedUncertain.clear();
});

const name = (job: Transfer) => job.remote.slice(job.remote.lastIndexOf('/') + 1);
const describe = (error: unknown) => sftpError(error, key => (te(key) ? t(key) : key));
const isUncertain = (job: Transfer) =>
  Boolean(
    (job.uncertain && job.error !== 'SFTP_DESTINATION_CHANGED') ||
    job.error === 'SFTP_RESULT_UNCERTAIN',
  );
const routeLabel = (job: Transfer) => {
  const remote = `${job.host}:${job.remote}`;
  return job.direction === 'upload'
    ? t('files.sourceToDestination', { source: job.local, destination: remote })
    : t('files.sourceToDestination', { source: remote, destination: job.local });
};
const action = async (job: Transfer, command: string, confirmed = false) => {
  if (
    pending.has(job.id) ||
    (command === 'transfer_retry' && job.error === 'SFTP_DESTINATION_CHANGED')
  )
    return;
  if (command === 'transfer_retry' && isUncertain(job) && !confirmed) {
    confirmedUncertain.add(job.id);
    await nextTick();
    document.getElementById('confirm-transfer-' + job.id)?.focus({ preventScroll: true });
    return;
  }
  confirmedUncertain.delete(job.id);
  pending.add(job.id);
  errors.delete(job.id);
  try {
    const sessionId = sessions.sshSessions.find(
      session =>
        session.status === 'connected' &&
        (session.connection.id ?? '') === job.hostId &&
        (Boolean(job.hostId) || session.effectiveEndpoint === job.host),
    )?.id;
    await invoke(command, { id: job.id, sessionId });
    await update();
  } catch (error) {
    errors.set(job.id, describe(error));
  } finally {
    pending.delete(job.id);
  }
};
</script>

<template>
  <PopoverRoot
    v-if="
      transfers.length ||
      opened ||
      ($route.name === 'Terminal' && sessions.activeSession?.kind === 'files')
    "
    v-model:open="opened"
    :modal="phone"
  >
    <PopoverTrigger as-child>
      <Button
        variant="ghost"
        size="icon-sm"
        class="relative h-7 w-7 text-muted-foreground hover:text-foreground"
        :aria-label="t('files.transfers')"
        :title="t('files.transfers')"
      >
        <ArrowDownUp :size="15" aria-hidden="true" />
        <span v-if="activeCount || attentionCount" class="transfer-count" aria-hidden="true">
          {{ activeCount + attentionCount > 99 ? '99+' : activeCount + attentionCount }}
        </span>
      </Button>
    </PopoverTrigger>
    <PopoverPortal>
      <PopoverContent
        :data-mobile-surface="phone ? 'sheet' : undefined"
        align="end"
        :side-offset="7"
        class="app-popover transfer-popover"
        :aria-label="t('files.transfers')"
      >
        <h2>{{ t('files.transfers') }}</h2>
        <p v-if="loading" class="transfer-message" role="status">{{ t('common.loading') }}</p>
        <p v-else-if="transferError" class="transfer-message" role="alert">
          {{ describe(transferError) }}
        </p>
        <p v-else-if="!transfers.length" class="transfer-message">{{ t('files.noTransfers') }}</p>
        <ul v-else class="transfer-list">
          <li v-for="job in transfers" :key="job.id" class="transfer-row">
            <div class="transfer-title">
              <span class="truncate" :title="job.remote">{{ name(job) }}</span>
              <span
                class="status"
                :data-tone="
                  job.status === 'failed'
                    ? 'error'
                    : job.status === 'complete'
                      ? 'success'
                      : undefined
                "
              >
                {{ t(`files.status.${job.status}`) }}
              </span>
            </div>
            <p class="transfer-detail">{{ t(`files.${job.direction}`) }} · {{ job.host }}</p>
            <p class="transfer-detail" :title="routeLabel(job)">{{ routeLabel(job) }}</p>
            <p v-if="isUncertain(job)" class="transfer-uncertain" role="alert">
              {{ t('files.uncertainTransfer', { destination: `${job.host}:${job.remote}` }) }}
            </p>
            <template v-if="transferActive(job) || job.total !== null">
              <progress
                :value="
                  job.total === null
                    ? undefined
                    : job.status === 'complete'
                      ? Math.max(1, job.total)
                      : job.bytes
                "
                :max="Math.max(1, job.total ?? 1)"
                :aria-label="t('files.progress', { name: name(job) })"
              ></progress>
              <p v-if="job.total !== null" class="transfer-detail">
                {{ formatBytes(job.bytes, locale) }} / {{ formatBytes(job.total, locale) }}
              </p>
            </template>
            <p v-if="errors.get(job.id) || job.error" class="transfer-error" role="alert">
              {{ errors.get(job.id) || describe(job.error) }}
            </p>
            <div class="transfer-actions">
              <Button
                v-if="transferActive(job)"
                variant="outline"
                size="sm"
                :disabled="pending.has(job.id) || job.status === 'cancelling'"
                @click="action(job, 'transfer_cancel')"
                >{{ t('files.cancelTransfer') }}</Button
              >
              <template v-else>
                <Button
                  v-if="job.status !== 'complete' && job.error !== 'SFTP_DESTINATION_CHANGED'"
                  variant="outline"
                  size="sm"
                  :disabled="pending.has(job.id) || confirmedUncertain.has(job.id)"
                  @click="action(job, 'transfer_retry')"
                  >{{ job.status === 'paused' ? t('files.resume') : t('common.retry') }}</Button
                >
                <Button
                  variant="ghost"
                  size="sm"
                  :disabled="pending.has(job.id)"
                  @click="action(job, 'transfer_forget')"
                >
                  {{ job.status === 'complete' ? t('files.dismiss') : t('files.discardPartial') }}
                </Button>
              </template>
            </div>
            <Button
              v-if="isUncertain(job) && confirmedUncertain.has(job.id)"
              :id="'confirm-transfer-' + job.id"
              size="sm"
              variant="outline"
              class="whitespace-normal h-auto"
              :disabled="pending.has(job.id)"
              @keydown.enter="$event.repeat && $event.preventDefault()"
              @click="$event.detail <= 1 && action(job, 'transfer_retry', true)"
              >{{ t('files.confirmDestination', { actual: job.host + ':' + job.remote }) }}</Button
            >
          </li>
        </ul>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>

<style scoped>
.transfer-count {
  position: absolute;
  inset-block-start: 1px;
  inset-inline-end: 1px;
  display: inline-flex;
  min-width: 14px;
  height: 14px;
  padding-inline: 3px;
  border-radius: 9999px;
  align-items: center;
  justify-content: center;
  background: hsl(var(--secondary));
  border: 1px solid hsl(var(--border));
  color: hsl(var(--foreground));
  font-size: 10px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1;
  pointer-events: none;
}
.transfer-popover {
  z-index: 35;
  width: min(350px, calc(100vw - 24px));
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--background));
  box-shadow: 0 8px 24px rgb(0 0 0 / 14%);
}
.transfer-popover h2 {
  padding: 10px 12px;
  border-bottom: 1px solid hsl(var(--border));
  font-size: 14px;
  font-weight: 600;
}
.transfer-message {
  padding: 12px;
  color: hsl(var(--muted-foreground));
}
.transfer-list {
  max-height: min(390px, 62vh);
  overflow: auto;
}
.transfer-row {
  display: grid;
  gap: 4px;
  padding: 10px 12px;
}
.transfer-row + .transfer-row {
  border-top: 1px solid hsl(var(--border));
}
.transfer-title {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  font-weight: 600;
}
.transfer-detail {
  color: hsl(var(--muted-foreground));
  font-size: 12px;
  overflow-wrap: anywhere;
  font-variant-numeric: tabular-nums;
}
.transfer-row progress {
  width: 100%;
  height: 7px;
  accent-color: hsl(var(--ring));
}
.transfer-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}
.transfer-error {
  color: hsl(var(--destructive-text));
  overflow-wrap: anywhere;
}
.transfer-uncertain {
  padding: 4px 6px;
  border-radius: 4px;
  border: 1px solid hsl(var(--status-warning) / 0.45);
  background: hsl(var(--status-warning) / 0.12);
  color: hsl(var(--foreground));
  font-size: 12px;
  overflow-wrap: anywhere;
}
</style>
