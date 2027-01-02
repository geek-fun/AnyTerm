<template>
  <section class="agents-page">
    <Teleport v-if="isPageActive" to="#app-main-bar-actions" defer>
      <DropdownMenu v-if="compact">
        <DropdownMenuTrigger as-child>
          <Button
            type="button"
            size="icon-sm"
            variant="ghost"
            class="h-7 w-7"
            :aria-label="$t('agents.views')"
            ><Ellipsis :size="16"
          /></Button>
        </DropdownMenuTrigger>
        <DropdownMenuContent align="end">
          <DropdownMenuItem v-for="item in viewOptions" :key="item.id" @select="setView(item.id)">
            {{ item.label }} <Check v-if="item.id === view" class="ms-auto" :size="14" />
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
      <SegmentedControl
        v-else
        :model-value="view"
        :options="viewOptions"
        :aria-label="$t('agents.views')"
        @update:model-value="setView"
      />
    </Teleport>
    <div
      v-if="error && (view === 'access' || view === 'activity')"
      class="page-notice"
      role="alert"
    >
      {{ $t(error) }}
      <Button
        v-if="error === 'mcp.loadFailed'"
        size="sm"
        variant="outline"
        type="button"
        @click="loadClients"
        >{{ $t('common.retry') }}</Button
      >
    </div>

    <div v-if="view === 'activity'" class="agents-columns" :class="{ 'has-requests': hasRequests }">
      <section class="agent-pane">
        <template v-if="hasRequests">
          <h2 id="requests-title">{{ $t('agents.requests') }}</h2>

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
        </template>
        <AgentActivity v-if="isPageActive" @review="openRequest" />
      </section>
      <section v-if="hasRequests" class="agent-pane agent-detail" aria-labelledby="review-title">
        <h2 id="review-title" ref="reviewHeading" tabindex="-1">{{ $t('agents.review') }}</h2>
        <div v-if="active" :key="active.id" :data-request="active.id" class="grid gap-3">
          <dl class="review-details">
            <dt>{{ $t('mcp.client') }}</dt>
            <dd>{{ active.client || $t('mcp.localClient') }}</dd>
            <dt>{{ $t('mcp.target') }}</dt>
            <dd>{{ active.hostLabel }}</dd>
            <template v-if="active.target">
              <dt>{{ $t('tasks.route') }}</dt>
              <dd>{{ targetRoute(active.target) || $t('tasks.direct') }}</dd>
              <dt>{{ $t('tasks.request') }}</dt>
              <dd class="font-mono">{{ active.id.slice(0, 8) }}</dd>
            </template>
            <template v-if="active.expiresAt">
              <dt>{{ $t('tasks.until') }}</dt>
              <dd>{{ new Date(active.expiresAt).toLocaleTimeString() }}</dd>
            </template>
            <dt>{{ $t('mcp.operation') }}</dt>
            <dd>
              {{ $t(mcpOperationKey(active.name)) }}
              <strong v-if="active.background">{{ $t('continuity.background') }}</strong>
            </dd>
          </dl>
          <FileWritePreview v-if="active.fileWrite" v-bind="active.fileWrite" />
          <pre v-else-if="active.command" class="review-command">{{ active.command }}</pre>
          <p v-if="active.command" class="text-xs text-muted-foreground">{{ $t('tasks.shell') }}</p>
          <p v-if="active.name === 'anyterm__host_resources'">{{ $t('tasks.diagnostic') }}</p>
          <p v-else-if="!active.fileWrite && !active.command">
            {{ $t('mcp.openReview') }}
          </p>
          <div class="review-actions">
            <Button
              type="button"
              variant="outline"
              :disabled="busy"
              @click="resolve(active, false)"
            >
              {{ $t('mcp.deny') }}
            </Button>
            <Button
              v-if="active.name === 'anyterm__host_resources'"
              variant="outline"
              type="button"
              :disabled="busy"
              @click="resolve(active, true, true)"
              >{{ $t('tasks.five') }}</Button
            >
            <Button type="button" :disabled="busy" @click="resolve(active, true)">
              {{ $t(busy ? 'mcp.saving' : 'mcp.approveOnce') }}
            </Button>
          </div>
        </div>
        <p v-else-if="selected" role="status">{{ $t('tasks.phase.expired') }}</p>
        <p v-else>{{ $t('agents.reviewDescription') }}</p>
      </section>
    </div>

    <section v-else-if="view === 'audit'" class="agent-pane" aria-labelledby="audit-title">
      <div class="audit-header">
        <h2 id="audit-title" class="audit-title">{{ $t('agents.unifiedAuditTitle') }}</h2>
        <div class="audit-export-actions">
          <Button
            v-for="format in auditFormats"
            :key="format"
            type="button"
            size="sm"
            variant="outline"
            :disabled="!filteredAuditRows.length || !!exporting || auditFailed || loadingAudit"
            :pending="exporting === format"
            @click="exportAudit(format)"
          >
            {{ $t(format === 'csv' ? 'agents.exportCsv' : 'agents.exportJson') }}
          </Button>
        </div>
      </div>

      <div class="audit-filters" role="group" :aria-label="$t('agents.auditFilters')">
        <div
          v-if="supportsMcp"
          class="actor-filter-pills"
          role="group"
          :aria-label="$t('agents.filterByActor')"
        >
          <button
            v-for="option in actorFilterOptions"
            :key="option.id"
            type="button"
            class="actor-filter-pill ui-pressable"
            :aria-pressed="actorFilter === option.id"
            @click="actorFilter = option.id as 'all' | 'assistant' | 'mcp'"
          >
            {{ option.label }}
          </button>
        </div>
        <select
          v-model="riskFilter"
          class="audit-select ui-field"
          :aria-label="$t('agents.filterByRisk')"
        >
          <option value="">{{ $t('agents.allRisks') }}</option>
          <option value="safe">{{ $t('assistant.riskSafeShort') }}</option>
          <option value="elevated">{{ $t('assistant.riskElevatedShort') }}</option>
          <option value="destructive">{{ $t('assistant.riskDestructiveShort') }}</option>
        </select>
      </div>

      <div v-if="auditFailed" class="flex flex-wrap gap-2 items-center" role="alert">
        <span>{{ $t('agents.auditLoadFailed') }}</span>
        <Button
          type="button"
          variant="outline"
          size="sm"
          :disabled="loadingAudit"
          @click="loadAudit()"
          >{{ $t('common.retry') }}</Button
        >
      </div>
      <p v-else-if="loadingAudit" class="subtle" role="status">{{ $t('common.loading') }}</p>
      <p v-else-if="!filteredAuditRows.length" class="subtle" role="status">
        {{ $t(actorFilter !== 'all' || riskFilter ? 'agents.noMatchingAudit' : 'mcp.noAudit') }}
      </p>
      <p v-else class="text-xs text-muted-foreground">
        {{ $t('agents.auditScope', { count: filteredAuditRows.length }) }}
      </p>
      <p
        v-if="exportNotice"
        :role="exportNotice === 'agents.auditExportFailed' ? 'alert' : 'status'"
        class="page-notice"
      >
        {{ $t(exportNotice) }}
      </p>
      <ul class="audit-list">
        <li v-for="row in filteredAuditRows.slice(0, visibleAuditCount)" :key="row.key">
          <div class="audit-row-main">
            <div class="audit-row-top">
              <Badge :variant="row.actorKind === 'assistant' ? 'secondary' : 'outline'">
                {{
                  $t(row.actorKind === 'assistant' ? 'agents.actorAssistant' : 'agents.actorMcp')
                }}
              </Badge>
              <span class="audit-op">{{ $t(mcpOperationKey(row.toolName)) }}</span>
              <Badge v-if="row.riskLevel" :variant="riskBadgeVariant(row.riskLevel)">
                {{ $t(riskLabelKey(row.riskLevel)) }}
              </Badge>
            </div>
            <code v-if="row.commandPreview" class="audit-command">{{ row.commandPreview }}</code>
            <small>
              {{ row.actorName }}
              <template v-if="row.targetLabel"> · {{ row.targetLabel }}</template>
            </small>
          </div>
          <div class="audit-row-meta">
            <small v-if="row.decisionLabel">{{ row.decisionLabel }}</small>
            <span class="audit-outcome">{{ row.outcomeLabel }}</span>
            <small v-if="row.durationMs">{{ row.durationMs }}ms</small>
            <small>{{ new Date(row.timestampMs).toLocaleString() }}</small>
          </div>
        </li>
      </ul>
      <Button
        v-if="visibleAuditCount < filteredAuditRows.length"
        variant="outline"
        type="button"
        size="sm"
        @click="visibleAuditCount += 100"
        >{{ $t('agents.moreAudit') }}</Button
      >
    </section>

    <section
      v-else-if="view === 'access'"
      class="agent-pane client-access"
      aria-labelledby="client-title"
    >
      <div class="section-heading">
        <h2 id="client-title">{{ $t('agents.localClients') }}</h2>
        <span class="status" :data-tone="mcpState.port ? 'success' : undefined">
          {{ $t(mcpState.port ? 'mcp.listening' : 'mcp.off') }}
        </span>
      </div>
      <p>{{ $t('agents.accessDescription') }}</p>
      <label class="access-toggle">
        <input
          type="checkbox"
          :checked="mcpState.access.enabled"
          :disabled="!loaded || busy"
          @change="updateEnabled"
        />
        {{ $t('mcp.enable') }}
      </label>
      <template v-if="mcpState.access.enabled">
        <template v-if="isOhos">
          <code v-if="mcpState.port" class="select-text"
            >http://127.0.0.1:{{ mcpState.port }}/mcp</code
          >
          <p class="subtle">{{ $t('mcp.httpHint') }}</p>
          <Button size="sm" variant="outline" :disabled="busy || !mcpState.port" @click="copyToken">
            {{ $t('mcp.copyToken') }}
          </Button>
          <p v-if="copied" role="status">{{ $t('mcp.tokenCopied') }}</p>
        </template>
        <p v-else class="subtle">{{ $t('mcp.clientSetup') }} <code>AnyTerm mcp-serve</code></p>
        <h3>{{ $t('mcp.hostAccess') }}</h3>
        <p class="subtle">{{ $t('agents.unifiedHostPolicyHint') }}</p>
        <p v-if="!hosts.length" class="subtle">{{ $t('mcp.noHosts') }}</p>
        <fieldset v-for="host in hosts" :key="host.id" class="host-grants">
          <legend class="host-grant-legend">
            <span>{{ host.name }}</span>
            <small
              v-if="host.environment || host.host"
              class="ms-1.5 text-muted-foreground font-normal"
            >
              {{
                [
                  host.environment,
                  host.username
                    ? `${host.username}@${host.host}:${host.port}`
                    : `${host.host}:${host.port}`,
                ]
                  .filter(Boolean)
                  .join(' · ')
              }}
            </small>
            <Badge variant="outline" class="ms-2 text-[11px]">
              {{ $t(hostPolicyLabelKey(host)) }}
            </Badge>
          </legend>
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
          <span>
            {{ tab.connection.name }}
            <small v-if="tab.effectiveEndpoint"> · {{ tab.effectiveEndpoint }}</small>
            <small v-if="tab.routeSummary"> · {{ tab.routeSummary }}</small>
            <small> · {{ tab.id }}</small>
          </span>
        </label>
      </template>
    </section>
  </section>
