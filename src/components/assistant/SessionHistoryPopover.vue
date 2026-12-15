<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child>
      <button
        type="button"
        class="thread-switcher ui-pressable"
        :aria-label="$t('assistant.sessionHistory')"
        :title="currentTitle"
      >
        <MessageSquare :size="13" class="shrink-0 text-muted-foreground" aria-hidden="true" />
        <span class="thread-switcher-title">{{ currentTitle }}</span>
        <ChevronDown :size="12" class="shrink-0 text-muted-foreground" aria-hidden="true" />
      </button>
    </PopoverTrigger>
    <PopoverContent align="start" class="w-72 p-2">
      <div class="history-popover">
        <div class="history-toolbar">
          <Input
            v-model="query"
            class="h-7 text-xs"
            :placeholder="$t('assistant.searchThreads')"
            :aria-label="$t('assistant.searchThreads')"
          />
          <Button
            type="button"
            size="sm"
            variant="outline"
            class="h-7 shrink-0 px-2 text-xs"
            @click="onNewChat"
          >
            <Plus :size="13" aria-hidden="true" />
            {{ $t('assistant.newChat') }}
          </Button>
        </div>

        <div class="history-list" role="listbox" :aria-label="$t('assistant.sessionHistory')">
          <p v-if="!filteredSessions.length" class="history-empty">
            {{ $t('assistant.noThreads') }}
          </p>
          <div
            v-for="item in filteredSessions"
            :key="item.id"
            class="history-row"
            :data-active="item.id === activeThreadId"
          >
            <form
              v-if="renamingId === item.id"
              class="history-rename-form"
              @submit.prevent="commitRename(item.id)"
            >
              <Input
                v-model="renameDraft"
                class="h-6 text-xs"
                :aria-label="$t('assistant.renameThread')"
                @keydown.esc.stop.prevent="renamingId = ''"
              />
              <Button type="submit" size="sm" variant="ghost" class="h-6 px-1.5 text-[11px]">
                {{ $t('common.save') }}
              </Button>
            </form>
            <template v-else>
              <button
                type="button"
                role="option"
                :aria-selected="item.id === activeThreadId"
                class="history-select ui-pressable"
                @click="selectThread(item.id)"
              >
                <span class="history-item-title">
                  <Pin
                    v-if="item.pinnedAt"
                    :size="11"
                    class="shrink-0 text-muted-foreground"
                    aria-hidden="true"
                  />
                  <span class="truncate">{{ item.title || $t('assistant.newChat') }}</span>
                </span>
                <span class="history-item-meta">
                  {{ formatTime(item.updatedAt) }}
                  <span v-if="item.archivedAt"> · {{ $t('assistant.archived') }}</span>
                </span>
              </button>
              <div class="history-row-actions">
                <button
                  type="button"
                  class="history-icon-btn ui-pressable"
                  :aria-label="$t(item.pinnedAt ? 'assistant.unpinThread' : 'assistant.pinThread')"
                  :title="$t(item.pinnedAt ? 'assistant.unpinThread' : 'assistant.pinThread')"
                  @click.stop="emit('pin', item.id, !item.pinnedAt)"
                >
                  <Pin :size="12" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="history-icon-btn ui-pressable"
                  :aria-label="$t('assistant.renameThread')"
                  :title="$t('assistant.renameThread')"
                  @click.stop="startRename(item)"
                >
                  <Pencil :size="12" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="history-icon-btn ui-pressable"
                  :aria-label="$t('assistant.exportMarkdown')"
                  :title="$t('assistant.exportMarkdown')"
                  @click.stop="emit('export', item.id)"
                >
                  <Download :size="12" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="history-icon-btn ui-pressable"
                  :aria-label="
                    $t(item.archivedAt ? 'assistant.unarchiveThread' : 'assistant.archiveThread')
                  "
                  :title="
                    $t(item.archivedAt ? 'assistant.unarchiveThread' : 'assistant.archiveThread')
                  "
                  @click.stop="emit('archive', item.id, !item.archivedAt)"
                >
                  <Archive :size="12" aria-hidden="true" />
                </button>
                <button
                  type="button"
                  class="history-icon-btn history-icon-btn--danger ui-pressable"
                  :aria-label="$t('assistant.deleteThread')"
                  :title="$t('assistant.deleteThread')"
                  @click.stop="confirmDeleteId = confirmDeleteId === item.id ? '' : item.id"
                >
                  <Trash2 :size="12" aria-hidden="true" />
                </button>
              </div>
            </template>
            <div v-if="confirmDeleteId === item.id" class="history-delete-confirm">
              <span>{{ $t('assistant.deleteThreadConfirm') }}</span>
              <div class="flex gap-1">
                <Button
                  type="button"
                  size="sm"
                  variant="destructive"
                  class="h-6 px-2 text-[11px]"
                  @click="doDelete(item.id)"
                >
                  {{ $t('common.delete') }}
                </Button>
                <Button
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-6 px-2 text-[11px]"
                  @click="confirmDeleteId = ''"
                >
                  {{ $t('dialogOps.cancel') }}
                </Button>
              </div>
            </div>
          </div>
        </div>

        <label class="history-archived-toggle">
          <input
            type="checkbox"
            :checked="includeArchived"
            @change="emit('toggleArchived', ($event.currentTarget as HTMLInputElement).checked)"
          />
          <span>{{ $t('assistant.showArchived') }}</span>
        </label>
      </div>
    </PopoverContent>
  </Popover>
