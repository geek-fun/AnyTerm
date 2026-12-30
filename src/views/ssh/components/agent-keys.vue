<template>
  <div class="grid gap-1.5">
    <p class="text-xs text-muted-foreground">{{ $t('sshAuth.agentMemory') }}</p>
    <div class="flex flex-wrap gap-2">
      <Button
        type="button"
        variant="outline"
        size="sm"
        :disabled="disabled || !!pending"
        :aria-busy="pending === 'load'"
        @click="run('load', $event)"
      >
        {{ $t('sshAuth.agentLoad') }}
      </Button>
      <Button
        v-if="showList"
        type="button"
        variant="outline"
        size="sm"
        :disabled="disabled || !!pending"
        @click="$emit('refresh')"
        >{{ $t('sshAuth.listKeys') }}</Button
      >
      <Button
        type="button"
        variant="outline"
        size="sm"
        :disabled="disabled || !!pending"
        :aria-busy="pending === 'clear'"
        @click="run('clear', $event)"
      >
        {{ $t('sshAuth.agentClear') }}
      </Button>
    </div>
    <p v-if="message" role="status" class="text-xs">{{ message }}</p>
  </div>
</template>
<script setup lang="ts">
import { onBeforeUnmount, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { invoke } from '@tauri-apps/api/core';
import { createSshAuthentication, sshErrorText } from '@/common/ssh';
import { Button } from '@/components/ui/button';

const props = defineProps<{ disabled: boolean; showList?: boolean }>();
const emit = defineEmits<{ pending: [boolean]; loaded: [string]; refresh: [] }>();
const { t } = useI18n();
const pending = ref<'load' | 'clear'>();
const message = ref('');
let auth: ReturnType<typeof createSshAuthentication> | undefined;
let disposed = false;
onBeforeUnmount(() => {
  disposed = true;
  auth?.cancel();
  emit('pending', false);
});
const run = async (action: 'load' | 'clear', event: MouseEvent) => {
  if (pending.value || props.disabled) return;
  pending.value = action;
  emit('pending', true);
  message.value = '';
  try {
    if (action === 'load') {
      auth = createSshAuthentication(event.currentTarget as HTMLElement);
      const id = await invoke<string>('load_ssh_agent_key', { onAuth: auth.onAuth });
      if (!disposed) emit('loaded', id);
    } else {
      await invoke('clear_ssh_agent');
      message.value = t('sshAuth.agentEmpty');
    }
  } catch (error) {
    if (error !== 'SSH_AUTH_CANCELLED') message.value = sshErrorText(error, t);
    return;
  } finally {
    auth?.finish();
    auth = undefined;
    pending.value = undefined;
    emit('pending', false);
  }
  if (!disposed) emit('refresh');
};
</script>
