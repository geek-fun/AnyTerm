<template>
  <section class="terminal-page">
    <header class="page-header">
      <h1>{{ $t('navigation.terminal') }}</h1>
      <div class="flex flex-wrap justify-end gap-2">
        <Button
          v-if="activeSession"
          id="terminal-forwarding"
          type="button"
          variant="outline"
          @click="
            forwarding?.open(activeSession.connection, 'terminal-forwarding', activeSession.id)
          "
        >
          {{ $t('forwarding.title') }}
        </Button>
        <Button
          variant="outline"
          class="gap-1.5"
          :disabled="activeSession?.status !== 'connected'"
          @click="monitorHost"
        >
          <Activity :size="15" aria-hidden="true" />{{ $t('monitoring.monitorHost') }}
        </Button>
      </div>
    </header>

    <div v-if="!sessions.length" class="empty-page">
      <Terminal :size="22" aria-hidden="true" />
      <h2>{{ $t('sessions.empty') }}</h2>
      <p>{{ $t('sessions.emptyDescription') }}</p>
      <Button as-child>
        <RouterLink id="terminal-browse-hosts" :to="{ name: 'Home' }">
          {{ $t('sessions.browseHosts') }}
        </RouterLink>
      </Button>
    </div>

    <div v-else class="terminal-columns">
      <section class="terminal-session" :aria-label="$t('sessions.shell')">
        <div class="session-bar">
          <div class="session-tabs" role="group" :aria-label="$t('sessions.tabs')">
            <div
              v-for="session in sessions"
              :key="session.id"
              class="session-tab"
              :data-active="activeId === session.id"
            >
              <button
                :id="`session-tab-${session.id}`"
                type="button"
                :aria-pressed="activeId === session.id"
                class="session-tab-select ui-pressable"
                @click="activeId = session.id"
              >
                {{ session.connection.name }}
              </button>
              <button
                type="button"
                class="session-tab-close ui-pressable"
                :aria-label="$t('sessions.closeTab', { name: session.connection.name })"
                @click="closeSession(session.id)"
              >
                <X :size="14" aria-hidden="true" />
              </button>
            </div>
          </div>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button
                type="button"
                size="icon-sm"
                variant="ghost"
                :aria-label="$t('sessions.newTab')"
                :disabled="sessions.length >= MAX_TERMINAL_SESSIONS"
              >
                <Plus :size="17" aria-hidden="true" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end" class="max-h-72 overflow-auto">
              <DropdownMenuItem
                v-for="host in hostStore.connections"
                :key="host.id"
                @select="sessionStore.open(host, true)"
              >
                {{ host.name }}
              </DropdownMenuItem>
              <DropdownMenuItem
                v-if="!hostStore.connections.length"
                @select="router.push({ name: 'Home' })"
              >
                {{ $t('sessions.browseHosts') }}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>

        <template v-if="activeSession">
          <div class="session-header">
            <strong>
              {{
                activeSession.username
                  ? `${activeSession.username}@${activeSession.connection.host}`
                  : activeSession.connection.host
              }}
            </strong>
            <div class="session-actions">
              <span
                class="status"
                :data-tone="sessionStatusTone(activeSession.status)"
                role="status"
              >
                {{ $t(`sessions.status.${activeSession.status}`) }}
              </span>
              <Button
                v-if="canReconnect"
                type="button"
                size="sm"
                variant="outline"
                @click="reconnect"
              >
                {{ $t('sessions.reconnect') }}
              </Button>
            </div>
          </div>
        </template>

        <p v-if="activeSession?.routeSkipped" class="page-notice" role="status">
          {{ $t('sshRoute.skipped') }}
        </p>
        <p v-if="activeSession?.error" class="page-notice" role="alert">
          {{ activeSession.error }}
        </p>

        <div class="terminal-body">
          <SshTerminal
            v-for="session in sessions"
            v-show="activeId === session.id"
            :key="session.id"
            ref="terminals"
            :session="session"
            :active="route.name === 'Terminal' && activeId === session.id"
          />
        </div>
      </section>

      <aside class="terminal-dock" :aria-label="$t('sessions.tools')">
        <div class="segmented" role="group" :aria-label="$t('sessions.tools')">
          <button
            v-for="item in tools"
            :key="item.id"
            type="button"
            :aria-pressed="activeTool === item.id"
            @click="tool = item.id"
          >
            {{ $t(item.label) }}
          </button>
        </div>
        <template v-if="assistantProvider">
          <TerminalAssistant
            v-for="session in sessions"
            v-show="activeTool === 'assistant' && session.id === activeId"
            :key="session.id"
            :session="session"
            :visible="
              activeTool === 'assistant' && session.id === activeId && route.name === 'Terminal'
            "
            :insert-command="insertSuggestion"
          />
        </template>
        <div v-if="activeTool === 'activity'" class="terminal-dock-content">
          <p class="subtle">{{ activeSession?.connection.name }}</p>
          <h2>{{ $t('agents.activity') }}</h2>
          <p>{{ $t('agents.sessionActivityEmpty') }}</p>
          <Button as-child variant="outline" size="sm">
            <RouterLink
              :to="{
                name: 'Agents',
                query: { view: 'activity' },
              }"
            >
              {{ $t('agents.open') }}
            </RouterLink>
          </Button>
          <Button v-if="!accountStatus?.ultimate" as-child variant="ghost" size="sm">
            <RouterLink :to="{ name: 'Settings', query: { section: 'account' } }">
              {{ $t('account.manageAccess') }}
            </RouterLink>
          </Button>
          <Button v-else-if="!assistantProvider" as-child variant="ghost" size="sm">
            <RouterLink :to="{ name: 'Settings', query: { section: 'assistant' } }">
              {{ $t('assistant.configure') }}
            </RouterLink>
          </Button>
        </div>
      </aside>
    </div>
    <ForwardingDialog ref="forwarding" />
  </section>