</template>

<script setup lang="ts">
import { isOhos, supportsMcp } from '@/composables/usePlatform';

import { agentView } from '@/composables/useAssistantWorkspace';
import AgentActivity from '@/components/assistant/AgentActivity.vue';
import { matchesSshTarget, savedSshTarget } from '@/common/hosts';
import { useSecretStore } from '@/store';
import { targetRoute } from '@/common/agentTasks';
import FileWritePreview from '@/components/assistant/FileWritePreview.vue';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Ellipsis, Check } from 'lucide-vue-next';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { SegmentedControl } from '@/components/ui/segmented-control';
import { useMediaQuery } from '@vueuse/core';
import { useRouteActive } from '@/composables';
import {
  assistantConfig,
  exportAiAuditLog,
  listAiAuditLog,
  type AiAccessLevel,
  type AuditLogEntry,
} from '@/common/assistant';
import {
  applyMcpState,
  setTerminalSharing,
  mcpToolGrants,
  mcpOperationKey,
  mcpState,
  refreshMcp,
  type Grant,
  type McpAccess,
  type McpAudit,
  type McpRequest,
  type McpStatus,
} from '@/common/mcp';
import { useConnectionStore, useSessionStore, type Connection, type SshSession } from '@/store';
import { useLang } from '@/lang';

