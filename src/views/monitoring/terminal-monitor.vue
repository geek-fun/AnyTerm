<template>
  <aside id="terminal-monitor" class="terminal-monitor" aria-labelledby="terminal-monitor-heading">
    <header class="flex items-center justify-between gap-2">
      <div class="min-w-0">
        <h2 id="terminal-monitor-heading">{{ $t('monitoring.monitorHost') }}</h2>
        <p
          v-if="endpointLabel"
          class="truncate text-xs text-muted-foreground"
          :title="endpointLabel"
        >
          {{ endpointLabel }}
        </p>
      </div>
      <Button
        size="icon-sm"
        variant="ghost"
        :aria-label="$t('common.close')"
        @click="emit('close')"
      >
        <X :size="15" aria-hidden="true" />
      </Button>
    </header>
    <div class="monitor-toolbar">
      <span class="status" :data-tone="statusTone(status)" role="status">
        {{ $t(`monitoring.${status}`) }}
      </span>
      <MonitorInterval v-model="monitoring.terminalInterval" />
    </div>
    <MonitorMetrics :sample="sample" show-cpu />
    <p class="monitor-timestamp">
      {{ $t('monitoring.lastSample') }} <time>{{ sampleTime(sample?.at) }}</time>
    </p>
    <p v-if="reading?.error" class="monitor-error" role="status">{{ errorLabel(reading.error) }}</p>
  </aside>
</template>

<script setup lang="ts">
import { X } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { latestSample, useMonitoringStore } from '@/store/monitoringStore';
import { statusTone, useMetricLabels } from './metrics';
import MonitorInterval from './monitor-interval.vue';
import MonitorMetrics from './monitor-metrics.vue';

const props = defineProps<{ connectionId: string; connected: boolean; endpointLabel?: string }>();
const emit = defineEmits<{ close: [] }>();
const monitoring = useMonitoringStore();
const reading = computed(() => monitoring.readings[props.connectionId]);
const status = computed(() =>
  props.connected ? (reading.value?.status ?? 'warmingUp') : 'paused',
);
const sample = computed(() => latestSample(reading.value));
const { sampleTime, errorLabel } = useMetricLabels();
</script>

<style scoped>
.terminal-monitor {
  box-sizing: border-box;
  height: 100%;
  min-width: 0;
  overflow: auto;
  padding: 10px 12px;
  border-inline-start: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
}
.terminal-monitor h2 {
  margin: 0;
  font-size: 0.875rem;
  font-weight: 600;
}
.monitor-toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  margin: 4px 0 12px;
}
.monitor-timestamp,
.monitor-error {
  margin: 12px 0 0;
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
}
.monitor-timestamp time {
  font-variant-numeric: tabular-nums;
}
@media (max-width: 960px) {
  .terminal-monitor {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
