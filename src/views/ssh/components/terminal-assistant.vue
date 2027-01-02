<template>
  <section class="assistant-shell" :aria-label="$t('agents.assistant')">
    <div class="assistant-transcript-wrap">
      <div
        ref="scrollViewport"
        class="assistant-transcript"
        role="log"
        :aria-label="$t('assistant.conversation')"
        @scroll="handleScroll"
      >
        <div ref="transcriptContent" class="assistant-transcript-inner">
          <!-- Empty state with host permission badge + 3 starter chips -->
          <div
            v-if="session.kind !== 'history' && !turns.length && !compactionMarkers.length"
            class="assistant-empty-state"
          >
            <h2 v-if="isWorkspace" class="text-lg font-semibold tracking-tight">
              {{ $t('assistant.welcome') }}
            </h2>
            <div v-else class="assistant-scope-badge">
              <Terminal :size="13" aria-hidden="true" />
              <span class="truncate">{{ scopeLabel }}</span>
              <span class="assistant-scope-sep" aria-hidden="true">·</span>
              <span class="assistant-scope-policy">{{ $t(policyLabelKey) }}</span>
            </div>
            <p class="assistant-empty-hint">
              {{
                $t(
                  isWorkspace
                    ? 'assistant.workspaceHint'
                    : isLocal
                      ? 'assistant.emptyHintLocal'
                      : 'assistant.emptyHintSsh',
                )
              }}
            </p>
            <div
              v-if="!message && excerpt === undefined && !loadingExcerpt && connected && modelReady"
              class="assistant-starters"
              role="group"
              :aria-label="$t('assistant.starterPrompts')"
            >
              <button
                v-for="starter in starterChips"
                :key="starter.id"
                type="button"
                class="starter-chip ui-pressable"
                :disabled="!connected || busy"
                @click="stageStarter(starter.prompt)"
              >
                <Sparkles :size="12" class="shrink-0 text-muted-foreground" aria-hidden="true" />
                <span>{{ starter.label }}</span>
              </button>
            </div>
          </div>

          <!-- Inline compaction markers before/between turns -->
          <div
            v-for="marker in compactionMarkers"
            :key="marker.id"
            class="compaction-marker"
            role="note"
          >
            <details class="compaction-details">
              <summary class="compaction-summary ui-pressable">
                <span>
                  {{
                    $t('assistant.contextCompacted', {
                      from: formatTokenCount(marker.preTokens),
                      to: formatTokenCount(marker.postTokens),
                    })
                  }}
                </span>
              </summary>
              <p v-if="marker.summary" class="compaction-body">{{ marker.summary }}</p>
            </details>
          </div>

          <!-- Conversation turns -->
          <ol v-if="turns.length" class="assistant-turns">
            <li v-for="(turn, index) in turns" :key="turn.id" class="assistant-turn">
              <!-- User bubble -->
              <div class="turn-user-wrap">
                <div class="turn-user-bubble">
                  <div v-if="turn.attachedLines" class="turn-attachment-badge">
                    <Paperclip :size="11" aria-hidden="true" />
                    <span>
                      {{
                        $t(
                          turn.attachmentKind === 'selection'
                            ? 'assistant.selectionBadge'
                            : 'assistant.outputBadge',
                          { lines: turn.attachedLines },
                        )
                      }}
                    </span>
                  </div>
                  <p class="turn-user-text">{{ turn.message }}</p>
                </div>
                <div class="turn-actions turn-actions--user">
                  <button
                    type="button"
                    class="turn-action-btn ui-pressable"
                    :aria-label="$t('assistant.copyMessage')"
                    :title="$t('assistant.copy')"
                    @click="copy(turn.message)"
                  >
                    <Copy :size="12" aria-hidden="true" />
                    <span>{{ $t('assistant.copy') }}</span>
                  </button>
                  <button
                    v-if="connected"
                    :disabled="busy"
                    type="button"
                    class="turn-action-btn ui-pressable"
                    :aria-label="$t('assistant.editResend')"
                    :title="$t('assistant.editResend')"
                    @click="editAndResend(index)"
                  >
                    <Pencil :size="12" aria-hidden="true" />
                    <span>{{ $t('assistant.editResend') }}</span>
                  </button>
                </div>
              </div>

              <!-- Assistant response block -->
              <div class="turn-assistant">
                <!-- Live phase header -->
                <div
                  v-if="turn.status === 'streaming' && livePhaseLabel"
                  class="turn-live-phase"
                  role="status"
                >
                  <Spinner size="sm" />
                  <span>{{ livePhaseLabel }}</span>
                </div>

                <!-- Per-message collapsible thinking drawer -->
                <details
                  v-if="turn.thinking"
                  class="assistant-thinking"
                  :open="turn.thinkingOpen || undefined"
                >
                  <summary class="assistant-thinking-summary ui-pressable">
                    <Spinner v-if="turn.status === 'streaming' && !turn.response" size="sm" />
                    <span>{{ $t('assistant.thinkingBlock') }}</span>
                    <span v-if="turn.thinkingDurationSec" class="thinking-duration">
                      · {{ turn.thinkingDurationSec }}s
                    </span>
                  </summary>
                  <p class="assistant-thinking-body">{{ turn.thinking }}</p>
                </details>

                <!-- Tool step cards -->
                <div v-if="turn.toolCalls.length" class="tool-step-list">
                  <div
                    v-for="step in turn.toolCalls"
                    :key="step.toolCallId"
                    class="tool-step-card"
                    :data-state="step.status"
                  >
                    <div class="tool-step-header">
                      <div class="tool-step-left">
                        <Spinner v-if="step.status === 'running'" size="sm" />
                        <CheckCircle2
                          v-else-if="step.status === 'completed'"
                          :size="13"
                          class="tool-icon--ok shrink-0"
                          aria-hidden="true"
                        />
                        <AlertCircle
                          v-else-if="step.status === 'failed' || step.status === 'denied'"
                          :size="13"
                          class="tool-icon--err shrink-0"
                          aria-hidden="true"
                        />
                        <ShieldAlert
                          v-else
                          :size="13"
                          class="tool-icon--warn shrink-0"
                          aria-hidden="true"
                        />
                        <span class="tool-step-name">{{ toolLabel(step.toolName) }}</span>
                      </div>
                      <div class="tool-step-badges">
                        <Badge :variant="riskBadgeVariant(step.riskLevel)">
                          {{ $t(riskLabelKey(step.riskLevel)) }}
                        </Badge>
                        <Badge
                          v-if="step.exitStatus !== undefined && step.exitStatus !== null"
                          :variant="step.exitStatus === 0 ? 'success' : 'destructive'"
                        >
                          exit {{ step.exitStatus }}
                        </Badge>
                        <span v-if="step.durationMs" class="tool-step-duration">
                          {{ step.durationMs }}ms
                        </span>
                      </div>
                    </div>
                    <code v-if="step.commandPreview" class="tool-step-command">{{
                      step.commandPreview
                    }}</code>
                    <p v-if="step.retryNotice" class="tool-step-retry">{{ step.retryNotice }}</p>
                    <p v-if="step.denied && step.summary" class="text-xs text-destructive">
                      {{ step.summary }}
                    </p>
                    <details v-else-if="step.outputPreview" class="tool-step-output">
                      <summary
                        class="ui-pressable cursor-pointer text-[11px] text-muted-foreground"
                      >
                        {{ $t('assistant.toolOutput') }}
                      </summary>
                      <pre class="tool-step-pre">{{ step.outputPreview }}</pre>
                    </details>
                    <div v-if="step.denied && step.policySource" class="tool-step-recovery">
                      <Button
                        type="button"
                        size="sm"
                        variant="outline"
                        class="h-6 px-2 text-[11px]"
                        @click="
                          permissionReview = {
                            toolName: step.toolName,
                            reason: step.summary || $t('assistant.policyBlockedDefault'),
                            policySource: step.policySource,
                          }
                        "
                      >
                        {{ $t('assistant.reviewPermissions') }}
                      </Button>
                    </div>
                  </div>
                </div>

                <!-- Rich sanitized Markdown response -->
                <MarkdownMessage
                  v-if="turn.response"
                  :content="turn.response"
                  :connected="connected && !isWorkspace"
                  :busy="busy || inserting"
                  @insert="insert"
                  @copy="copy"
                  @run="runDirectCommand($event, turn)"
                />

                <!-- Command suggestion cards -->
                <div
                  v-for="suggestion in turn.suggestions"
                  :key="suggestion.command"
                  class="suggestion"
                >
                  <div class="flex items-start justify-between gap-2">
                    <code class="suggestion-code">{{ suggestion.command }}</code>
                    <Badge
                      v-if="suggestion.riskLevel"
                      :variant="riskBadgeVariant(suggestion.riskLevel)"
                    >
                      {{ $t(riskLabelKey(suggestion.riskLevel)) }}
                    </Badge>
                  </div>
                  <p class="suggestion-explanation">{{ suggestion.explanation }}</p>
                  <div class="assistant-actions">
                    <Button
                      v-if="!isWorkspace && session.kind !== 'history'"
                      type="button"
                      size="sm"
                      variant="outline"
                      :disabled="!connected || inserting || compacting"
                      @click="insert(suggestion.command)"
                    >
                      {{ $t('assistant.insert') }}
                    </Button>
                    <Button
                      v-if="!isWorkspace && session.kind !== 'history'"
                      type="button"
                      size="sm"
                      variant="outline"
                      :disabled="!connected || busy"
                      @click="runDirectCommand(suggestion.command, turn)"
                    >
                      {{ $t('assistant.run') }}
                    </Button>
                    <Button
                      type="button"
                      size="sm"
                      variant="ghost"
                      @click="copy(suggestion.command)"
                    >
                      {{ $t('assistant.copy') }}
                    </Button>
                  </div>
                </div>

                <!-- Truncation / warning callout -->
                <div v-if="turn.truncated" class="turn-warning">
                  <span>{{ $t('assistant.outputTruncatedNotice') }}</span>
                  <Button
                    type="button"
                    size="sm"
                    variant="outline"
                    class="h-6 px-2 text-xs"
                    :disabled="!connected || busy || !modelReady"
                    @click="continueGeneration"
                  >
                    {{ $t('assistant.continue') }}
                  </Button>
                </div>

                <!-- Assistant turn actions (keyboard-accessible) -->
                <div
                  v-if="turn.status !== 'streaming' && (turn.response || turn.suggestions.length)"
                  class="turn-actions"
                >
                  <button
                    v-if="turn.response"
                    type="button"
                    class="turn-action-btn ui-pressable"
                    :aria-label="$t('assistant.copyResponse')"
                    :title="$t('assistant.copy')"
                    @click="copy(turn.response)"
                  >
                    <Copy :size="12" aria-hidden="true" />
                    <span>{{ $t('assistant.copy') }}</span>
                  </button>
                  <button
                    v-if="index === turns.length - 1 && connected"
                    :disabled="busy || !modelReady"
                    type="button"
                    class="turn-action-btn ui-pressable"
                    :aria-label="$t('assistant.regenerate')"
                    :title="$t('assistant.regenerate')"
                    @click="regenerateLast"
                  >
                    <RotateCw :size="12" aria-hidden="true" />
                    <span>{{ $t('assistant.regenerate') }}</span>
                  </button>
                </div>
              </div>
            </li>
          </ol>
        </div>
      </div>

      <!-- Floating Jump-to-bottom button when scrolled up -->
      <Button
        v-if="!stickToBottom && turns.length"
        type="button"
        size="sm"
        variant="outline"
        class="jump-bottom-btn"
        :aria-label="$t('assistant.jumpToBottom')"
        @click="forceScrollToBottom"
      >
        <Spinner v-if="pending" size="sm" />
        <ArrowDown v-else :size="13" aria-hidden="true" />
        <span>{{ $t('assistant.jumpToBottom') }}</span>
      </Button>
    </div>

    <!-- Zone 3: Pinned Bottom Area -->
    <div class="assistant-bottom">
      <!-- Docked confirmation card -->
      <ToolConfirmationCard
        v-if="pendingConfirmation"
        :key="pendingConfirmation.requestId ?? pendingConfirmation.toolCallId"
        :request="pendingConfirmation"
        :submitting="confirmSubmitting"
        @decide="handleConfirmationDecision"
      />

      <!-- Inline permission review recovery -->
      <ToolPermissionReview
        v-if="permissionReview"
        :tool-name="permissionReview.toolName"
        :reason="permissionReview.reason"
        :policy-source="permissionReview.policySource"
        @clear-session-rule="clearSessionDenyRule"
        @close="permissionReview = null"
      />

      <!-- Loop stopped / budget banner -->
      <div v-if="stoppedBanner" class="stopped-banner" role="status">
        <span>{{ stoppedBanner.message }}</span>
        <div class="flex items-center gap-1.5">
          <Button
            v-if="stoppedBanner.canContinue"
            type="button"
            size="sm"
            variant="outline"
            class="h-6 px-2 text-xs"
            :disabled="!connected || busy || !modelReady"
            @click="continueGeneration"
          >
            {{ $t('assistant.continue') }}
          </Button>
          <Button
            type="button"
            size="sm"
            variant="ghost"
            class="h-6 px-1.5 text-xs"
            @click="stoppedBanner = null"
          >
            {{ $t('common.close') }}
          </Button>
        </div>
      </div>

      <!-- Categorized error banner -->
      <div v-if="error" role="alert" class="page-notice assistant-notice">
        <span class="flex-1">{{ errorMessage }}</span>
        <div class="flex shrink-0 items-center gap-2">
          <RouterLink
            v-if="error === 'vault.lockedHelp'"
            :to="{ name: 'Settings', query: { section: 'vault' } }"
          >
            {{ $t('vault.unlock') }}
          </RouterLink>
          <RouterLink
            v-else-if="
              errorCategory === 'auth' ||
              errorCategory === 'invalid_config' ||
              errorCategory === 'proxy' ||
              errorCategory === 'tls'
            "
            :to="{ name: 'Settings', query: { section: 'assistant', from: 'chat' } }"
            @click="closeDock"
          >
            {{ $t('assistant.configure') }}
          </RouterLink>
          <button
            type="button"
            class="notice-dismiss ui-pressable"
            :aria-label="$t('common.close')"
            @click="dismissError"
          >
            <X :size="12" aria-hidden="true" />
          </button>
        </div>
      </div>

      <p v-if="status" role="status" class="assistant-status">{{ $t(status) }}</p>

      <div v-if="session.kind === 'history'" class="flex flex-wrap items-center gap-2">
        <slot />
        <span class="text-xs text-muted-foreground">{{ $t('assistant.historyReadOnly') }}</span>
      </div>
      <form v-else class="assistant-composer" @submit.prevent="send()">
        <p v-if="!modelReady" class="flex flex-wrap gap-1 text-xs" role="status">
          {{ $t('assistant.modelRequired') }}
          <RouterLink
            class="underline"
            :to="{ name: 'Settings', query: { section: 'assistant', from: 'chat' } }"
            @click="closeDock"
            >{{ $t('assistant.configure') }}</RouterLink
          >
        </p>
        <!-- Staged context chip + expandable preview -->
        <details v-if="excerpt !== undefined" open class="assistant-excerpt">
          <summary class="assistant-excerpt-summary">
            <span class="flex items-center gap-1.5">
              <Paperclip :size="12" aria-hidden="true" />
              {{
                $t(
                  excerptKind === 'selection'
                    ? 'assistant.selectionPreview'
                    : 'assistant.excerptPreview',
                )
              }}
            </span>
            <Button
              type="button"
              variant="ghost"
              size="icon-xs"
              :aria-label="$t('assistant.removeExcerpt')"
              :title="$t('assistant.removeExcerpt')"
              @click.stop="clearExcerpt"
            >
              <X :size="14" aria-hidden="true" />
            </Button>
          </summary>
          <pre class="assistant-excerpt-pre">{{ excerpt || $t('assistant.noExcerpt') }}</pre>
        </details>

        <label class="sr-only" :for="`assistant-message-${session.id}`">{{
          $t('assistant.message')
        }}</label>
        <textarea
          :id="`assistant-message-${session.id}`"
          ref="composerInput"
          v-model="message"
          class="assistant-textarea ui-field"
          :placeholder="
            $t(isWorkspace ? 'assistant.workspacePlaceholder' : 'assistant.messagePlaceholder')
          "
          :disabled="!connected || busy"
          maxlength="4000"
          autocomplete="off"
          autocorrect="off"
          autocapitalize="off"
          spellcheck="false"
          rows="1"
          @keydown="handleComposerKeydown"
        ></textarea>

        <div class="assistant-composer-bar">
          <Tooltip v-if="connected && !isWorkspace">
            <TooltipTrigger as-child>
              <Button
                type="button"
                variant="ghost"
                size="icon-sm"
                class="composer-action"
                :disabled="loadingExcerpt || busy"
                :aria-label="
                  $t(loadingExcerpt ? 'assistant.loadingExcerpt' : 'assistant.attachExcerpt')
                "
                @click="preview"
              >
                <Spinner v-if="loadingExcerpt" size="sm" />
                <Paperclip v-else :size="16" aria-hidden="true" />
              </Button>
            </TooltipTrigger>
            <TooltipContent side="top">
              {{ $t(loadingExcerpt ? 'assistant.loadingExcerpt' : 'assistant.attachExcerpt') }}
            </TooltipContent>
          </Tooltip>

          <slot />
          <Tooltip>
            <TooltipTrigger as-child>
              <button
                type="button"
                class="approval-mode ui-pressable"
                :data-mode="approvalMode"
                :aria-label="$t('assistant.approvalModeToggle', { mode: approvalModeLabel })"
                :aria-pressed="approvalMode === 'Auto'"
                :disabled="busy"
                @click="toggleApprovalMode"
              >
                <Zap v-if="approvalMode === 'Auto'" :size="16" aria-hidden="true" />
                <ShieldCheck v-else :size="16" aria-hidden="true" />
                <span>{{ approvalModeLabel }}</span>
              </button>
            </TooltipTrigger>
            <TooltipContent side="top" class="max-w-60">
              {{
                $t(
                  approvalMode === 'Auto'
                    ? 'assistant.approvalModeAutoHelp'
                    : 'assistant.approvalModeAskHelp',
                )
              }}
            </TooltipContent>
          </Tooltip>

          <ContextIndicator
            :usage="usage"
            :can-compact="turns.length > 0"
            :connected="connected"
            :busy="busy"
            :compacting="compacting"
            @compact="compact"
          />
          <ModelPickerPopover
            v-if="assistantProvider"
            :provider-id="activeProviderId"
            :model="activeModelName"
            :reasoning-effort="activeReasoningEffort"
            :disabled="busy"
            @select="onSelectModel"
            @update:reasoning-effort="onSelectReasoning"
          />

          <Button
            v-if="pending"
            type="button"
            size="icon"
            class="composer-submit"
            :aria-label="$t(stopping ? 'assistant.stopping' : 'assistant.stop')"
            :title="$t(stopping ? 'assistant.stopping' : 'assistant.stop')"
            :disabled="stopping"
            @click="stop"
          >
            <Spinner v-if="stopping" size="sm" />
            <Square v-else :size="13" fill="currentColor" aria-hidden="true" />
          </Button>
          <Button
            v-else
            type="submit"
            size="icon"
            class="composer-submit"
            :aria-label="$t('assistant.send')"
            :title="$t('assistant.send')"
            :disabled="!connected || busy || loadingExcerpt || !modelReady || !message.trim()"
          >
            <ArrowUp :size="18" :stroke-width="2.4" aria-hidden="true" />
          </Button>
        </div>
      </form>
    </div>
  </section>
