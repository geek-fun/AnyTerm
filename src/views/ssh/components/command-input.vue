<template>
  <div class="command-editor" :data-touch="touch" @focusin="emit('focus')">
    <div class="command-meta">
      <span class="truncate" :title="target">{{ target }}</span>
      <span v-if="error" role="alert">{{ $t(error) }}</span>
      <span v-else-if="invalid" role="alert">{{ $t('terminalInput.invalid') }}</span>
      <span v-else-if="!canRun">{{ $t('terminalInput.insertOnly') }}</span>
      <span v-else>{{ $t('terminalInput.help') }}</span>
    </div>
    <div class="command-row">
      <textarea
        ref="editor"
        v-model="draft"
        class="ui-field"
        :rows="Math.min(4, draft.split('\n').length)"
        :disabled="!connected"
        :readonly="!!pending && !touch"
        :aria-readonly="!!pending"
        :aria-busy="!!pending"
        :aria-label="$t('terminalInput.editor')"
        :placeholder="$t('terminalInput.placeholder')"
        autocorrect="off"
        autocapitalize="off"
        autocomplete="off"
        spellcheck="false"
        @beforeinput="pending && $event.preventDefault()"
        @input="error = ''"
        @compositionstart="composing = true"
        @compositionend="endComposition"
        @keydown="keydown"
      />
      <div class="command-actions">
        <Button
          type="button"
          variant="outline"
          size="sm"
          :disabled="!ready"
          :pending="pending === 'insert'"
          :pending-label="$t('terminalInput.sending')"
          @pointerdown.prevent
          @click="submit(false)"
          >{{ $t('terminalInput.insert') }}</Button
        >
        <Button
          type="button"
          size="sm"
          :disabled="!ready || !canRun"
          :pending="pending === 'run'"
          :pending-label="$t('terminalInput.sending')"
          @pointerdown.prevent
          @click="submit(true)"
          >{{ $t('terminalInput.run') }}</Button
        >
      </div>
    </div>
    <Button
      v-if="completion"
      type="button"
      variant="secondary"
      size="sm"
      class="draft-suggestion"
      :aria-label="
        $t('continuity.insertSuffix', { suffix: completion, shortcut: completionShortcut })
      "
      :title="$t('continuity.complete', { shortcut: completionShortcut })"
      @pointerdown.prevent
      @click="complete"
    >
      <code class="truncate">{{ completion }}</code><kbd>{{ completionShortcut }}</kbd>
    </Button>
    <Dialog :open="review !== undefined" @update:open="open => !open && (review = undefined)">
      <DialogContent @close-auto-focus.prevent="focus">
        <DialogHeader>
          <DialogTitle>{{ $t('terminalShortcuts.pasteTitle') }}</DialogTitle>
          <DialogDescription>{{ $t('terminalInput.review', { target }) }}</DialogDescription>
        </DialogHeader>
        <pre class="max-h-40 overflow-auto whitespace-pre-wrap break-all" tabindex="0">{{
          draft
        }}</pre>
        <DialogFooter>
          <Button variant="outline" @click="review = undefined">{{ $t('common.cancel') }}</Button>
          <Button :disabled="!ready || (review && !canRun)" @click="submit(!!review, true)">
            {{ $t(review ? 'terminalInput.run' : 'terminalInput.insert') }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>

<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { completionShortcut } from '@/common/terminalShortcuts';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { historyCompletion } from './shell-integration';
import { draftPayload } from './terminal-input';

const props = defineProps<{
  target: string;
  touch: boolean;
  connected: boolean;
  active: boolean;
  canRun: boolean;
  bracketed: boolean;
  history: string[];
  write: (draft: string, run: boolean) => Promise<void>;
}>();
const emit = defineEmits<{ focus: []; inserted: [] }>();
const editor = ref<HTMLTextAreaElement>();
const draft = ref('');
const composing = ref(false);
const pending = ref<'' | 'insert' | 'run'>('');
const error = ref('');
const review = ref<boolean>();
const dismissed = ref('');
let compositionEnded = -Infinity;
const endComposition = () => {
  composing.value = false;
  compositionEnded = performance.now();
};
const invalid = computed(() => !!draft.value.trim() && !draftPayload(draft.value, props.bracketed));
const ready = computed(
  () =>
    props.active &&
    props.connected &&
    !!draft.value.trim() &&
    !invalid.value &&
    !composing.value &&
    !pending.value,
);
const completion = computed(() =>
  ready.value && draft.value !== dismissed.value
    ? historyCompletion(draft.value, props.history)
    : '',
);
const focus = () => {
  if (props.active && props.connected) editor.value?.focus({ preventScroll: true });
};
const insert = (text: string) => {
  const field = editor.value;
  if (
    !field ||
    !props.active ||
    !props.connected ||
    composing.value ||
    pending.value ||
    review.value !== undefined
  )
    return false;
  field.setRangeText(text, field.selectionStart, field.selectionEnd, 'end');
  draft.value = field.value;
  error.value = '';
  focus();
  return true;
};
const complete = () => {
  if (!completion.value) return;
  editor.value?.setSelectionRange(draft.value.length, draft.value.length);
  insert(completion.value);
};
const submit = async (run: boolean, confirmed = false) => {
  if (!ready.value || (run && !props.canRun)) return;
  if (!confirmed && /[\r\n]/.test(draft.value)) {
    review.value = run;
    return;
  }
  review.value = undefined;
  // On iPad, toggling readOnly while awaiting the write can dismiss the keyboard.
  // Block edits with beforeinput there and preserve any non-cancellable IME update.
  if (props.touch && !confirmed) focus();
  const submitted = draft.value;
  pending.value = run ? 'run' : 'insert';
  error.value = '';
  try {
    await props.write(submitted, run);
    if (draft.value !== submitted) return;
    draft.value = '';
    if (!run) emit('inserted');
  } catch {
    error.value = 'terminalInput.failed';
  } finally {
    pending.value = '';
  }
};
const keydown = (event: KeyboardEvent) => {
  if (composing.value || event.isComposing || event.keyCode === 229) return;
  if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
    event.preventDefault();
    if (!event.repeat && performance.now() - compositionEnded > 100) void submit(true);
  } else if (completion.value && event.key === 'ArrowRight' && event.altKey) {
    event.preventDefault();
    complete();
  } else if (event.key === 'Escape') {
    dismissed.value = draft.value;
  }
};
watch(draft, () => (dismissed.value = ''));
watch(
  () => props.active && props.connected,
  active => {
    if (!active) {
      review.value = undefined;
      composing.value = false;
    }
  },
);
defineExpose({ focus, insert, pending, composing });
</script>

