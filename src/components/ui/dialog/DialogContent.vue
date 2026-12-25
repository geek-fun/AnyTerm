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
import { computed, provide, ref, useId } from 'vue';
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import { Button } from '@/components/ui/button';
import { pageBarKey, usePageLayer } from './page';
import { ChevronLeft, X } from 'lucide-vue-next';
import { cn } from '@/lib/utils';

defineOptions({ inheritAttrs: false });

type Props = {
  class?: HTMLAttributes['class'];
  showClose?: boolean;
  mobile?: 'page' | 'sheet' | 'dialog';
  mobileDirty?: boolean;
  mobileRoot?: boolean;
  trackEdits?: boolean;
} & DialogContentProps;

const props = withDefaults(defineProps<Props>(), {
  class: undefined,
  showClose: true,
});

const emits = defineEmits<DialogContentEmits>();

const phone = usePhoneLayout();
const surface = computed(() =>
  phone.value && props.mobile !== 'dialog' ? props.mobile : undefined,
);
const page = computed(() => surface.value === 'page');
const id = useId();
const { enter, exit, zIndex } = usePageLayer(id);
provide(
  pageBarKey,
  computed(() => (page.value ? id : undefined)),
);
const closeControl = ref<HTMLButtonElement>();
const edited = ref(false);
const discard = ref(false);
const onInput = () => {
  if (page.value && props.trackEdits) edited.value = true;
};
const requestBack = () => {
  if (!props.showClose || props.mobileRoot) return;
  if (props.mobileDirty || edited.value) discard.value = true;
  else closeControl.value?.click();
};
const leave = () => {
  discard.value = false;
  closeControl.value?.click();
};
const escape = (event: KeyboardEvent) => {
  if (!page.value || event.defaultPrevented) return;
  event.preventDefault();
  requestBack();
};
const reset = () => {
  edited.value = discard.value = false;
};
const delegatedProps = computed(() => {
  const {
    class: _,
    showClose: __,
    mobile: _mobile,
    mobileDirty: _dirty,
    mobileRoot: _root,
    trackEdits: _track,
    ...delegated
  } = props;
  return delegated;
});

const forwarded = useForwardPropsEmits(delegatedProps, emits);
</script>

<template>
  <DialogPortal>
    <DialogOverlay v-if="!page" class="app-dialog-overlay bg-background/80 inset-0 fixed z-50" />
    <DialogContent
      v-bind="{
        ...$attrs,
        ...forwarded,
        ...(page ? { role: 'region', style: [$attrs.style, { zIndex }] } : {}),
      }"
      :data-mobile-surface="surface"
      :class="
        cn(
          'app-dialog fixed z-50 grid gap-3 bg-background',
          !surface &&
            'left-1/2 top-1/2 max-w-lg -translate-x-1/2 -translate-y-1/2 border border-border p-4 shadow-lg rounded-lg',
          props.class,
        )
      "
      @escape-key-down="escape"
      @pointer-down-outside="page && $event.preventDefault()"
      @close-auto-focus="reset"
      @input="onInput"
    >
      <header v-if="page" class="mobile-page-bar" @vue:mounted="enter" @vue:unmounted="exit">
        <Button
          v-if="!mobileRoot"
          :disabled="!showClose"
          type="button"
          size="icon"
          variant="ghost"
          class="mobile-page-back"
          :aria-label="$t('common.back')"
          @click="requestBack"
        >
          <ChevronLeft :size="23" aria-hidden="true" />
        </Button>
        <div :id="id + '-title'" class="mobile-page-title" />
        <div :id="id + '-action'" class="mobile-page-action" />
        <DialogClose as-child><button ref="closeControl" type="button" hidden /></DialogClose>
      </header>
      <slot />

      <DialogClose
        v-if="showClose && !page"
        class="dialog-close-button ui-pressable"
        :aria-label="$t('common.close')"
      >
        <X :size="16" aria-hidden="true" />
      </DialogClose>
    </DialogContent>
  </DialogPortal>
  <DestructiveConfirmDialog
    v-if="discard"
    :open="discard"
    :title="$t('common.discardTitle')"
    :message="$t('common.discardMessage')"
    :confirm-label="$t('files.discardChanges')"
    @cancel="discard = false"
    @confirm="leave"
  />
</template>

<style scoped>
.dialog-close-button {
  position: absolute;
  inset-block-start: 10px;
  right: 10px;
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
