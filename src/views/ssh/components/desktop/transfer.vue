<script setup lang="ts">
import { isOhos } from '@/composables/usePlatform';
import { computed, ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { ClipboardPaste, FolderOpen, FileDown, ArrowLeftRight, X } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import type { InputEvent } from './protocol';

export type Transfer = {
  state:
    'idle' | 'offered' | 'receiving' | 'received' | 'saved' | 'failed' | 'expired' | 'unsupported';
  files: boolean;
  receive: boolean;
  bytes: number;
};
const props = defineProps<{
  session: string;
  available: boolean;
  transfer: Transfer;
  active: boolean;
}>();
const emit = defineEmits<{ input: [events: InputEvent[]]; pause: []; focus: [] }>();
const open = ref(false);
const pending = ref<'picker' | 'clipboard'>();
const error = ref('');
const busy = computed(
  () => props.transfer.state === 'receiving' || props.transfer.state === 'offered',
);
watch(
  () => props.active,
  active => {
    if (!active) open.value = false;
  },
);
watch(
  () => props.transfer,
  () => {
    error.value = '';
  },
);
const offer = async (picker: boolean) => {
  if (pending.value || busy.value) return;
  error.value = '';
  pending.value = picker ? 'picker' : 'clipboard';
  emit('pause');
  try {
    if (await invoke<boolean>('desktop_offer', { id: props.session, picker })) {
      open.value = false;
      emit('focus');
    }
  } catch (err) {
    error.value =
      (err instanceof Error ? err.message : String(err)) === 'RDP_EMPTY' ? 'empty' : 'failed';
  } finally {
    pending.value = undefined;
  }
};
const receive = () => {
  if (!props.transfer.receive || pending.value || busy.value) return;
  emit('pause');
  emit('input', [{ kind: 'receiveFiles' }]);
  open.value = false;
};
</script>
<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child>
      <Button
        size="sm"
        variant="outline"
        :disabled="!available"
        :title="$t('desktop.transfer.title')"
      >
        <ArrowLeftRight :size="14" aria-hidden="true" />{{
          $t(transfer.receive ? 'desktop.transfer.ready' : 'desktop.transfer.title')
        }}
      </Button>
    </PopoverTrigger>
    <PopoverContent
      align="end"
      class="grid gap-2 text-xs"
      @close-auto-focus="busy && $event.preventDefault()"
    >
      <strong>{{ $t('desktop.transfer.title') }}</strong>
      <p v-if="!isOhos" class="text-muted-foreground">{{ $t('desktop.transfer.hint') }}</p>
      <Button
        size="sm"
        variant="outline"
        :pending="pending === 'clipboard'"
        :pending-label="$t('desktop.transfer.preparing')"
        :disabled="!!pending || busy"
        @click="offer(false)"
      >
        <span class="inline-flex items-center gap-1.5"
          ><ClipboardPaste :size="14" aria-hidden="true" />{{
            $t(isOhos ? 'desktop.transfer.image' : 'desktop.transfer.send')
          }}</span
        >
      </Button>
      <Button
        size="sm"
        variant="outline"
        :pending="pending === 'picker'"
        :pending-label="$t('desktop.choosing')"
        :disabled="!!pending || busy || !transfer.files"
        @click="offer(true)"
      >
        <span class="inline-flex items-center gap-1.5"
          ><FolderOpen :size="14" aria-hidden="true" />{{ $t('desktop.transfer.pick') }}</span
        >
      </Button>
      <div class="border-t border-border pt-2 text-muted-foreground">
        {{
          $t(
            transfer.files
              ? isOhos
                ? 'desktop.transfer.chooseDestination'
                : 'desktop.transfer.incoming'
              : 'desktop.transfer.unsupported',
          )
        }}
      </div>
      <Button
        size="sm"
        variant="outline"
        :disabled="!!pending || busy || !transfer.receive"
        @click="receive"
      >
        <FileDown :size="14" aria-hidden="true" />{{ $t('desktop.transfer.receive') }}
      </Button>
      <p v-if="error" role="alert" class="text-destructive-text">
        {{ $t('desktop.transfer.' + error) }}
      </p>
    </PopoverContent>
  </Popover>
  <Button
    v-if="busy"
    size="sm"
    variant="ghost"
    @click="emit('input', [{ kind: 'cancelTransfer' }])"
  >
    <X :size="14" aria-hidden="true" />{{
      $t(transfer.state === 'offered' ? 'desktop.transfer.stop' : 'dialogOps.cancel')
    }}
  </Button>
</template>
