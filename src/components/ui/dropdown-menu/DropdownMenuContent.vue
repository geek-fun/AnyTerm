<script setup lang="ts">
import type { DropdownMenuContentEmits, DropdownMenuContentProps } from 'radix-vue';
import type { HTMLAttributes } from 'vue';
import { DropdownMenuContent, DropdownMenuPortal, useForwardPropsEmits } from 'radix-vue';
import { computed } from 'vue';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { cn } from '@/lib/utils';

const phone = usePhoneLayout();
const props = withDefaults(
  defineProps<DropdownMenuContentProps & { class?: HTMLAttributes['class'] }>(),
  {
    sideOffset: 4,
  },
);

const emits = defineEmits<DropdownMenuContentEmits>();

const delegatedProps = computed(() => {
  const { class: _, ...delegated } = props;
  return delegated;
});

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <DropdownMenuPortal>
    <DropdownMenuContent
      v-bind="forwarded"
      :data-mobile-surface="phone ? 'sheet' : undefined"
      :class="
        cn(
          'app-popover z-50 min-w-32 overflow-hidden rounded-md border bg-popover p-1 text-popover-foreground shadow-md',
          props.class,
        )
      "
    >
      <slot />
    </DropdownMenuContent>
  </DropdownMenuPortal>
</template>
