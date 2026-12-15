<template>
  <section class="assistant-panel" :aria-label="$t('agents.assistant')">
    <div class="assistant-meta">
      <span v-if="usage" class="assistant-context-usage">{{
        $t('assistant.contextUsage', { used: usage.usedTokens, capacity: usage.capacity })
      }}</span>
      <div class="assistant-meta-actions">
        <Button
          v-if="usage && turns.length"
          type="button"
          size="sm"
          variant="ghost"
          class="h-6 px-2 text-xs"
          :disabled="!connected || busy"
          @click="compact"
        >
          {{ $t(compacting ? 'assistant.compacting' : 'assistant.compact') }}
        </Button>
      </div>
    </div>
    <ol v-if="turns.length" class="assistant-thread" :aria-label="$t('assistant.conversation')">
      <li v-for="(turn, index) in turns" :key="index">
        <p class="assistant-question">{{ turn.message }}</p>
        <details v-if="turn.thinking" class="assistant-thinking">
          <summary class="ui-pressable cursor-pointer text-xs font-medium text-muted-foreground">
            {{ $t('assistant.thinkingBlock') }}
          </summary>
          <p class="assistant-thinking-body">{{ turn.thinking }}</p>
        </details>
        <p v-if="turn.response" class="assistant-response">{{ turn.response }}</p>
        <div v-for="suggestion in turn.suggestions" :key="suggestion.command" class="suggestion">
          <div class="flex items-start justify-between gap-2">
            <code>{{ suggestion.command }}</code>
            <Badge v-if="suggestion.riskLevel" :variant="riskBadgeVariant(suggestion.riskLevel)">
              {{ $t(riskLabelKey(suggestion.riskLevel)) }}
            </Badge>
          </div>
          <p>{{ suggestion.explanation }}</p>
          <div class="assistant-actions">
            <Button
              type="button"
              size="sm"
              variant="outline"
              :disabled="!connected || inserting || compacting"
              @click="insert(suggestion.command)"
            >
              {{ $t('assistant.insert') }}
            </Button>
            <Button type="button" size="sm" variant="ghost" @click="copy(suggestion.command)">
              {{ $t('assistant.copy') }}
            </Button>
          </div>
        </div>
      </li>
    </ol>
    <form class="assistant-composer" @submit.prevent="send">
      <label class="sr-only" :for="`assistant-message-${session.id}`">{{
        $t('assistant.message')
      }}</label>
      <textarea
        :id="`assistant-message-${session.id}`"
        v-model="message"
        class="ui-field"
        :placeholder="$t('assistant.messagePlaceholder')"
        :disabled="!connected || busy"
        maxlength="4000"
        rows="3"
      ></textarea>
      <Button
        v-if="excerpt === undefined && connected"
        type="button"
        variant="ghost"
        size="sm"
        class="justify-self-start"
        :disabled="loadingExcerpt || busy"
        @click="preview"
      >
        {{ $t(loadingExcerpt ? 'assistant.loadingExcerpt' : 'assistant.attachExcerpt') }}
      </Button>
      <details v-if="excerpt !== undefined" open class="assistant-excerpt">
        <summary>{{ $t('assistant.excerptPreview') }}</summary>
        <pre>{{ excerpt || $t('assistant.noExcerpt') }}</pre>
        <Button type="button" variant="ghost" size="sm" @click="excerpt = undefined">
          {{ $t('assistant.removeExcerpt') }}
        </Button>
      </details>
      <p v-if="error" role="alert" class="page-notice assistant-notice">
        <span>{{ $t(error) }}</span>
        <RouterLink
          v-if="error === 'vault.lockedHelp'"
          :to="{ name: 'Settings', query: { section: 'vault' } }"
        >
          {{ $t('vault.unlock') }}
        </RouterLink>
      </p>
      <p v-if="status" role="status" class="assistant-status">{{ $t(status) }}</p>
      <div class="assistant-composer-bar">
        <div class="assistant-actions">
          <Button type="submit" size="sm" :disabled="!connected || busy || !message.trim()">
            {{ $t(pending ? 'assistant.sending' : 'assistant.send') }}
          </Button>
          <Button
            v-if="pending"
            type="button"
            size="sm"
            variant="outline"
            :disabled="stopping"
            @click="stop"
          >
            {{ $t(stopping ? 'assistant.stopping' : 'assistant.stop') }}
          </Button>
        </div>
        <ModelPickerPopover
          v-if="assistantProvider"
          :provider-id="activeProviderId"
          :model="activeModelName"
          :reasoning-effort="activeReasoningEffort"
          :disabled="busy"
          @select="onSelectModel"
          @update:reasoning-effort="onSelectReasoning"
        />
      </div>
    </form>
  </section>
