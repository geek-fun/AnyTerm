<template>
  <div class="terminal-settings">
    <section class="preference-section" :aria-label="$t('terminalExperience.schemes')">
      <h3>{{ $t('terminalExperience.schemes') }}</h3>
      <div v-for="mode in modes" :key="mode" class="preference-row">
        <label :for="`terminal-scheme-${mode}`">{{ $t(`setting.${mode}`) }}</label>
        <Select
          :model-value="selectedScheme(mode)"
          @update:model-value="value => changeScheme(mode, value)"
        >
          <SelectTrigger :id="`terminal-scheme-${mode}`" class="preference-field">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="default">{{ $t('terminalExperience.defaultScheme') }}</SelectItem>
            <SelectItem
              v-for="scheme in terminalSchemeOptions(mode)"
              :key="scheme.id"
              :value="scheme.id"
            >
              <span class="scheme-option">
                <span
                  class="scheme-swatch"
                  :style="{ background: scheme.colors.background, color: scheme.colors.foreground }"
                  aria-hidden="true"
                  >Aa</span
                >
                {{ scheme.name }}
              </span>
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
      <div class="preference-row">
        <p class="muted">{{ $t('terminalExperience.importHelp') }}</p>
        <div class="preference-actions">
          <Button
            type="button"
            variant="outline"
            :disabled="!!schemePending"
            @click="updateSchemes('refresh')"
          >
            {{ $t('terminalExperience.reloadSchemes') }}
          </Button>
          <Button
            type="button"
            variant="outline"
            :disabled="!!schemePending"
            :pending="schemePending === 'import'"
            :pending-label="$t('common.loading')"
            @click="updateSchemes('import')"
          >
            {{ $t('terminalExperience.importScheme') }}
          </Button>
        </div>
      </div>
      <p v-if="schemePending" class="sr-only" role="status">{{ $t('common.loading') }}</p>
      <p v-if="schemeError" class="preference-error" role="alert">{{ $t(schemeError) }}</p>
    </section>

    <section class="preference-section" :aria-label="$t('terminalExperience.buffer')">
      <h3>{{ $t('terminalExperience.buffer') }}</h3>
      <form class="preference-row" @submit.prevent="saveScrollback">
        <div>
          <label for="terminal-scrollback">{{ $t('terminalExperience.scrollback') }}</label>
          <p id="terminal-scrollback-help" class="muted">
            {{ $t('terminalExperience.scrollbackHelp') }}
          </p>
        </div>
        <div class="preference-actions">
          <Input
            id="terminal-scrollback"
            v-model="scrollback"
            type="number"
            :min="0"
            :max="MAX_SCROLLBACK"
            step="1"
            required
            class="scrollback-input"
            aria-describedby="terminal-scrollback-help"
          />
          <Button
            type="submit"
            variant="outline"
            :disabled="Number(scrollback) === app.terminalScrollback"
          >
            {{ $t('common.save') }}
          </Button>
        </div>
      </form>
      <div class="preference-row">
        <p id="terminal-history-help" class="muted">{{ $t('terminalExperience.historyHelp') }}</p>
        <div class="preference-actions">
          <Button
            type="button"
            variant="outline"
            :aria-pressed="app.terminalHistoryEnabled"
            aria-describedby="terminal-history-help"
            @click="app.terminalHistoryEnabled = !app.terminalHistoryEnabled"
          >
            {{
              $t(
                app.terminalHistoryEnabled
                  ? 'terminalExperience.historyOn'
                  : 'terminalExperience.historyOff',
              )
            }}
          </Button>
          <Button
            id="clear-terminal-history"
            type="button"
            variant="outline"
            @click="confirmClear = true"
          >
            {{ $t('terminalExperience.clearHistory') }}
          </Button>
        </div>
      </div>
    </section>

    <section class="preference-section" :aria-label="$t('terminalExperience.shortcuts')">
      <h3>{{ $t('terminalExperience.shortcuts') }}</h3>
      <p id="terminal-shortcut-help" class="muted">{{ $t('terminalExperience.shortcutHelp') }}</p>
      <div v-for="id in shortcutIds" :key="id" class="preference-row">
        <label :for="`terminal-shortcut-${id}`">{{ $t(`terminalExperience.${id}`) }}</label>
        <Input
          :id="`terminal-shortcut-${id}`"
          :model-value="shortcutLabel(app.terminalShortcuts[id])"
          class="preference-field"
          readonly
          data-shortcut-input
          :aria-invalid="shortcutError?.id === id || undefined"
          :aria-describedby="
            shortcutError?.id === id ? 'terminal-shortcut-error' : 'terminal-shortcut-help'
          "
          @keydown="(event: KeyboardEvent) => setShortcut(id, event)"
        />
      </div>
      <p v-if="shortcutError" id="terminal-shortcut-error" class="preference-error" role="alert">
        {{ $t(shortcutError.key) }}
      </p>
      <Button type="button" variant="outline" class="justify-self-start" @click="resetShortcuts">
        {{ $t('terminalExperience.resetShortcuts') }}
      </Button>
    </section>

    <DestructiveConfirmDialog
      v-model:open="confirmClear"
      :title="$t('terminalExperience.clearHistory')"
      :message="$t('terminalExperience.clearHistoryHelp')"
      :confirm-label="$t('terminalExperience.clearHistory')"
      :loading="clearing"
      @confirm="clearHistory"
      @close-auto-focus="restoreClearFocus"
    >
      <p v-if="clearError" class="preference-error" role="alert">
        {{ $t('terminalExperience.historyFailed') }}
      </p>
    </DestructiveConfirmDialog>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {
  DEFAULT_SCROLLBACK,
  MAX_SCROLLBACK,
  defaultTerminalShortcuts,
  importTerminalScheme,
  loadTerminalSchemes,
  matchesTerminalShortcut,
  readTerminalShortcut,
  shortcutIds,
  shortcutLabel,
  terminalSchemeOptions,
  type SchemeMode,
  type TerminalShortcut,
} from '@/common/terminalPreferences';
import { useAppStore } from '@/store';

