<template>
  <PopoverRoot
    :modal="phone"
    :open="!!mode"
    @update:open="
      open => {
        if (!open) close();
      }
    "
  >
    <PopoverAnchor id="terminal-library-buttons" class="library-buttons">
      <Button
        v-for="item in buttons"
        :id="`terminal-${item.id}`"
        :key="item.id"
        type="button"
        size="icon-sm"
        variant="ghost"
        :aria-label="$t(`terminalExperience.${item.id}`)"
        :title="
          [$t(`terminalExperience.${item.id}`), shortcutLabel(app.shortcutBindings[item.id])]
            .filter(Boolean)
            .join(' · ')
        "
        aria-haspopup="dialog"
        :aria-expanded="mode === item.id"
        @click="toggle(item.id)"
      >
        <component :is="item.icon" :size="16" aria-hidden="true" />
      </Button>
    </PopoverAnchor>
    <PopoverPortal>
      <PopoverContent
        :data-mobile-surface="phone ? 'sheet' : undefined"
        class="command-library"
        data-non-modal
        align="end"
        :side-offset="5"
        :collision-padding="10"
        :aria-label="$t(`terminalExperience.${mode || 'snippets'}`)"
        @open-auto-focus="focusSearch"
        @close-auto-focus="restoreFocus"
        @interact-outside="keepAnchorInteraction"
      >
        <header class="library-header">
          <strong>{{ $t(`terminalExperience.${mode || 'snippets'}`) }}</strong>
          <Button
            v-if="mode === 'snippets'"
            type="button"
            variant="outline"
            size="sm"
            :disabled="pending || !!draft"
            @click="edit()"
          >
            <Plus :size="14" aria-hidden="true" />{{ $t('terminalExperience.addSnippet') }}
          </Button>
        </header>
        <div v-if="draft && removing" class="library-form">
          <p class="break-words" role="alert">
            {{ $t('terminalExperience.deleteSnippetConfirm', { name: removing.name }) }}
          </p>
          <div class="library-form-actions">
            <Button
              id="snippet-cancel-delete"
              type="button"
              size="sm"
              variant="outline"
              :disabled="pending"
              @click="cancelRemoval"
              >{{ $t('dialogOps.cancel') }}</Button
            >
            <Button
              type="button"
              size="sm"
              variant="destructive"
              :disabled="pending"
              :pending="pending"
              @click="remove"
              >{{ $t('terminalExperience.deleteSnippet') }}</Button
            >
          </div>
        </div>
        <form v-else-if="draft" class="library-form" @submit.prevent="save">
          <label for="snippet-name">{{ $t('terminalExperience.snippetName') }}</label>
          <Input
            id="snippet-name"
            v-model="draft.name"
            maxlength="80"
            :aria-invalid="invalidField === 'name' || undefined"
            :aria-describedby="invalidField === 'name' ? 'terminal-library-error' : undefined"
            :disabled="pending"
            @input="clearValidation"
          />
          <label for="snippet-command">{{ $t('terminalExperience.snippetCommand') }}</label>
          <Input
            id="snippet-command"
            v-model="draft.command"
            maxlength="4096"
            :aria-invalid="invalidField === 'command' || undefined"
            :aria-describedby="invalidField === 'command' ? 'terminal-library-error' : undefined"
            :disabled="pending"
            @input="clearValidation"
          />
          <div class="library-form-actions">
            <Button
              v-if="snippets.some(snippet => snippet.id === draft?.id)"
              id="snippet-delete"
              type="button"
              size="sm"
              variant="ghost"
              :disabled="pending"
              @click="confirmRemoval"
            >
              {{ $t('terminalExperience.deleteSnippet') }}
            </Button>
            <Button type="button" size="sm" variant="outline" :disabled="pending" @click="endEdit">
              {{ $t('dialogOps.cancel') }}
            </Button>
            <Button
              type="submit"
              size="sm"
              :disabled="pending"
              :pending="pending"
              :pending-label="$t('common.loading')"
            >
              {{ $t('common.save') }}
            </Button>
          </div>
        </form>
        <template v-else>
          <Input
            id="terminal-library-search"
            v-model="query"
            :aria-label="$t('terminalExperience.filterCommands')"
            :placeholder="$t('terminalExperience.filterCommands')"
            @keydown.enter.prevent="insert(entries[0]?.command)"
          />
          <p v-if="loading" class="library-feedback" role="status">{{ $t('common.loading') }}</p>
          <p v-else-if="!entries.length && !error" class="library-feedback" role="status">
            {{
              $t(
                query
                  ? 'terminalExperience.noCommands'
                  : mode === 'history'
                    ? 'terminalExperience.emptyHistory'
                    : 'terminalExperience.emptySnippets',
              )
            }}
          </p>
          <ul v-else-if="!error" class="library-results">
            <li v-for="entry in entries" :key="entry.id">
              <Button
                type="button"
                variant="ghost"
                class="library-entry"
                :disabled="!canInsert"
                :title="entry.command"
                @click="insert(entry.command)"
              >
                <strong v-if="entry.name">{{ entry.name }}</strong>
                <code>{{ entry.command }}</code>
                <small v-if="entry.hostName">{{ entry.hostName }}</small>
              </Button>
              <Button
                v-if="mode === 'snippets'"
                type="button"
                size="icon-sm"
                variant="ghost"
                :aria-label="$t('terminalExperience.editSnippet', { name: entry.name })"
                @click="edit({ id: entry.id, name: entry.name, command: entry.command })"
              >
                <Pencil :size="14" aria-hidden="true" />
              </Button>
            </li>
          </ul>
        </template>
        <p v-if="error" id="terminal-library-error" class="library-error" role="alert">
          {{ $t(error) }}
        </p>
        <Button
          v-if="error === 'terminalExperience.libraryFailed' && !draft"
          type="button"
          size="sm"
          variant="outline"
          @click="load"
        >
          {{ $t('common.retry') }}
        </Button>
      </PopoverContent>
    </PopoverPortal>
  </PopoverRoot>
