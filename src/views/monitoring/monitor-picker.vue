<script setup lang="ts">
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogDescription,
  DialogFooter,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { buildTargetSummary } from '@/common/hosts';
import { useConnectionStore, useSecretStore } from '@/store';
import { useMonitoringStore } from '@/store/monitoringStore';

const props = defineProps<{ hostId?: string }>();
const emit = defineEmits<{ select: [ids: string[]]; close: [] }>();
const connections = useConnectionStore();
const secrets = useSecretStore();
const monitoring = useMonitoringStore();
const query = ref('');
const selected = ref<string[]>([]);
const choices = computed(() => {
  const watched = new Set(monitoring.watched);
  return connections.allConnections.flatMap(({ host, connection }) => {
    if (
      connection.protocol !== 'ssh' ||
      (props.hostId ? host.id !== props.hostId : watched.has(connection.id))
    )
      return [];
    const summary = buildTargetSummary(host, connection, connections.hostRecords, secrets.secrets);
    return [
      {
        id: connection.id,
        hostId: host.id,
        title: [host.name, summary.label].filter(Boolean).join(' · '),
        detail: [
          summary.effectiveEndpoint,
          summary.environment,
          summary.routeSummary === 'Direct' ? null : summary.routeSummary,
        ]
          .filter(Boolean)
          .join(' · '),
        repair: !!connection.repairIssue,
      },
    ];
  });
});
const results = computed(() => {
  const term = query.value.trim().toLocaleLowerCase();
  return choices.value.filter(item =>
    [item.title, item.detail].join(' ').toLocaleLowerCase().includes(term),
  );
});
const valid = computed(() =>
  selected.value.filter(id => choices.value.some(item => item.id === id && !item.repair)),
);
const submit = () => {
  if (!valid.value.length) return;
  emit('close');
  emit('select', valid.value);
};
</script>

<template>
  <Dialog :open="true" @update:open="open => !open && emit('close')">
    <DialogContent mobile="sheet">
      <DialogHeader>
        <DialogTitle>{{ $t('monitoring.add') }}</DialogTitle>
        <DialogDescription>{{ $t('monitoring.pickHint') }}</DialogDescription>
      </DialogHeader>
      <Input
        v-model="query"
        type="search"
        :aria-label="$t('home.search')"
        :placeholder="$t('home.search')"
      />
      <div class="max-h-[42vh] overflow-auto">
        <p v-if="!results.length" class="p-3 text-sm text-muted-foreground" role="status">
          {{ $t('home.noMatches') }}
        </p>
        <div v-for="item in results" :key="item.id" class="flex items-center">
          <label class="choice ui-pressable min-w-0 flex-1">
            <input v-model="selected" type="checkbox" :value="item.id" :disabled="item.repair" />
            <span class="min-w-0">
              <strong class="block font-medium">{{ item.title }}</strong>
              <span class="text-xs text-muted-foreground">{{ item.detail }}</span>
              <span v-if="item.repair" class="block text-xs text-destructive-text">{{
                $t('home.needsRepair')
              }}</span>
            </span>
          </label>
          <Button v-if="item.repair" as-child variant="outline" size="sm">
            <RouterLink
              :to="{
                name: 'Home',
                query: {
                  editHost: item.hostId,
                  conn: item.id,
                  from: hostId ? undefined : 'monitoring',
                },
              }"
              @click="emit('close')"
              >{{ $t('common.edit') }}</RouterLink
            >
          </Button>
        </div>
      </div>
      <DialogFooter>
        <Button variant="outline" @click="emit('close')">{{ $t('dialogOps.cancel') }}</Button>
        <Button :disabled="!valid.length" @click="submit">{{
          $t('monitoring.startSelected', { count: valid.length })
        }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
.choice {
  display: flex;
  gap: 12px;
  align-items: center;
  padding: 9px;
  border-radius: 6px;
  font-size: 0.875rem;
  overflow-wrap: anywhere;
  cursor: pointer;
}
.choice:has(:disabled) {
  cursor: default;
}
.choice:not(:has(:disabled)):hover {
  background: var(--list-hover-bg);
}
.choice:has(:checked) {
  background: hsl(var(--selection));
}
.choice:focus-within {
  box-shadow: inset 0 0 0 2px hsl(var(--ring));
}
</style>
