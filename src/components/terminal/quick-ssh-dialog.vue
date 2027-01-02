<script setup lang="ts">
import { formatEndpoint, legacyConnectionToHostRecord, type HostRecord } from '@/common/hosts';
import { ulid } from 'ulidx';
import { useLang } from '@/lang';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogHeader,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import { useConnectionStore, useSessionStore } from '@/store';
import { useWorkspaceTabs } from './workspaceTabs';

const { t } = useLang();
const sessionStore = useSessionStore();
const hostStore = useConnectionStore();
const emit = defineEmits<{ connect: [host: HostRecord] }>();
const { showWorkspace } = useWorkspaceTabs();
let saved: HostRecord | undefined;
const quickSshOpen = ref(false);
const saving = ref(false);
const error = ref('');
const quickSsh = reactive({ host: '', port: 22, username: '', saveToHosts: false });
let opener: HTMLElement | null;
const open = () => {
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  Object.assign(quickSsh, { host: '', port: 22, username: '', saveToHosts: false });
  error.value = '';
  quickSshOpen.value = true;
};
let connected = false;
const afterQuickClose = (event: Event) => {
  event.preventDefault();
  if (saved) emit('connect', saved);
  else if (connected) void showWorkspace();
  else opener?.focus();
  opener = null;
  saved = undefined;
  connected = false;
};
const submitQuickSsh = async () => {
  const host = quickSsh.host.trim();
  const username = quickSsh.username.trim();
  if (saving.value || !host || !username) return;
  if (!sessionStore.canOpenTerminal) {
    error.value = t('sessions.limit');
    return;
  }
  const connection = {
    name: host,
    host,
    username,
    port: quickSsh.port || 22,
    secretId: null,
    authMethod: 'password' as const,
    routeHops: [],
    tags: [],
    sshOptions: [],
  };
  if (quickSsh.saveToHosts) {
    saving.value = true;
    error.value = '';
    try {
      const record = legacyConnectionToHostRecord({ ...connection, id: ulid(), hostId: ulid() });
      saved = await hostStore.saveHostRecord(record);
    } catch {
      error.value = t('home.saveFailed');
      return;
    } finally {
      saving.value = false;
    }
  } else {
    connected = Boolean(
      sessionStore.openTabWithMeta({
        kind: 'ssh',
        connection,
        hostName: host,
        effectiveEndpoint: username + '@' + formatEndpoint(host, connection.port),
        routeSummary: 'Direct',
      }),
    );
    if (!connected) {
      error.value = t('sessions.limit');
      return;
    }
  }
  quickSshOpen.value = false;
};
defineExpose({ open });
</script>
<template>
  <Dialog :open="quickSshOpen" @update:open="open => !open && !saving && (quickSshOpen = false)">
    <DialogContent mobile="sheet" @close-auto-focus="afterQuickClose">
      <DialogHeader>
        <DialogTitle>{{ $t('sessions.quickConnect') }} · SSH</DialogTitle>
        <DialogDescription>{{ $t('sessions.quickConnectNote') }}</DialogDescription>
      </DialogHeader>
      <form class="grid gap-3" @submit.prevent="submitQuickSsh">
        <fieldset :disabled="saving" class="min-w-0 grid gap-3">
          <div class="grid grid-cols-[minmax(0,1fr)_96px] gap-2">
            <label class="grid gap-1 text-sm">
              <span>{{ $t('ssh.host') }}</span>
              <Input v-model="quickSsh.host" required placeholder="server.example.com" />
            </label>
            <label class="grid gap-1 text-sm">
              <span>{{ $t('ssh.port') }}</span>
              <Input v-model.number="quickSsh.port" type="number" min="1" max="65535" required />
            </label>
          </div>
          <label class="grid gap-1 text-sm">
            <span>{{ $t('ssh.username') }}</span>
            <Input v-model="quickSsh.username" required placeholder="ops" />
          </label>
          <label class="flex items-center gap-2 text-sm">
            <input v-model="quickSsh.saveToHosts" type="checkbox" />
            <span>{{ $t('sessions.saveToHosts') }}</span>
          </label>
        </fieldset>
        <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="saving" @click="quickSshOpen = false">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button type="submit" :pending="saving" :disabled="saving">{{
            $t('desktop.connect')
          }}</Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>
