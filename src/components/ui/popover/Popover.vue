<script setup lang="ts">
import type { PopoverRootEmits, PopoverRootProps } from 'radix-vue';
import { PopoverRoot, useForwardPropsEmits } from 'radix-vue';

import { usePhoneLayout } from '@/composables/useMobileNavigation';
const phone = usePhoneLayout();
const props = defineProps<PopoverRootProps>();
const emits = defineEmits<PopoverRootEmits>();
const forwarded = useForwardPropsEmits(props, emits);
</script>

<template>
  <PopoverRoot v-bind="forwarded" :modal="phone || props.modal">
    <slot />
  </PopoverRoot>
</template>
