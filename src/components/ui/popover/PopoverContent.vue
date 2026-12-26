<script setup lang="ts">
import type { PopoverContentEmits, PopoverContentProps } from 'radix-vue';
import type { HTMLAttributes } from 'vue';
import { PopoverContent, PopoverPortal, useForwardPropsEmits } from 'radix-vue';
import { computed } from 'vue';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { cn } from '@/lib/utils';

defineOptions({ inheritAttrs: false });
const phone = usePhoneLayout();
const props = withDefaults(
  defineProps<PopoverContentProps & { class?: HTMLAttributes['class'] }>(),
  {
    align: 'center',
    sideOffset: 6,
  },
);

const emits = defineEmits<PopoverContentEmits>();

const delegatedProps = computed(() => {
  const { class: _, ...delegated } = props;
  return delegated;
});

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <PopoverPortal>
    <PopoverContent
      v-bind="{ ...forwarded, ...$attrs }"
      :data-mobile-surface="phone ? 'sheet' : undefined"
      :class="
        cn(
          'app-popover z-50 w-72 rounded-lg border border-border bg-popover p-3 text-popover-foreground shadow-md outline-none',
          props.class,
        )
      "
    >
      <slot />
    </PopoverContent>
  </PopoverPortal>
</template>
