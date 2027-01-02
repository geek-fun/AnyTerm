<template>
  <div class="context-indicator-group">
    <Popover v-if="usage">
      <PopoverTrigger as-child>
        <button
          type="button"
          class="context-ring-trigger ui-pressable"
          :aria-label="$t('assistant.contextDetails')"
          :title="usageLabel"
        >
          <svg class="context-ring-svg" viewBox="0 0 20 20" aria-hidden="true">
            <circle class="context-ring-track" cx="10" cy="10" r="7.5" />
            <circle
              class="context-ring-fill"
              :data-tone="tone"
              cx="10"
              cy="10"
              r="7.5"
              :stroke-dasharray="CIRCUMFERENCE"
              :stroke-dashoffset="dashOffset"
            />
          </svg>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" side="top" class="w-64 p-3">
        <div class="context-popover">
          <div class="context-popover-title">{{ $t('assistant.contextWindowTitle') }}</div>
          <dl class="context-popover-grid">
            <dt>{{ $t('assistant.contextUsed') }}</dt>
            <dd>{{ usage.usedTokens.toLocaleString() }}</dd>
            <dt>{{ $t('assistant.contextCapacity') }}</dt>
            <dd>{{ usage.capacity.toLocaleString() }}</dd>
            <template v-if="usage.modelWindow">
              <dt>{{ $t('assistant.contextModelWindow') }}</dt>
              <dd>{{ usage.modelWindow.toLocaleString() }}</dd>
            </template>
            <dt>{{ $t('assistant.autoCompactStatus') }}</dt>
            <dd>{{ $t(usage.autoCompact ? 'common.enabled' : 'common.disabled') }}</dd>
          </dl>
          <Button
            v-if="canCompact"
            type="button"
            size="sm"
            variant="outline"
            :disabled="!connected || busy"
            @click="emit('compact')"
          >
            <Minimize2 :size="14" class="me-1.5" aria-hidden="true" />
            {{ $t(compacting ? 'assistant.compacting' : 'assistant.compact') }}
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  </div>
</template>

<script setup lang="ts">
import { Minimize2 } from 'lucide-vue-next';
import { computed } from 'vue';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useLang } from '@/lang';
import type { ContextUsage } from '@/common/assistant';

const CIRCUMFERENCE = 2 * Math.PI * 7.5;

const props = defineProps<{
  usage?: ContextUsage;
  canCompact: boolean;
  connected: boolean;
  busy: boolean;
  compacting: boolean;
}>();

const emit = defineEmits<{
  compact: [];
}>();

const { t } = useLang();

const ratio = computed(() => {
  if (!props.usage || props.usage.capacity <= 0) return 0;
  return Math.min(1, Math.max(0, props.usage.usedTokens / props.usage.capacity));
});

const dashOffset = computed(() => CIRCUMFERENCE * (1 - ratio.value));

const tone = computed<'normal' | 'warning' | 'danger'>(() => {
  if (ratio.value >= 0.9) return 'danger';
  if (ratio.value >= 0.75) return 'warning';
  return 'normal';
});

const usageLabel = computed(() =>
  props.usage
    ? t('assistant.contextUsage', {
        used: props.usage.usedTokens,
        capacity: props.usage.capacity,
      })
    : '',
);
</script>

<style scoped>
.context-indicator-group {
  margin-inline-start: auto;
  flex: none;
  width: var(--action-size);
  height: var(--action-size);
}

.context-ring-trigger {
  display: grid;
  place-items: center;
  width: 100%;
  height: 100%;
  border-radius: 8px;
  color: hsl(var(--muted-foreground));
}

.context-ring-trigger:hover {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.context-ring-trigger:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}

.context-ring-svg {
  width: 15px;
  height: 15px;
  flex-shrink: 0;
  transform: rotate(-90deg);
}

.context-ring-track {
  fill: none;
  stroke: hsl(var(--muted-foreground) / 0.38);
  stroke-width: 2.2;
}

.context-ring-fill {
  fill: none;
  stroke: hsl(var(--ring));
  stroke-width: 2.2;
  stroke-linecap: round;
}

.context-ring-fill[data-tone='warning'] {
  stroke: hsl(var(--warning-text, 38 92% 50%));
}

.context-ring-fill[data-tone='danger'] {
  stroke: hsl(var(--destructive-text));
}

.context-popover {
  display: grid;
  gap: 8px;
  font-size: 12px;
}

.context-popover-title {
  font-weight: 600;
}

.context-popover-grid {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 4px 12px;
  margin: 0;
  font-variant-numeric: tabular-nums;
}

.context-popover-grid dt {
  color: hsl(var(--muted-foreground));
}

.context-popover-grid dd {
  margin: 0;
  font-weight: 500;
}
</style>