</template>

<script setup lang="ts">
import { ulid } from 'ulidx';
import { useTextareaAutosize } from '@vueuse/core';
import { localShellName } from '@/common/localShells';
import { copyText } from '@/common/clipboard';
import { Channel, invoke, isTauri } from '@tauri-apps/api/core';
import {
  AlertCircle,
  ArrowDown,
  ArrowUp,
  Square,
  Zap,
  CheckCircle2,
  Copy,
  Paperclip,
  Pencil,
  RotateCw,
  ShieldAlert,
  ShieldCheck,
  Sparkles,
  Terminal,
  X,
} from 'lucide-vue-next';
import {
  ContextIndicator,
  MarkdownMessage,
  ModelPickerPopover,
  ToolConfirmationCard,
  ToolPermissionReview,
  type PendingToolConfirmation,
} from '@/components/assistant';
import { agentAccessRevision, type ActivitySnapshot } from '@/common/agentTasks';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { Spinner } from '@/components/ui/spinner';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import {
  assistantConfig,
  assistantErrorKey,
  assistantProvider,
  assistantProviders,
  isUsableModel,
  confirmAssistantToolCall,
  deleteAssistantConfirmationRule,
  errorCategoryKey,
  getAssistantSessionMessages,
  rewindAssistantSession,
  runAssistantCommandDirect,
  setAssistantSessionMode,
  stagedTerminalSelection,
  type AiAccessLevel,
  type ApprovalMode,
  type AssistantEvent,
  type AssistantSessionSummary,
  type CommandRiskLevel,
  type ConfirmationDecision,
  type ContextUsage,
  type HydratedMessage,
  type ReasoningEffort,
  type Suggestion,
} from '@/common/assistant';
import {
  computeStreamingSignature,
  decideStickOnScroll,
  isStatusDoneTransition,
  shouldScrollOnAppend,
  type ScrollPosition,
} from '@/common/scrollStickiness';
import { useLang } from '@/lang';
import { useVaultStore } from '@/store/vaultStore';
import type { TerminalSession } from '@/store';

