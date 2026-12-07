<script setup lang="ts">
import type { DialogContentEmits, DialogContentProps } from 'radix-vue';
import type { HTMLAttributes } from 'vue';
import {
  DialogClose,
  DialogContent,
  DialogOverlay,
  DialogPortal,
  useForwardPropsEmits,
} from 'radix-vue';
import { computed } from 'vue';
import { X } from 'lucide-vue-next';
import { cn } from '@/lib/utils';

defineOptions({ inheritAttrs: false });

type Props = {
  class?: HTMLAttributes['class'];
  showClose?: boolean;
} & DialogContentProps;

const props = withDefaults(defineProps<Props>(), {
  class: undefined,
  showClose: true,
});

const emits = defineEmits<DialogContentEmits>();

const delegatedProps = computed(() => {
  const { class: _, showClose: __, ...delegated } = props;
  return delegated;
});

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <DialogPortal>
    <DialogOverlay
      class="bg-background/80 inset-0 fixed z-50 motion-safe:data-[state=closed]:animate-out motion-safe:data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=closed]:fade-out-0"
    />
    <DialogContent
      v-bind="{ ...$attrs, ...forwarded }"
      :class="
        cn(
          'app-dialog fixed left-1/2 top-1/2 z-50 grid max-w-lg -translate-x-1/2 -translate-y-1/2 gap-3 border border-border bg-background p-4 shadow-lg motion-safe:data-[state=open]:animate-in motion-safe:data-[state=closed]:animate-out data-[state=open]:fade-in-0 data-[state=closed]:fade-out-0 rounded-lg',
          props.class,
        )
      "
    >
      <slot />

      <DialogClose
        v-if="showClose"
        class="dialog-close-button ui-pressable"
        :aria-label="$t('common.close')"
      >
        <X :size="16" aria-hidden="true" />
      </DialogClose>
    </DialogContent>
  </DialogPortal>
</template>

<style scoped>
.dialog-close-button {
  position: absolute;
  inset-block-start: 10px;
  inset-inline-end: 10px;
  display: grid;
  inline-size: 28px;
  block-size: 28px;
  place-items: center;
  border-radius: 5px;
  color: hsl(var(--muted-foreground));
}

.dialog-close-button:hover {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}
</style>
