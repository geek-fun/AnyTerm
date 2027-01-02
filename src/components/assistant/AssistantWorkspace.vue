<script setup lang="ts">
import {
  ChevronDown,
  History,
  SquarePen,
  SquareTerminal,
  Expand,
  Sparkles,
  X,
} from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import WindowControls from '@/components/layout/WindowControls.vue';
import { useShellRightPane } from '@/composables/useShellRightPane';
import { useAssistantWorkspace } from '@/composables/useAssistantWorkspace';
import { useConnectionStore, useSessionStore, useSecretStore } from '@/store';
import type { TerminalSession } from '@/store/sessionStore';
import {
  assistantProvider,
  assistantProvidersLoaded as loaded,
  loadAssistantProvider,
  listAssistantSessions,
  archiveAssistantSession,
  deleteAssistantSession,
  pinAssistantSession,
  renameAssistantSession,
  exportAssistantSessionMarkdown,
  type AssistantSessionSummary,
  assistantHistoryRevision,
} from '@/common/assistant';
import SessionHistory from './SessionHistory.vue';
import { Popover, PopoverTrigger, PopoverContent } from '@/components/ui/popover';
import { useLang } from '@/lang';
import { useMediaQuery } from '@vueuse/core';
import { copyText } from '@/common/clipboard';
import { toast } from 'vue-sonner';
import { buildTargetSummary, type ConnectionRecord, type HostRecord } from '@/common/hosts';
import { openSessionsForConnection } from '@/common/sessionLauncher';
import { localShellName } from '@/common/localShells';
import TerminalAssistant from '@/views/ssh/components/terminal-assistant.vue';