type UnifiedAuditDisplayRow = {
  entry: AuditLogEntry;
  key: string;
  timestampMs: number;
  actorKind: 'assistant' | 'mcp';
  actorName: string;
  targetLabel: string;
  toolName: string;
  commandPreview: string;
  riskLevel: string;
  decisionLabel: string;
  outcomeLabel: string;
  durationMs?: number | null;
};

const route = useRoute();
const router = useRouter();
const isPageActive = useRouteActive();
const compact = useMediaQuery('(max-width: 1023px)');
const { t, te } = useLang();
const hostStore = useConnectionStore();
const sessionStore = useSessionStore();
const view = computed(() => agentView(route.query));
const hasRequests = computed(() => supportsMcp && !!mcpState.value.requests.length);
const viewOptions = computed(() => [
  { id: 'chat', label: t('agents.chat') },
  {
    id: 'activity',
    label:
      t('agents.activity') + (hasRequests.value ? ' (' + mcpState.value.requests.length + ')' : ''),
  },
  { id: 'audit', label: t('agents.audit') },
  ...(supportsMcp ? [{ id: 'access', label: t('agents.access') }] : []),
]);
const grants = [
  { id: 'openSession', label: 'mcp.openSession' },
  { id: 'readOutput', label: 'mcp.readOutput' },
  { id: 'runCommand', label: 'mcp.runCommand' },
  ...mcpToolGrants,
] as const;
const hosts = computed(() =>
  hostStore.connections.filter((host): host is Connection & { id: string } => Boolean(host.id)),
);
const shareable = computed(() =>
  sessionStore.sshSessions.filter(tab => {
    const grant = mcpState.value.access.hosts[tab.connection.id ?? ''];
    return (
      tab.status === 'connected' &&
      (grant?.readOutput ||
        grant?.sftpList ||
        grant?.sftpRead ||
        grant?.sftpWrite ||
        grant?.hostResources)
    );
  }),
);