</template>

<script setup lang="ts">
import { Channel, invoke } from '@tauri-apps/api/core';
import { ModelPickerPopover } from '@/components/assistant';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
  assistantErrorKey,
  assistantProvider,
  assistantProviders,
  type AssistantEvent,
  type CommandRiskLevel,
  type ContextUsage,
  type ReasoningEffort,
  type Suggestion,
} from '@/common/assistant';
import { useVaultStore } from '@/store/vaultStore';
import type { SshSession } from '@/store';

const props = defineProps<{
  session: SshSession;
  visible: boolean;
  insertCommand: (sessionId: string, command: string) => Promise<void>;
}>();
const vault = useVaultStore();
const message = ref('');
const excerpt = ref<string>();
const loadingExcerpt = ref(false);
const pending = ref(false);
const compacting = ref(false);
const busy = computed(() => pending.value || compacting.value);
const usage = ref<ContextUsage>();
const stopping = ref(false);
const inserting = ref(false);
const error = ref('');
const status = ref('');
const turns = ref<
  { message: string; thinking: string; response: string; suggestions: Suggestion[] }[]
>([]);
const connected = computed(() => props.visible && props.session.status === 'connected');

const overrideProviderId = ref<string>();
const overrideModel = ref<string>();
const overrideReasoning = ref<ReasoningEffort>();

const activeProviderId = computed(
  () => overrideProviderId.value ?? assistantProvider.value?.id ?? '',
);
const activeProviderObj = computed(
  () =>
    assistantProviders.value.find(p => p.id === activeProviderId.value) ?? assistantProvider.value,
);
const activeModelName = computed(
  () => overrideModel.value ?? activeProviderObj.value?.selectedModel ?? '',
);
const activeModelDefaultReasoning = computed<ReasoningEffort>(() => {
  const entry = activeProviderObj.value?.models.find(m => m.name === activeModelName.value);
  return entry?.reasoningEffort ?? 'auto';
});
const activeReasoningEffort = computed<ReasoningEffort>(
  () => overrideReasoning.value ?? activeModelDefaultReasoning.value,
);

const onSelectModel = (payload: {
  providerId: string;
  model: string;
  reasoningEffort: ReasoningEffort;
}) => {
  overrideProviderId.value = payload.providerId;
  overrideModel.value = payload.model;
  overrideReasoning.value = payload.reasoningEffort;
};

const onSelectReasoning = (effort: ReasoningEffort) => {
  overrideReasoning.value = effort;
};

const hasModelOverride = () => {
  const def = assistantProvider.value;
  if (!def) return false;
  return (
    (overrideProviderId.value !== undefined && overrideProviderId.value !== def.id) ||
    (overrideModel.value !== undefined && overrideModel.value !== def.selectedModel)
  );
};

const target = () => {
  const base: Record<string, unknown> = {
    connectionId: props.session.connection.id,
    sessionId: props.session.id,
  };
  if (hasModelOverride()) {
    if (activeProviderId.value) base.providerId = activeProviderId.value;
    if (activeModelName.value) base.model = activeModelName.value;
  }
  return base;
};

const riskBadgeVariant = (risk: CommandRiskLevel) => {
  if (risk === 'destructive') return 'destructive';
  if (risk === 'elevated') return 'warning';
  return 'success';
};

const riskLabelKey = (risk: CommandRiskLevel) => {
  if (risk === 'destructive') return 'assistant.riskDestructiveShort';
  if (risk === 'elevated') return 'assistant.riskElevatedShort';
  return 'assistant.riskSafeShort';
};

watchEffect(cleanup => {
  if (!connected.value || busy.value || !assistantProvider.value) return;
  let current = true;
  cleanup(() => {
    current = false;
  });
  void invoke<ContextUsage>('get_agent_context_usage', target())
    .then(result => {
      if (current) usage.value = result;
    })
    .catch(() => {});
});

watch(
  () => vault.status?.locked,
  (locked, wasLocked) => {
    if (wasLocked && locked === false && error.value === 'vault.lockedHelp') error.value = '';
  },
);