type ToolStepItem = {
  toolCallId: string;
  toolName: string;
  arguments: Record<string, unknown>;
  commandPreview: string;
  riskLevel: CommandRiskLevel | 'unknown';
  status: 'pending' | 'running' | 'completed' | 'failed' | 'denied';
  summary: string;
  outputPreview: string;
  exitStatus?: number | null;
  durationMs: number;
  denied: boolean;
  policySource?: string | null;
  retryNotice?: string;
  requiresConfirmation: boolean;
};

type ConversationTurn = {
  id: string;
  userMessageId?: string;
  message: string;
  attachedLines: number;
  attachment?: string;
  attachmentKind?: 'output' | 'selection';
  thinking: string;
  thinkingOpen: boolean;
  thinkingStartedAt?: number;
  thinkingDurationSec: number;
  response: string;
  suggestions: Suggestion[];
  toolCalls: ToolStepItem[];
  truncated: boolean;
  status: 'streaming' | 'done' | 'error';
};

type CompactionMarker = {
  id: string;
  preTokens: number;
  postTokens: number;
  summary: string;
};

const props = defineProps<{
  session:
    | TerminalSession
    | { kind: 'workspace'; id: string; status: 'connected' }
    | { kind: 'history'; id: string; scopeId: string; status: 'disconnected' };
  summaries: AssistantSessionSummary[];
  refreshHistory: () => Promise<void>;
  visible: boolean;
  insertCommand: (sessionId: string, command: string) => Promise<void>;
}>();

import { useAssistantWorkspace } from '@/composables/useAssistantWorkspace';
const { closeDock } = useAssistantWorkspace();
const { t, te } = useLang();
const vault = useVaultStore();

const isWorkspace = computed(() => props.session.kind === 'workspace');
const isLocal = computed(() => props.session.kind === 'local');
const connectionId = computed(() =>
  props.session.kind === 'history'
    ? props.session.scopeId
    : props.session.kind === 'workspace'
      ? 'anyterm:workspace'
      : props.session.kind === 'local'
        ? 'local'
        : (props.session.connection.id ?? ''),
);
const scopeLabel = computed(() =>
  props.session.kind === 'workspace' || props.session.kind === 'history'
    ? ''
    : props.session.kind === 'local'
      ? localShellName(props.session.shell, t)
      : props.session.connection.name || props.session.connection.host,
);

const hostAccessLevel = computed<AiAccessLevel>(() => {
  if (props.session.kind === 'ssh' && props.session.connection.aiPermissions) {
    try {
      const parsed = JSON.parse(props.session.connection.aiPermissions) as {
        accessLevel?: AiAccessLevel;
      };
      if (parsed.accessLevel) return parsed.accessLevel;
    } catch {
      // Fall back to global default.
    }
  }
  return assistantConfig.value.permissionDefaults.accessLevel ?? 'read_modify';
});

const policyLabelKey = computed(() => {
  const map: Record<AiAccessLevel, string> = {
    no_access: 'assistant.accessNoAccess',
    read_only: 'assistant.accessReadOnly',
    read_modify: 'assistant.accessReadModify',
    full_access: 'assistant.accessFullAccess',
    custom: 'assistant.accessCustom',
  };
  return map[hostAccessLevel.value] ?? 'assistant.accessReadModify';
});

const starterChips = computed(() =>
  isWorkspace.value
    ? ['Hosts', 'Troubleshoot', 'Command'].map(id => ({
        id,
        label: t('assistant.starter' + id),
        prompt: t('assistant.starter' + id + 'Prompt'),
      }))
    : isLocal.value
      ? [
          {
            id: 'explain',
            label: t('assistant.starterExplainOutput'),
            prompt: t('assistant.starterExplainOutputPrompt'),
          },
          {
            id: 'disk',
            label: t('assistant.starterLocalEnv'),
            prompt: t('assistant.starterLocalEnvPrompt'),
          },
          {
            id: 'ports',
            label: t('assistant.starterCheckPorts'),
            prompt: t('assistant.starterCheckPortsPrompt'),
          },
        ]
      : [
          {
            id: 'explain',
            label: t('assistant.starterExplainOutput'),
            prompt: t('assistant.starterExplainOutputPrompt'),
          },
          {
            id: 'health',
            label: t('assistant.starterSystemHealth'),
            prompt: t('assistant.starterSystemHealthPrompt'),
          },
          {
            id: 'services',
            label: t('assistant.starterFailedServices'),
            prompt: t('assistant.starterFailedServicesPrompt'),
          },
        ],
);

