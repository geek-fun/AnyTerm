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
          <span class="context-ring-text">{{ usageLabel }}</span>
        </button>
      </PopoverTrigger>
      <PopoverContent align="end" class="w-64 p-3">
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
        </div>
      </PopoverContent>
    </Popover>
    <Button
      v-if="usage && canCompact"
      :aria-label="$t(compacting ? 'assistant.compacting' : 'assistant.compact')"
      :title="$t(compacting ? 'assistant.compacting' : 'assistant.compact')"
      type="button"
      size="sm"
      variant="ghost"
      class="h-6 px-2 text-xs"
      :disabled="!connected || busy"
      @click="emit('compact')"
    >
      <Minimize2 class="compact-icon" :size="14" aria-hidden="true" />
      <span class="compact-label">{{
        $t(compacting ? 'assistant.compacting' : 'assistant.compact')
      }}</span>
    </Button>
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
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.context-ring-trigger {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 24px;
  max-width: 100%;
  border: 1px solid transparent;
  border-radius: 5px;
  background: transparent;
  padding: 0 5px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  font-variant-numeric: tabular-nums;
  cursor: pointer;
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
  stroke: hsl(var(--border));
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

.context-ring-text {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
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
.compact-icon {
  display: none;
}
@container assistant (max-width: 880px) {
  .compact-label,
  .context-ring-text {
    display: none;
  }
  .compact-icon {
    display: block;
  }
}
</style>
