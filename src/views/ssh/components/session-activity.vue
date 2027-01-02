<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { ScrollText } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogTrigger,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
} from '@/components/ui/dialog';
import { useAppStore, defaultShellSettings, type SshSession, type ShellSettings } from '@/store';
import AgentActivity from '@/components/assistant/AgentActivity.vue';
import { jobs, refreshJobs, runningJob, jobsFailed } from '@/common/terminalJobs';
import { useLang } from '@/lang';
import { formatBytes } from '@/common/sftp';
import { completionShortcut } from '@/common/terminalShortcuts';
import type TerminalPane from './terminal-pane.vue';
import type { CommandBlock } from './shell-integration';

const props = defineProps<{ session: SshSession; pane: InstanceType<typeof TerminalPane> }>();
const emit = defineEmits<{ askAi: [text: string]; plain: [] }>();
const { t, locale } = useLang();
const app = useAppStore();
const open = ref(false);
const section = ref<'blocks' | 'tmux' | 'jobs' | 'settings'>('blocks');
const hostId = computed(() => props.session.connection.id ?? '');
const settings = computed(() => app.shellSettings[hostId.value] ?? defaultShellSettings);
const patch = (change: Partial<ShellSettings>) => {
  app.shellSettings[hostId.value] = { ...settings.value, ...change };
};
const now = ref(Date.now());
const error = ref('');
const preparing = ref<number>();
const cancelling = ref<string>();
const sessionJobs = computed(() => jobs.value.filter(job => job.session_id === props.session.id));
const runningCount = computed(() => sessionJobs.value.filter(runningJob).length);
watch(
  [() => props.session.id, () => props.session.status],
  ([, status]) => {
    if (status === 'connected') void refreshJobs();
  },
  { immediate: true },
);
const activityLabel = computed(() => {
  const labels = [t('continuity.title')];
  if (runningCount.value) labels.push(t('continuity.runningJobs', { count: runningCount.value }));
  if (props.pane.tmux.length)
    labels.push(t('continuity.tmuxCount', { count: props.pane.tmux.length }));
  return labels.join(' · ');
});
const requesting = ref(false);
const toggleNotifications = async (event: Event) => {
  const input = event.currentTarget as HTMLInputElement;
  if (requesting.value) return;
  error.value = '';
  if (!input.checked) {
    app.desktopNotifications = false;
    return;
  }
  requesting.value = true;
  try {
    await invoke('request_terminal_notifications');
    app.desktopNotifications = true;
  } catch {
    input.checked = false;
    error.value = t('continuity.notifyError');
  } finally {
    requesting.value = false;
  }
};
const duration = (ms: number) =>
  ms < 1000
    ? ms + ' ms'
    : ms < 60000
      ? (ms / 1000).toFixed(1) + ' s'
      : Math.floor(ms / 60000) + ' m ' + Math.floor((ms / 1000) % 60) + ' s';
watch(open, (visible, _, onCleanup) => {
  error.value = '';
  if (!visible) return;
  now.value = Date.now();
  void refreshJobs();
  const timer = setInterval(() => {
    now.value = Date.now();
    if (section.value === 'jobs' && runningCount.value) void refreshJobs();
  }, 1000);
  onCleanup(() => clearInterval(timer));
});
const cancel = async (id: string) => {
  if (cancelling.value) return;
  cancelling.value = id;
  error.value = '';
  try {
    await invoke('cancel_terminal_job', { jobId: id });
    await refreshJobs();
  } catch {
    error.value = t('continuity.cancelError');
  } finally {
    cancelling.value = undefined;
  }
};
const analyze = async (block: CommandBlock) => {
  if (preparing.value) return;
  const id = props.session.id;
  preparing.value = block.id;
  error.value = '';
  try {
    const text = await invoke<string>('redact_terminal_block', {
      text: [block.cwd, block.command, t('continuity.exit', { code: block.exit }), block.output]
        .filter(Boolean)
        .join('\n'),
    });
    if (!open.value || props.session.id !== id || !props.pane.blocks.includes(block)) return;
    open.value = false;
    await nextTick();
    emit('askAi', text);
  } catch {
    error.value = t('continuity.analysisError');
  } finally {
    preparing.value = undefined;
  }
};
const sections = ['blocks', 'tmux', 'jobs', 'settings'] as const;
</script>