const compact = async () => {
  if (!connected.value || busy.value || !turns.value.length) return;
  compacting.value = true;
  error.value = '';
  status.value = '';
  try {
    usage.value = await invoke<ContextUsage>('compact_agent_session', target());
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    compacting.value = false;
  }
};

const preview = async () => {
  if (!connected.value || loadingExcerpt.value || busy.value) return;
  loadingExcerpt.value = true;
  error.value = '';
  try {
    excerpt.value = await invoke<string>('assistant_terminal_excerpt', {
      connectionId: props.session.connection.id,
      sessionId: props.session.id,
    });
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    loadingExcerpt.value = false;
  }
};

const send = async () => {
  const text = message.value.trim();
  if (!connected.value || busy.value || loadingExcerpt.value || !text) return;
  const turn = reactive({
    message: text,
    thinking: '',
    response: '',
    suggestions: [] as Suggestion[],
  });
  const onEvent = new Channel<AssistantEvent>();
  onEvent.onmessage = event => {
    if (event.kind === 'delta') turn.response += event.content;
    else if (event.kind === 'thinking') turn.thinking += event.content;
    else if (event.kind === 'context') usage.value = event.usage;
    else if (!turn.suggestions.some(suggestion => suggestion.command === event.suggestion.command))
      turn.suggestions.push(event.suggestion);
  };
  turns.value.push(turn);
  const request: Record<string, unknown> = {
    ...target(),
    message: text,
    excerpt: excerpt.value,
  };
  if (overrideReasoning.value !== undefined) {
    request.reasoningEffort = overrideReasoning.value;
  }
  message.value = '';
  excerpt.value = undefined;
  error.value = '';
  status.value = 'assistant.thinking';
  pending.value = true;
  try {
    await invoke('run_agent_loop', { request, onEvent });
  } catch (failure) {
    error.value = assistantErrorKey(failure);
    if (!turn.response && !turn.suggestions.length && !turn.thinking) {
      turns.value.pop();
      message.value = text;
      excerpt.value = request.excerpt as string | undefined;
    }
  } finally {
    onEvent.onmessage = () => {};
    pending.value = false;
    stopping.value = false;
    status.value = '';
  }
};

const stop = async () => {
  if (stopping.value || !pending.value) return;
  stopping.value = true;
  try {
    await invoke('cancel_agent_loop', { sessionId: props.session.id });
  } catch (failure) {
    error.value = assistantErrorKey(failure);
    stopping.value = false;
  }
};

const insert = async (command: string) => {
  if (!connected.value || inserting.value) return;
  inserting.value = true;
  error.value = '';
  try {
    await props.insertCommand(props.session.id, command);
    status.value = 'assistant.inserted';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    inserting.value = false;
  }
};

const copy = async (command: string) => {
  error.value = '';
  try {
    await navigator.clipboard.writeText(command);
    status.value = 'assistant.copied';
  } catch {
    error.value = 'assistant.copyFailed';
  }
};
</script>

<style scoped>
.assistant-panel,
.assistant-composer {
  display: grid;
  gap: 10px;
}
.assistant-panel {
  padding: 12px 14px;
}
.assistant-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 6px 10px;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}
.assistant-meta-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-inline-start: auto;
}
.assistant-panel a {
  color: hsl(var(--primary-text));
  font-size: 12px;
}
.assistant-thread {
  display: grid;
  gap: 12px;
  padding: 0;
  list-style: none;
}
.assistant-thread li {
  display: grid;
  gap: 8px;
  border-block-end: 1px solid hsl(var(--border));
  padding-block-end: 10px;
}
.assistant-question {
  font-weight: 600;
}
.assistant-response,
.assistant-question {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
.assistant-thinking {
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding: 6px 8px;
}
.assistant-thinking-body {
  margin-top: 6px;
  max-height: 10rem;
  overflow-y: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}
.assistant-empty,
.assistant-status {
  color: hsl(var(--muted-foreground));
}
.assistant-composer textarea {
  width: 100%;
  resize: vertical;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
  padding: 8px;
}
.assistant-composer-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.assistant-excerpt pre {
  max-height: 12rem;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}
.suggestion {
  display: grid;
  gap: 6px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  padding: 8px;
  overflow-wrap: anywhere;
}
.suggestion code {
  user-select: text;
}
.assistant-notice {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 4px 10px;
}
.assistant-notice a {
  text-decoration: underline;
  text-underline-offset: 2px;
}
.assistant-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
</style>