const busy = ref(false);
const loaded = ref(false);
const error = ref('');
const exportNotice = ref('');
const auditFormats = ['json', 'csv'] as const;
const exporting = ref<'json' | 'csv'>();
const loadingAudit = ref(false);
const auditFailed = ref(false);
const visibleAuditCount = ref(100);
const legacyAudit = ref<McpAudit[]>([]);
const unifiedAudit = ref<AuditLogEntry[]>([]);
const actorFilter = ref<'all' | 'assistant' | 'mcp'>('all');
const riskFilter = ref('');
const selected = ref('');
const reviewHeading = ref<HTMLElement>();
const openRequest = async (id: string) => {
  selected.value = id;
  await nextTick();
  reviewHeading.value?.focus();
};
watch(
  () => route.query.request,
  id => {
    if (typeof id === 'string') void openRequest(id);
  },
  { immediate: true },
);

const actorFilterOptions = computed(() => [
  { id: 'all', label: t('agents.filterAll') },
  { id: 'assistant', label: t('agents.actorAssistant') },
  { id: 'mcp', label: t('agents.actorMcp') },
]);

const active = computed(() =>
  selected.value
    ? mcpState.value.requests.find(request => request.id === selected.value)
    : mcpState.value.requests[0],
);

const riskBadgeVariant = (risk: string) => {
  const lower = risk.toLowerCase();
  if (lower === 'destructive') return 'destructive';
  if (lower === 'elevated') return 'warning';
  return lower === 'safe' ? 'success' : 'outline';
};

const riskLabelKey = (risk: string) => {
  const lower = risk.toLowerCase();
  if (lower === 'destructive') return 'assistant.riskDestructiveShort';
  if (lower === 'elevated') return 'assistant.riskElevatedShort';
  return lower === 'safe' ? 'assistant.riskSafeShort' : 'assistant.riskUnknown';
};

