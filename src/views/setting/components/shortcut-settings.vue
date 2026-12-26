<template>
  <section class="shortcut-settings" aria-labelledby="terminal-shortcuts">
    <h3 id="terminal-shortcuts" :tabindex="-1">{{ $t('terminalExperience.shortcuts') }}</h3>
    <div v-for="(actions, group) in shortcutGroups" :key="group" class="shortcut-group">
      <h4>{{ $t(`terminalShortcuts.groups.${group}`) }}</h4>
      <div v-for="id in actions" :key="id" class="shortcut-row" @focusout="leaveRow(id, $event)">
        <div class="shortcut-value">
          <span>{{ $t(shortcutActionKey(id)) }}</span>
          <kbd v-if="app.shortcutBindings[id]" :aria-label="shortcutAria(app.shortcutBindings[id])">
            {{ shortcutLabel(app.shortcutBindings[id]) }}
          </kbd>
          <span v-else>{{ $t('terminalShortcuts.unassigned') }}</span>
        </div>
        <div class="shortcut-controls">
          <Button
            :id="`record-shortcut-${id}`"
            type="button"
            variant="outline"
            size="sm"
            data-shortcut-input
            data-shortcut-recorder
            :aria-label="
              recording === id
                ? $t('terminalShortcuts.recordFor', { action: $t(shortcutActionKey(id)) })
                : $t('terminalShortcuts.changeFor', { action: $t(shortcutActionKey(id)) })
            "
            :aria-describedby="
              recording === id || error?.id === id ? `shortcut-message-${id}` : undefined
            "
            @click="startRecording(id)"
            @keydown="recordShortcut(id, $event)"
          >
            {{ $t(recording === id ? 'terminalShortcuts.record' : 'terminalShortcuts.change') }}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            :disabled="!app.shortcutBindings[id]"
            :aria-label="$t('terminalShortcuts.removeFor', { action: $t(shortcutActionKey(id)) })"
            @click="clearBinding(id)"
          >
            {{ $t('terminalShortcuts.remove') }}
          </Button>
          <Button
            type="button"
            variant="ghost"
            size="sm"
            :aria-label="$t('terminalShortcuts.restoreFor', { action: $t(shortcutActionKey(id)) })"
            @click="restoreBinding(id)"
          >
            {{ $t('terminalShortcuts.restore') }}
          </Button>
        </div>
        <p
          v-if="error?.id === id || recording === id"
          :id="`shortcut-message-${id}`"
          class="shortcut-message"
          :role="error?.id === id ? 'alert' : 'status'"
        >
          <template v-if="error?.id === id">
            {{
              error.conflict
                ? $t('terminalShortcuts.conflict', {
                    action: $t(shortcutActionKey(error.conflict)),
                  })
                : $t('terminalShortcuts.invalid')
            }}
          </template>
          <template v-else>{{ $t('terminalShortcuts.recordHelp') }}</template>
        </p>
      </div>
    </div>
    <Button type="button" variant="outline" class="justify-self-start" @click="reset">
      {{ $t('terminalExperience.resetShortcuts') }}
    </Button>
  </section>
</template>

<script setup lang="ts">
import {
  canAssignShortcut,
  defaultTerminalShortcuts,
  ignoreShortcutEvent,
  isShortcutTab,
  readTerminalShortcut,
  shortcutActionKey,
  shortcutAria,
  shortcutConflict,
  visibleShortcutGroups as shortcutGroups,
  shortcutLabel,
  type Shortcut,
  type TerminalShortcut,
} from '@/common/terminalShortcuts';
import { Button } from '@/components/ui/button';
import { useAppStore } from '@/store';

const app = useAppStore();
const recording = ref<TerminalShortcut>();
const error = ref<{ id: TerminalShortcut; conflict?: TerminalShortcut }>();

const finish = () => {
  recording.value = undefined;
  error.value = undefined;
};
const startRecording = (id: TerminalShortcut) => {
  error.value = undefined;
  recording.value = id;
  document.getElementById(`record-shortcut-${id}`)?.focus();
};
const save = (id: TerminalShortcut, key: Shortcut) => {
  const conflict = shortcutConflict(app.shortcutBindings, id, key);
  if (conflict) {
    error.value = { id, conflict };
    return;
  }
  app.setTerminalShortcut(id, key);
  finish();
};
const recordShortcut = (id: TerminalShortcut, event: KeyboardEvent) => {
  if (recording.value !== id) return;
  // Leave Tab and macOS Option+Tab to the system for keyboard navigation.
  if (isShortcutTab(event) && !event.ctrlKey && !event.metaKey) return;
  if (ignoreShortcutEvent(event)) return;
  event.preventDefault();
  if (event.repeat || ['Control', 'Meta', 'Alt', 'Shift'].includes(event.key)) return;
  if (event.key === 'Escape') return finish();
  const key = readTerminalShortcut(event);
  if (key && canAssignShortcut(id, key)) save(id, key);
  else error.value = { id };
};
const leaveRow = (id: TerminalShortcut, event: FocusEvent) => {
  if (recording.value === id) {
    recording.value = undefined;
    if (error.value?.id === id) error.value = undefined;
  }
  if (
    error.value?.id === id &&
    (!(event.relatedTarget instanceof Node) ||
      !(event.currentTarget as HTMLElement).contains(event.relatedTarget))
  )
    error.value = undefined;
};
const clearBinding = (id: TerminalShortcut) => {
  app.setTerminalShortcut(id, null);
  finish();
  document.getElementById(`record-shortcut-${id}`)?.focus();
};
const restoreBinding = (id: TerminalShortcut) => {
  finish();
  const key = defaultTerminalShortcuts[id];
  if (key) save(id, key);
};
const reset = () => {
  app.resetTerminalShortcuts();
  finish();
};
</script>

<style scoped>
.shortcut-settings {
  display: grid;
  gap: 12px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 18px;
}

.shortcut-settings h3 {
  font-weight: 600;
}

.shortcut-group h4 {
  margin-block-end: 4px;
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}

.shortcut-row {
  display: flex;
  min-width: 0;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 4px 12px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 6px;
}

.shortcut-value {
  display: flex;
  flex: 1 1 215px;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 4px 12px;
}

.shortcut-value > :last-child {
  color: hsl(var(--muted-foreground));
}

.shortcut-controls {
  display: flex;
  flex-wrap: wrap;
  gap: 4px;
}

.shortcut-message {
  flex-basis: 100%;
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}

.shortcut-message[role='alert'] {
  color: hsl(var(--destructive-text));
}
</style>
