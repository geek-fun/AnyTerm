<template>
  <select
    v-model.number="interval"
    class="ui-field monitor-interval"
    :aria-label="$t('monitoring.interval')"
  >
    <option v-for="seconds in monitorIntervals" :key="seconds" :value="seconds">
      {{ $t('monitoring.seconds', { seconds }) }}
    </option>
  </select>
</template>

<script setup lang="ts">
import { monitorIntervals } from '@/store/monitoringStore';
const interval = defineModel<number>();
</script>

<style scoped>
.monitor-interval {
  min-width: 0;
  height: 34px;
  padding-inline: 9px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
  color: hsl(var(--foreground));
  font-size: 0.8125rem;
}
</style>
