<template>
  <component :is="inlineConnection ? 'section' : Dialog" :open="show" @update:open="setOpen">
    <component
      :is="inlineConnection ? 'div' : DialogContent"
      :mobile="inlineConnection ? undefined : 'page'"
      :mobile-dirty="!inlineConnection && !!draft"
      :show-close="inlineConnection ? undefined : !phone || !busy"
      :class="inlineConnection ? 'grid gap-3' : 'forwarding-dialog max-w-3xl overflow-y-auto'"
      @close-auto-focus="restoreFocus"
    >
      <DialogHeader v-if="!inlineConnection">
        <DialogTitle>{{ $t('forwarding.title') }}</DialogTitle>
        <DialogDescription>{{ host?.name }} · {{ host?.host }}</DialogDescription>
      </DialogHeader>

      <div class="flex flex-wrap items-center justify-between gap-2">
        <p class="text-sm text-muted-foreground">
          {{ $t(connected ? 'forwarding.tabScope' : 'forwarding.connectToStart') }}
        </p>
        <Button
          id="forwarding-add"
          type="button"
          size="sm"
          :disabled="!!draft || busy"
          @click="edit()"
        >
          {{ $t('forwarding.add') }}
        </Button>
      </div>

      <div v-if="!forwardingAllowed" class="flex flex-wrap items-center gap-2 text-sm">
        <p>{{ $t('forwarding.ultimateRequired') }}</p>
        <Button as-child variant="outline" size="sm">
          <RouterLink
            :to="{ name: 'Settings', query: { section: 'account' } }"
            @click="setOpen(false)"
          >
            {{ $t('account.manageAccess') }}
          </RouterLink>
        </Button>
      </div>

      <p v-if="listError" role="alert" class="text-sm text-destructive-text">
        {{ listError }}
        <Button type="button" size="sm" variant="ghost" @click="refresh(true)">
          {{ $t('forwarding.retry') }}
        </Button>
      </p>
      <p v-else-if="loading" role="status" class="text-sm">{{ $t('common.loading') }}</p>
      <p v-else-if="!rows.length && !draft" class="py-4 text-sm text-muted-foreground">
        {{ $t('forwarding.empty') }}
      </p>

      <div v-if="rows.length" class="overflow-x-auto">
        <table class="w-full border-collapse text-left text-sm">
          <thead class="text-xs text-muted-foreground">
            <tr>
              <th scope="col">{{ $t('forwarding.kind') }}</th>
              <th scope="col">{{ $t('forwarding.listen') }}</th>
              <th scope="col">{{ $t('forwarding.target') }}</th>
              <th scope="col">{{ $t('forwarding.status') }}</th>
              <th scope="col" class="sr-only">{{ $t('forwarding.actions') }}</th>
            </tr>
          </thead>
          <tbody>
            <template v-for="row in rows" :key="row.id">
              <tr class="border-t border-border align-top">
                <td>
                  {{ $t(`forwarding.kindNames.${row.kind}`) }}
                  <span v-if="row.protocol" class="block text-xs text-muted-foreground">
                    {{ $t(`sshRoute.protocols.${row.protocol}`) }}
                  </span>
                  <span v-if="row.autoStart" class="block text-xs text-muted-foreground">
                    {{ $t('forwarding.autoStartShort') }}
                  </span>
                </td>
                <td class="font-mono text-xs">
                  {{ endpoint(row.bindAddress, row.status.listeningPort ?? row.bindPort) }}
                </td>
                <td class="max-w-36 break-all font-mono text-xs">
                  {{
                    row.destinationAddress
                      ? endpoint(row.destinationAddress, row.destinationPort)
                      : '—'
                  }}
                </td>
                <td class="whitespace-nowrap">
                  <span
                    class="status"
                    :data-tone="
                      row.status.listeningPort ? 'success' : row.status.error ? 'error' : undefined
                    "
                  >
                    {{
                      $t(
                        row.status.listeningPort
                          ? 'forwarding.listening'
                          : row.status.error
                            ? 'forwarding.failed'
                            : 'forwarding.stopped',
                      )
                    }}
                  </span>
                  <span
                    v-if="row.status.listeningPort"
                    class="block text-xs tabular-nums text-muted-foreground"
                  >
                    {{ $t('forwarding.bytes', { count: numbers.format(row.status.bytes) }) }}
                  </span>
                  <span
                    v-if="row.status.ownerSessionId"
                    class="block text-xs text-muted-foreground"
                  >
                    {{
                      $t(
                        row.status.ownerSessionId === sessionId
                          ? 'sshRoute.inThisTab'
                          : 'sshRoute.inTab',
                        { tab: ownerLabel(row.status.ownerSessionId) },
                      )
                    }}
                  </span>
                  <span v-else-if="row.autoStart && !forwardingAllowed" class="block text-xs">
                    {{ $t('sshRoute.ultimate') }}
                  </span>
                </td>
                <td class="text-right whitespace-nowrap">
                  <Button
                    size="sm"
                    variant="outline"
                    class="forwarding-toggle"
                    :disabled="
                      !connected || busy || !!draft || (!isRunning(row) && !forwardingAllowed)
                    "
                    :pending="action?.id === row.id"
                    :pending-label="
                      $t(
                        (action?.id === row.id ? action.running : !isRunning(row))
                          ? 'forwarding.starting'
                          : 'forwarding.stopping',
                      )
                    "
                    @click="setRunning(row, false)"
                  >
                    {{ $t(row.status.listeningPort ? 'forwarding.stop' : 'forwarding.start') }}
                  </Button>
                  <Button
                    :id="`forwarding-edit-${row.id}`"
                    size="icon-sm"
                    variant="ghost"
                    :aria-label="$t('forwarding.edit')"
                    :disabled="isRunning(row) || busy || !!draft"
                    @click="edit(row)"
                    ><Pencil :size="14" aria-hidden="true"
                  /></Button>
                  <Button
                    :id="`forwarding-remove-${row.id}`"
                    size="icon-sm"
                    variant="ghost"
                    :aria-label="$t('forwarding.remove')"
                    :disabled="isRunning(row) || busy || !!draft"
                    @click="removing = row"
                    ><Trash2 :size="14" aria-hidden="true"
                  /></Button>
                </td>
              </tr>
              <tr
                v-if="
                  rowErrors[row.id] || (row.status.error && !hideAccountError(row.status.error))
                "
              >
                <td colspan="5" class="text-xs text-destructive-text" role="status">
                  {{ rowErrors[row.id] || errorText(row.status.error) }}
                </td>
              </tr>
              <tr v-if="row.status.ownerSessionId && row.status.ownerSessionId !== sessionId">
                <td colspan="5">
                  <div class="flex flex-wrap gap-1">
                    <Button
                      size="sm"
                      variant="ghost"
                      :disabled="busy || !!draft"
                      @click="switchTo(row.status.ownerSessionId)"
                    >
                      {{ $t('sshRoute.switchTab') }}
                    </Button>
                    <Button
                      v-if="connected && forwardingAllowed"
                      size="sm"
                      variant="ghost"
                      :disabled="busy || !!draft"
                      @click="setRunning(row, true)"
                    >
                      {{ $t('sshRoute.transfer') }}
                    </Button>
                  </div>
                </td>
              </tr>
            </template>
          </tbody>
        </table>
      </div>

      <form v-if="draft" class="grid gap-3 border-t border-border pt-3" @submit.prevent="save">
        <div class="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_6rem] gap-2">
          <div class="grid gap-1.5">
            <Label for="forwarding-kind">{{ $t('forwarding.kind') }}</Label>
            <Select
              :model-value="draft.kind"
              :disabled="busy"
              @update:model-value="value => (draft!.kind = value as Rule['kind'])"
            >
              <SelectTrigger id="forwarding-kind"><SelectValue /></SelectTrigger>
              <SelectContent>
                <SelectItem v-for="kind in kinds" :key="kind" :value="kind">
                  {{ $t(`forwarding.kindNames.${kind}`) }}
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div class="grid gap-1.5">
            <Label for="forwarding-bind">{{ $t('forwarding.listen') }}</Label>
            <Input
              id="forwarding-bind"
              v-model="draft.bindAddress"
              required
              spellcheck="false"
              :disabled="busy"
              @update:model-value="draft.allowNonLoopback = false"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="forwarding-port">{{ $t('ssh.port') }}</Label>
            <Input
              id="forwarding-port"
              :model-value="draft.bindPort"
              required
              type="number"
              min="0"
              max="65535"
              :disabled="busy"
              @update:model-value="value => (draft!.bindPort = Number(value))"
            />
          </div>
        </div>
        <p class="text-xs text-muted-foreground">{{ $t('forwarding.portHint') }}</p>
        <div v-if="draft.kind === 'dynamic'" class="grid gap-1.5">
          <Label for="forwarding-protocol">{{ $t('sshRoute.protocol') }}</Label>
          <Select v-model="draft.protocol" :disabled="busy">
            <SelectTrigger id="forwarding-protocol"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem v-for="protocol in protocols" :key="protocol" :value="protocol">{{
                $t(`sshRoute.protocols.${protocol}`)
              }}</SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div v-if="fixedTarget" class="grid grid-cols-[minmax(0,1fr)_6rem] gap-2">
          <div class="grid gap-1.5">
            <Label for="forwarding-target">{{ $t('forwarding.target') }}</Label>
            <Input
              id="forwarding-target"
              :model-value="draft.destinationAddress ?? ''"
              required
              spellcheck="false"
              :disabled="busy"
              @update:model-value="value => (draft!.destinationAddress = String(value))"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="forwarding-target-port">{{ $t('ssh.port') }}</Label>
            <Input
              id="forwarding-target-port"
              :model-value="draft.destinationPort ?? undefined"
              required
              type="number"
              min="1"
              max="65535"
              :disabled="busy"
              @update:model-value="value => (draft!.destinationPort = Number(value))"
            />
          </div>
        </div>
        <p v-if="draft.kind === 'remote' && offLoopback" class="text-xs text-muted-foreground">
          {{ $t('forwarding.remoteHint') }}
        </p>
        <label v-if="offLoopback" class="flex items-start gap-2 text-sm">
          <input
            v-model="draft.allowNonLoopback"
            type="checkbox"
            class="ui-field mt-0.5"
            required
            :disabled="busy"
          />
          {{ $t('forwarding.allowNonLoopback') }}
        </label>
        <label class="flex items-center gap-2 text-sm">
          <input v-model="draft.autoStart" type="checkbox" class="ui-field" :disabled="busy" />
          {{ $t('forwarding.autoStart') }}
        </label>
        <p v-if="formError" role="alert" class="text-sm text-destructive-text">{{ formError }}</p>
        <DialogFooter>
          <Button type="button" variant="outline" :disabled="busy" @click="finishEdit">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button
            type="submit"
            :disabled="busy"
            :pending="saving"
            :pending-label="$t('common.saving')"
          >
            {{ $t('common.save') }}
          </Button>
        </DialogFooter>
      </form>
    </component>
    <DestructiveConfirmDialog
      :open="!!removing"
      :title="$t('forwarding.remove')"
      :message="$t('forwarding.removeMessage')"
      :confirm-label="$t('common.remove')"
      :loading="deleting"
      @close-auto-focus="restoreRemovalFocus"
      @update:open="removing = undefined"
      @confirm="remove"
    >
      <p v-if="deleteError" role="alert" class="text-sm text-destructive-text">{{ deleteError }}</p>
    </DestructiveConfirmDialog>
  </component>
