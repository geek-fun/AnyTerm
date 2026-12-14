<template>
  <section class="agents-page">
    <Teleport v-if="isPageActive" to="#app-main-bar-actions" defer>
      <SegmentedControl
        :model-value="view"
        :options="viewOptions"
        :aria-label="$t('agents.views')"
        @update:model-value="setView($event as 'activity' | 'access')"
      />
    </Teleport>
    <p v-if="error" class="page-notice" role="alert">{{ $t(error) }}</p>
    <div v-if="view === 'activity'" class="agents-columns">
      <section class="agent-pane" aria-labelledby="requests-title">
        <h2 id="requests-title">{{ $t('agents.requests') }}</h2>
        <p v-if="!mcpState.requests.length" class="subtle">{{ $t('agents.emptyRequests') }}</p>
        <ul class="request-list">
          <li v-for="request in mcpState.requests" :key="request.id">
            <Button
              type="button"
              variant="ghost"
              class="request-button"
              :aria-pressed="active?.id === request.id"
              @click="selected = request.id"
            >
              <span>{{ $t(mcpOperationKey(request.name)) }}</span>
              <small>{{ request.hostLabel }}</small>
            </Button>
          </li>
        </ul>
        <h2 class="audit-title">{{ $t('mcp.audit') }}</h2>
        <p v-if="!audit.length" class="subtle">{{ $t('mcp.noAudit') }}</p>
        <ul class="audit-list">
          <li v-for="(row, index) in audit" :key="`${row.time}-${index}`">
            <div>
              <span>{{ $t(mcpOperationKey(row.operation)) }}</span>
              <small>{{ row.client || $t('mcp.localClient') }}</small>
            </div>
            <div>
              <small v-if="row.decision !== 'not_required' && row.decision !== 'unrecorded'">
                {{ $t(`mcp.reviewDecision.${row.decision}`) }}
              </small>
              <span>
                {{
                  $t(
                    row.status === 200
                      ? 'mcp.completed'
                      : row.status === 0
                        ? 'mcp.processing'
                        : 'mcp.notCompleted',
                  )
                }}
              </span>
              <small>{{ new Date(row.time).toLocaleString() }}</small>
            </div>
          </li>
        </ul>
      </section>
      <section class="agent-pane agent-detail" aria-labelledby="review-title">
        <h2 id="review-title">{{ $t('agents.review') }}</h2>
        <template v-if="active">
          <dl class="review-details">
            <dt>{{ $t('mcp.client') }}</dt>
            <dd>{{ active.client || $t('mcp.localClient') }}</dd>
            <dt>{{ $t('mcp.target') }}</dt>
            <dd>{{ active.hostLabel }}</dd>
            <dt>{{ $t('mcp.operation') }}</dt>
            <dd>{{ $t(mcpOperationKey(active.name)) }}</dd>
          </dl>
          <pre v-if="active.command" class="review-command">{{ active.command }}</pre>
          <p>{{ $t(active.command ? 'mcp.commandReview' : 'mcp.openReview') }}</p>
          <div class="review-actions">
            <Button
              type="button"
              variant="outline"
              :disabled="busy"
              @click="resolve(active, false)"
            >
              {{ $t('mcp.deny') }}
            </Button>
            <Button type="button" :disabled="busy" @click="resolve(active, true)">
              {{ $t(busy ? 'mcp.saving' : 'mcp.approveOnce') }}
            </Button>
          </div>
        </template>
        <template v-else>
          <p>{{ $t('agents.reviewDescription') }}</p>
        </template>
      </section>
    </div>
    <section v-else class="agent-pane client-access" aria-labelledby="client-title">
      <div class="section-heading">
        <h2 id="client-title">{{ $t('agents.localClients') }}</h2>
        <span class="status" :data-tone="mcpState.port ? 'success' : undefined">
          {{ $t(mcpState.port ? 'mcp.listening' : 'mcp.off') }}
        </span>
      </div>
      <p>{{ $t('agents.accessDescription') }}</p>
      <div v-if="loaded && !accountStatus?.ultimate && !mcpState.access.enabled">
        <p>{{ $t('account.ultimateRequired') }}</p>
        <Button as-child variant="outline" size="sm">
          <RouterLink :to="{ name: 'Settings', query: { section: 'account' } }">
            {{ $t('account.title') }}
          </RouterLink>
        </Button>
      </div>
      <label v-else class="access-toggle">
        <input
          type="checkbox"
          :checked="mcpState.access.enabled"
          :disabled="!loaded || busy"
          @change="updateEnabled"
        />
        {{ $t('mcp.enable') }}
      </label>
      <template v-if="mcpState.access.enabled">
        <p class="subtle">{{ $t('mcp.clientSetup') }} <code>AnyTerm mcp-serve</code></p>
        <h3>{{ $t('mcp.hostAccess') }}</h3>
        <p v-if="!hosts.length" class="subtle">{{ $t('mcp.noHosts') }}</p>
        <fieldset v-for="host in hosts" :key="host.id" class="host-grants">
          <legend>{{ host.name }}</legend>
          <label v-for="item in grants" :key="item.id" class="access-toggle">
            <input
              type="checkbox"
              :checked="mcpState.access.hosts[host.id]?.[item.id] ?? false"
              :disabled="busy"
              @change="updateGrant(host.id, item.id, $event)"
            />
            {{ $t(item.label) }}
          </label>
        </fieldset>
        <h3>{{ $t('mcp.sharedTabs') }}</h3>
        <p v-if="!shareable.length" class="subtle">{{ $t('mcp.noShareableTabs') }}</p>
        <label v-for="tab in shareable" :key="tab.id" class="access-toggle tab-share">
          <input
            type="checkbox"
            :checked="mcpState.shared.includes(tab.id)"
            :disabled="busy"
            @change="share(tab, $event)"
          />
          <span
            >{{ tab.connection.name }} <small>{{ tab.id }}</small></span
          >
        </label>
      </template>
    </section>
  </section>
