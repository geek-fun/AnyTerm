<script setup lang="ts">
import type { TabsTriggerProps } from 'radix-vue';
import { TabsTrigger } from 'radix-vue';
import { cn } from '@/lib/utils';

type Props = {
  class?: string;
} & TabsTriggerProps;

const props = defineProps<Props>();
</script>

<template>
  <TabsTrigger
    v-bind="props"
    :class="
      cn(
        'ui-pressable inline-flex items-center justify-center whitespace-nowrap rounded-sm px-3 py-1.5 text-sm font-medium disabled:pointer-events-none disabled:opacity-50 hover:text-foreground data-[state=active]:bg-[var(--tabs-pill-bg)] data-[state=active]:text-foreground data-[state=active]:shadow-[var(--tabs-pill-shadow)] cursor-pointer disabled:cursor-not-allowed',
        props.class,
      )
    "
  >
    <slot />
  </TabsTrigger>
</template>