</template>

<script setup lang="ts">
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { invoke } from '@tauri-apps/api/core';
import { Pencil, Trash2 } from 'lucide-vue-next';
import { ulid } from 'ulidx';
import { Button } from '@/components/ui/button';
import { accountErrorKey } from '@/common/account';
import { useRouter } from 'vue-router';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { useLang } from '@/lang';
import { type Connection, useSessionStore } from '@/store';

const kinds = ['local', 'remote', 'dynamic'] as const;
const protocols = ['both', 'socks5', 'httpConnect'] as const;
type Rule = {
  id: string;
  kind: (typeof kinds)[number];
  protocol?: (typeof protocols)[number];
  bindAddress: string;
  bindPort: number;
  destinationAddress: string | null;
  destinationPort: number | null;
  autoStart: boolean;
  allowNonLoopback: boolean;
};
type Row = Rule & {
  status: {
    listeningPort: number | null;
    ownerSessionId?: string;
    bytes: number;
    error: string | null;
  };
};

const phone = usePhoneLayout();
const { t, locale } = useLang();
const sessions = useSessionStore();
const router = useRouter();
const { inlineConnection = undefined } = defineProps<{ inlineConnection?: Connection }>();
const forwardingAllowed = ref(true);
const ownerLabel = (id: string) => {
  const index = sessions.sessions.findIndex(session => session.id === id);
  return index < 0 ? id : String(index + 1);
};
let switchTarget: string | null | undefined;
const activateOwner = (id: string) => {
  sessions.activate(id);
  void router.push({ name: 'Terminal' });
};
const switchTo = (id: string) => {
  if (inlineConnection) {
    activateOwner(id);
  } else {
    switchTarget = id;
    setOpen(false);
  }
};
const show = ref(false);
const host = shallowRef<Connection>();
const sessionId = ref<string>();
const connected = computed(() =>
  sessions.sessions.some(
    session => session.id === sessionId.value && session.status === 'connected',
  ),
);
const numbers = computed(() => new Intl.NumberFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en-US'));
const rows = ref<Row[]>([]);
const draft = ref<Rule>();
const loading = ref(false);
const listError = ref('');
const formError = ref('');
const rowErrors = ref<Record<string, string>>({});
const deleteError = ref('');
const action = ref<{ id: string; running: boolean }>();
const saving = ref(false);
const deleting = ref(false);
const removing = ref<Row>();
const busy = computed(() => !!action.value || saving.value || deleting.value);
const fixedTarget = computed(() => draft.value?.kind === 'local' || draft.value?.kind === 'remote');
const offLoopback = computed(() => {
  const bind = draft.value?.bindAddress.trim() ?? '';
  const loopbackV4 = /^127(?:\.[0-9]{1,3}){3}$/.test(bind);
  return !!bind && !loopbackV4 && !['::1', '0:0:0:0:0:0:0:1'].includes(bind);
});
let opener = '';
let editorOpener = '';
let removalOpener = '';
let revision = 0;
let reading = false;

const endpoint = (address: string, port: number | null) =>
  `${address.includes(':') ? `[${address}]` : address}:${port || t('forwarding.automaticPort')}`;

const knownErrors = new Set([
  'FORWARD_INVALID',
  'FORWARD_BIND_IP',
  'FORWARD_BIND_CONFIRM',
  'FORWARD_PORT_IN_USE',
  'FORWARD_LOCAL_BIND',
  'FORWARD_REMOTE_BIND',
  'FORWARD_REMOTE_TIMEOUT',
  'FORWARD_REMOTE_CANCEL_FAILED',
  'FORWARD_RULE_RUNNING',
  'FORWARD_RULE_NOT_FOUND',
  'FORWARD_RULE_RUNNING_ELSEWHERE',
  'SSH_SESSION_NOT_FOUND',
]);
const errorText = (error: unknown) => {
  const message = error instanceof Error ? error.message : String(error);
  if (message.startsWith('ACCOUNT_')) return t(accountErrorKey(error));
  const [code, ...parts] = message.split(': ');
  return knownErrors.has(code)
    ? t(`forwarding.errors.${code}`, { detail: parts.join(': ') })
    : t('forwarding.errors.other', { detail: message });
};

const isRunning = (row: Row) => !!row.status.listeningPort;
const hideAccountError = (error: string) =>
  !forwardingAllowed.value &&
  ['ACCOUNT_SIGN_IN_REQUIRED', 'ACCOUNT_ULTIMATE_REQUIRED'].includes(error);
const refresh = async (force = false) => {
  if ((!force && reading) || !host.value?.id) return;
  const attempt = ++revision;
  reading = true;
  try {
    const result = await invoke<Row[]>('list_forwarding_rules', {
      connectionId: host.value.id,
      sessionId: sessionId.value ?? null,
    });
    if (attempt !== revision) return;
    rows.value = result;
    listError.value = '';
  } catch (failure) {
    if (attempt === revision) listError.value = errorText(failure);
  } finally {
    if (attempt === revision) {
      loading.value = false;
      reading = false;
    }
  }
};
const setOpen = (open: boolean) => {
  if (!open && removing.value) return;
  show.value = open;
};
const restoreFocus = (event: Event) => {
  event.preventDefault();
  const target = switchTarget;
  if (target) {
    // Keep later focus cleanup from returning to the forwarding button.
    switchTarget = null;
    activateOwner(target);
  } else if (target === undefined) {
    document.getElementById(opener)?.focus();
  }
};
const restoreRemovalFocus = (event: Event) => {
  event.preventDefault();
  (document.getElementById(removalOpener) ?? document.getElementById('forwarding-add'))?.focus();
};

watch(show, (open, _, cleanup) => {
  if (!open) return;
  const timer = window.setInterval(() => {
    if (!busy.value) void refresh();
  }, 1000);
  cleanup(() => window.clearInterval(timer));
});
watch(connected, () => {
  if (show.value) void refresh();
});
watch(removing, row => {
  if (!row) return;
  removalOpener = `forwarding-remove-${row.id}`;
  deleteError.value = '';
});

const open = (connection: Connection, buttonId: string, tab?: string) => {
  if (busy.value || !connection.id) return;
  revision++;
  reading = false;
  host.value = connection;
  opener = buttonId;
  switchTarget = undefined;
  sessionId.value = tab;
  rows.value = [];
  draft.value = undefined;
  listError.value = '';
  rowErrors.value = {};
  loading.value = true;
  show.value = true;
  void refresh();
  void invoke<boolean>('ssh_route_allowed')
    .then(result => (forwardingAllowed.value = result !== false))
    .catch(() => {});
};

const openForHost = (connection: Connection, buttonId: string) => {
  const tab = sessions.sshSessions.find(
    session => session.connection.id === connection.id && session.status === 'connected',
  );
  open(connection, buttonId, tab?.id);
};
watch(
  () => inlineConnection,
  connection => {
    if (connection) openForHost(connection, '');
  },
  { immediate: true },
);

const edit = async (row?: Row) => {
  editorOpener = row ? `forwarding-edit-${row.id}` : 'forwarding-add';
  draft.value = row
    ? { ...row, protocol: row.protocol ?? 'both' }
    : {
        id: ulid(),
        kind: 'local',
        protocol: 'both',
        bindAddress: '127.0.0.1',
        bindPort: 0,
        destinationAddress: '',
        destinationPort: null,
        autoStart: true,
        allowNonLoopback: false,
      };
  formError.value = '';
  await nextTick();
  document.getElementById('forwarding-kind')?.focus();
};
const finishEdit = async () => {
  draft.value = undefined;
  await nextTick();
  document.getElementById(editorOpener)?.focus();
};

const save = async () => {
  if (busy.value || !draft.value) return;
  saving.value = true;
  formError.value = '';
  try {
    const rule: Rule = {
      ...draft.value,
      protocol: fixedTarget.value ? undefined : (draft.value.protocol ?? 'both'),
      bindPort: Number(draft.value.bindPort),
      destinationPort: fixedTarget.value ? Number(draft.value.destinationPort) : null,
      allowNonLoopback: offLoopback.value && draft.value.allowNonLoopback,
    };
    await invoke('save_forwarding_rule', { connectionId: host.value?.id, rule });
    delete rowErrors.value[rule.id];
    await refresh(true);
    saving.value = false;
    await finishEdit();
  } catch (failure) {
    formError.value = errorText(failure);
  } finally {
    saving.value = false;
  }
};

const remove = async () => {
  if (busy.value || !removing.value) return;
  deleting.value = true;
  deleteError.value = '';
  try {
    await invoke('remove_forwarding_rule', {
      connectionId: host.value?.id,
      ruleId: removing.value.id,
    });
    rows.value = rows.value.filter(row => row.id !== removing.value?.id);
    deleting.value = false;
    removing.value = undefined;
    await refresh(true);
  } catch (failure) {
    deleteError.value = errorText(failure);
  } finally {
    deleting.value = false;
  }
};

const setRunning = async (row: Row, transfer = false) => {
  if (busy.value || !connected.value) return;
  action.value = { id: row.id, running: transfer || !isRunning(row) };
  delete rowErrors.value[row.id];
  try {
    await invoke('set_forwarding_running', {
      sessionId: sessionId.value,
      ruleId: row.id,
      running: action.value.running,
      transfer,
    });
  } catch (failure) {
    rowErrors.value[row.id] = errorText(failure);
  } finally {
    await refresh(true);
    action.value = undefined;
  }
};

defineExpose({ open, openForHost });
</script>

<style scoped>
.forwarding-dialog {
  max-height: calc(100dvh - 2rem);
}

th,
td {
  padding: 0.55rem 0.5rem;
}

.forwarding-toggle {
  min-inline-size: 6.5rem;
}
</style>