</template>

<script setup lang="ts">
import { invoke, isTauri } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import { Button } from '@/components/ui/button';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { useRouteActive } from '@/composables';
import { accountStatus, refreshAccount } from '@/common/account';
import {
  applyMcpState,
  mcpOperationKey,
  mcpState,
  refreshMcp,
  type Grant,
  type McpAccess,
  type McpAudit,
  type McpRequest,
  type McpStatus,
} from '@/common/mcp';
import {
  MAX_TERMINAL_SESSIONS,
  useConnectionStore,
  useSessionStore,
  type Connection,
  type SshSession,
} from '@/store';

import { useLang } from '@/lang';

const route = useRoute();
const router = useRouter();
const isPageActive = useRouteActive();
const { t } = useLang();
const hostStore = useConnectionStore();
const sessionStore = useSessionStore();
const view = computed(() => (route.query.view === 'access' ? 'access' : 'activity'));
const views = [
  { id: 'activity', label: 'agents.activity' },
  { id: 'access', label: 'agents.access' },
] as const;
const viewOptions = computed(() => views.map(item => ({ id: item.id, label: t(item.label) })));
const grants = [
  { id: 'openSession', label: 'mcp.openSession' },
  { id: 'readOutput', label: 'mcp.readOutput' },
  { id: 'runCommand', label: 'mcp.runCommand' },
] as const;
const hosts = computed(() =>
  hostStore.connections.filter((host): host is Connection & { id: string } => Boolean(host.id)),
);
const shareable = computed(() =>
  sessionStore.sshSessions.filter(
    tab =>
      tab.status === 'connected' &&
      mcpState.value.access.hosts[tab.connection.id ?? '']?.readOutput,
  ),
);
const busy = ref(false);
const loaded = ref(false);
const error = ref('');
const audit = ref<McpAudit[]>([]);
const selected = ref('');
const active = computed(
  () =>
    mcpState.value.requests.find(request => request.id === selected.value) ??
    mcpState.value.requests[0],
);
let auditTimer: ReturnType<typeof setInterval> | undefined;
let disposed = false;

const loadAudit = async () => {
  if (view.value !== 'activity') return;
  audit.value = await invoke<McpAudit[]>('get_mcp_audit').catch(() => audit.value);
};

onMounted(async () => {
  if (!isTauri()) return;
  try {
    await Promise.all([refreshMcp(), refreshAccount(), hostStore.fetchConnections(), loadAudit()]);
    loaded.value = true;
  } catch {
    error.value = 'mcp.loadFailed';
  }
  if (!disposed) auditTimer = setInterval(() => void loadAudit(), 1500);
});
onUnmounted(() => {
  disposed = true;
  clearInterval(auditTimer);
});
watch(view, () => {
  if (isTauri()) void loadAudit();
});

const setView = (next: 'activity' | 'access') =>
  router.replace({ name: 'Agents', query: next === 'access' ? { view: next } : {} });

const checked = (event: Event) => (event.currentTarget as HTMLInputElement).checked;