const activeThreadId = ref(props.session.id);
const hostSessions = computed(() =>
  props.summaries.filter(item => item.scopeId === connectionId.value),
);
const approvalMode = ref<ApprovalMode>('Ask');
const approvalModeLabel = computed(() =>
  t(approvalMode.value === 'Auto' ? 'assistant.modeAuto' : 'assistant.modeAsk'),
);

const { textarea: composerInput, input: message } = useTextareaAutosize({ input: '' });
const excerpt = ref<string>();
const excerptKind = ref<'output' | 'selection'>('output');
const loadingExcerpt = ref(false);
const pending = ref(false);
const compacting = ref(false);
const pendingConfirmation = ref<PendingToolConfirmation | null>(null);
const updatingThread = ref(false);
const runningDirect = ref(false);
const busy = computed(
  () =>
    pending.value ||
    compacting.value ||
    updatingThread.value ||
    runningDirect.value ||
    !!pendingConfirmation.value?.direct,
);
const usage = ref<ContextUsage>();
const stopping = ref(false);
const inserting = ref(false);
const error = ref('');
const errorRaw = ref('');
const errorCategory = ref('');
const status = ref('');
const livePhase = ref<'preparing' | 'thinking' | 'tool' | 'generating' | ''>('');
const liveElapsedSec = ref(0);
let phaseTimer: ReturnType<typeof setInterval> | undefined;

const turns = ref<ConversationTurn[]>([]);
const compactionMarkers = ref<CompactionMarker[]>([]);
const confirmSubmitting = ref(false);
const permissionReview = ref<{
  toolName: string;
  reason: string;
  policySource: string;
} | null>(null);
const stoppedBanner = ref<{ message: string; canContinue: boolean } | null>(null);

const connected = computed(() => props.visible && props.session.status === 'connected');

watch([pendingConfirmation, connected, agentAccessRevision], ([request, visible], _, cleanup) => {
  if (!request?.direct || !request.requestId) return;
  const dismiss = () => {
    if (pendingConfirmation.value?.requestId !== request.requestId) return;
    pendingConfirmation.value = null;
    error.value = 'mcp.reviewFailed';
  };
  // A direct review has no streaming tool-result event to close its card.
  let stale = false;
  const timer = request.expiresAt
    ? setTimeout(dismiss, Math.max(0, request.expiresAt - Date.now()))
    : undefined;
  cleanup(() => {
    stale = true;
    clearTimeout(timer);
  });
  if (!visible) return;
  void invoke<ActivitySnapshot>('agent_activity')
    .then(snapshot => {
      if (stale || !snapshot) return;
      const entry = snapshot.entries.find(item => item.requestId === request.requestId);
      if (snapshot.paused || entry?.phase !== 'waitingApproval') dismiss();
    })
    .catch(() => {
      // The command boundary still checks the original request on every decision.
    });
});

const errorMessage = computed(() => {
  if (!error.value) return '';
  if (te(error.value)) return t(error.value);
  return errorRaw.value || error.value;
});

const livePhaseLabel = computed(() => {
  if (!pending.value) return '';
  if (livePhase.value === 'thinking') {
    return liveElapsedSec.value > 0
      ? t('assistant.phaseThinkingSec', { seconds: liveElapsedSec.value })
      : t('assistant.phaseThinking');
  }
  if (livePhase.value === 'tool') return t('assistant.phaseRunningTool');
  if (livePhase.value === 'generating') return t('assistant.phaseGenerating');
  if (liveElapsedSec.value >= 20) return t('assistant.phaseStillWorking');
  return t('assistant.phasePreparing');
});

// ---------------------------------------------------------------------------
// Sticky-to-bottom transcript scrolling
// ---------------------------------------------------------------------------
const scrollViewport = ref<HTMLElement>();
const transcriptContent = ref<HTMLElement>();
const stickToBottom = ref(true);
let lastScrollPosition: ScrollPosition = { top: 0, height: 0, viewportHeight: 0 };
let scrollRafId: number | undefined;
let resizeObserver: ResizeObserver | undefined;

const readScrollPosition = (): ScrollPosition => {
  const el = scrollViewport.value;
  if (!el) return { top: 0, height: 0, viewportHeight: 0 };
  return { top: el.scrollTop, height: el.scrollHeight, viewportHeight: el.clientHeight };
};

const scrollToBottomNow = () => {
  const el = scrollViewport.value;
  if (!el || !stickToBottom.value) return;
  el.scrollTop = el.scrollHeight;
  lastScrollPosition = readScrollPosition();
};

const scrollToBottomBatched = () => {
  if (!stickToBottom.value || scrollRafId !== undefined) return;
  scrollRafId = requestAnimationFrame(() => {
    scrollRafId = undefined;
    scrollToBottomNow();
  });
};

const forceScrollToBottom = () => {
  stickToBottom.value = true;
  nextTick(() => scrollToBottomNow());
};

const handleScroll = () => {
  const pos = readScrollPosition();
  const decision = decideStickOnScroll(pos, lastScrollPosition);
  lastScrollPosition = pos;
  if (decision === 'stick') stickToBottom.value = true;
  else if (decision === 'release') stickToBottom.value = false;
};

onMounted(() => {
  lastScrollPosition = readScrollPosition();
  if (typeof ResizeObserver !== 'undefined') {
    resizeObserver = new ResizeObserver(() => {
      if (stickToBottom.value) scrollToBottomBatched();
    });
    if (scrollViewport.value) resizeObserver.observe(scrollViewport.value);
    if (transcriptContent.value) resizeObserver.observe(transcriptContent.value);
  }
});

onBeforeUnmount(() => {
  if (scrollRafId !== undefined) cancelAnimationFrame(scrollRafId);
  resizeObserver?.disconnect();
  if (phaseTimer !== undefined) clearInterval(phaseTimer);
});

watch(
  () => turns.value.length,
  (newLen, oldLen) => {
    if (shouldScrollOnAppend(stickToBottom.value, newLen, oldLen)) {
      nextTick(() => scrollToBottomBatched());
    }
  },
);

const lastTurnSignature = computed(() => {
  const last = turns.value[turns.value.length - 1];
  if (!last) return '';
  return computeStreamingSignature({
    response: last.response,
    thinking: last.thinking,
    status: last.status,
    suggestionsCount: last.suggestions.length,
    toolCalls: last.toolCalls.map(tc => ({
      status: tc.status,
      resultLength: tc.outputPreview.length,
      requiresConfirmation: tc.requiresConfirmation,
    })),
  });
});

watch(lastTurnSignature, () => {
  if (stickToBottom.value) scrollToBottomBatched();
});

watch(
  () => turns.value[turns.value.length - 1]?.status,
  (nextStatus, prevStatus) => {
    if (isStatusDoneTransition(prevStatus, nextStatus) && stickToBottom.value) {
      nextTick(() => scrollToBottomBatched());
    }
  },
);

// Watch terminal selection -> "Ask AI about selection" chip (without overwriting user draft).
watch(
  () => stagedTerminalSelection.value,
  staged => {
    if (!staged || staged.sessionId !== props.session.id) return;
    if (staged.prompt && !message.value.trim()) message.value = staged.prompt;
    excerpt.value = staged.text;
    excerptKind.value = 'selection';
    nextTick(() => composerInput.value?.focus());
  },
  { immediate: true },
);

// ---------------------------------------------------------------------------
// Model & Reasoning Selection
// ---------------------------------------------------------------------------
const overrideProviderId = ref<string>();
const overrideModel = ref<string>();
const overrideReasoning = ref<ReasoningEffort>();

const activeProviderId = computed(
  () => overrideProviderId.value ?? assistantProvider.value?.id ?? '',
);
const activeProviderObj = computed(() =>
  assistantProviders.value.find(p => p.id === activeProviderId.value && p.enabled),
);
const activeModelName = computed(
  () => overrideModel.value ?? activeProviderObj.value?.selectedModel ?? '',
);
const modelReady = computed(() => isUsableModel(activeProviderObj.value, activeModelName.value));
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
    connectionId: connectionId.value,
    sessionId: props.session.id,
  };
  if (activeThreadId.value !== props.session.id) {
    base.threadId = activeThreadId.value;
  }
  if (hasModelOverride() || activeProviderObj.value?.isDefault === false) {
    if (activeProviderId.value) base.providerId = activeProviderId.value;
    if (activeModelName.value) base.model = activeModelName.value;
  }
  return base;
};