<style scoped>
.command-editor {
  position: relative;
  flex: 1;
  min-width: 0;
  container-type: inline-size;
}
.command-meta,
.command-row,
.command-actions {
  display: flex;
  align-items: center;
  gap: 6px;
}
.command-meta {
  justify-content: space-between;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  margin-bottom: 4px;
}
.command-meta span:first-child {
  color: hsl(var(--foreground));
}
.command-meta [role='alert'] {
  color: hsl(var(--destructive));
}
.command-row textarea {
  resize: none;
  min-width: 0;
  flex: 1;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  padding: 6px 8px;
  font:
    13px/18px Menlo,
    Consolas,
    monospace;
  color: hsl(var(--foreground));
  background: hsl(var(--background));
}
.draft-suggestion {
  position: absolute;
  bottom: calc(100% + 10px);
  right: 0;
  z-index: 4;
  max-width: 95%;
  gap: 10px;
}
[data-touch='true'] textarea {
  font-size: 16px;
  line-height: 26px;
}
[data-touch='true'] .command-actions button {
  min-height: 40px;
}
@container (max-width: 370px) {
  .command-row {
    flex-wrap: wrap;
  }
  .command-row textarea {
    flex-basis: 100%;
  }
  .command-actions {
    margin-inline-start: auto;
  }
  .command-meta {
    flex-wrap: wrap;
    gap: 2px;
  }
}
</style>
