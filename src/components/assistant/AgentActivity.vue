<script setup lang="ts">
import { useAssistantWorkspace } from '@/composables/useAssistantWorkspace';
import { Button } from '@/components/ui/button';
import { ChevronRight, BellOff } from 'lucide-vue-next';
import { useSessionStore } from '@/store';
import { useLang } from '@/lang';
import { mcpOperationKey } from '@/common/mcp';
import {
  useAgentActivity,
  reviewSession,
  quietUntil,
  targetRoute,
  needsAttention,
  isActive,
  type AgentTask,
} from '@/common/agentTasks';

const props = defineProps<{ sessionId?: string }>();
const emit = defineEmits<{ leave: []; review: [id: string] }>();
const { snapshot, now, busy, failed, actionFailed, control, refresh } = useAgentActivity();
const sessions = useSessionStore();
const router = useRouter();
const { t, locale } = useLang();
const selected = ref('');
const attention = ref(false);
const filter = ref('');
const ended = ref(false);
const quiet = computed(() => quietUntil.value > now.value);
const entries = computed(() =>
  (snapshot.value?.entries ?? []).filter(
    e => !props.sessionId || e.target.sessionId === props.sessionId,
  ),
);
const focusTask = ref('');
const actionLabel = (name: string) =>
  t(name === 'anyterm__run_command' ? 'assistant.toolRunCommand' : mcpOperationKey(name));
const visible = computed(() =>
  entries.value.filter(e => {
    const q = filter.value.trim().toLocaleLowerCase();
    return (
      (!focusTask.value || focusTask.value === e.taskId) &&
      (!attention.value || needsAttention(e)) &&
      (!q ||
        [
          e.caller,
          e.target.environment,
          e.target.label,
          ...e.target.route,
          actionLabel(e.capability),
          e.requestId,
        ]
          .join(' ')
          .toLocaleLowerCase()
          .includes(q))
    );
  }),
);
const blocked = (item: AgentTask) =>
  snapshot.value?.blocked.includes(item.callerId) || snapshot.value?.taken.includes(item.id);
const missingCallers = computed(
  () =>
    snapshot.value?.restricted.filter(
      id => !entries.value.some(t => t.callerId === id && blocked(t)),
    ) ?? [],
);

const related = (item: AgentTask) =>
  entries.value.filter(other => other.taskId === item.taskId).length;
const live = (item: AgentTask) =>
  sessions.sessions.find(
    s =>
      s.id === item.target.sessionId &&
      (s.kind === 'local' || (s.kind === 'ssh' && s.connection.id === item.target.connectionId)) &&
      s.status === 'connected',
  );
const jump = async (item: AgentTask, review = false) => {
  const session = live(item);
  if (!session) {
    ended.value = true;
    return;
  }
  ended.value = false;
  emit('leave');
  sessions.activate(session.id);
  if (review) reviewSession.value = session.id;
  await router.push({ name: 'Terminal', query: { session: session.id } });
};
const takeOver = async (item: AgentTask) => {
  if (await control('takeOver', item)) await jump(item);
};
const assistant = useAssistantWorkspace();
const inspect = async (item: AgentTask) => {
  if (item.source === 'assistant' && !item.target.sessionId && !item.target.connectionId) {
    assistant.targetId.value = assistant.workspace.id;
    await router.push({ name: 'Agents' });
    return;
  }
  if (item.source === 'assistant') return jump(item, true);
  if (props.sessionId) {
    emit('leave');
    await router.push({ name: 'Agents', query: { request: item.requestId } });
  } else emit('review', item.requestId);
};
const clock = (ms: number) =>
  new Date(ms).toLocaleTimeString(locale.value === 'zhCN' ? 'zh-CN' : 'en-US', {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
  });
const elapsed = (item: AgentTask) =>
  Math.max(
    0,
    Math.floor(
      ((isActive(item) ? now.value : (item.events[item.events.length - 1]?.at ?? item.startedAt)) -
        item.startedAt) /
        1000,
    ),
  );
</script>