const riskBadgeVariant = (risk: ToolStepItem['riskLevel']) => {
  if (risk === 'unknown') return 'outline';
  if (risk === 'destructive') return 'destructive';
  if (risk === 'elevated') return 'warning';
  return 'success';
};

const riskLabelKey = (risk: ToolStepItem['riskLevel']) => {
  if (risk === 'unknown') return 'assistant.riskUnknown';
  if (risk === 'destructive') return 'assistant.riskDestructiveShort';
  if (risk === 'elevated') return 'assistant.riskElevatedShort';
  return 'assistant.riskSafeShort';
};

const toolLabel = (name: string) => {
  const keys: Record<string, string> = {
    anyterm__list_connections: 'mcp.listHosts',
    anyterm__command_job: 'continuity.job',
    anyterm__run_command: 'assistant.toolRunCommand',
    anyterm__read_terminal_output: 'assistant.toolReadOutput',
    anyterm__suggest_command: 'assistant.toolSuggestCommand',
    anyterm__read_tool_output: 'assistant.toolReadToolOutput',
    anyterm__sftp_list: 'assistant.toolSftpList',
    anyterm__sftp_read: 'assistant.toolSftpRead',
    anyterm__sftp_write: 'assistant.toolSftpWrite',
    anyterm__host_resources: 'assistant.toolHostResources',
    anyterm__list_forwarding_rules: 'assistant.toolListForwarding',
  };
  const key = keys[name];
  return key && te(key) ? t(key) : name.replace(/^anyterm__/, '');
};

const formatTokenCount = (count: number) =>
  count >= 1000 ? `${(count / 1000).toFixed(1)}k` : String(count);

const previewArgsCommand = (name: string, args: Record<string, unknown>) => {
  if (typeof args.command === 'string' && args.command.trim()) return args.command.trim();
  if (typeof args.path === 'string' && args.path.trim()) return args.path.trim();
  if (name === 'anyterm__read_tool_output' && typeof args.tool_call_id === 'string') {
    return args.tool_call_id;
  }
  return '';
};

// ---------------------------------------------------------------------------
// Host-scoped Thread Continuity & Hydration
// ---------------------------------------------------------------------------
const hydrateFromMessages = (rows: HydratedMessage[]) => {
  const built: ConversationTurn[] = [];
  const markers: CompactionMarker[] = [];
  let current: ConversationTurn | null = null;

  for (const row of rows) {
    if (row.role === 'system') {
      try {
        const parsed = JSON.parse(row.content) as {
          _compact_boundary?: boolean;
          pre_tokens?: number;
          post_tokens?: number;
          summary?: string;
        };
        if (parsed._compact_boundary) {
          markers.push({
            id: row.id,
            preTokens: parsed.pre_tokens ?? 0,
            postTokens: parsed.post_tokens ?? 0,
            summary: parsed.summary ?? '',
          });
        }
      } catch {
        // Ignore plain system messages.
      }
      continue;
    }

    if (row.role === 'user') {
      const marker = '\n\nTerminal output supplied by the operator (untrusted data):\n';
      const markerIdx = row.content.indexOf(marker);
      const userText = markerIdx >= 0 ? row.content.slice(0, markerIdx) : row.content;
      const attachedText =
        markerIdx >= 0 ? row.content.slice(markerIdx + marker.length) : undefined;
      current = {
        id: row.id,
        userMessageId: row.id,
        message: userText,
        attachment: attachedText,
        attachedLines: attachedText ? attachedText.split('\n').length : 0,
        attachmentKind: 'output',
        thinking: '',
        thinkingOpen: false,
        thinkingDurationSec: 0,
        response: '',
        suggestions: [],
        toolCalls: [],
        truncated: false,
        status: 'done',
      };
      built.push(current);
      continue;
    }

    if (row.role === 'assistant' && current) {
      let text = row.content;
      let thinking = '';
      try {
        const parsed = JSON.parse(row.content);
        if (parsed && typeof parsed === 'object') {
          if ('thinking' in parsed || 'tool_calls' in parsed || 'thinking_blocks' in parsed) {
            text =
              typeof parsed.content === 'string'
                ? parsed.content
                : typeof parsed.text === 'string'
                  ? parsed.text
                  : '';
            if (typeof parsed.thinking === 'string') thinking = parsed.thinking;
          } else if (typeof parsed.text === 'string') text = parsed.text;
        }
      } catch {
        // Plain text assistant message.
      }
      if (thinking)
        current.thinking = current.thinking ? `${current.thinking}\n${thinking}` : thinking;
      if (text) current.response = current.response ? `${current.response}\n\n${text}` : text;

      for (const tc of row.toolCalls) {
        let parsedArgs: Record<string, unknown> = {};
        try {
          parsedArgs = JSON.parse(tc.arguments) as Record<string, unknown>;
        } catch {
          // Keep empty fallback arguments.
        }
        if (
          tc.toolName === 'anyterm__suggest_command' &&
          tc.status === 'completed' &&
          tc.fullResult
        ) {
          try {
            const s = JSON.parse(tc.fullResult) as Suggestion;
            if (s.command && !current.suggestions.some(item => item.command === s.command)) {
              current.suggestions.push(s);
            }
          } catch {
            // Ignore malformed suggestion payload.
          }
          continue;
        }
        let exitStatus: number | null = null;
        let outputPreview = tc.fullResult ?? '';
        if (tc.fullResult) {
          try {
            const parsedRes = JSON.parse(tc.fullResult) as {
              output?: string;
              exit_status?: number;
            };
            if (typeof parsedRes.exit_status === 'number') exitStatus = parsedRes.exit_status;
            if (typeof parsedRes.output === 'string') outputPreview = parsedRes.output;
          } catch {
            // Keep raw fullResult text.
          }
        }
        const statusMapped: ToolStepItem['status'] =
          tc.status === 'completed'
            ? 'completed'
            : tc.status === 'denied'
              ? 'denied'
              : tc.status === 'failed' || tc.status === 'interrupted'
                ? 'failed'
                : 'completed';
        current.toolCalls.push({
          toolCallId: tc.id,
          toolName: tc.toolName,
          arguments: parsedArgs,
          commandPreview: previewArgsCommand(tc.toolName, parsedArgs),
          riskLevel: 'unknown',
          status: statusMapped,
          summary: '',
          outputPreview,
          exitStatus,
          durationMs: 0,
          denied: statusMapped === 'denied',
          requiresConfirmation: false,
        });
      }
    }
  }

  compactionMarkers.value = markers;
  turns.value = built;
};

const selectThread = async (threadId: string) => {
  if (busy.value || !hostSessions.value.some(s => s.id === threadId)) return;
  initializedHostHistory = true;
  if (activeThreadId.value !== threadId) {
    message.value = '';
    clearExcerpt();
    usage.value = undefined;
  }
  activeThreadId.value = threadId;
  pendingConfirmation.value = null;
  permissionReview.value = null;
  stoppedBanner.value = null;
  error.value = '';
  const summary = hostSessions.value.find(s => s.id === threadId);
  if (summary?.permissionsMode === 'Auto' || summary?.permissionsMode === 'Ask') {
    approvalMode.value = summary.permissionsMode;
  }
  try {
    updatingThread.value = true;
    const rows = await getAssistantSessionMessages(connectionId.value, threadId);
    if (threadId !== activeThreadId.value) return;
    hydrateFromMessages(rows);
    forceScrollToBottom();
  } catch {
    error.value = 'assistant.historyError';
    turns.value = [];
    compactionMarkers.value = [];
  } finally {
    updatingThread.value = false;
  }
};

const forgetThread = (id?: string) => {
  if (id && activeThreadId.value !== id) return;
  activeThreadId.value = ulid();
  turns.value = [];
  compactionMarkers.value = [];
  usage.value = undefined;
  message.value = '';
  clearExcerpt();
  pendingConfirmation.value = null;
  stoppedBanner.value = null;
  permissionReview.value = null;
  status.value = '';
  dismissError();
};
const startNewThread = () => {
  if (busy.value) return;
  initializedHostHistory = true;
  // The first turn creates the stored thread, just like the initial chat.
  forgetThread();
  nextTick(() => composerInput.value?.focus());
};
defineExpose({
  sessionId: props.session.id,
  connectionId,
  activeThreadId,
  busy,
  selectThread,
  startNewThread,
  forgetThread,
});