<template>
  <Dialog v-model:open="open">
    <DialogTrigger as-child>
      <Button
        id="session-activity"
        type="button"
        size="icon-sm"
        variant="ghost"
        :aria-label="activityLabel"
        :title="activityLabel"
        class="relative"
      >
        <ScrollText :size="16" aria-hidden="true" />
        <span v-if="runningCount" class="activity-count tabular-nums" aria-hidden="true">{{
          runningCount
        }}</span>
      </Button>
    </DialogTrigger>
    <DialogContent mobile="page" class="session-activity">
      <DialogHeader>
        <DialogTitle>{{ $t('continuity.title') }}</DialogTitle>
        <DialogDescription class="truncate"
          >{{ session.connection.name }} ·
          {{ pane.cwd || session.connection.host }}</DialogDescription
        >
      </DialogHeader>
      <div class="flex flex-wrap gap-1" role="group" :aria-label="$t('continuity.title')">
        <Button
          v-for="key in sections"
          :key="key"
          size="sm"
          type="button"
          :variant="section === key ? 'secondary' : 'ghost'"
          :aria-pressed="section === key"
          @click="
            section = key;
            error = '';
          "
        >
          {{ $t('continuity.' + key) }}
          {{
            key === 'jobs' && runningCount
              ? runningCount
              : key === 'tmux' && pane.tmux.length
                ? pane.tmux.length
                : ''
          }}
        </Button>
      </div>
      <div class="activity-body">
        <p v-if="error" class="text-destructive-text" role="alert">{{ error }}</p>
        <template v-if="section === 'blocks'">
          <div v-if="!pane.blocks.length" class="space-y-3">
            <p class="subtle">
              {{ $t(settings.mode === 'off' ? 'continuity.disabled' : 'continuity.empty') }}
            </p>
            <Button size="sm" variant="outline" @click="section = 'settings'">{{
              $t('continuity.configure')
            }}</Button>
          </div>
          <article v-for="block in pane.blocks" :key="block.id">
            <div class="line">
              <strong :class="{ 'text-destructive-text': block.exit }">{{
                block.duration === undefined
                  ? $t('continuity.status.running')
                  : block.exit === undefined
                    ? $t('continuity.status.unknown')
                    : $t('continuity.exit', { code: block.exit })
              }}</strong>
              <span class="tabular-nums">{{
                duration(block.duration ?? Math.max(0, now - block.started))
              }}</span>
              <span class="subtle truncate">{{ block.cwd }}</span>
            </div>
            <code>{{ block.command || $t('continuity.hidden') }}</code>
            <details v-if="block.output">
              <summary class="cursor-pointer">{{ $t('continuity.output') }}</summary>
              <pre>{{ block.output }}</pre>
            </details>
            <Button
              v-if="block.exit"
              size="sm"
              variant="outline"
              :disabled="!!preparing || session.status !== 'connected'"
              @click="analyze(block)"
            >
              {{ $t(preparing === block.id ? 'continuity.preparing' : 'continuity.analyze') }}
            </Button>
          </article>
        </template>
        <template v-if="section === 'tmux'">
          <p class="subtle">{{ $t('continuity.tmuxHint') }}</p>
          <div class="line">
            <Button
              size="sm"
              :disabled="pane.discovering || session.status !== 'connected'"
              @click="pane.discover(true)"
              >{{ $t('continuity.create') }}</Button
            >
            <Button
              variant="outline"
              size="sm"
              :disabled="pane.discovering || session.status !== 'connected'"
              @click="pane.discover()"
              >{{ $t('continuity.refresh') }}</Button
            >
            <Button
              v-if="session.tmux"
              variant="outline"
              size="sm"
              @click="
                open = false;
                emit('plain');
              "
              >{{ $t('continuity.plain') }}</Button
            >
          </div>
          <p v-if="pane.discovering" role="status">{{ $t('continuity.searching') }}</p>
          <p v-else-if="pane.discoveryError" class="text-destructive-text" role="alert">
            {{ pane.discoveryError }}
          </p>
          <p v-else-if="!pane.tmux.length" class="subtle">{{ $t('continuity.none') }}</p>
          <article v-for="target in pane.tmux" :key="target.id" class="line">
            <code class="flex-1">{{ target.name }}</code><span>{{
              $t('continuity.clients', { count: target.attached })
            }}</span>
            <Button
              size="sm"
              variant="outline"
              :disabled="pane.discovering || session.status !== 'connected'"
              @click="pane.attach(target)"
              >{{ $t('continuity.attach') }}</Button
            >
          </article>
        </template>
        <template v-if="section === 'jobs'">
          <p v-if="pane.lastOutputAt" class="subtle">
            {{ $t('tasks.lastOutput') }} · {{ new Date(pane.lastOutputAt).toLocaleTimeString() }}
          </p>
          <AgentActivity v-if="open" :session-id="session.id" @leave="open = false" />
          <p class="subtle">{{ $t('continuity.jobsHint') }}</p>
          <p v-if="jobsFailed" class="text-destructive-text" role="alert">
            {{ $t('continuity.jobsError') }}
          </p>
          <p v-else-if="!sessionJobs.length">{{ $t('continuity.noJobs') }}</p>
          <article v-for="job in sessionJobs" :key="job.job_id">
            <div class="line">
              <strong>{{ $t('continuity.status.' + job.status) }}</strong>
              <span>{{ job.source === 'mcp' ? 'MCP' : 'AI' }} · {{ job.target }}</span>
              <span class="tabular-nums"
                >{{ duration(job.duration_ms) }} · {{ formatBytes(job.bytes, locale) }}</span
              >
              <span v-if="job.exit_status != null">{{
                $t('continuity.exit', { code: job.exit_status })
              }}</span>
            </div>
            <code>{{ job.command }}</code>
            <p v-if="job.error" class="text-destructive-text" role="alert">{{ job.error }}</p>
            <pre v-if="job.output" tabindex="0">{{ job.output }}</pre>
            <Button
              v-if="runningJob(job)"
              size="sm"
              variant="outline"
              :disabled="!!cancelling || job.status === 'stopping'"
              @click="cancel(job.job_id)"
              >{{
                $t(
                  cancelling === job.job_id || job.status === 'stopping'
                    ? 'continuity.status.stopping'
                    : 'continuity.cancel',
                )
              }}</Button
            >
          </article>
        </template>
        <template v-if="section === 'settings'">
          <label class="line"
            >{{ $t('continuity.mode') }}
            <select
              class="ui-field border bg-background rounded-md px-2 h-8"
              :value="settings.mode"
              @change="
                patch({ mode: ($event.target as HTMLSelectElement).value as ShellSettings['mode'] })
              "
            >
              <option value="auto">{{ $t('continuity.auto') }}</option>
              <option value="passive">{{ $t('continuity.passive') }}</option>
              <option value="bash">Bash 4.4+</option>
              <option value="zsh">Zsh</option>
              <option value="fish">Fish</option>
              <option value="pwsh">PowerShell 7+</option>
              <option value="off">{{ $t('continuity.off') }}</option>
            </select>
          </label>
          <p class="subtle">{{ $t('continuity.shellHint', { shortcut: completionShortcut }) }}</p>
          <label>
            <input
              type="checkbox"
              :disabled="settings.mode === 'off'"
              :checked="!!settings.highlight"
              @change="patch({ highlight: !settings.highlight })"
            />
            {{ $t('terminalDisplay.highlight') }}
          </label>
          <p class="subtle">{{ $t('terminalDisplay.highlightHelp') }}</p>
          <label
            ><input
              type="checkbox"
              :disabled="settings.mode === 'off'"
              :checked="settings.follow"
              @change="patch({ follow: !settings.follow })"
            />{{ $t('continuity.follow') }}</label
          >
          <label
            ><input
              type="checkbox"
              :checked="settings.discover"
              @change="patch({ discover: !settings.discover })"
            />{{ $t('continuity.discover') }}</label
          >
          <h3 class="font-semibold pt-3">{{ $t('continuity.application') }}</h3>
          <label
            ><input v-model="app.rememberLayout" type="checkbox" />{{
              $t('continuity.remember')
            }}</label
          >
          <label
            ><input
              :checked="app.desktopNotifications || requesting"
              :disabled="requesting"
              :aria-busy="requesting"
              type="checkbox"
              @change="toggleNotifications"
            />{{ $t('continuity.notify') }}</label
          >
        </template>
      </div>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
.session-activity {
  width: min(94vw, 640px);
  max-width: 94vw;
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: auto auto minmax(0, 1fr);
  height: min(80vh, 580px);
}
.activity-body {
  overflow: auto;
  min-height: 0;
  font-size: 13px;
  overflow-wrap: anywhere;
  padding-inline-end: 4px;
}
.activity-body > *,
article > * {
  margin-block-end: 10px;
}
article {
  border-block-start: 1px solid hsl(var(--border));
  padding-block-start: 12px;
}
.activity-body label:not(.line) {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 8px;
  align-items: start;
}
.line {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}
code,
pre {
  display: block;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
pre {
  max-height: 180px;
  overflow: auto;
  padding: 8px;
  border-radius: 6px;
  background: hsl(var(--muted));
}
.subtle {
  color: hsl(var(--muted-foreground));
}
.activity-count {
  position: absolute;
  inset-block-start: -2px;
  inset-inline-end: -2px;
  font-size: 10px;
  line-height: 14px;
  min-width: 14px;
  border-radius: 8px;
  background: hsl(var(--primary));
  color: hsl(var(--primary-foreground));
}
</style>