const hostPolicyLabelKey = (host: Connection) => {
  let level: AiAccessLevel = assistantConfig.value.permissionDefaults.accessLevel ?? 'read_modify';
  if (host.aiPermissions) {
    try {
      const parsed = JSON.parse(host.aiPermissions) as { accessLevel?: AiAccessLevel };
      if (parsed.accessLevel) level = parsed.accessLevel;
    } catch {
      // Fall back to global default.
    }
  }
  const map: Record<AiAccessLevel, string> = {
    no_access: 'assistant.accessNoAccess',
    read_only: 'assistant.accessReadOnly',
    read_modify: 'assistant.accessReadModify',
    full_access: 'assistant.accessFullAccess',
    custom: 'assistant.accessCustom',
  };
  return map[level] ?? 'assistant.accessReadModify';
};

const decisionLabel = (decision: string) => {
  const key = `mcp.reviewDecision.${decision}`;
  if (te(key)) return t(key);
  if (decision === 'auto_approved') return t('agents.decisionAutoApproved');
  if (decision === 'allow_once' || decision === 'allow_always')
    return t('mcp.reviewDecision.approved');
  if (decision === 'cancel') return t('mcp.reviewDecision.canceled');
  if (decision === 'insert_instead') return t('assistant.insertInstead');
  if (decision === 'deny' || decision === 'deny_always') return t('mcp.reviewDecision.denied');
  return '';
};

const displayRows = computed<UnifiedAuditDisplayRow[]>(() => {
  const fromUnified: UnifiedAuditDisplayRow[] = unifiedAudit.value.map(entry => ({
    entry,
    key: `u-${entry.id}`,
    timestampMs: entry.timestampMs,
    actorKind: entry.actorKind === 'assistant' ? 'assistant' : 'mcp',
    actorName: entry.actorName || t('mcp.localClient'),
    targetLabel: entry.targetLabel || entry.targetId || '',
    toolName: entry.toolName,
    commandPreview:
      entry.commandOrSummary && entry.commandOrSummary !== entry.toolName
        ? entry.commandOrSummary
        : '',
    riskLevel: entry.riskLevel || 'unknown',
    decisionLabel: decisionLabel(entry.decision),
    outcomeLabel:
      [
        'denied',
        'deny',
        'deny_always',
        'failed',
        'cancel',
        'canceled',
        'insert_instead',
        'timed_out',
      ].includes(entry.decision) ||
      entry.error ||
      (entry.exitStatus != null && entry.exitStatus !== 0)
        ? t('mcp.notCompleted')
        : t('mcp.completed'),
    durationMs: entry.durationMs,
  }));

  // Include legacy MCP audit entries (e.g. historical rows or minimal test fixtures) when unified list has no MCP rows.
  const hasUnifiedMcp = fromUnified.some(row => row.actorKind === 'mcp');
  const fromLegacy: UnifiedAuditDisplayRow[] = hasUnifiedMcp
    ? []
    : legacyAudit.value.map((row, idx) => ({
        entry: {
          id: `legacy-${row.time}-${idx}`,
          timestampMs: row.time,
          actorKind: 'mcp',
          actorName: row.client,
          targetId: row.connectionId,
          toolName: row.operation,
          commandOrSummary: row.operation,
          riskLevel: 'unknown',
          decision: row.decision,
          error: row.status === 200 ? null : row.status === 0 ? 'pending' : String(row.status),
        },
        key: `l-${row.time}-${idx}`,
        timestampMs: row.time,
        actorKind: 'mcp',
        actorName: row.client || t('mcp.localClient'),
        targetLabel: row.connectionId ?? '',
        toolName: row.operation,
        commandPreview: '',
        riskLevel: '',
        decisionLabel:
          row.decision !== 'not_required' && row.decision !== 'unrecorded'
            ? t(`mcp.reviewDecision.${row.decision}`)
            : '',
        outcomeLabel: t(
          row.status === 200
            ? 'mcp.completed'
            : row.status === 0
              ? 'mcp.processing'
              : 'mcp.notCompleted',
        ),
      }));

  return [...fromUnified, ...fromLegacy]
    .sort((a, b) => b.timestampMs - a.timestampMs)
    .slice(0, 2000);
});

const filteredAuditRows = computed(() =>
  displayRows.value.filter(row => {
    if (actorFilter.value !== 'all' && row.actorKind !== actorFilter.value) return false;
    if (riskFilter.value && row.riskLevel.toLowerCase() !== riskFilter.value) return false;
    return true;
  }),
);

