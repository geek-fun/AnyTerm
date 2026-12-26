<script setup lang="ts">
import { Monitor, Plus, PlugZap, Terminal } from 'lucide-vue-next';
import { ulid } from 'ulidx';
import { toast } from 'vue-sonner';
import { useLang } from '@/lang';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Badge } from '@/components/ui/badge';
import {
  Dialog,
  DialogContent,
  DialogTitle,
  DialogHeader,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
  DropdownMenuSeparator,
} from '@/components/ui/dropdown-menu';
import { touchTerminal } from '@/composables/usePlatform';
import {
  MAX_TERMINAL_SESSIONS,
  MAX_WORKSPACE_SESSIONS,
  useConnectionStore,
  useSecretStore,
  useSessionStore,
} from '@/store';
import {
  legacyConnectionToHostRecord,
  type HostRecord,
  type ConnectionRecord,
} from '@/common/hosts';
import { launchSavedConnection } from '@/common/sessionLauncher';
import { refreshLocalShells, type LocalShell } from '@/common/localShells';
import LocalShellItems from './local-shell-items.vue';
import { useWorkspaceTabs } from './workspaceTabs';

const { t } = useLang();
const router = useRouter();
const sessionStore = useSessionStore();
const hostStore = useConnectionStore();
const secretStore = useSecretStore();
const { allSavedEntries, showWorkspace, openQuickDesktop } = useWorkspaceTabs();
const newMenuQuery = ref('');
const filteredSavedEntries = computed(() => {
  const q = newMenuQuery.value.trim().toLowerCase();
  return q ? allSavedEntries.value.filter(e => e.searchText.includes(q)) : allSavedEntries.value;
});

// Let Radix release its focus trap before opening a sheet or focusing a terminal.
let afterMenu: (() => void) | undefined;
const launch = (action: () => void) => {
  afterMenu = action;
};
const focusAfterMenu = (event: Event) => {
  const action = afterMenu;
  afterMenu = undefined;
  if (!action) return;
  event.preventDefault();
  action();
};
const openLocalFromMenu = (shell: LocalShell) =>
  launch(() => {
    if (sessionStore.openLocal(shell)) void showWorkspace();
    else toast.error(t('sessions.limit'));
  });
const startSaved = (host: HostRecord, conn: ConnectionRecord) => {
  const result = launchSavedConnection(host, conn, {
    newSession: true,
    allHosts: hostStore.hostRecords,
    secrets: secretStore.secrets,
  });
  if (result.kind === 'limit_reached') toast.error(t('sessions.limit'));
  else if (result.kind === 'repair_required')
    toast.error(t('home.repairHelp', { issue: result.issue }));
  else if (result.kind === 'ssh_tunnel_required') toast.error(t('desktop.errors.VNC_SSH'));
  else {
    if (result.kind === 'duplicate') sessionStore.activate(result.requestId);
    return true;
  }
  return false;
};
const openSavedFromMenu = (host: HostRecord, conn: ConnectionRecord) =>
  launch(() => {
    if (startSaved(host, conn)) void showWorkspace();
  });
const quickSshOpen = ref(false);
const saving = ref(false);
const error = ref('');
const quickSsh = reactive({ host: '', port: 22, username: '', saveToHosts: false });
const openQuickSshDialog = () => {
  Object.assign(quickSsh, { host: '', port: 22, username: '', saveToHosts: false });
  error.value = '';
  quickSshOpen.value = true;
};
let connected = false;
const afterQuickClose = (event: Event) => {
  event.preventDefault();
  if (connected) void showWorkspace();
  else document.getElementById('new-session')?.focus();
  connected = false;
};
const submitQuickSsh = async () => {
  const host = quickSsh.host.trim();
  const username = quickSsh.username.trim();
  if (saving.value || !host || !username) return;
  if (
    sessionStore.terminalSessions.length >= MAX_TERMINAL_SESSIONS ||
    sessionStore.sessions.length >= MAX_WORKSPACE_SESSIONS
  ) {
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
      const saved = await hostStore.saveHostRecord(record);
      connected = startSaved(saved, saved.connections[0]);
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
        effectiveEndpoint: username + '@' + host + ':' + connection.port,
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
</script>
<template>
  <DropdownMenu
    @update:open="
      open => {
        if (open) {
          newMenuQuery = '';
          if (!touchTerminal) void refreshLocalShells();
          void hostStore.fetchConnections();
        }
      }
    "
  >
    <DropdownMenuTrigger as-child>
      <Button
        id="new-session"
        type="button"
        size="icon-sm"
        variant="ghost"
        class="h-7 w-7 shrink-0"
        :title="$t('sessions.newTab')"
        :aria-label="$t('sessions.newTab')"
      >
        <Plus v-if="$route.name === 'Terminal'" :size="16" aria-hidden="true" />
        <PlugZap v-else :size="16" aria-hidden="true" />
      </Button>
    </DropdownMenuTrigger>
    <DropdownMenuContent
      align="start"
      class="max-h-88 w-72 overflow-auto"
      @close-auto-focus="focusAfterMenu"
    >
      <div class="p-1.5" @keydown.stop>
        <Input
          v-model="newMenuQuery"
          class="h-7 text-xs"
          :aria-label="$t('sessions.searchConnections')"
          :placeholder="$t('sessions.searchConnections')"
        />
      </div>
      <DropdownMenuSeparator />

      <DropdownMenuItem v-if="!touchTerminal" @select="launch(() => openQuickDesktop())">
        <Monitor :size="14" aria-hidden="true" /> {{ $t('desktop.open') }}
      </DropdownMenuItem>
      <DropdownMenuItem @select="launch(openQuickSshDialog)">
        <Terminal :size="14" aria-hidden="true" />
        {{ $t('sessions.quickConnect') }} · SSH
      </DropdownMenuItem>
      <DropdownMenuSeparator v-if="!touchTerminal" />
      <LocalShellItems
        v-if="!touchTerminal && sessionStore.terminalSessions.length < MAX_TERMINAL_SESSIONS"
        @launch="openLocalFromMenu"
      />
      <DropdownMenuSeparator />
      <template v-if="filteredSavedEntries.length">
        <DropdownMenuItem
          v-for="item in filteredSavedEntries"
          :key="item.conn.id"
          :disabled="
            (item.conn.protocol === 'ssh' &&
              sessionStore.terminalSessions.length >= MAX_TERMINAL_SESSIONS) ||
            sessionStore.sessions.length >= MAX_WORKSPACE_SESSIONS
          "
          @select="openSavedFromMenu(item.host, item.conn)"
        >
          <div class="flex min-w-0 flex-1 items-center justify-between gap-2">
            <span class="truncate">{{ item.title }}</span>
            <Badge variant="outline" class="text-[10px] uppercase shrink-0">
              {{ item.conn.protocol }}
            </Badge>
          </div>
        </DropdownMenuItem>
      </template>
      <DropdownMenuItem v-else @select="router.push({ name: 'Home' })">
        {{ $t('sessions.browseHosts') }}
      </DropdownMenuItem>
    </DropdownMenuContent>
  </DropdownMenu>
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