const perform = async (failure: string, action: () => Promise<void>) => {
  if (busy.value) return;
  busy.value = true;
  error.value = '';
  try {
    await action();
  } catch {
    error.value = failure;
  } finally {
    busy.value = false;
  }
};

const save = (access: McpAccess) =>
  perform('mcp.saveFailed', async () => {
    applyMcpState(await invoke<McpStatus>('save_mcp_access', { access }));
  });

const updateEnabled = (event: Event) => save({ ...mcpState.value.access, enabled: checked(event) });
const updateGrant = (id: string, field: keyof Grant, event: Event) => {
  const access = mcpState.value.access;
  const previous = access.hosts[id] ?? { openSession: false, readOutput: false, runCommand: false };
  return save({
    ...access,
    hosts: { ...access.hosts, [id]: { ...previous, [field]: checked(event) } },
  });
};
const share = (tab: SshSession, event: Event) => {
  const shared = checked(event);
  return perform('mcp.saveFailed', async () => {
    applyMcpState(
      await invoke<McpStatus>('share_mcp_terminal', {
        connectionId: tab.connection.id,
        sessionId: tab.id,
        shared,
      }),
    );
  });
};

const resolve = (request: McpRequest, allowed: boolean) =>
  perform('mcp.reviewFailed', async () => {
    if (!allowed) {
      await invoke('resolve_mcp_request', { id: request.id, approvedSessionId: null });
      return;
    }
    if (request.name !== 'anyterm__open_session') {
      if (!request.sessionId) throw new Error();
      await invoke('resolve_mcp_request', { id: request.id, approvedSessionId: request.sessionId });
      return;
    }
    await hostStore.fetchConnections();
    const host = hosts.value.find(host => host.id === request.connectionId);
    const existing = sessionStore.sshSessions.find(
      tab => tab.connection.id === request.connectionId && tab.status === 'connected',
    );
    if (!host || (!existing && sessionStore.sessions.length >= MAX_TERMINAL_SESSIONS))
      throw new Error();
    const sessionId = existing?.id ?? ulid();
    await invoke('resolve_mcp_request', { id: request.id, approvedSessionId: sessionId });
    if (existing) sessionStore.activate(existing.id);
    else sessionStore.open(host, true, sessionId);
    await router.push({ name: 'Terminal', query: { session: sessionId } });
  });
</script>

<style scoped>
.agents-page {
  display: flex;
  min-height: 100%;
  flex-direction: column;
}
.agents-columns {
  display: grid;
  grid-template-columns: minmax(195px, 0.8fr) minmax(0, 1.45fr);
  flex: 1;
}
.agent-pane {
  min-width: 0;
  padding: 20px var(--page-gutter);
}
.agent-pane p {
  margin-block: 9px 12px;
}
.agent-detail {
  border-inline-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
}
.client-access {
  width: 100%;
  max-width: 660px;
}
.client-access h3,
.audit-title {
  margin-block: 20px 8px;
}
.access-toggle {
  display: flex;
  align-items: baseline;
  gap: 8px;
  padding-block: 4px;
  overflow-wrap: anywhere;
}
.access-toggle input:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 2px;
}
.host-grants {
  padding: 8px 0;
  border-block-end: 1px solid hsl(var(--border));
}
.host-grants legend {
  font-weight: 600;
  overflow-wrap: anywhere;
}
.tab-share small,
.audit-list small,
.request-button small {
  display: block;
  color: hsl(var(--muted-foreground));
}
.review-details {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 6px 12px;
  margin-block: 12px;
  overflow-wrap: anywhere;
}
.review-details dt {
  color: hsl(var(--muted-foreground));
}
.review-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.review-command {
  padding: 10px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}
.request-list,
.audit-list {
  padding: 0;
  list-style: none;
}
.request-button {
  display: grid;
  justify-items: start;
  width: 100%;
  height: auto;
  padding-block: 6px;
  text-align: start;
  white-space: normal;
  overflow-wrap: anywhere;
}
.request-button:hover {
  background: var(--list-hover-bg);
}
.request-button[aria-pressed='true'] {
  background: var(--list-active-bg);
  color: hsl(var(--foreground));
  font-weight: 600;
}
.audit-list li {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 6px;
  padding-block: 8px;
  border-block-end: 1px solid hsl(var(--border));
  overflow-wrap: anywhere;
}
@media (max-width: 580px) {
  .agents-columns {
    grid-template-columns: minmax(0, 1fr);
  }
  .agent-detail {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