</template>

<script setup lang="ts">
import { usePhoneLayout } from '@/composables/useMobileNavigation';
import { invoke } from '@tauri-apps/api/core';
import { Braces, History, Pencil, Plus } from 'lucide-vue-next';
import { PopoverAnchor, PopoverContent, PopoverPortal, PopoverRoot } from 'radix-vue';
import { ulid } from 'ulidx';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { fuzzyRank } from '@/common/terminalPreferences';
import { shortcutLabel } from '@/common/terminalShortcuts';
import { useAppStore } from '@/store';
import { insertableCommand } from './command-capture';

type LibraryMode = 'history' | 'snippets';
type Snippet = { id: string; name: string; command: string };
type HistoryEntry = { id: number; hostName: string; command: string };
type Entry = Snippet & { hostName?: string };

const props = defineProps<{
  canInsert: boolean;
  insertCommand: (_command: string) => boolean;
}>();
const phone = usePhoneLayout();
const app = useAppStore();
const mode = ref<LibraryMode>();
const query = ref('');
const snippets = ref<Snippet[]>([]);
const history = ref<HistoryEntry[]>([]);
const draft = ref<Snippet>();
const removing = ref<Snippet>();
const confirmRemoval = () => {
  error.value = '';
  removing.value = snippets.value.find(item => item.id === draft.value?.id);
  void focusField('snippet-cancel-delete');
};
const cancelRemoval = () => {
  removing.value = undefined;
  error.value = '';
  void focusField('snippet-delete');
};
const loading = ref(false);
const pending = ref(false);
const error = ref('');
const validName = (name: string) => !!name.trim() && !/\p{Cc}/u.test(name);
const invalidField = ref<'name' | 'command'>();
const clearValidation = () => {
  if (error.value !== 'terminalExperience.invalidSnippet') return;
  invalidField.value = undefined;
  error.value = '';
};
const showValidation = (field: 'name' | 'command') => {
  invalidField.value = field;
  error.value = 'terminalExperience.invalidSnippet';
  void focusField(`snippet-${field}`);
};
let returnFocus: HTMLElement | null = null;
let restoreOnClose = true;
let revision = 0;
const buttons = [
  { id: 'snippets', icon: Braces },
  { id: 'history', icon: History },
] as const;

const entries = computed(() => {
  const results: Entry[] =
    mode.value === 'history'
      ? history.value.map(entry => ({ ...entry, id: String(entry.id), name: '' }))
      : snippets.value;
  return results
    .map(entry => ({
      entry,
      rank: fuzzyRank(query.value, `${entry.name} ${entry.command} ${entry.hostName ?? ''}`),
    }))
    .filter(({ rank }) => Number.isFinite(rank))
    .sort((a, b) => a.rank - b.rank)
    .map(({ entry }) => entry);
});

const load = async () => {
  const next = mode.value;
  if (!next) return;
  const request = ++revision;
  loading.value = true;
  error.value = '';
  try {
    if (next === 'snippets') {
      const result = await invoke<Snippet[]>('list_terminal_snippets');
      if (request === revision) snippets.value = result;
    } else {
      const result = await invoke<HistoryEntry[]>('list_terminal_history');
      if (request === revision) history.value = result;
    }
  } catch {
    if (request === revision) error.value = 'terminalExperience.libraryFailed';
  } finally {
    if (request === revision) loading.value = false;
  }
};