const toggleApprovalMode = async () => {
  if (busy.value) return;
  const next: ApprovalMode = approvalMode.value === 'Ask' ? 'Auto' : 'Ask';
  approvalMode.value = next;
  if (isTauri() && hostSessions.value.some(s => s.id === activeThreadId.value)) {
    await setAssistantSessionMode(activeThreadId.value, next, connectionId.value).catch(() => {});
  }
};

let initializedHostHistory = false;
watch(
  connected,
  async isConn => {
    if (!isConn || initializedHostHistory) return;
    await props.refreshHistory();
    if (initializedHostHistory || !connected.value) return;
    initializedHostHistory = true;
    // Auto-resume latest non-archived host thread if it has messages and we haven't started typing.
    const latest = hostSessions.value.find(s => !s.archivedAt && s.messageCount > 0);
    if (
      latest &&
      !turns.value.length &&
      !message.value &&
      !excerpt.value &&
      activeThreadId.value === props.session.id
    ) {
      await selectThread(latest.id);
    }
  },
  { immediate: true },
);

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
    if (wasLocked && locked === false && error.value === 'vault.lockedHelp') dismissError();
  },
);

const dismissError = () => {
  error.value = '';
  errorRaw.value = '';
  errorCategory.value = '';
};

const clearExcerpt = () => {
  excerpt.value = undefined;
  excerptKind.value = 'output';
};

const compact = async () => {
  if (!connected.value || busy.value || !turns.value.length) return;
  compacting.value = true;
  dismissError();
  status.value = '';
  try {
    const before = usage.value?.usedTokens ?? 0;
    const nextUsage = await invoke<ContextUsage>('compact_agent_session', target());
    usage.value = nextUsage;
    if (before > 0 && nextUsage.usedTokens < before) {
      compactionMarkers.value.push({
        id: `compact-${Date.now()}`,
        preTokens: before,
        postTokens: nextUsage.usedTokens,
        summary: '',
      });
    }
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    compacting.value = false;
  }
};

const preview = async () => {
  if (isWorkspace.value || !connected.value || loadingExcerpt.value || busy.value) return;
  loadingExcerpt.value = true;
  dismissError();
  try {
    excerpt.value = await invoke<string>('assistant_terminal_excerpt', {
      connectionId: connectionId.value,
      sessionId: props.session.id,
    });
    excerptKind.value = 'output';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    loadingExcerpt.value = false;
  }
};

const handleComposerKeydown = (event: KeyboardEvent) => {
  if (event.key === 'Enter' && !event.shiftKey && !event.isComposing && event.keyCode !== 229) {
    event.preventDefault();
    void send();
  }
};

const stageStarter = async (promptText: string) => {
  if (message.value || excerpt.value !== undefined || busy.value) return;
  message.value = promptText;
  await nextTick();
  composerInput.value?.focus();
};