const emit = defineEmits<{
  connect: [host: HostRecord, connection: ConnectionRecord, newSession: boolean];
}>();
const router = useRouter();
const route = useRoute();
const sessions = useSessionStore();
const hosts = useConnectionStore();
const secrets = useSecretStore();
const rightPane = useShellRightPane();
const {
  workspace,
  targetId,
  fullPage,
  dockOpen,
  visible,
  overlay,
  locked,
  insertHandler,
  closeDock,
  showAssistant,
  dockWidth,
  DOCK_MIN_WIDTH,
  DOCK_MAX_WIDTH,
  startDockResize,
  resetDockWidth,
  handleDockResizeKeydown,
} = useAssistantWorkspace();
const docked = computed(() => dockOpen.value && !overlay.value);
const loadFailed = ref(false);
const { t } = useLang();
type ChatPanel = InstanceType<typeof TerminalAssistant>;
const panels = shallowReactive(new Map<string, ChatPanel>());
const registerPanel = (id: string, panel: unknown) => {
  if (panel) panels.set(id, panel as ChatPanel);
  else panels.delete(id);
};
const active = computed(() => panels.get(targetId.value));
const wide = useMediaQuery('(min-width: 900px)');
const inlineHistory = computed(() => fullPage.value && wide.value);
const historyOpen = ref(false);
const includeArchived = ref(false);
const summaries = ref<AssistantSessionSummary[]>([]);
const preview = ref<{
  kind: 'history';
  id: string;
  threadId: string;
  scopeId: string;
  status: 'disconnected';
}>();
const conversations = computed(() => [
  workspace,
  ...sessions.terminalSessions,
  ...(preview.value ? [preview.value] : []),
]);
const scopeName = (scope?: string | null) => {
  if (!scope || scope === 'anyterm:workspace') return '';
  if (scope === 'local') return t('localTerminal.title');
  return (
    hosts.connections.find(host => host.id === scope)?.name || t('assistant.previousConnection')
  );
};
let generation = 0;
const refreshHistory = async () => {
  const current = ++generation;
  try {
    const result = await listAssistantSessions(null, includeArchived.value);
    if (current === generation && Array.isArray(result))
      summaries.value = result.filter(
        s => s.scopeId && (s.messageCount > 0 || s.titleCustomized || s.pinnedAt),
      );
  } catch {
    if (current === generation && visible.value) toast.error(t('assistant.historyError'));
  }
};
watch(assistantHistoryRevision, () => {
  ++generation;
  summaries.value = [];
  for (const panel of panels.values()) panel.forgetThread();
  if (preview.value) targetId.value = workspace.id;
  preview.value = undefined;
});
watch([visible, inlineHistory], () => {
  historyOpen.value = false;
});
watch(includeArchived, refreshHistory);
watch(
  visible,
  show => {
    if (show) void refreshHistory();
  },
  { immediate: true },
);
const scopeFor = (id: string) => summaries.value.find(row => row.id === id)?.scopeId;
const selectThread = async (threadId: string) => {
  const scope = scopeFor(threadId);
  if (!scope) return;
  historyOpen.value = false;
  const candidates = Array.from(panels.values()).filter(
    panel => panel.connectionId === scope && panel.sessionId !== preview.value?.id,
  );
  const match =
    candidates.find(p => p.activeThreadId === threadId) ??
    candidates.find(p => p.sessionId === targetId.value) ??
    (candidates.length === 1 ? candidates[0] : undefined);
  if (assistantProvider.value && match && (!match.busy || match.activeThreadId === threadId)) {
    targetId.value = match.sessionId;
    if (match.activeThreadId !== threadId) await match.selectThread(threadId);
  } else {
    preview.value = {
      kind: 'history',
      scopeId: scope,
      threadId,
      id: 'history-' + threadId,
      status: 'disconnected',
    };
    targetId.value = preview.value.id;
    await nextTick();
    if (active.value?.sessionId === 'history-' + threadId)
      await active.value.selectThread(threadId);
  }
};
const startNew = async () => {
  historyOpen.value = false;
  if (targetId.value === preview.value?.id) targetId.value = workspace.id;
  await nextTick();
  active.value?.startNewThread();
};
const changeHistory = async (id: string, change: (scope: string) => Promise<unknown>) => {
  const scope = scopeFor(id);
  if (!scope) return;
  try {
    await change(scope);
    await refreshHistory();
  } catch {
    toast.error(t('assistant.historyError'));
  }
};
const remove = async (id: string) => {
  if (Array.from(panels.values()).some(panel => panel.activeThreadId === id && panel.busy))
    return toast.error(t('assistant.busyError'));
  await changeHistory(id, async scope => {
    await deleteAssistantSession(id, scope);
    for (const panel of panels.values()) panel.forgetThread(id);
    if (preview.value?.threadId === id) {
      if (targetId.value === preview.value.id) targetId.value = workspace.id;
      preview.value = undefined;
    }
  });
};
const exportThread = async (id: string) => {
  const scope = scopeFor(id);
  if (!scope) return;
  try {
    await copyText(await exportAssistantSessionMarkdown(scope, id));
    toast.success(t('assistant.exportedMarkdown'));
  } catch {
    toast.error(t('assistant.copyFailed'));
  }
};
const historyProps = computed(() => ({
  sessions: summaries.value.map(row => ({ ...row, scopeLabel: scopeName(row.scopeId) })),
  activeThreadId: active.value?.activeThreadId ?? '',
  includeArchived: includeArchived.value,
  onToggleArchived: (value: boolean) => {
    includeArchived.value = value;
  },
  onSelect: selectThread,
  onDelete: remove,
  onExport: exportThread,
  onPin: (id: string, pinned: boolean) =>
    changeHistory(id, scope => pinAssistantSession(id, pinned, scope)),
  onArchive: (id: string, archived: boolean) =>
    changeHistory(id, scope => archiveAssistantSession(id, archived, scope)),
  onRename: (id: string, title: string) =>
    changeHistory(id, scope => renameAssistantSession(id, title, scope)),
}));

const loadProviders = async () => {
  loadFailed.value = false;
  try {
    await loadAssistantProvider();
  } catch {
    loadFailed.value = true;
  }
};
watch(
  [visible, locked],
  ([show, isLocked]) => {
    if (show && !isLocked && !loaded.value) void loadProviders();
  },
  { immediate: true },
);

const targetLabel = (s: TerminalSession) => {
  if (s.kind === 'local') return localShellName(s.shell, t);
  const endpoint =
    s.effectiveEndpoint ||
    [s.username || s.connection.username, s.connection.host].filter(Boolean).join('@');
  return [s.connection.name, endpoint].filter(Boolean).join(' · ');
};
const targetName = (s: TerminalSession) =>
  s.kind === 'local' ? localShellName(s.shell, t) : s.connection.name || s.connection.host;
