<template>
  <section
    class="confirmation-card"
    role="region"
    :aria-label="$t('assistant.confirmationTitle')"
    :data-risk="request.riskLevel"
  >
    <div class="confirmation-header">
      <div class="confirmation-title-row">
        <ShieldAlert :size="14" class="shrink-0" aria-hidden="true" />
        <span class="confirmation-title">{{ $t('assistant.confirmationTitle') }}</span>
      </div>
      <div class="confirmation-badges">
        <Badge v-if="request.arguments.background === true">{{
          $t('continuity.background')
        }}</Badge>
        <Badge :variant="riskVariant">{{ $t(riskLabelKey) }}</Badge>
      </div>
    </div>
    <p v-if="listingConnections" class="confirmation-explanation">
      {{ $t('assistant.shareConnectionNames') }}
    </p>
    <div v-else class="confirmation-target">
      <span class="confirmation-target-label">{{ $t('assistant.targetHost') }}</span>
      <code>{{ request.targetLabel }}</code>
    </div>
    <p
      v-if="request.target && !listingConnections"
      class="text-xs text-muted-foreground break-words"
    >
      {{ $t('tasks.route') }} · {{ targetRoute(request.target) || $t('tasks.direct') }} ·
      {{ request.requestId?.slice(0, 8) }}
    </p>
    <p v-if="request.expiresAt" class="text-xs text-muted-foreground">
      {{ $t('tasks.until') }} {{ new Date(request.expiresAt).toLocaleTimeString() }}
    </p>
    <FileWritePreview
      v-if="request.toolName === 'anyterm__sftp_write'"
      :previous="
        typeof request.arguments.previous === 'string' ? request.arguments.previous : undefined
      "
      :path="String(request.arguments.path)"
      :content="String(request.arguments.content)"
      :revision="typeof request.arguments.revision === 'string' ? request.arguments.revision : null"
    />
    <pre v-else-if="previewText" class="confirmation-preview">{{ previewText }}</pre>
    <p v-if="request.toolName === 'anyterm__run_command'" class="text-xs text-muted-foreground">
      {{ $t('tasks.shell') }}
    </p>
    <p v-if="request.explanation" class="confirmation-explanation">{{ request.explanation }}</p>
    <p v-if="request.riskLevel === 'destructive'" class="confirmation-destructive-note">
      {{ $t('assistant.destructiveAlwaysConfirm') }}
    </p>
    <div class="confirmation-actions">
      <Button
        type="button"
        size="sm"
        :variant="request.riskLevel === 'destructive' ? 'destructive' : 'default'"
        :disabled="submitting"
        @click="emit('decide', 'allow_once')"
      >
        {{ $t('assistant.allowOnce') }}
      </Button>
      <Button
        v-if="request.allowAlwaysEligible && request.riskLevel === 'elevated'"
        type="button"
        size="sm"
        variant="outline"
        :disabled="submitting"
        @click="emit('decide', 'allow_always')"
      >
        {{ $t('assistant.allowAlwaysSession') }}
      </Button>
      <Button
        v-if="commandText"
        type="button"
        size="sm"
        variant="outline"
        :disabled="submitting"
        @click="emit('decide', 'insert_instead')"
      >
        {{ $t('assistant.insertInstead') }}
      </Button>
      <Button
        type="button"
        size="sm"
        variant="ghost"
        :disabled="submitting"
        @click="emit('decide', 'deny')"
      >
        {{ $t('assistant.deny') }}
      </Button>
      <Button
        v-if="showDenyAlways"
        type="button"
        size="sm"
        variant="ghost"
        :disabled="submitting"
        @click="emit('decide', 'deny_always')"
      >
        {{ $t('assistant.denyAlways') }}
      </Button>
      <Button
        type="button"
        size="sm"
        variant="ghost"
        class="ms-auto"
        :disabled="submitting"
        @click="emit('decide', 'cancel')"
      >
        {{ $t('dialogOps.cancel') }}
      </Button>
    </div>
  </section>
</template>

<script setup lang="ts">
import FileWritePreview from './FileWritePreview.vue';
import { targetRoute } from '@/common/agentTasks';
import { ShieldAlert } from 'lucide-vue-next';
import { computed } from 'vue';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import type { CommandRiskLevel, ConfirmationDecision } from '@/common/assistant';

export type PendingToolConfirmation = {
  requestId?: string;
  expiresAt?: number;
  target?: import('@/common/agentTasks').TaskTarget;
  toolCallId: string;
  toolName: string;
  arguments: Record<string, unknown>;
  riskLevel: CommandRiskLevel;
  allowAlwaysEligible: boolean;
  targetLabel: string;
  explanation?: string | null;
  direct?: boolean;
  turnId?: string;
  confirmationToken?: string | null;
};

const props = defineProps<{
  request: PendingToolConfirmation;
  submitting?: boolean;
}>();

const emit = defineEmits<{
  decide: [decision: ConfirmationDecision];
}>();

const listingConnections = computed(() => props.request.toolName === 'anyterm__list_connections');
const commandText = computed(() =>
  typeof props.request.arguments.command === 'string' ? props.request.arguments.command : '',
);

const previewText = computed(() => {
  if (listingConnections.value) return '';
  if (commandText.value) return commandText.value;
  if (typeof props.request.arguments.path === 'string') {
    return `${props.request.toolName} ${props.request.arguments.path}`;
  }
  return JSON.stringify(props.request.arguments, null, 2);
});

const showDenyAlways = computed(() => !props.request.direct);

const riskVariant = computed(() => {
  if (props.request.riskLevel === 'destructive') return 'destructive';
  if (props.request.riskLevel === 'elevated') return 'warning';
  return 'success';
});

const riskLabelKey = computed(() => {
  if (props.request.riskLevel === 'destructive') return 'assistant.riskDestructiveShort';
  if (props.request.riskLevel === 'elevated') return 'assistant.riskElevatedShort';
  return 'assistant.riskSafeShort';
});
</script>

<style scoped>
.confirmation-card {
  grid-template-columns: minmax(0, 1fr);
  max-height: 45vh;
  overflow: auto;
  display: grid;
  gap: 8px;
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
  background: hsl(var(--card));
  padding: 10px 12px;
}

.confirmation-card[data-risk='destructive'] {
  border-color: hsl(var(--destructive) / 0.45);
}

.confirmation-card[data-risk='elevated'] {
  border-color: hsl(var(--warning-text, 38 92% 50%) / 0.45);
}

.confirmation-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.confirmation-title-row {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  font-weight: 600;
}

.confirmation-target {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.confirmation-target code {
  border-radius: 4px;
  background: hsl(var(--surface));
  padding: 1px 5px;
  color: hsl(var(--foreground));
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
}

.confirmation-preview {
  margin: 0;
  max-height: 7rem;
  overflow: auto;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
  padding: 6px 8px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  user-select: text;
}

.confirmation-explanation {
  margin: 0;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.confirmation-destructive-note {
  margin: 0;
  font-size: 11px;
  color: hsl(var(--destructive-text));
}

.confirmation-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}
</style>