const app = useAppStore();
const modes = ['light', 'dark'] as const;
const scrollback = ref<string | number>(app.terminalScrollback ?? DEFAULT_SCROLLBACK);
const schemePending = ref<'refresh' | 'import'>();
const schemeError = ref('');
const confirmClear = ref(false);
const clearing = ref(false);
const clearError = ref(false);
const shortcutError = ref<{ id: TerminalShortcut; key: string }>();

const selectedScheme = (mode: SchemeMode) =>
  terminalSchemeOptions(mode).some(scheme => scheme.id === app.terminalSchemes[mode])
    ? app.terminalSchemes[mode]
    : 'default';
const changeScheme = (mode: SchemeMode, value: unknown) => {
  if (typeof value === 'string') app.terminalSchemes[mode] = value;
};

const updateSchemes = async (operation: 'refresh' | 'import') => {
  if (schemePending.value) return;
  schemePending.value = operation;
  schemeError.value = '';
  try {
    if (operation === 'refresh') await loadTerminalSchemes();
    else await importTerminalScheme();
  } catch (failure) {
    schemeError.value = String(failure).includes('TERMINAL_SCHEME_INVALID')
      ? 'terminalExperience.invalidScheme'
      : 'terminalExperience.schemeFailed';
  } finally {
    schemePending.value = undefined;
  }
};
onMounted(() => updateSchemes('refresh'));

const saveScrollback = () => {
  if (scrollback.value !== '') app.setTerminalScrollback(Number(scrollback.value));
};

const setShortcut = (id: TerminalShortcut, event: KeyboardEvent) => {
  if (['Tab', 'Escape', 'Control', 'Meta', 'Alt', 'Shift'].includes(event.key)) return;
  event.preventDefault();
  if (event.repeat || event.isComposing) return;
  const shortcut = readTerminalShortcut(event);
  if (!shortcut) {
    shortcutError.value = { id, key: 'terminalExperience.invalidShortcut' };
  } else if (
    shortcutIds.some(
      other => other !== id && matchesTerminalShortcut(event, app.terminalShortcuts[other]),
    )
  ) {
    shortcutError.value = { id, key: 'terminalExperience.shortcutInUse' };
  } else {
    app.terminalShortcuts[id] = shortcut;
    shortcutError.value = undefined;
  }
};

const resetShortcuts = () => {
  app.terminalShortcuts = structuredClone(defaultTerminalShortcuts);
  shortcutError.value = undefined;
};
const clearHistory = async () => {
  if (clearing.value) return;
  clearError.value = false;
  clearing.value = true;
  try {
    await invoke('clear_terminal_history');
    confirmClear.value = false;
  } catch {
    clearError.value = true;
  } finally {
    clearing.value = false;
  }
};
const restoreClearFocus = (event: Event) => {
  event.preventDefault();
  clearError.value = false;
  document.getElementById('clear-terminal-history')?.focus();
};
</script>

<style scoped>
.terminal-settings,
.preference-section {
  display: grid;
  min-width: 0;
  gap: 12px;
}
.terminal-settings {
  gap: 22px;
}
.preference-section + .preference-section {
  border-block-start: 1px solid hsl(var(--border));
  padding-block-start: 18px;
}
.preference-section h3 {
  font-weight: 600;
}
.preference-row,
.preference-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px 10px;
}
.preference-row {
  justify-content: space-between;
}
.preference-field {
  width: min(180px, 100%);
}
.scrollback-input {
  width: 88px;
}
.scheme-option {
  display: flex;
  align-items: center;
  gap: 7px;
}
.scheme-swatch {
  display: inline-grid;
  place-items: center;
  width: 24px;
  height: 18px;
  border: 1px solid hsl(var(--border));
  border-radius: 3px;
  font: 11px monospace;
}
.muted {
  color: hsl(var(--muted-foreground));
  font-size: 13px;
}
.preference-error {
  color: hsl(var(--destructive-text));
}
</style>
