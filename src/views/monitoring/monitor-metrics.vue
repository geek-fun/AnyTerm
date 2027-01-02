<template>
  <dl class="resource-metrics">
    <div v-if="showCpu && omit !== 'cpu'">
      <dt>{{ $t('monitoring.cpu') }}</dt>
      <dd>{{ percent(sample?.cpu) }}</dd>
    </div>
    <div v-if="omit !== 'memory'">
      <dt>{{ $t('monitoring.memory') }}</dt>
      <dd>{{ percent(sample?.memory) }}</dd>
    </div>
    <div v-if="omit !== 'disk'">
      <dt>{{ $t('monitoring.disk') }}</dt>
      <dd>{{ percent(sample?.disk) }}</dd>
    </div>
    <div v-if="omit !== 'rxBytesPerSecond'">
      <dt>{{ $t('monitoring.received') }}</dt>
      <dd>{{ formatRate(sample?.rxBytesPerSecond) }}</dd>
    </div>
    <div v-if="omit !== 'txBytesPerSecond'">
      <dt>{{ $t('monitoring.sent') }}</dt>
      <dd>{{ formatRate(sample?.txBytesPerSecond) }}</dd>
    </div>
    <div>
      <dt>{{ $t('monitoring.uptime') }}</dt>
      <dd>{{ formatUptime(sample?.uptimeSeconds) }}</dd>
    </div>
    <div v-if="showLatency && omit !== 'latencyMs'">
      <dt>{{ $t('monitoring.latency') }}</dt>
      <dd>{{ sample ? $t('monitoring.milliseconds', { value: sample.latencyMs }) : missing }}</dd>
    </div>
  </dl>
</template>

<script setup lang="ts">
import type { ResourceSample } from '@/store/monitoringStore';
import { missing, percent, useMetricLabels } from './metrics';
defineProps<{
  sample?: ResourceSample;
  omit?: keyof ResourceSample;
  showCpu?: boolean;
  showLatency?: boolean;
}>();
const { formatRate, formatUptime } = useMetricLabels();
</script>

<style scoped>
.resource-metrics {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 112px), 1fr));
  gap: 10px 16px;
  margin: 0;
}
.resource-metrics dt {
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
}
.resource-metrics dd {
  margin: 2px 0 0;
  color: hsl(var(--foreground));
  font-size: 0.9rem;
  font-variant-numeric: tabular-nums;
  font-weight: 550;
}
</style>