let auditGeneration = 0;
let pendingAudit = false;
const loadAudit = async (background = false) => {
  if (view.value !== 'audit' || !isPageActive.value || !isTauri() || pendingAudit) return;
  const generation = auditGeneration;
  pendingAudit = true;
  loadingAudit.value = !background;
  try {
    const rows = await listAiAuditLog({
      limit: 2000,
      actorKind: actorFilter.value === 'all' ? null : actorFilter.value,
      riskLevel: riskFilter.value || null,
    });
    const legacy =
      supportsMcp &&
      !riskFilter.value &&
      actorFilter.value !== 'assistant' &&
      !rows.some(row => row.actorKind === 'mcp')
        ? await invoke<McpAudit[]>('get_mcp_audit')
        : [];
    if (generation !== auditGeneration) return;
    unifiedAudit.value = rows;
    legacyAudit.value = legacy;
    auditFailed.value = false;
  } catch {
    if (generation === auditGeneration) auditFailed.value = true;
  } finally {
    if (generation === auditGeneration) {
      pendingAudit = false;
      loadingAudit.value = false;
    }
  }
};

const exportAudit = async (format: 'json' | 'csv') => {
  if (exporting.value || !filteredAuditRows.value.length || auditFailed.value || loadingAudit.value)
    return;
  exporting.value = format;
  exportNotice.value = '';
  const generation = auditGeneration;
  try {
    const saved = await exportAiAuditLog(
      format,
      filteredAuditRows.value.map(row => row.entry),
    );
    if (saved && generation === auditGeneration) exportNotice.value = 'agents.auditSaved';
  } catch {
    if (generation === auditGeneration) exportNotice.value = 'agents.auditExportFailed';
  } finally {
    exporting.value = undefined;
  }
};

const loadClients = async () => {
  if (!isTauri() || !supportsMcp) return;
  error.value = '';
  try {
    await Promise.all([refreshMcp(), hostStore.fetchConnections()]);
    loaded.value = true;
  } catch {
    error.value = 'mcp.loadFailed';
  }
};
onMounted(loadClients);
watch(view, () => {
  if (error.value !== 'mcp.loadFailed') error.value = '';
});
watch(
  [view, isPageActive, actorFilter, riskFilter],
  (_, __, onCleanup) => {
    exportNotice.value = '';
    visibleAuditCount.value = 100;
    auditFailed.value = false;
    unifiedAudit.value = [];
    legacyAudit.value = [];
    if (!isPageActive.value || view.value !== 'audit') return;
    void loadAudit();
    const timer = setInterval(() => {
      if (!exporting.value && !auditFailed.value) void loadAudit(true);
    }, 5000);
    onCleanup(() => {
      clearInterval(timer);
      ++auditGeneration;
      pendingAudit = false;
      loadingAudit.value = false;
    });
  },
  { immediate: true },
);

const setView = (next: string) =>
  router.replace({ name: 'Agents', query: next === 'chat' ? {} : { view: next } });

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
    await hostStore.fetchConnections();
  });

const copied = ref(false);
watch(
  () => mcpState.value.port,
  () => (copied.value = false),
);
const copyToken = () =>
  perform('assistant.copyFailed', async () => {
    copied.value = false;
    await invoke('copy_mcp_token');
    copied.value = true;
  });

const updateEnabled = async (event: Event) => {
  const input = event.currentTarget as HTMLInputElement;
  await save({ ...mcpState.value.access, enabled: checked(event) });
  input.checked = mcpState.value.access.enabled;
};
const updateGrant = async (id: string, field: keyof Grant, event: Event) => {
  const access = mcpState.value.access;
  const input = event.currentTarget as HTMLInputElement;
  const previous = access.hosts[id] ?? { openSession: false, readOutput: false, runCommand: false };
  await save({
    ...access,
    hosts: { ...access.hosts, [id]: { ...previous, [field]: checked(event) } },
  });
  input.checked = !!mcpState.value.access.hosts[id]?.[field];
};
const share = async (tab: SshSession, event: Event) => {
  const input = event.currentTarget as HTMLInputElement;
  const shared = checked(event);
  await perform('mcp.saveFailed', async () => {
    if (!tab.connection.id) throw new Error('SSH_HOST_NOT_FOUND');
    await setTerminalSharing(tab.connection.id, tab.id, shared);
  });
  input.checked = mcpState.value.shared.includes(tab.id);
};

