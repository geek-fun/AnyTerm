<template>
  <section
    id="terminal-monitor"
    class="terminal-monitor"
    :aria-label="$t('monitoring.monitorHost')"
  >
    <p v-if="endpointLabel" class="truncate text-xs text-muted-foreground" :title="endpointLabel">
      {{ endpointLabel }}
    </p>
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
  </section>
</template>

<script setup lang="ts">
import { latestSample, useMonitoringStore } from '@/store/monitoringStore';
import { statusTone, useMetricLabels } from './metrics';
import MonitorInterval from './monitor-interval.vue';
import MonitorMetrics from './monitor-metrics.vue';

const props = defineProps<{ connectionId: string; connected: boolean; endpointLabel?: string }>();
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
  background: hsl(var(--surface));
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
