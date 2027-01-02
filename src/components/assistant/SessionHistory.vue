<template>
  <section class="history-popover" :aria-label="$t('assistant.sessionHistory')">
    <h2 class="text-sm font-semibold">{{ $t('assistant.sessionHistory') }}</h2>
    <div class="history-toolbar">
      <Input
        v-model="query"
        class="h-7 text-xs"
        :placeholder="$t('assistant.searchThreads')"
        :aria-label="$t('assistant.searchThreads')"
      />
    </div>

    <div class="history-list" role="listbox" :aria-label="$t('assistant.sessionHistory')">
      <p v-if="!filteredSessions.length" class="history-empty">
        {{ $t(query.trim() ? 'assistant.noThreadMatches' : 'assistant.noThreads') }}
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
              {{ [item.scopeLabel, formatTime(item.updatedAt)].filter(Boolean).join(' · ') }}
              <span v-if="item.archivedAt"> · {{ $t('assistant.archived') }}</span>
            </span>
          </button>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button
                variant="ghost"
                size="icon-sm"
                type="button"
                class="h-7 w-7"
                :aria-label="$t('assistant.chatActions', { title: item.title })"
              >
                <Ellipsis :size="14" aria-hidden="true" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <DropdownMenuItem @select="emit('pin', item.id, !item.pinnedAt)"
                ><Pin :size="14" />{{
                  $t(item.pinnedAt ? 'assistant.unpinThread' : 'assistant.pinThread')
                }}</DropdownMenuItem
              >
              <DropdownMenuItem @select="startRename(item)"
                ><Pencil :size="14" />{{ $t('assistant.renameThread') }}</DropdownMenuItem
              >
              <DropdownMenuItem @select="emit('export', item.id)"
                ><Download :size="14" />{{ $t('assistant.exportMarkdown') }}</DropdownMenuItem
              >
              <DropdownMenuItem @select="emit('archive', item.id, !item.archivedAt)"
                ><Archive :size="14" />{{
                  $t(item.archivedAt ? 'assistant.unarchiveThread' : 'assistant.archiveThread')
                }}</DropdownMenuItem
              >
              <DropdownMenuItem class="text-destructive" @select="confirmDeleteId = item.id"
                ><Trash2 :size="14" />{{ $t('assistant.deleteThread') }}</DropdownMenuItem
              >
            </DropdownMenuContent>
          </DropdownMenu>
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
  </section>
</template>

<script setup lang="ts">
import { Archive, Ellipsis, Download, Pencil, Pin, Trash2 } from 'lucide-vue-next';
import { computed, ref } from 'vue';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  DropdownMenuItem,
} from '@/components/ui/dropdown-menu';
import { useLang } from '@/lang';
import type { AssistantSessionSummary } from '@/common/assistant';

const props = defineProps<{
  sessions: (AssistantSessionSummary & { scopeLabel: string })[];
  activeThreadId: string;
  includeArchived: boolean;
}>();

const emit = defineEmits<{
  select: [threadId: string];
  rename: [threadId: string, title: string];
  pin: [threadId: string, pinned: boolean];
  archive: [threadId: string, archived: boolean];
  delete: [threadId: string];
  export: [threadId: string];
  toggleArchived: [include: boolean];
}>();

const query = ref('');
const renamingId = ref('');
const renameDraft = ref('');
const confirmDeleteId = ref('');

const filteredSessions = computed(() => {
  const needle = query.value.trim().toLowerCase();
  if (!needle) return props.sessions;
  return props.sessions.filter(item =>
    [item.title, item.scopeLabel].join(' ').toLowerCase().includes(needle),
  );
});

const { locale } = useLang();
const dateFormat = computed(
  () =>
    new Intl.DateTimeFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en-US', {
      month: 'short',
      day: 'numeric',
    }),
);
const formatTime = (ms: number) => (ms && Number.isFinite(ms) ? dateFormat.value.format(ms) : '');

const selectThread = (id: string) => {
  confirmDeleteId.value = '';
  renamingId.value = '';
  emit('select', id);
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
.history-popover {
  display: grid;
  grid-template-rows: auto auto minmax(0, 1fr) auto;
  gap: 10px;
  height: 100%;
  min-height: 0;
  padding: 14px 10px;
}
.history-popover h2 {
  padding-inline: 4px;
}
.history-toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
}

.history-list {
  display: grid;
  gap: 2px;
  align-content: start;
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
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  font-size: 11px;
  color: hsl(var(--muted-foreground));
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
