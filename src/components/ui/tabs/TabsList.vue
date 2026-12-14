<script setup lang="ts">
import type { TabsListProps } from 'radix-vue';
import { TabsList } from 'radix-vue';
import { ref } from 'vue';
import { useLiquidIndicator } from '@/composables';
import { cn } from '@/lib/utils';

type Props = {
  class?: string;
} & TabsListProps;

const props = defineProps<Props>();
const listEl = ref<HTMLElement | null>(null);
const setListRef = (value: unknown) => {
  listEl.value =
    value instanceof HTMLElement ? value : ((value as { $el?: HTMLElement })?.$el ?? null);
};

const { visible, isMoving, indicatorStyle } = useLiquidIndicator({
  containerRef: listEl,
  getActiveElement: () =>
    listEl.value?.querySelector<HTMLElement>('[role="tab"][data-state="active"]') ?? null,
  observeMutations: true,
  copyBorderRadius: true,
});
</script>

<template>
  <TabsList
    :ref="setListRef"
    v-bind="props"
    :class="
      cn(
        'tabs-list-liquid relative isolate inline-flex h-10 items-center justify-center rounded-md bg-muted p-1 text-muted-foreground',
        visible && 'tabs-list-liquid--ready',
        props.class,
      )
    "
  >
    <span
      v-show="visible"
      aria-hidden="true"
      class="tabs-liquid-pill pointer-events-none absolute left-0 top-0 z-0 rounded-sm"
      :class="{ 'tabs-liquid-pill--moving': isMoving }"
      :style="indicatorStyle"
    />
    <slot />
  </TabsList>
</template>

<style scoped>
.tabs-liquid-pill {
  background: var(--tabs-pill-bg);
  box-shadow: var(--tabs-pill-shadow);
}

.tabs-liquid-pill--moving {
  box-shadow: var(--tabs-pill-shadow), var(--liquid-sheen);
}

.tabs-list-liquid :deep([role='tab']) {
  position: relative;
  z-index: 1;
}

.tabs-list-liquid--ready :deep([role='tab'][data-state='active']) {
  background-color: transparent !important;
  box-shadow: none !important;
}
</style>
