<script setup lang="ts">
import type { PrimitiveProps } from 'radix-vue';
import type { HTMLAttributes } from 'vue';
import type { ButtonVariants } from '.';
import { Primitive } from 'radix-vue';
import { computed } from 'vue';
import { cn } from '@/lib/utils';
import { Spinner } from '@/components/ui/spinner';
import { buttonVariants } from '.';

type Props = {
  variant?: ButtonVariants['variant'];
  size?: ButtonVariants['size'];
  class?: HTMLAttributes['class'];
  pending?: boolean;
  pendingLabel?: string;
} & PrimitiveProps;

const props = withDefaults(defineProps<Props>(), {
  as: 'button',
});

const delegatedProps = computed(() => {
  const { class: _, variant, size, as, asChild, pending, pendingLabel, ...delegated } = props;
  return delegated;
});
</script>

<template>
  <Primitive
    :as="as"
    :as-child="asChild"
    :class="cn(buttonVariants({ variant, size }), props.class)"
    :data-pending="pending || undefined"
    :aria-busy="pending || undefined"
    v-bind="delegatedProps"
  >
    <span v-if="pendingLabel && !asChild" class="button-labels">
      <span :data-hidden="pending"><slot /></span>
      <span class="pending-label" :data-hidden="!pending">
        <span class="pending-icon"><Spinner v-if="pending" size="sm" /></span>
        {{ pendingLabel }}
      </span>
    </span>
    <slot v-else />
  </Primitive>
</template>

<style scoped>
.button-labels {
  display: inline-grid;
  place-items: center;
}

.button-labels > span {
  grid-area: 1 / 1;
}

.button-labels > [data-hidden='true'] {
  visibility: hidden;
}

.pending-label {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.pending-icon {
  display: inline-grid;
  inline-size: 1rem;
  block-size: 1rem;
}

.ui-pressable[data-pending='true']:disabled {
  opacity: 1;
}
</style>