</template>

<script setup lang="ts">
import {
  Archive,
  ChevronDown,
  Download,
  MessageSquare,
  Pencil,
  Pin,
  Plus,
  Trash2,
} from 'lucide-vue-next';
import { computed, ref } from 'vue';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { useLang } from '@/lang';
import type { AssistantSessionSummary } from '@/common/assistant';

const props = defineProps<{
  sessions: AssistantSessionSummary[];
  activeThreadId: string;
  includeArchived: boolean;
}>();

const emit = defineEmits<{
  select: [threadId: string];
  newChat: [];
  rename: [threadId: string, title: string];
  pin: [threadId: string, pinned: boolean];
  archive: [threadId: string, archived: boolean];
  delete: [threadId: string];
  export: [threadId: string];
  toggleArchived: [include: boolean];
}>();

const { t } = useLang();
const open = ref(false);
const query = ref('');
const renamingId = ref('');
const renameDraft = ref('');
const confirmDeleteId = ref('');

const currentTitle = computed(() => {
  const active = props.sessions.find(s => s.id === props.activeThreadId);
  return active?.title?.trim() || t('assistant.newChat');
});

const filteredSessions = computed(() => {
  const needle = query.value.trim().toLowerCase();
  if (!needle) return props.sessions;
  return props.sessions.filter(item => item.title.toLowerCase().includes(needle));
});

const formatTime = (ms: number) => {
  if (!ms) return '';
  try {
    return new Date(ms).toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
  } catch {
    return '';
  }
};

const selectThread = (id: string) => {
  open.value = false;
  confirmDeleteId.value = '';
  renamingId.value = '';
  emit('select', id);
};

const onNewChat = () => {
  open.value = false;
  confirmDeleteId.value = '';
  renamingId.value = '';
  emit('newChat');
};

const startRename = (item: AssistantSessionSummary) => {
  renamingId.value = item.id;
  renameDraft.value = item.title;
  confirmDeleteId.value = '';
};

const commitRename = (id: string) => {
  const clean = renameDraft.value.trim();
  if (clean) emit('rename', id, clean);
  renamingId.value = '';
};

const doDelete = (id: string) => {
  confirmDeleteId.value = '';
  emit('delete', id);
};
</script>

<style scoped>
.thread-switcher {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  min-width: 0;
  max-width: 170px;
  height: 26px;
  border: 1px solid transparent;
  border-radius: 5px;
  background: transparent;
  padding: 0 6px;
  font-size: 12px;
  font-weight: 500;
  color: hsl(var(--foreground));
  cursor: pointer;
}

.thread-switcher:hover {
  background: var(--list-hover-bg);
}

.thread-switcher:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}

.thread-switcher-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.history-popover {
  display: grid;
  gap: 8px;
}

.history-toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
}

.history-list {
  display: grid;
  gap: 2px;
  max-height: 240px;
  overflow-y: auto;
}

.history-empty {
  margin: 0;
  padding: 12px 6px;
  text-align: center;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}

.history-row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 4px;
  border-radius: 5px;
  padding: 3px 4px;
}

.history-row:hover {
  background: var(--list-hover-bg);
}

.history-row[data-active='true'] {
  background: var(--list-active-bg);
}

.history-select {
  display: grid;
  gap: 1px;
  min-width: 0;
  border: 0;
  background: transparent;
  padding: 2px 4px;
  text-align: start;
  cursor: pointer;
}

.history-select:focus-visible {
  outline: 2px solid hsl(var(--ring));
  border-radius: 4px;
}

.history-item-title {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  font-size: 12px;
  font-weight: 500;
}

.history-item-meta {
  font-size: 11px;
  color: hsl(var(--muted-foreground));
}

.history-row-actions {
  display: flex;
  align-items: center;
  gap: 1px;
}

.history-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 22px;
  height: 22px;
  border: 0;
  border-radius: 4px;
  background: transparent;
  color: hsl(var(--muted-foreground));
  cursor: pointer;
}

.history-icon-btn:hover {
  background: hsl(var(--surface));
  color: hsl(var(--foreground));
}

.history-icon-btn--danger:hover {
  color: hsl(var(--destructive-text));
}

.history-icon-btn:focus-visible {
  outline: 2px solid hsl(var(--ring));
}

.history-rename-form {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  gap: 4px;
}

.history-delete-confirm {
  grid-column: 1 / -1;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  border-top: 1px solid hsl(var(--border));
  padding-top: 4px;
  font-size: 11px;
  color: hsl(var(--destructive-text));
}

.history-archived-toggle {
  display: flex;
  align-items: center;
  gap: 6px;
  border-top: 1px solid hsl(var(--border));
  padding-top: 6px;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
  cursor: pointer;
}
</style>
