<script setup lang="ts">
import type { HTMLAttributes } from 'vue';
import {
  AlertDialog,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog';
import { Button } from '@/components/ui/button';
import { TriangleAlert } from 'lucide-vue-next';
import { cn } from '@/lib/utils';
import { useLang } from '@/lang';

const props = withDefaults(
  defineProps<{
    open: boolean;
    title: string;
    message: string;
    detail?: string;
    confirmLabel?: string;
    loadingLabel?: string;
    confirmVariant?: 'destructive' | 'warning';
    loading?: boolean;
    confirmDisabled?: boolean;
    class?: HTMLAttributes['class'];
  }>(),
  {
    detail: undefined,
    confirmLabel: 'Confirm',
    confirmVariant: 'destructive',
    loading: false,
  },
);

const emit = defineEmits<{
  'update:open': [value: boolean];
  confirm: [];
  cancel: [];
  'close-auto-focus': [event: Event];
}>();

const { t } = useLang();
const pendingText = computed(() => props.loadingLabel ?? t('common.loading'));

const handleOpenChange = (open: boolean) => {
  if (!open && props.loading) return;
  if (!open) emit('cancel');
  emit('update:open', open);
};
</script>

<template>
  <AlertDialog :open="props.open" @update:open="handleOpenChange">
    <AlertDialogContent
      :class="cn('sm:max-w-md', props.class)"
      @close-auto-focus="emit('close-auto-focus', $event)"
    >
      <AlertDialogHeader>
        <div class="flex gap-3 items-start">
          <div
            class="confirmation-icon rounded-full flex shrink-0 h-10 w-10 items-center justify-center"
            :data-variant="props.confirmVariant"
          >
            <TriangleAlert class="h-5 w-5" aria-hidden="true" />
          </div>
          <div class="flex-1 space-y-1">
            <AlertDialogTitle>{{ props.title }}</AlertDialogTitle>
            <AlertDialogDescription>
              {{ props.message }}
            </AlertDialogDescription>
            <p v-if="props.detail" class="text-xs text-muted-foreground pt-1">
              {{ props.detail }}
            </p>
          </div>
        </div>
      </AlertDialogHeader>

      <!-- Slot for extra content (e.g. PK summary, table name confirmation) -->
      <div v-if="$slots.default" class="px-6">
        <slot />
      </div>

      <p class="sr-only" role="status">{{ props.loading ? pendingText : '' }}</p>
      <AlertDialogFooter class="gap-2 sm:justify-end">
        <AlertDialogCancel :disabled="props.loading">
          {{ $t('dialogOps.cancel') }}
        </AlertDialogCancel>
        <Button
          type="button"
          :variant="props.confirmVariant === 'warning' ? 'default' : 'destructive'"
          :disabled="props.loading || props.confirmDisabled"
          :pending="props.loading"
          :pending-label="pendingText"
          @click="emit('confirm')"
        >
          {{ props.confirmLabel }}
        </Button>
      </AlertDialogFooter>
    </AlertDialogContent>
  </AlertDialog>
</template>

<style scoped>
.confirmation-icon {
  background: hsl(var(--destructive) / 0.1);
  color: hsl(var(--destructive-text));
}

.confirmation-icon[data-variant='warning'] {
  background: hsl(var(--status-warning) / 0.1);
  color: hsl(var(--status-warning));
}
</style>
