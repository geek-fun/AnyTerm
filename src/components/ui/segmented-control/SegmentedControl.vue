<script setup lang="ts">
import { ref } from 'vue';
import { useLiquidIndicator } from '@/composables';

export type SegmentedOption<T extends string = string> = {
  id: T;
  label: string;
};

const props = defineProps<{
  options: readonly SegmentedOption[];
  modelValue: string;
  ariaLabel?: string;
}>();

const emit = defineEmits<{
  'update:modelValue': [value: string];
}>();

const containerRef = ref<HTMLElement | null>(null);
const { visible, isMoving, indicatorStyle } = useLiquidIndicator({
  containerRef,
  getActiveElement: () =>
    containerRef.value?.querySelector<HTMLElement>('button[aria-pressed="true"]') ?? null,
  watchSources: [() => props.modelValue, () => props.options.length],
});
</script>

<template>
  <div ref="containerRef" class="segmented relative isolate" role="group" :aria-label="ariaLabel">
    <span
      v-show="visible"
      aria-hidden="true"
      class="segmented-liquid-pill pointer-events-none absolute left-0 top-0 z-0 rounded-[5px]"
      :class="{ 'segmented-liquid-pill--moving': isMoving }"
      :style="indicatorStyle"
    />
    <button
      v-for="item in options"
      :key="item.id"
      type="button"
      class="ui-pressable relative z-10"
      :class="{ 'segmented-btn--liquid': visible }"
      :aria-pressed="modelValue === item.id"
      @click="emit('update:modelValue', item.id)"
    >
      {{ item.label }}
    </button>
  </div>
</template>

<style scoped>
.segmented-liquid-pill {
  background: var(--tabs-pill-bg);
  box-shadow: var(--tabs-pill-shadow);
}

.segmented-liquid-pill--moving {
  box-shadow: var(--tabs-pill-shadow), var(--liquid-sheen);
}

.segmented button.segmented-btn--liquid[aria-pressed='true'] {
  background: transparent;
  box-shadow: none;
}

@media (prefers-reduced-motion: no-preference) {
  .segmented button {
    transition:
      background-color var(--motion-fast) var(--motion-ease-out),
      color var(--motion-fast) var(--motion-ease-out);
  }
}
</style>