</template>

<script setup lang="ts">
import { Activity, Plus, Terminal, X } from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { Button } from '@/components/ui/button';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  MAX_TERMINAL_SESSIONS,
  sessionStatusTone,
  useConnectionStore,
  useSessionStore,
} from '@/store';
import ForwardingDialog from './components/forwarding-dialog.vue';
import SshTerminal from './components/ssh-terminal.vue';
import TerminalAssistant from './components/terminal-assistant.vue';
import { assistantProvider, loadAssistantProvider } from '@/common/assistant';
import { accountStatus, refreshAccount } from '@/common/account';

defineOptions({ name: 'TerminalView' });

const sessionStore = useSessionStore();
const hostStore = useConnectionStore();
const { sessions, activeId, activeSession } = storeToRefs(sessionStore);
const route = useRoute();
const router = useRouter();
const tool = ref<'assistant' | 'activity'>('assistant');
const sessionTools = [
  { id: 'assistant', label: 'agents.assistant' },
  { id: 'activity', label: 'agents.activity' },
] as const;
const tools = computed(() =>
  sessionTools.filter(item => item.id === 'activity' || assistantAvailable.value),
);
const assistantAvailable = computed(() => assistantProvider.value && accountStatus.value?.ultimate);
const activeTool = computed(() => (assistantAvailable.value ? tool.value : 'activity'));
const forwarding = useTemplateRef<InstanceType<typeof ForwardingDialog>>('forwarding');
const terminals = useTemplateRef<InstanceType<typeof SshTerminal>[]>('terminals');
const insertSuggestion = async (sessionId: string, command: string) => {
  const terminal = terminals.value?.find(item => item.sessionId === sessionId);
  if (!terminal) throw new Error('SSH_SESSION_NOT_FOUND');
  await terminal.insertSuggestion(command);
};
onActivated(() => {
  void loadAssistantProvider().catch(() => {});
  void refreshAccount().catch(() => {});
});
const canReconnect = computed(
  () => activeSession.value?.status === 'disconnected' || activeSession.value?.status === 'error',
);
const closeSession = async (id: string) => {
  const wasActive = id === activeId.value;
  sessionStore.close(id);
  await nextTick();
  if (!activeId.value) document.getElementById('terminal-browse-hosts')?.focus();
  else if (!wasActive) document.getElementById(`session-tab-${activeId.value}`)?.focus();
};

function monitorHost() {
  if (!activeSession.value) return;
  return router.push({ name: 'Monitoring', query: { session: activeSession.value.id } });
}

function reconnect() {
  const session = activeSession.value;
  if (!session) return;
  const saved = hostStore.connections.find(connection => connection.id === session.connection.id);
  sessionStore.reconnect(session.id, saved ?? session.connection);
}
</script>

<style scoped>
.terminal-page {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
}

.terminal-columns {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(215px, 28%);
  min-height: 0;
  flex: 1;
}

.terminal-session {
  display: flex;
  min-width: 0;
  min-height: 0;
  flex-direction: column;
}

.session-bar {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
  border-block-end: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding: 5px 8px;
}

.session-tabs {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 3px;
  overflow-x: auto;
}

.session-tab {
  display: flex;
  align-items: center;
  border-radius: 5px;
  color: hsl(var(--muted-foreground));
}

.session-tab:is(:hover, [data-active='true']) {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}

.session-tab[data-active='true'] {
  font-weight: 600;
}

.session-tab-select {
  max-width: 150px;
  overflow: hidden;
  padding: 5px 7px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.session-tab-close {
  display: grid;
  inline-size: 24px;
  block-size: 24px;
  place-items: center;
  margin-inline-end: 3px;
  border-radius: 4px;
}

.session-tab-close:hover {
  background: hsl(var(--border));
}

.session-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 5px 10px;
  min-height: 43px;
  padding: 6px 13px;
  overflow-wrap: anywhere;
}

.session-header strong {
  font-weight: 600;
}

.session-actions {
  display: flex;
  align-items: center;
  gap: 10px;
}

.terminal-body {
  min-height: 0;
  flex: 1;
  background: hsl(var(--terminal-background));
}

.terminal-dock {
  min-width: 0;
  overflow: auto;
  border-inline-start: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
}

.terminal-dock > .segmented {
  border-block-end: 1px solid hsl(var(--border));
  padding: 8px 11px;
}

.terminal-dock-content {
  display: grid;
  justify-items: start;
  gap: 8px;
  padding: 16px;
}

.terminal-dock-content p {
  color: hsl(var(--muted-foreground));
}

@media (max-width: 640px) {
  .terminal-columns {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(210px, 1fr) auto;
  }

  .terminal-dock {
    max-height: 35vh;
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