const close = (force = false, restore = true) => {
  if (!mode.value || (pending.value && !force)) return;
  restoreOnClose = restore;
  mode.value = undefined;
  revision++;
  draft.value = undefined;
  removing.value = undefined;
};

const focusField = (id: string) => nextTick(() => document.getElementById(id)?.focus());
const focusSearch = (event: Event) => {
  event.preventDefault();
  void focusField('terminal-library-search');
};
const restoreFocus = (event: Event) => {
  event.preventDefault();
  const focused = document.activeElement;
  if (restoreOnClose && (focused === document.body || focused?.closest('.command-library'))) {
    returnFocus?.focus();
  }
  restoreOnClose = true;
};

const keepAnchorInteraction = (event: CustomEvent<{ originalEvent: Event }>) => {
  const target = event.detail.originalEvent.target;
  if (target instanceof Element && target.closest('#terminal-library-buttons'))
    event.preventDefault();
};

const toggle = (next: LibraryMode) => {
  if (pending.value) return;
  if (mode.value === next) {
    close();
    return;
  }
  if (!mode.value)
    returnFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  mode.value = next;
  query.value = '';
  draft.value = undefined;
  removing.value = undefined;
  void load();
  void focusField('terminal-library-search');
};

const insert = (command?: string) => {
  if (!props.canInsert || !command || loading.value || error.value) return;
  if (props.insertCommand(command)) close(false, false);
};

const edit = (snippet?: Snippet) => {
  invalidField.value = undefined;
  draft.value = snippet ? { ...snippet } : { id: ulid(), name: '', command: '' };
  error.value = '';
  void focusField('snippet-name');
};
const endEdit = () => {
  draft.value = undefined;
  removing.value = undefined;
  error.value = '';
  void focusField('terminal-library-search');
};

const mutate = async (operation: string, payload: { snippet: Snippet } | { id: string }) => {
  if (pending.value) return;
  const request = ++revision;
  pending.value = true;
  loading.value = false;
  error.value = '';
  try {
    snippets.value = await invoke<Snippet[]>(operation, payload);
    if (request === revision) endEdit();
  } catch (failure) {
    if (request !== revision) return;
    const message = String(failure);
    if (message.includes('TERMINAL_COMMAND_INVALID')) {
      showValidation(draft.value && !validName(draft.value.name) ? 'name' : 'command');
    } else {
      error.value = message.includes('TERMINAL_SNIPPET_LIMIT')
        ? 'terminalExperience.snippetLimit'
        : 'terminalExperience.libraryFailed';
    }
  } finally {
    pending.value = false;
  }
};

const save = () => {
  if (!draft.value) return;
  if (!validName(draft.value.name)) return showValidation('name');
  if (!insertableCommand(draft.value.command)) return showValidation('command');
  void mutate('save_terminal_snippet', { snippet: { ...draft.value } });
};
const remove = () => {
  if (removing.value) void mutate('remove_terminal_snippet', { id: removing.value.id });
};

const closeForFocusChange = () => {
  if (!mode.value) return;
  const restore = !!document.activeElement?.closest('.command-library');
  close(true, false);
  if (restore) returnFocus?.focus();
};

defineExpose({ toggle, close, closeForFocusChange });
</script>

<style scoped>
.library-buttons,
.library-header,
.library-form-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}
.library-buttons button {
  flex: 0 0 28px;
  width: 28px;
  height: 28px;
}
.command-library {
  display: grid;
  width: min(360px, calc(100vw - 20px));
  max-height: min(460px, var(--radix-popover-content-available-height));
  overflow: auto;
  gap: 9px;
  z-index: 45;
  border: 1px solid hsl(var(--border));
  border-radius: 7px;
  background: hsl(var(--background));
  padding: 10px;
}
.library-header {
  min-height: 28px;
  justify-content: space-between;
}
.library-form {
  display: grid;
  gap: 6px;
}
.library-form-actions {
  justify-content: end;
}
.library-results {
  display: grid;
  gap: 2px;
  margin: 0;
  padding: 0;
  list-style: none;
}
.library-results li {
  display: flex;
  align-items: center;
}
.library-entry {
  display: grid;
  flex: 1;
  min-width: 0;
  height: auto;
  min-height: 32px;
  justify-content: stretch;
  justify-items: start;
  gap: 1px;
  text-align: start;
}
.library-entry :is(strong, code, small) {
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.library-entry small,
.library-feedback {
  color: hsl(var(--muted-foreground));
}
.library-error {
  color: hsl(var(--destructive-text));
}
</style>