const choices = computed(() =>
  sessions.terminalSessions.map((session, index, all) => {
    const label = targetName(session);
    const duplicate = all.some(s => s.id !== session.id && targetName(s) === label);
    const prefix = duplicate ? '#' + (index + 1) + ' · ' : '';
    return { session, name: prefix + targetLabel(session), label: prefix + label };
  }),
);
const selectedTarget = computed(() => {
  const current = choices.value.find(item => item.session.id === targetId.value);
  if (current) return current;
  const label =
    targetId.value === preview.value?.id
      ? scopeName(preview.value.scopeId)
      : t('assistant.selectTerminal');
  return { label, name: label };
});
const saved = computed(() =>
  hosts.hostRecords.flatMap(host =>
    host.connections
      .filter(
        c =>
          c.protocol === 'ssh' &&
          !c.repairIssue &&
          !openSessionsForConnection(host, c, {
            allHosts: hosts.hostRecords,
            secrets: secrets.secrets,
          }).some(s => s.status === 'connected'),
      )
      .map(connection => {
        const summary = buildTargetSummary(host, connection, hosts.hostRecords, secrets.secrets);
        const name = [
          host.name,
          summary.label,
          summary.effectiveEndpoint,
          summary.environment,
          summary.routeSummary !== 'Direct' ? summary.routeSummary : '',
        ]
          .filter(Boolean)
          .join(' · ');
        return { host, connection, name };
      }),
  ),
);
const selectTarget = async (event: Event) => {
  const old = targetId.value === preview.value?.id ? preview.value : undefined;
  const el = event.currentTarget as HTMLSelectElement;
  const entry = saved.value.find(row => 'connect:' + row.connection.id === el.value);
  if (entry) {
    el.value = targetId.value;
    const matches = () =>
      openSessionsForConnection(entry.host, entry.connection, {
        allHosts: hosts.hostRecords,
        secrets: secrets.secrets,
      });
    const existing = matches();
    emit(
      'connect',
      entry.host,
      entry.connection,
      existing.length > 0 &&
        existing.every(s => s.status !== 'connecting' && s.status !== 'connected'),
    );
    const session = sessions.activeTerminalSession;
    if (
      session?.kind !== 'ssh' ||
      !matches().some(
        s => s.id === session.id && (s.status === 'connecting' || s.status === 'connected'),
      )
    )
      return;
    showAssistant(session.id);
    await nextTick();
    if (targetId.value !== session.id) return;
  } else {
    targetId.value = el.value;
  }
  if (old && active.value?.connectionId === old.scopeId && !active.value.busy) {
    void active.value.selectThread(old.threadId);
  }
  preview.value = undefined;
};
const insert = async (sessionId: string, command: string) => {
  if (!sessions.terminalSessions.some(s => s.id === sessionId && s.status === 'connected'))
    throw new Error('SSH_SESSION_NOT_FOUND');
  sessions.activate(sessionId);
  if (route.name !== 'Terminal') await router.push({ name: 'Terminal' });
  await nextTick();
  if (!insertHandler.value || sessions.activeId !== sessionId || route.name !== 'Terminal')
    throw new Error('SSH_SESSION_NOT_FOUND');
  await insertHandler.value(sessionId, command);
};
const hide = async () => {
  closeDock();
  await nextTick();
  document.getElementById('terminal-assistant-toggle')?.focus();
};
</script>

