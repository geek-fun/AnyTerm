<script setup lang="ts">
import { ref, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { ShieldCheck, Trash2 } from 'lucide-vue-next';
import {
  Dialog,
  DialogContent,
  DialogTrigger,
  DialogTitle,
  DialogDescription,
} from '@/components/ui/dialog';
import { Button } from '@/components/ui/button';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import { vaultErrorKey } from '@/common/vault';

type Certificate = { endpoint: string; fingerprint: string };
const open = ref(false);
const entries = ref<Certificate[]>([]);
const selected = ref<Certificate>();
const busy = ref(false);
const error = ref('');
const load = async () => {
  busy.value = true;
  error.value = '';
  try {
    entries.value = await invoke<Certificate[]>('desktop_certificates');
  } catch (err) {
    error.value = vaultErrorKey(err, 'desktop.errors.STORAGE_UNAVAILABLE');
  } finally {
    busy.value = false;
  }
};
watch(open, show => {
  if (show) void load();
});
const remove = async () => {
  if (!selected.value || busy.value) return;
  busy.value = true;
  try {
    await invoke('remove_desktop_certificate', { certificate: selected.value });
    await load();
  } catch (err) {
    error.value = vaultErrorKey(err, 'desktop.errors.STORAGE_UNAVAILABLE');
  } finally {
    selected.value = undefined;
    busy.value = false;
  }
};
</script>
<template>
  <Dialog v-model:open="open">
    <DialogTrigger as-child>
      <Button type="button" variant="ghost" size="sm"
        ><ShieldCheck :size="14" aria-hidden="true" />{{ $t('desktop.certificates') }}</Button
      >
    </DialogTrigger>
    <DialogContent mobile="page" class="max-w-lg">
      <DialogTitle>{{ $t('desktop.certificates') }}</DialogTitle>
      <DialogDescription>{{ $t('desktop.certHelp') }}</DialogDescription>
      <p v-if="error" role="alert" class="text-destructive-text">{{ $t(error) }}</p>
      <p v-else-if="busy" role="status">{{ $t('common.loading') }}</p>
      <p v-else-if="!entries.length">{{ $t('desktop.noCerts') }}</p>
      <div v-else class="max-h-70 overflow-y-auto">
        <div
          v-for="item in entries"
          :key="item.endpoint"
          class="flex items-center gap-3 border-b border-border py-2"
        >
          <div class="min-w-0 flex-1 break-all select-text">
            <strong>{{ item.endpoint }}</strong>
            <div class="font-mono text-xs text-muted-foreground">
              SHA-256 {{ item.fingerprint }}
            </div>
          </div>
          <Button
            size="icon-sm"
            variant="ghost"
            :aria-label="$t('desktop.forget')"
            @click="selected = item"
            ><Trash2 :size="15" aria-hidden="true"
          /></Button>
        </div>
      </div>
      <DestructiveConfirmDialog
        :open="!!selected"
        :title="$t('desktop.forget')"
        :message="selected?.endpoint ?? ''"
        :detail="selected?.fingerprint.match(/.{1,8}/g)?.join(' ')"
        :loading="busy"
        :confirm-label="$t('desktop.forget')"
        @cancel="selected = undefined"
        @confirm="remove"
      />
    </DialogContent>
  </Dialog>
</template>