const resolve = (request: McpRequest, allowed: boolean, allowDiagnostics = false) =>
  perform('mcp.reviewFailed', async () => {
    if (!allowed) {
      await invoke('resolve_mcp_request', { id: request.id, approvedSessionId: null });
      if (selected.value === request.id) selected.value = '';
      reviewHeading.value?.focus();
      await loadAudit();
      return;
    }
    if (request.name !== 'anyterm__open_session') {
      if (!request.sessionId) throw new Error();
      await invoke('resolve_mcp_request', {
        id: request.id,
        approvedSessionId: request.sessionId,
        ...(allowDiagnostics ? { allowDiagnostics: true } : {}),
      });
      if (selected.value === request.id) selected.value = '';
      reviewHeading.value?.focus();
      await loadAudit();
      return;
    }
    await hostStore.fetchConnections();
    const host = hosts.value.find(host => host.id === request.connectionId);
    const current = () => {
      const row = hostStore.findConnectionById(request.connectionId);
      if (!row) return undefined;
      const target = savedSshTarget(
        row.host,
        row.connection,
        hostStore.hostRecords,
        useSecretStore().secrets,
      );
      if (
        request.target &&
        (request.target.hostId !== target.hostId ||
          JSON.stringify(request.target.revisions) !== JSON.stringify(target.revisions))
      )
        return undefined;
      return target;
    };
    const reviewed = current();
    if (!reviewed) throw new Error();
    const existing = sessionStore.sshSessions.find(
      tab => tab.status === 'connected' && matchesSshTarget(tab, reviewed),
    );
    if (!host || (!existing && !sessionStore.canOpenTerminal)) throw new Error();
    const sessionId = existing?.id ?? ulid();
    await invoke('resolve_mcp_request', { id: request.id, approvedSessionId: sessionId });
    if (selected.value === request.id) selected.value = '';
    if (!current()) throw new Error();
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
.agents-columns.has-requests {
  display: grid;
  grid-template-columns: minmax(260px, 1.1fr) minmax(0, 1.15fr);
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
.client-access h3 {
  margin-block: 20px 8px;
}
.audit-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin-block: 20px 8px;
}
.audit-title {
  margin: 0;
}
.audit-export-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}
.audit-filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
  margin-bottom: 10px;
}
.actor-filter-pills {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--surface));
  padding: 2px;
}
.actor-filter-pill {
  height: 24px;
  border: 0;
  border-radius: 5px;
  background: transparent;
  padding: 0 8px;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
  cursor: pointer;
}
.actor-filter-pill:hover {
  color: hsl(var(--foreground));
}
.actor-filter-pill[aria-pressed='true'] {
  background: var(--tabs-pill-bg, hsl(var(--card)));
  color: hsl(var(--foreground));
  font-weight: 500;
}
.actor-filter-pill:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}
.audit-select {
  height: 28px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
  padding: 0 8px;
  font-size: 12px;
  color: hsl(var(--foreground));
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
.host-grant-legend {
  display: flex;
  align-items: center;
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
  gap: 6px 10px;
  padding-block: 8px;
  border-block-end: 1px solid hsl(var(--border));
  overflow-wrap: anywhere;
}
.audit-row-main {
  display: grid;
  gap: 3px;
  min-width: 0;
  flex: 1 1 200px;
}
.audit-row-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}
.audit-op {
  font-weight: 500;
  font-size: 13px;
}
.audit-command {
  display: inline-block;
  max-width: 100%;
  border-radius: 4px;
  background: hsl(var(--surface));
  padding: 1px 5px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  overflow-wrap: anywhere;
}
.audit-row-meta {
  display: grid;
  justify-items: end;
  align-content: start;
  gap: 2px;
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}
.audit-outcome {
  font-weight: 500;
}
@media (max-width: 680px) {
  .agents-columns.has-requests {
    grid-template-columns: minmax(0, 1fr);
  }
  .agent-detail {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
