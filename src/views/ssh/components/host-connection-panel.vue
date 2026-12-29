<script setup lang="ts">
import { Dialog, DialogContent, DialogPageAction, DialogTitle } from '@/components/ui/dialog';
import { Button } from '@/components/ui/button';
import { usePhoneLayout } from '@/composables/useMobileNavigation';

defineOptions({ inheritAttrs: false });
const props = defineProps<{
  busy: boolean;
  protocol: string;
  target: string;
  initialFocus?: string;
}>();
const emit = defineEmits<{ back: [] }>();
const phone = usePhoneLayout();

// Wait for the parent focus trap to pause before moving into a newly opened editor.
const focusInitialField = (event: Event) => {
  const field = props.initialFocus && document.getElementById(props.initialFocus);
  if (!field) return;
  event.preventDefault();
  field.focus({ preventScroll: true });
  field.scrollIntoView({ block: 'nearest' });
};
</script>

<template>
  <Dialog v-if="phone" open @update:open="open => !open && !busy && emit('back')">
    <DialogContent
      mobile="page"
      :show-close="!busy"
      :aria-describedby="undefined"
      @open-auto-focus="focusInitialField"
    >
      <DialogTitle>{{
        $t('home.protocolConnection', { protocol: protocol.toUpperCase() })
      }}</DialogTitle>
      <DialogPageAction>
        <Button type="button" :disabled="busy" @click="emit('back')">{{
          $t('common.done')
        }}</Button>
      </DialogPageAction>
      <div v-bind="$attrs">
        <p v-if="target" class="break-all text-sm text-muted-foreground">{{ target }}</p>
        <slot />
        <slot name="test" />
      </div>
    </DialogContent>
  </Dialog>
  <div v-else v-bind="$attrs"><slot /></div>
</template>