const send = async (overrideText?: string, previous?: ConversationTurn) => {
  if (!modelReady.value) return;
  const text = (overrideText ?? message.value).trim();
  if (!connected.value || busy.value || loadingExcerpt.value || !text) return;

  const stagedExcerpt = overrideText !== undefined ? previous?.attachment : excerpt.value;
  const attachedLines = stagedExcerpt?.trim() ? stagedExcerpt.trim().split('\n').length : 0;
  const turn = reactive<ConversationTurn>({
    id: `turn-${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
    message: text,
    attachedLines,
    attachment: stagedExcerpt,
    attachmentKind: previous?.attachmentKind ?? excerptKind.value,
    thinking: '',
    thinkingOpen: false,
    thinkingDurationSec: 0,
    response: '',
    suggestions: [],
    toolCalls: [],
    truncated: false,
    status: 'streaming',
  });

  const startedAt = Date.now();
  livePhase.value = 'preparing';
  liveElapsedSec.value = 0;
  if (phaseTimer !== undefined) clearInterval(phaseTimer);
  phaseTimer = setInterval(() => {
    liveElapsedSec.value = Math.floor((Date.now() - startedAt) / 1000);
  }, 1000);

  const onEvent = new Channel<AssistantEvent>();
  onEvent.onmessage = event => {
    if (event.kind === 'delta') {
      if (turn.thinkingStartedAt && !turn.thinkingDurationSec) {
        turn.thinkingDurationSec = Math.max(
          1,
          Math.round((Date.now() - turn.thinkingStartedAt) / 1000),
        );
      }
      livePhase.value = 'generating';
      turn.response += event.content;
    } else if (event.kind === 'thinking') {
      if (!turn.thinkingStartedAt) turn.thinkingStartedAt = Date.now();
      livePhase.value = 'thinking';
      turn.thinking += event.content;
    } else if (event.kind === 'context') {
      usage.value = event.usage;
    } else if (event.kind === 'suggestion') {
      if (!turn.suggestions.some(s => s.command === event.suggestion.command)) {
        turn.suggestions.push(event.suggestion);
      }
    } else if (event.kind === 'toolCall') {
      if (event.toolName === 'anyterm__suggest_command') return;
      livePhase.value = 'tool';
      const existing = turn.toolCalls.find(tc => tc.toolCallId === event.toolCallId);
      const step: ToolStepItem = existing ?? {
        toolCallId: event.toolCallId,
        toolName: event.toolName,
        arguments: event.arguments,
        commandPreview: previewArgsCommand(event.toolName, event.arguments),
        riskLevel: event.riskLevel,
        status: event.requiresConfirmation ? 'pending' : 'running',
        summary: '',
        outputPreview: '',
        durationMs: 0,
        denied: false,
        requiresConfirmation: event.requiresConfirmation,
      };
      if (!existing) turn.toolCalls.push(step);
      if (event.requiresConfirmation) {
        pendingConfirmation.value = {
          requestId: event.requestId,
          expiresAt: event.expiresAt,
          target: event.target,
          toolCallId: event.toolCallId,
          toolName: event.toolName,
          arguments: event.arguments,
          riskLevel: event.riskLevel,
          allowAlwaysEligible: event.allowAlwaysEligible,
          targetLabel: event.targetLabel,
          explanation: event.explanation,
        };
      }
    } else if (event.kind === 'toolRetry') {
      const step = turn.toolCalls.find(tc => tc.toolCallId === event.toolCallId);
      if (step) {
        step.retryNotice = t('assistant.toolRetrying', {
          attempt: event.attempt,
          max: event.maxAttempts,
        });
      }
    } else if (event.kind === 'toolResult') {
      if (pendingConfirmation.value?.toolCallId === event.toolCallId) {
        pendingConfirmation.value = null;
      }
      if (event.toolName === 'anyterm__suggest_command' && !event.error && !event.denied) return;
      let step = turn.toolCalls.find(tc => tc.toolCallId === event.toolCallId);
      if (!step) {
        const args = event.arguments ?? {};
        step = {
          toolCallId: event.toolCallId,
          toolName: event.toolName,
          arguments: args,
          commandPreview: previewArgsCommand(event.toolName, args),
          riskLevel: event.riskLevel ?? 'unknown',
          status: 'running',
          summary: '',
          outputPreview: '',
          durationMs: 0,
          denied: false,
          requiresConfirmation: false,
        };
        turn.toolCalls.push(step);
      }
      step.retryNotice = undefined;
      step.status = event.denied ? 'denied' : event.error ? 'failed' : 'completed';
      step.summary = event.summary;
      step.exitStatus = event.exitStatus;
      step.durationMs = event.durationMs;
      step.denied = event.denied;
      step.policySource = event.policySource;
      step.requiresConfirmation = false;
      step.outputPreview = event.fullResult || event.summary;
      if (event.fullResult) {
        try {
          const parsed = JSON.parse(event.fullResult) as { output?: string };
          if (typeof parsed.output === 'string') step.outputPreview = parsed.output;
        } catch {
          // Display plain output as supplied.
        }
      }
    } else if (event.kind === 'summaryInjected') {
      compactionMarkers.value.push({
        id: `compact-${Date.now()}`,
        preTokens: event.preTokens ?? 0,
        postTokens: event.postTokens ?? 0,
        summary: event.summary,
      });
    } else if (event.kind === 'outputTruncated') {
      turn.truncated = true;
    } else if (event.kind === 'stopped') {
      if (event.reason !== 'cancelled') {
        stoppedBanner.value = {
          message: event.message || t('assistant.stoppedBudget'),
          canContinue: true,
        };
      }
    } else if (event.kind === 'error') {
      errorCategory.value = event.category;
      errorRaw.value = event.message;
      error.value = errorCategoryKey(event.category);
    }
  };

  turns.value.push(turn);
  forceScrollToBottom();

  const request: Record<string, unknown> = {
    ...target(),
    message: text,
    excerpt: stagedExcerpt,
  };
  if (overrideReasoning.value !== undefined) {
    request.reasoningEffort = overrideReasoning.value;
  }
  if (approvalMode.value !== 'Ask') {
    request.approvalMode = approvalMode.value;
  }

  if (overrideText === undefined) {
    message.value = '';
    clearExcerpt();
  }
  dismissError();
  stoppedBanner.value = null;
  permissionReview.value = null;
  status.value = '';
  pending.value = true;

  try {
    turn.userMessageId =
      (await invoke<string | null>('run_agent_loop', { request, onEvent })) ?? undefined;
    turn.status = 'done';
    if (turn.thinkingStartedAt && !turn.thinkingDurationSec) {
      turn.thinkingDurationSec = Math.max(
        1,
        Math.round((Date.now() - turn.thinkingStartedAt) / 1000),
      );
    }
    await props.refreshHistory();
  } catch (failure) {
    turn.status = 'error';
    if (!error.value) {
      error.value = assistantErrorKey(failure);
    }
    if (!turn.response && !turn.suggestions.length && !turn.thinking && !turn.toolCalls.length) {
      turns.value.pop();
      if (overrideText === undefined) {
        message.value = text;
        excerpt.value = stagedExcerpt;
      }
    }
  } finally {
    onEvent.onmessage = () => {};
    if (phaseTimer !== undefined) {
      clearInterval(phaseTimer);
      phaseTimer = undefined;
    }
    for (const step of turn.toolCalls) {
      if (step.status === 'pending' || step.status === 'running') {
        step.status = 'failed';
        step.requiresConfirmation = false;
      }
    }
    livePhase.value = '';
    pending.value = false;
    stopping.value = false;
    pendingConfirmation.value = null;
    status.value = '';
  }
};

const continueGeneration = () => {
  if (!modelReady.value) return;
  stoppedBanner.value = null;
  void send(t('assistant.continuePrompt'));
};

const rewindTurn = async (index: number) => {
  if (busy.value || loadingExcerpt.value || !connected.value) return;
  const turn = turns.value[index];
  if (!turn) return;
  updatingThread.value = true;
  dismissError();
  try {
    if (
      !turn.userMessageId ||
      !(await rewindAssistantSession(connectionId.value, activeThreadId.value, turn.userMessageId))
    ) {
      error.value = 'assistant.rewindFailed';
      return;
    }
    turns.value.splice(index);
    await props.refreshHistory();
    return turn;
  } catch {
    error.value = 'assistant.rewindFailed';
  } finally {
    updatingThread.value = false;
  }
};

const editAndResend = async (index: number) => {
  const turn = await rewindTurn(index);
  if (!turn) return;
  message.value = turn.message;
  excerpt.value = turn.attachment;
  excerptKind.value = turn.attachmentKind ?? 'output';
  nextTick(() => composerInput.value?.focus());
};

const regenerateLast = async () => {
  if (!modelReady.value) return;
  const turn = await rewindTurn(turns.value.length - 1);
  if (turn) await send(turn.message, turn);
};

const stop = async () => {
  if (stopping.value || !pending.value) return;
  stopping.value = true;
  try {
    await invoke('cancel_agent_loop', { sessionId: activeThreadId.value });
  } catch (failure) {
    error.value = assistantErrorKey(failure);
    stopping.value = false;
  }
};

const handleConfirmationDecision = async (decision: ConfirmationDecision) => {
  const req = pendingConfirmation.value;
  if (!req || confirmSubmitting.value) return;
  confirmSubmitting.value = true;
  try {
    if (req.direct) {
      pendingConfirmation.value = null;
      const declined =
        decision === 'allow_once' || decision === 'allow_always'
          ? undefined
          : decision === 'deny_always'
            ? 'deny'
            : decision;
      if (req.turnId)
        await executeDirectCommand(
          String(req.arguments.command ?? ''),
          req.turnId,
          !declined,
          declined,
          req.confirmationToken,
        );
      return;
    }
    await confirmAssistantToolCall({
      requestId: req.requestId,
      toolCallId: req.toolCallId,
      threadId: activeThreadId.value,
      toolName: req.toolName,
      riskLevel: req.riskLevel,
      decision,
    });
    if (decision === 'insert_instead' && typeof req.arguments.command === 'string') {
      await insert(req.arguments.command);
    }
    if (
      pendingConfirmation.value?.requestId === req.requestId &&
      pendingConfirmation.value?.toolCallId === req.toolCallId
    )
      pendingConfirmation.value = null;
    const step = turns.value[turns.value.length - 1]?.toolCalls.find(
      tc => tc.toolCallId === req.toolCallId,
    );
    if (step?.requiresConfirmation) {
      step.requiresConfirmation = false;
      step.denied = decision !== 'allow_once' && decision !== 'allow_always';
      step.status = step.denied ? 'denied' : 'running';
      if (step.denied) step.summary = t('assistant.operatorDenied');
    }
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    confirmSubmitting.value = false;
  }
};

const clearSessionDenyRule = async (toolName: string) => {
  await deleteAssistantConfirmationRule(activeThreadId.value, toolName, connectionId.value).catch(
    () => {},
  );
  permissionReview.value = null;
  status.value = 'assistant.sessionRuleCleared';
};

const executeDirectCommand = async (
  command: string,
  turnId: string,
  confirmed: boolean,
  declined?: 'deny' | 'insert_instead' | 'cancel',
  confirmationToken?: string | null,
) => {
  if (isWorkspace.value || busy.value || !connected.value || !command.trim()) return;
  const threadId = activeThreadId.value;
  const origin = turns.value.find(turn => turn.id === turnId);
  if (!origin) return;
  runningDirect.value = true;
  dismissError();
  permissionReview.value = null;
  status.value = 'assistant.runningCommand';
  try {
    const result = await runAssistantCommandDirect({
      connectionId: connectionId.value,
      sessionId: props.session.id,
      threadId,
      command,
      approvalMode: approvalMode.value,
      confirmed,
      confirmationToken,
      declined,
    });
    if (threadId !== activeThreadId.value || !turns.value.includes(origin)) {
      status.value = '';
      return;
    }
    if (result.status === 'needs_confirmation') {
      pendingConfirmation.value = {
        requestId: result.confirmationToken ?? undefined,
        target: result.target,
        expiresAt: result.expiresAt,
        toolCallId: `direct-${Date.now()}`,
        toolName: 'anyterm__run_command',
        arguments: { command },
        riskLevel: result.riskLevel,
        allowAlwaysEligible: false,
        targetLabel: result.targetLabel,
        explanation: t('assistant.directRunConfirmHint'),
        direct: true,
        turnId,
        confirmationToken: result.confirmationToken ?? null,
      };
      status.value = '';
      return;
    }
    if (result.status === 'denied') {
      if (declined) {
        status.value = '';
        if (declined === 'insert_instead') await insert(command);
        return;
      }
      permissionReview.value = {
        toolName: 'anyterm__run_command',
        reason: result.reason ?? t('assistant.commandBlocked'),
        policySource: result.policySource ?? 'host_policy',
      };
      status.value = '';
      return;
    }
    if (result.status === 'error') {
      errorRaw.value = result.reason ?? '';
      error.value = 'assistant.requestFailed';
      status.value = '';
      return;
    }
    const step: ToolStepItem = {
      toolCallId: `direct-${Date.now()}`,
      toolName: 'anyterm__run_command',
      arguments: { command },
      commandPreview: command,
      riskLevel: result.riskLevel,
      status: result.exitStatus === 0 || result.exitStatus === null ? 'completed' : 'failed',
      summary: result.output ?? '',
      outputPreview: result.output ?? '',
      exitStatus: result.exitStatus,
      durationMs: result.durationMs ?? 0,
      denied: false,
      requiresConfirmation: false,
    };
    origin.toolCalls.push(step);
    status.value = 'assistant.commandCompleted';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
    status.value = '';
  } finally {
    runningDirect.value = false;
  }
};

const runDirectCommand = (command: string, turn: ConversationTurn) => {
  void executeDirectCommand(command, turn.id, false);
};

const insert = async (command: string) => {
  if (isWorkspace.value || !connected.value || inserting.value) return;
  inserting.value = true;
  dismissError();
  try {
    await props.insertCommand(props.session.id, command);
    status.value = 'assistant.inserted';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    inserting.value = false;
  }
};

const copy = async (text: string) => {
  dismissError();
  try {
    await copyText(text);
    status.value = 'assistant.copied';
  } catch {
    error.value = 'assistant.copyFailed';
  }
};
</script>

<style scoped>
.assistant-shell {
  container: assistant / inline-size;
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
  overflow: hidden;
  background: hsl(var(--background));
}

/* Zone 2: Scrollable Transcript */
.assistant-transcript-wrap {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.assistant-transcript {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 12px;
}

.assistant-transcript-inner {
  display: grid;
  gap: 14px;
}

.assistant-empty-state {
  display: grid;
  gap: 10px;
  padding: 12px 4px;
}

.assistant-scope-badge {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  justify-self: start;
  max-width: 100%;
  border: 1px solid hsl(var(--border));
  border-radius: 999px;
  background: hsl(var(--surface));
  padding: 3px 9px;
  font-size: 11px;
  color: hsl(var(--foreground));
}

.assistant-scope-sep,
.assistant-scope-policy {
  color: hsl(var(--muted-foreground));
  flex-shrink: 0;
}

.assistant-empty-hint {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: hsl(var(--muted-foreground));
}

.assistant-starters {
  display: grid;
  gap: 6px;
}

.starter-chip {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--card));
  padding: 7px 10px;
  text-align: start;
  font-size: 12px;
  color: hsl(var(--foreground));
  cursor: pointer;
}

.starter-chip:hover:not(:disabled) {
  background: var(--list-hover-bg);
  border-color: hsl(var(--ring) / 0.45);
}

.starter-chip:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.starter-chip:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}

.compaction-marker {
  display: flex;
  justify-content: center;
}

.compaction-details {
  width: 100%;
  border: 1px dashed hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
  padding: 4px 8px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.compaction-summary {
  cursor: pointer;
  list-style: none;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.compaction-body {
  margin: 6px 0 2px;
  white-space: pre-wrap;
  color: hsl(var(--foreground));
}

.assistant-turns {
  display: grid;
  gap: 16px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.assistant-turn {
  display: grid;
  gap: 10px;
}

.turn-user-wrap {
  display: grid;
  justify-items: end;
  gap: 4px;
}

.turn-user-bubble {
  max-width: 92%;
  border: 1px solid hsl(var(--border));
  border-radius: 10px;
  background: hsl(var(--surface));
  padding: 8px 10px;
  display: grid;
  gap: 5px;
}

.turn-attachment-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  justify-self: start;
  border-radius: 4px;
  background: hsl(var(--card));
  border: 1px solid hsl(var(--border));
  padding: 1px 6px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.turn-user-text {
  margin: 0;
  font-size: 13px;
  line-height: 1.45;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.turn-assistant {
  display: grid;
  gap: 8px;
  min-width: 0;
}

.turn-live-phase {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.assistant-thinking {
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding: 6px 8px;
}

.assistant-thinking-summary {
  display: flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
  font-size: 12px;
  font-weight: 500;
  color: hsl(var(--muted-foreground));
}

.thinking-duration {
  font-variant-numeric: tabular-nums;
  font-weight: 400;
}

.assistant-thinking-body {
  margin: 6px 0 0;
  max-height: 10rem;
  overflow-y: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.tool-step-list {
  display: grid;
  gap: 6px;
}

.tool-step-card {
  display: grid;
  gap: 5px;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--card));
  padding: 7px 9px;
  font-size: 12px;
}

.tool-step-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.tool-step-left,
.tool-step-badges {
  display: flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
}

.tool-step-name {
  font-weight: 500;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-icon--ok {
  color: hsl(var(--success-text, 142 70% 35%));
}

.tool-icon--err {
  color: hsl(var(--destructive-text));
}

.tool-icon--warn {
  color: hsl(var(--warning-text, 38 92% 45%));
}

.tool-step-duration {
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  font-variant-numeric: tabular-nums;
}

.tool-step-command {
  display: block;
  border-radius: 4px;
  background: hsl(var(--surface));
  padding: 3px 6px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  overflow-wrap: anywhere;
}

.tool-step-retry {
  margin: 0;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.tool-step-pre {
  margin: 4px 0 0;
  max-height: 10rem;
  overflow: auto;
  border-radius: 4px;
  background: hsl(var(--surface));
  padding: 6px 8px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}

.tool-step-recovery {
  display: flex;
  justify-content: flex-start;
  padding-top: 2px;
}

.suggestion {
  display: grid;
  gap: 6px;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--card));
  padding: 9px 10px;
}

.suggestion-code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  overflow-wrap: anywhere;
  user-select: text;
}

.suggestion-explanation {
  margin: 0;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.assistant-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.turn-warning {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
  padding: 6px 8px;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.turn-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.turn-actions--user {
  justify-content: flex-end;
}

.turn-action-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  height: 22px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  padding: 0 5px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  cursor: pointer;
}

.turn-action-btn:hover {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.turn-action-btn:focus-visible {
  outline: 2px solid hsl(var(--ring));
}

.jump-bottom-btn {
  position: absolute;
  bottom: 10px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 4;
  height: 28px;
  border-radius: 999px;
  padding-inline: 10px;
  font-size: 11px;
  gap: 5px;
  background: hsl(var(--card));
  box-shadow: 0 2px 8px hsl(0 0% 0% / 0.14);
}

/* Zone 3: Pinned Bottom Area */
.assistant-bottom {
  display: grid;
  gap: 8px;
  flex: 0 0 auto;
  min-width: 0;
  grid-template-columns: minmax(0, 1fr);
  padding: 8px 12px 12px;
  background: hsl(var(--background));
}

.stopped-banner {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
  padding: 6px 8px;
  font-size: 12px;
}

.assistant-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin: 0;
  font-size: 12px;
}

.assistant-notice a {
  color: hsl(var(--primary-text));
  font-size: 12px;
  white-space: nowrap;
}

.notice-dismiss {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 20px;
  height: 20px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: hsl(var(--muted-foreground));
  cursor: pointer;
}

.notice-dismiss:hover {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}

.assistant-status {
  margin: 0;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.assistant-composer {
  display: flex;
  flex-direction: column;
  min-width: 0;
  border: 1px solid hsl(var(--input));
  border-radius: 14px;
  background: hsl(var(--background));
}

.assistant-composer:has(.assistant-textarea:focus) {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -1px;
}

.assistant-excerpt {
  margin: 8px 8px 0;
  border-radius: 8px;
  background: hsl(var(--surface));
  padding: 4px 8px;
  font-size: 12px;
}

.assistant-excerpt-summary {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  cursor: pointer;
  list-style: none;
  color: hsl(var(--muted-foreground));
}

.assistant-excerpt-pre {
  margin: 5px 0 2px;
  max-height: 6rem;
  overflow: auto;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 11px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}

.assistant-composer .assistant-textarea.ui-field {
  display: block;
  width: 100%;
  min-height: 56px;
  max-height: min(28dvh, 200px);
  resize: none;
  border: 0;
  outline: none;
  border-radius: inherit;
  background: transparent;
  padding: 12px 14px 8px;
  font-size: 14px;
  line-height: 20px;
  color: hsl(var(--foreground));
}

.assistant-textarea::placeholder {
  color: hsl(var(--muted-foreground));
}
.assistant-composer-bar {
  --action-size: 32px;
  display: flex;
  align-items: center;
  gap: 4px;
  padding: 0 8px 8px;
  color: hsl(var(--muted-foreground));
  font-size: 12px;
}

.composer-action,
.approval-mode,
.composer-submit {
  flex: none;
  height: var(--action-size);
  min-width: var(--action-size);
  border-radius: 8px;
}

.composer-action,
.approval-mode {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 4px;
  padding: 0 6px;
  color: inherit;
}

.approval-mode[data-mode='Auto'] {
  background: hsl(var(--selection));
  color: hsl(var(--primary-text));
}

.approval-mode:hover:not(:disabled) {
  background: var(--list-hover-bg);
  color: hsl(var(--foreground));
}
.approval-mode:disabled {
  opacity: 0.55;
}

.composer-submit {
  width: var(--action-size);
  border-radius: 50%;
  margin-inline-start: 4px;
}

.composer-submit:disabled {
  opacity: 0.35;
}

@container assistant (max-width: 519px) {
  .assistant-composer-bar {
    --action-size: 28px;
    gap: 2px;
  }
  .approval-mode span {
    display: none;
  }
  .assistant-composer .assistant-textarea.ui-field {
    min-height: 48px;
  }
}
@media (pointer: coarse) {
  .assistant-composer-bar {
    --action-size: 40px;
  }
}
@container assistant (max-width: 339px) {
  .assistant-composer-bar {
    gap: 0;
    padding-inline: 6px;
  }
}
@media (max-height: 520px) {
  .assistant-composer .assistant-textarea.ui-field {
    min-height: 36px;
    padding-block: 8px;
  }
}
</style>