<template>
  <section v-if="snapshot || failed" class="task-panel" :aria-label="$t('tasks.title')">
    <div class="task-actions">
      <div class="me-auto grid items-center">
        <h2 class="col-start-1 row-start-1 text-sm font-semibold" :class="{ invisible: busy }">
          {{ $t('tasks.title') }}
        </h2>
        <span
          class="col-start-1 row-start-1 text-muted-foreground"
          :class="{ invisible: !busy }"
          role="status"
          >{{ $t('tasks.updating') }}</span
        >
      </div>
      <template v-if="!sessionId && snapshot">
        <Button
          type="button"
          variant="ghost"
          size="sm"
          :aria-pressed="quiet"
          @click="quietUntil = quiet ? 0 : Date.now() + 1800000"
        >
          <BellOff :size="14" aria-hidden="true" />{{ $t(quiet ? 'tasks.unmute' : 'tasks.mute') }}
        </Button>
        <Button
          type="button"
          size="sm"
          variant="outline"
          :disabled="!!busy"
          @click="control(snapshot.paused ? 'resumeAll' : 'revokeAll')"
          >{{ $t(snapshot.paused ? 'tasks.resumeAll' : 'tasks.revokeAll') }}</Button
        >
      </template>
    </div>
    <p v-if="failed || actionFailed" role="alert" class="text-destructive-text">
      {{ $t('tasks.failed') }}
      <Button v-if="failed" type="button" size="sm" variant="outline" @click="refresh(true)">{{
        $t('tasks.retry')
      }}</Button>
    </p>

    <p v-if="snapshot?.paused" role="status">{{ $t('tasks.paused') }}</p>
    <p v-if="ended" role="status">{{ $t('tasks.ended') }}</p>
    <p v-if="sessionId" class="text-muted-foreground">{{ $t('tasks.cli') }}</p>
    <div v-if="!sessionId && missingCallers.length" class="task-actions">
      <Button
        v-for="caller in missingCallers"
        :key="caller"
        variant="outline"
        size="sm"
        :disabled="!!busy"
        @click="control('unblock', { id: caller, jobId: null })"
        >{{ $t('tasks.resume') }} · {{ caller.slice(0, 8) }}</Button
      >
    </div>
    <template v-if="snapshot && entries.length">
      <div v-if="focusTask" class="task-actions">
        <Button type="button" size="sm" variant="outline" @click="focusTask = ''">{{
          $t('tasks.all')
        }}</Button>
      </div>
      <div v-if="!sessionId" class="task-actions">
        <input
          v-model="filter"
          class="ui-field min-w-0 flex-1 rounded-md border border-border bg-background px-2 py-1.5"
          type="search"
          :aria-label="$t('tasks.search')"
          :placeholder="$t('tasks.search')"
        />
        <Button
          type="button"
          size="sm"
          :variant="attention ? 'default' : 'outline'"
          :aria-pressed="attention"
          @click="attention = !attention"
          >{{ $t('tasks.attention') }} · {{ entries.filter(needsAttention).length }}</Button
        >
      </div>
      <p v-if="!visible.length" role="status">{{ $t('tasks.empty') }}</p>
      <div class="task-feed">
        <div v-for="item in visible" :key="item.id" class="task-item">
          <button
            class="ui-pressable task-summary"
            type="button"
            :aria-expanded="selected === item.id"
            @click="selected = selected === item.id ? '' : item.id"
          >
            <ChevronRight
              :size="14"
              aria-hidden="true"
              :class="{ 'rotate-90': selected === item.id }"
            />
            <span class="min-w-0"
              ><strong>{{ item.caller }} · {{ actionLabel(item.capability) }}</strong>
              <span class="block text-muted-foreground">{{
                [item.target.environment, item.target.label].filter(Boolean).join(' · ')
              }}</span>
              <small v-if="snapshot.temporary[item.id]" class="block text-muted-foreground"
                >{{ $t('tasks.grantedUntil') }} {{ clock(snapshot.temporary[item.id]) }}</small
              >
            </span>
            <span class="text-end"
              ><span :class="{ 'text-destructive-text': needsAttention(item) }">{{
                $t('tasks.phase.' + item.phase)
              }}</span>
              <small class="block text-muted-foreground"
                >{{ clock(item.events[item.events.length - 1]?.at ?? item.startedAt) }} ·
                {{ elapsed(item) }}s</small
              ></span
            >
          </button>
          <div v-if="selected === item.id" class="task-details">
            <p>{{ $t('tasks.route') }} · {{ targetRoute(item.target) || $t('tasks.direct') }}</p>
            <p class="font-mono text-muted-foreground">
              {{ item.source }} · {{ item.callerId.slice(0, 8) }} · {{ item.requestId.slice(0, 8) }}
            </p>
            <ol>
              <li v-for="event in item.events" :key="event.sequence">
                <time class="me-2 text-muted-foreground">{{ clock(event.at) }}</time>{{
                  $t('tasks.phase.' + event.phase)
                }}
                · {{ $t('tasks.reason.' + event.cause) }}
              </li>
            </ol>
            <p v-if="item.phase === 'unknown'">{{ $t('tasks.unknown') }}</p>
            <p v-if="item.target.sessionId && !live(item)">{{ $t('tasks.ended') }}</p>
            <p v-if="blocked(item)">{{ $t('tasks.blocked') }}</p>
            <p v-if="isActive(item)">{{ $t('tasks.takeoverHint') }}</p>
            <div class="task-actions">
              <Button
                v-if="related(item) > 1 && !focusTask"
                variant="outline"
                size="sm"
                type="button"
                @click="
                  focusTask = item.taskId;
                  filter = '';
                  attention = false;
                "
                >{{ $t('tasks.related') }} · {{ related(item) }}</Button
              >
              <Button
                v-if="item.phase === 'waitingApproval'"
                type="button"
                size="sm"
                :disabled="!!busy"
                @click="inspect(item)"
                >{{ $t('tasks.review') }}</Button
              >
              <Button
                v-if="!sessionId && live(item)"
                type="button"
                size="sm"
                variant="outline"
                @click="jump(item)"
                >{{ $t('tasks.go') }}</Button
              >
              <Button
                v-if="isActive(item) && live(item) && !blocked(item)"
                type="button"
                size="sm"
                variant="outline"
                :disabled="!!busy"
                @click="takeOver(item)"
                >{{ $t('tasks.takeOver') }}</Button
              >
              <Button
                v-if="item.jobId && isActive(item)"
                type="button"
                size="sm"
                variant="outline"
                :disabled="!!busy || item.phase === 'cancelRequested'"
                @click="control('cancel', item)"
                >{{ $t('tasks.cancel') }}</Button
              >
              <Button
                v-if="snapshot.temporary[item.id]"
                type="button"
                size="sm"
                variant="outline"
                :disabled="!!busy"
                @click="control('endGrant', item)"
                >{{ $t('tasks.endGrant') }} · {{ clock(snapshot.temporary[item.id]) }}</Button
              >
              <Button
                type="button"
                size="sm"
                variant="outline"
                :disabled="!!busy"
                @click="control(blocked(item) ? 'resume' : 'revoke', item)"
                >{{ $t(blocked(item) ? 'tasks.resume' : 'tasks.revoke') }}</Button
              >
            </div>
          </div>
        </div>
      </div>
      <Button
        v-if="!sessionId"
        variant="ghost"
        type="button"
        size="sm"
        :disabled="!!busy"
        @click="control('clear')"
        >{{ $t('tasks.clear') }}</Button
      >
    </template>
    <p v-else-if="snapshot" class="text-muted-foreground">{{ $t('tasks.empty') }}</p>
  </section>
</template>
<style scoped>
.task-panel {
  display: grid;
  gap: 10px;
  font-size: 12px;
  min-width: 0;
  margin: 0 0 18px;
  overflow-wrap: anywhere;
}
.task-feed {
  max-height: min(45vh, 480px);
  overflow: auto;
  overscroll-behavior: contain;
}
.task-item {
  border-bottom: 1px solid var(--workspace-divider);
}
.task-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}
.task-summary {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) minmax(70px, auto);
  text-align: start;
  align-items: center;
  gap: 6px;
  width: 100%;
  padding: 10px 4px;
  border-radius: 6px;
}
.task-summary:hover {
  background: var(--list-hover-bg);
}
.task-summary:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}
.task-details {
  display: grid;
  gap: 8px;
  padding: 8px 10px 12px;
  background: hsl(var(--surface));
  border-radius: 6px;
}
.task-details ol {
  list-style: none;
  padding: 0;
  font-variant-numeric: tabular-nums;
}
@media (max-width: 680px), (pointer: coarse) {
  .task-panel button,
  .task-panel input {
    min-height: 44px;
  }
}
</style>