<template>
  <Teleport to="#assistant-pane" defer :disabled="!docked">
    <div
      v-show="dockOpen || fullPage"
      id="assistant-workspace"
      class="assistant-workspace"
      :class="{
        'assistant-page': fullPage,
        'terminal-dock': dockOpen,
        'terminal-dock--compact': overlay,
      }"
      @keydown.esc="dockOpen && !$event.defaultPrevented && hide()"
    >
      <div
        v-if="docked"
        class="dock-resize-handle"
        role="separator"
        tabindex="0"
        aria-orientation="vertical"
        :aria-label="$t('assistant.resizeDock')"
        :aria-valuemin="DOCK_MIN_WIDTH"
        :aria-valuemax="DOCK_MAX_WIDTH"
        :aria-valuenow="dockWidth"
        @pointerdown="startDockResize"
        @dblclick="resetDockWidth"
        @keydown="handleDockResizeKeydown"
      />
      <header
        v-if="dockOpen"
        class="terminal-dock-header"
        :class="{ 'native-controls': docked && rightPane?.showWindowControlsInPane.value }"
        data-tauri-drag-region
      >
        <Sparkles :size="15" aria-hidden="true" />
        <span class="flex-1 truncate text-sm font-semibold" data-tauri-drag-region>{{
          $t('assistant.aiAssistant')
        }}</span>
        <div id="assistant-dock-actions" class="flex items-center gap-1" />
        <Button as-child variant="ghost" size="icon-sm" class="h-7 w-7">
          <RouterLink
            :to="{ name: 'Agents' }"
            :title="$t('agents.open')"
            :aria-label="$t('agents.open')"
            ><Expand :size="14"
          /></RouterLink>
        </Button>
        <Button
          type="button"
          size="icon-sm"
          variant="ghost"
          class="h-7 w-7"
          :aria-label="$t('assistant.collapseDock')"
          @click="hide"
          ><X :size="15"
        /></Button>
        <WindowControls v-if="docked && rightPane?.showWindowControlsInPane.value" />
      </header>
      <div class="assistant-content">
        <aside v-if="inlineHistory && !locked" class="assistant-history">
          <SessionHistory v-bind="historyProps" />
        </aside>
        <Teleport
          v-if="visible"
          :to="fullPage ? '#assistant-window-actions' : '#assistant-dock-actions'"
          defer
        >
          <Button
            type="button"
            size="icon-sm"
            variant="ghost"
            class="h-7 w-7"
            :aria-label="$t('assistant.newChat')"
            :title="$t('assistant.newChat')"
            :disabled="active?.busy || !assistantProvider"
            @click="startNew"
            ><SquarePen :size="15"
          /></Button>
          <Popover v-if="!inlineHistory" v-model:open="historyOpen">
            <PopoverTrigger as-child>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                class="h-7 w-7"
                :title="$t('assistant.sessionHistory')"
                :aria-label="$t('assistant.sessionHistory')"
                ><History :size="16"
              /></Button>
            </PopoverTrigger>
            <PopoverContent class="history-popup p-0" align="end">
              <SessionHistory v-bind="historyProps" />
            </PopoverContent>
          </Popover>
        </Teleport>
        <div v-if="visible && locked" class="setup">
          <p>{{ $t('vault.locked') }}</p>
          <Button as-child
            ><RouterLink
              :to="{ name: 'Settings', query: { section: 'vault' } }"
              @click="closeDock"
              >{{ $t('vault.unlock') }}</RouterLink
            ></Button
          >
        </div>
        <div v-else-if="visible && !loaded" class="setup">
          <template v-if="loadFailed">
            <p role="alert">{{ $t('assistant.loadSettingsFailed') }}</p>
            <Button variant="outline" @click="loadProviders">{{ $t('common.retry') }}</Button>
          </template>
          <p v-else role="status">{{ $t('common.loading') }}</p>
        </div>
        <div v-else-if="visible && !assistantProvider && targetId !== preview?.id" class="setup">
          <Sparkles :size="24" aria-hidden="true" />
          <h2 class="text-lg font-semibold">{{ $t('assistant.welcome') }}</h2>
          <p class="text-sm text-muted-foreground">{{ $t('assistant.setupHint') }}</p>
          <Button as-child
            ><RouterLink
              :to="{ name: 'Settings', query: { section: 'assistant', from: 'chat' } }"
              @click="closeDock"
              >{{ $t('assistant.configure') }}</RouterLink
            ></Button
          >
        </div>
        <template v-else-if="assistantProvider || preview">
          <TerminalAssistant
            v-for="session in conversations"
            v-show="visible && session.id === targetId"
            :ref="node => registerPanel(session.id, node)"
            :key="session.id"
            :summaries="summaries"
            :refresh-history="refreshHistory"
            :session="session"
            :visible="visible && session.id === targetId"
            :insert-command="insert"
          >
            <label v-if="visible && session.id === targetId" class="target">
              <SquareTerminal class="shrink-0" :size="15" aria-hidden="true" />
              <span class="truncate">{{ selectedTarget.label }}</span>
              <ChevronDown class="shrink-0" :size="12" aria-hidden="true" />
              <select
                class="ui-field"
                :title="selectedTarget.name"
                :aria-label="$t('assistant.target')"
                :value="targetId"
                @change="selectTarget"
              >
                <option :value="workspace.id">{{ $t('assistant.selectTerminal') }}</option>
                <option v-if="preview" disabled :value="preview.id">
                  {{ scopeName(preview.scopeId) }}
                </option>
                <optgroup v-if="choices.length" :label="$t('assistant.terminals')">
                  <option
                    v-for="item in choices"
                    :key="item.session.id"
                    :value="item.session.id"
                    :disabled="item.session.status !== 'connected'"
                  >
                    {{ item.name }}
                  </option>
                </optgroup>
                <optgroup v-if="saved.length" :label="$t('assistant.connectHost')">
                  <option
                    v-for="{ name, connection } in saved"
                    :key="connection.id"
                    :value="'connect:' + connection.id"
                  >
                    {{ name }}
                  </option>
                </optgroup>
              </select>
            </label>
          </TerminalAssistant>
        </template>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.assistant-workspace {
  position: relative;
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
  background: hsl(var(--background));
}
.terminal-dock--compact {
  position: absolute;
  inset: var(--title-row-height, 40px) 0 0;
  z-index: 10;
}
:global(html[data-mobile] .assistant-workspace.terminal-dock--compact) {
  top: 48px;
}
.terminal-dock-header {
  display: flex;
  align-items: center;
  gap: 5px;
  padding-inline: 12px calc(8px + var(--pane-controls-width, 0px));
  height: var(--title-row-height, 40px);
  flex: none;
  border-bottom: 1px solid var(--workspace-divider);
}
.native-controls {
  padding-inline-end: 0;
}
.dock-resize-handle {
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  z-index: 10;
  width: 5px;
  cursor: col-resize;
}
.dock-resize-handle:is(:hover, :focus-visible) {
  background: hsl(var(--ring) / 0.45);
}
.setup {
  margin: auto;
  display: grid;
  gap: 14px;
  max-width: 420px;
  padding: 24px;
  justify-items: center;
  text-align: center;
  overflow: auto;
}
.target {
  position: relative;
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding-inline: 6px;
  height: var(--action-size, 32px);
  min-width: 0;
  max-width: min(42%, 300px);
  border-radius: 8px;
  font-size: 12px;
  color: hsl(var(--foreground));
}

