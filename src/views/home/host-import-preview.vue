<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { touchTerminal } from '@/composables/usePlatform';
import type { HostArchive } from '@/common/hostTransfer';

const props = defineProps<{ hosts: HostArchive['hosts']; disabled: boolean }>();
const selected = defineModel<Set<string>>({ required: true });
const query = ref('');
const batchSize = 100;
const limit = ref(batchSize);
const list = ref<HTMLElement>();

const rows = computed(() =>
  props.hosts.map(({ id, name, username, host, port }) => {
    const address = host.includes(':') && !host.startsWith('[') ? `[${host}]` : host;
    const endpoint = `${username ? username + '@' : ''}${address}:${port}`;
    return { id, name, endpoint };
  }),
);
const filter = computed(() => query.value.trim().toLocaleLowerCase());
const matches = computed(() =>
  filter.value
    ? rows.value.filter(row =>
        `${row.name} ${row.endpoint}`.toLocaleLowerCase().includes(filter.value),
      )
    : rows.value,
);
const showMore = async () => {
  const firstNewRow = limit.value;
  limit.value += batchSize;
  await nextTick();
  list.value?.querySelectorAll('input')[firstNewRow]?.focus();
};
const checkedCount = computed(() =>
  matches.value.reduce((count, row) => count + Number(selected.value.has(row.id)), 0),
);
const allChecked = computed(
  () => !!matches.value.length && checkedCount.value === matches.value.length,
);
const toggleAll = () => {
  const next = new Set(selected.value);
  for (const { id } of matches.value) {
    if (allChecked.value) next.delete(id);
    else next.add(id);
  }
  selected.value = next;
};

watch(
  () => props.hosts,
  () => (query.value = ''),
);
watch(matches, () => {
  limit.value = batchSize;
  list.value?.scrollTo(0, 0);
});
</script>

<template>
  <section class="grid min-w-0 gap-2" aria-labelledby="host-import-count">
    <Input
      v-if="hosts.length > 8"
      v-model="query"
      type="search"
      :aria-label="$t('home.search')"
      :placeholder="$t('home.search')"
      :disabled="disabled"
    />
    <div class="min-w-0 overflow-hidden rounded-md border border-border">
      <div class="flex flex-wrap items-center justify-between gap-x-2 bg-muted px-3 text-xs">
        <label
          class="ui-pressable flex items-center gap-2.5 font-medium"
          :class="touchTerminal ? 'min-h-[42px]' : 'min-h-9'"
          :data-disabled="disabled || !matches.length || undefined"
        >
          <input
            type="checkbox"
            class="ui-field h-4 w-4"
            :disabled="disabled || !matches.length"
            :checked="allChecked"
            :indeterminate="checkedCount > 0 && !allChecked"
            @change="toggleAll"
          />
          {{ $t(filter ? 'hostLibrary.selectMatches' : 'hostLibrary.selectAll') }}
        </label>
        <span id="host-import-count" class="text-muted-foreground tabular-nums" role="status">
          {{ $t('hostLibrary.previewCount', { count: selected.size, total: hosts.length }) }}
        </span>
      </div>
      <ul ref="list" class="host-import-list overflow-y-auto overscroll-contain">
        <li v-if="!matches.length" class="p-3 text-sm text-muted-foreground" role="status">
          {{ $t('home.noMatches') }}
        </li>
        <li v-for="row in matches.slice(0, limit)" :key="row.id" class="border-t border-border">
          <label
            class="ui-pressable flex items-center gap-2.5 px-3 py-1.5 text-sm"
            :class="[
              selected.has(row.id) && 'host-selected',
              disabled ? 'cursor-not-allowed' : 'host-selectable',
            ]"
            :data-disabled="disabled || undefined"
          >
            <input
              v-model="selected"
              type="checkbox"
              class="ui-field h-4 w-4 shrink-0"
              :value="row.id"
              :disabled="disabled"
            />
            <span class="min-w-0">
              <span class="block truncate font-medium" :title="row.name">{{ row.name }}</span>
              <span
                class="block truncate font-mono text-xs text-muted-foreground"
                :title="row.endpoint"
                >{{ row.endpoint }}</span
              >
            </span>
          </label>
        </li>
        <li v-if="matches.length > limit" class="p-1">
          <Button class="w-full" variant="ghost" size="sm" :disabled="disabled" @click="showMore">
            {{ $t('hostLibrary.showMore') }}
          </Button>
        </li>
      </ul>
    </div>
  </section>
</template>

<style scoped>
.host-import-list {
  max-height: min(36dvh, 20rem, max(7rem, 100dvh - 25rem));
}

.host-selectable:hover {
  background: var(--list-hover-bg);
}

.host-selected {
  background: var(--list-active-bg);
}

.host-selected.host-selectable:hover {
  background: var(--list-active-hover-bg);
}
</style>
