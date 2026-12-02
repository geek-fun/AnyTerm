<script setup lang="ts">
import type { DialogTitleProps } from 'radix-vue';
import type { HTMLAttributes } from 'vue';
import { DialogTitle } from 'radix-vue';
import { computed } from 'vue';
import { cn } from '@/lib/utils';

const props = defineProps<DialogTitleProps & { class?: HTMLAttributes['class'] }>();

const delegatedProps = computed(() => {
  const { class: _, ...delegated } = props;
  return delegated;
});
</script>

<template>
  <DialogTitle
    v-bind="delegatedProps"
    :class="
      cn(
        'flex items-center gap-2 text-base font-semibold leading-none tracking-tight [&>svg]:shrink-0 [&>svg]:text-muted-foreground',
        props.class,
      )
    "
  >
    <slot />
  </DialogTitle>
</template>