.target select {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  opacity: 0;
  cursor: pointer;
}

.target:hover {
  background: var(--list-hover-bg);
}
.target:active {
  background: var(--list-active-bg);
}

.target:focus-within {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}

@container assistant (max-width: 519px) {
  .target {
    max-width: none;
    padding-inline: 4px;
  }
}
@container assistant (max-width: 399px) {
  .target svg:first-child {
    display: none;
  }
}

.assistant-content {
  flex: 1;
  display: flex;
  min-width: 0;
  min-height: 0;
}
.assistant-content :deep(.assistant-shell) {
  flex: 1;
  min-width: 0;
}
.assistant-history {
  width: clamp(202px, 19vw, 284px);
  flex: none;
  border-inline-end: 1px solid var(--workspace-divider);
}
.history-popup {
  width: min(310px, 95vw);
  height: min(440px, 70vh);
}
.assistant-page :deep(.assistant-transcript-inner),
.assistant-page :deep(.assistant-bottom) {
  width: min(100%, 800px);
  margin-inline: auto;
}
.assistant-page :deep(.assistant-empty-state) {
  margin-block: clamp(10px, 12vh, 130px) 12px;
  justify-items: center;
  text-align: center;
  gap: 16px;
}
.assistant-page :deep(.assistant-scope-badge) {
  justify-self: center;
}
.assistant-page :deep(.assistant-empty-state h2) {
  font-size: 22px;
}
.assistant-page :deep(.assistant-empty-hint) {
  font-size: 14px;
  max-width: 460px;
}
.assistant-page :deep(.assistant-starters) {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 8px;
}
.assistant-page :deep(.starter-chip) {
  width: auto;
  padding: 9px 12px;
  font-size: 13px;
}
.assistant-page :deep(.assistant-bottom) {
  padding-bottom: clamp(12px, 3vh, 28px);
}
</style>
