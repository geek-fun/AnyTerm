<template>
  <Dialog :open="open" @update:open="value => (open = value)">
    <DialogContent
      mobile="page"
      class="palette"
      @open-auto-focus="focusInput"
      @close-auto-focus="restoreFocus"
    >
      <DialogTitle>{{ $t('terminalExperience.palette') }}</DialogTitle>
      <DialogDescription class="sr-only">{{
        $t('terminalExperience.paletteHelp')
      }}</DialogDescription>
      <div class="palette-query">
        <Search :size="16" aria-hidden="true" />
        <Input
          id="command-palette-query"
          v-model="query"
          :placeholder="$t('terminalExperience.palettePlaceholder')"
          :aria-label="$t('terminalExperience.palettePlaceholder')"
          role="combobox"
          aria-controls="command-palette-results"
          :aria-activedescendant="filtered[index] ? optionId(index) : undefined"
          aria-expanded="true"
          aria-autocomplete="list"
          @keydown.down.prevent="move(1)"
          @keydown.up.prevent="move(-1)"
          @keydown.enter="submit"
        />
      </div>
      <div
        id="command-palette-results"
        class="palette-results"
        role="listbox"
        :aria-label="$t('terminalExperience.palette')"
      >
        <button
          v-for="(action, position) in filtered"
          :id="optionId(position)"
          :key="action.id"
          type="button"
          role="option"
          tabindex="-1"
          :aria-selected="index === position"
          :aria-busy="action.pending"
          :disabled="action.disabled"
          :aria-disabled="action.disabled || action.pending"
          class="ui-pressable palette-option"
          :class="{ 'with-detail': action.detail }"
          @pointermove="index = position"
          @mousedown.prevent
          @click="choose(action)"
        >
          <span :title="action.label">{{ action.label }}</span>
          <span v-if="action.detail" class="palette-detail">{{ action.detail }}</span>
          <kbd v-if="actionShortcut(action.id)" :aria-label="actionShortcut(action.id)?.aria">
            {{ actionShortcut(action.id)?.label }}
          </kbd>
        </button>
      </div>
      <p v-if="localShellsFailed" class="text-xs text-destructive-text" role="alert">
        {{ $t('localTerminal.discoveryFailed') }}
      </p>
      <p v-if="!filtered.length" class="palette-empty" role="status">
        {{ $t('terminalExperience.noActions') }}
      </p>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { Search } from 'lucide-vue-next';
import { Dialog, DialogContent, DialogDescription, DialogTitle } from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { localShellsFailed } from '@/common/localShells';
import { fuzzyRank } from '@/common/terminalPreferences';
import { isTerminalShortcut, shortcutAria, shortcutLabel } from '@/common/terminalShortcuts';
import { useAppStore } from '@/store';
import type { PaletteAction } from './paletteActions';

const props = defineProps<{ actions: PaletteAction[] }>();
const app = useAppStore();
const actionShortcut = (id: string) => {
  const key = isTerminalShortcut(id) ? app.shortcutBindings[id] : null;
  if (key) return { label: shortcutLabel(key), aria: shortcutAria(key) };
};
const open = ref(false);
const query = ref('');
const index = ref(0);
let opener: HTMLElement | null = null;
const selected = shallowRef<PaletteAction>();
const filtered = computed(() =>
  props.actions
    .filter(action => !action.searchOnly || query.value.trim())
    .filter(
      action =>
        !action.requiresTerm ||
        query.value.toLowerCase().includes(action.requiresTerm.toLowerCase()),
    )
    .map(action => ({
      action,
      rank: Math.min(
        fuzzyRank(query.value, [action.label, action.detail].filter(Boolean).join(' ')),
        action.alias ? fuzzyRank(query.value, action.alias) : Infinity,
      ),
    }))
    .filter(({ rank }) => Number.isFinite(rank))
    .sort((a, b) => a.rank - b.rank)
    .map(({ action }) => action),
);

const optionId = (position: number) => `command-palette-option-${position}`;
const move = (by: number) => {
  const count = filtered.value.length;
  if (!count) return;
  index.value = (index.value + by + count) % count;
  document.getElementById(optionId(index.value))?.scrollIntoView({ block: 'nearest' });
};
watch([query, filtered], ([nextQuery, next], [previousQuery, previous]) => {
  if (nextQuery === previousQuery) {
    const currentId = previous?.[index.value]?.id;
    const preserved = currentId ? next.findIndex(action => action.id === currentId) : -1;
    if (preserved >= 0) {
      index.value = preserved;
      return;
    }
  }
  index.value = 0;
  document.getElementById('command-palette-results')?.scrollTo(0, 0);
});

const focusInput = (event: Event) => {
  event.preventDefault();
  document.getElementById('command-palette-query')?.focus();
};
const restoreFocus = (event: Event) => {
  event.preventDefault();
  opener?.focus();
  const action = selected.value;
  selected.value = undefined;
  action?.run();
};
const submit = (event: KeyboardEvent) => {
  if (event.isComposing || event.keyCode === 229) return;
  event.preventDefault();
  choose(filtered.value[index.value]);
};
const choose = (action?: PaletteAction) => {
  if (!action || action.disabled || action.pending) return;
  if (action.keepOpen) {
    action.run();
    return;
  }
  selected.value = action;
  open.value = false;
};
const toggle = () => {
  if (open.value) {
    open.value = false;
    return;
  }
  opener = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  query.value = '';
  index.value = 0;
  open.value = true;
};
defineExpose({ toggle, open, closing: computed(() => !open.value && !!selected.value) });
</script>

<style scoped>
.palette {
  max-width: 520px;
}
.palette-query {
  display: flex;
  align-items: center;
  gap: 8px;
}
.palette-query > svg {
  flex: none;
  color: hsl(var(--muted-foreground));
}
.palette-results {
  max-height: min(46vh, 350px);
  overflow: auto;
}
.palette-option {
  display: flex;
  width: 100%;
  min-height: 36px;
  align-items: center;
  gap: 8px;
  padding: 5px 8px;
  border-radius: 5px;
  text-align: start;
}
.palette-option:disabled {
  opacity: 0.5;
}
.palette-option:hover:not(:disabled, [aria-selected='true']) {
  background: var(--list-hover-bg);
}
.palette-option[aria-selected='true'] {
  background: var(--list-active-bg);
  color: hsl(var(--foreground));
}
.palette-option > span {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.palette-detail,
.palette-option kbd,
.palette-empty {
  color: hsl(var(--muted-foreground));
  font-size: 12px;
}
@media (max-width: 520px) {
  .palette-option.with-detail {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 0;
  }
}
.palette-option kbd {
  flex: none;
  margin-inline-start: auto;
}
</style>
