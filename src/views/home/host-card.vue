<script setup lang="ts">
import { Monitor, Star } from 'lucide-vue-next';
import { hostIcon } from '@/common/hostMarkers';
import { formatEndpoint, type HostRecord } from '@/common/hosts';
import { sessionStatusTone, type SessionStatus } from '@/store';
import { useLang } from '@/lang';
import { touchTerminal } from '@/composables/usePlatform';

const props = defineProps<{
  host: HostRecord;
  favorite: boolean;
  environment: string;
  status?: SessionStatus;
  connected: number;
}>();
defineEmits<{ edit: [opener: string, organization: boolean] }>();
const { t } = useLang();

const address = computed(() => {
  const first = props.host.connections[0];
  return (
    props.host.address.trim() || (first ? formatEndpoint(first.effectiveHost, first.port) : '')
  );
});
const repair = computed(() => props.host.connections.some(c => c.repairIssue));
const statusText = computed(() => {
  if (props.connected > 1) return t('hostLibrary.connectedCount', { count: props.connected });
  return props.status ? t(`sessions.status.${props.status}`) : t('hostLibrary.notConnected');
});
const tags = computed(() => {
  const available = 3 - Number(!!props.environment) - Number(repair.value);
  return props.host.tags.slice(0, available);
});
const metadata = computed(() =>
  [props.host.operatingSystem || t('hostLibrary.setSystem'), props.environment, ...props.host.tags]
    .filter(Boolean)
    .join(' · '),
);
</script>

<template>
  <article
    class="host-card"
    :class="{ touch: touchTerminal }"
    :aria-label="host.name"
    :data-host-id="host.id"
  >
    <div class="card-heading">
      <button
        :id="`host-detail-${host.id}`"
        type="button"
        class="card-identity ui-pressable"
        :aria-label="$t('home.openDetails', { name: host.name })"
        :title="[host.name, address].filter(Boolean).join(' · ')"
        @click="$emit('edit', `host-detail-${host.id}`, false)"
      >
        <span class="host-marker" :data-host-color="host.color" aria-hidden="true">
          <component :is="hostIcon(host.icon)" :size="19" />
        </span>
        <span class="min-w-0">
          <span class="flex items-center gap-1.5">
            <strong class="truncate">{{ host.name }}</strong>
            <Star
              v-if="favorite"
              :size="13"
              class="shrink-0 text-[hsl(var(--status-warning))]"
              fill="currentColor"
              :aria-label="$t('home.favorites')"
            />
          </span>
          <span class="host-address truncate">{{ address }}</span>
        </span>
      </button>
      <slot name="menu" />
    </div>

    <div class="card-metadata">
      <button
        :id="`host-metadata-${host.id}`"
        type="button"
        class="host-metadata ui-pressable"
        :aria-label="$t('hostLibrary.editMetadata', { name: host.name })"
        :aria-description="metadata"
        :title="metadata"
        @click="$emit('edit', `host-metadata-${host.id}`, true)"
      >
        <span class="host-system">
          <svg
            v-if="/^windows\b/i.test(host.operatingSystem || '')"
            width="12"
            height="12"
            viewBox="0 0 13 13"
            fill="currentColor"
            aria-hidden="true"
          >
            <path d="M0 0h6v6H0zM7 0h6v6H7zM0 7h6v6H0zM7 7h6v6H7z" />
          </svg>
          <Monitor v-else :size="14" aria-hidden="true" />
          <span class="truncate">{{ host.operatingSystem || $t('hostLibrary.setSystem') }}</span>
        </span>
        <span v-if="repair || environment || tags.length" class="host-tags">
          <span v-if="repair" class="host-tag repair">{{ $t('home.needsRepair') }}</span>
          <span v-if="environment" class="host-tag environment">{{ environment }}</span>
          <span v-for="tag in tags" :key="tag" class="host-tag">{{ tag }}</span>
          <span v-if="tags.length < host.tags.length" class="more-tags"
            >+{{ host.tags.length - tags.length }}</span
          >
        </span>
      </button>
      <span
        class="host-status"
        :data-status="status || 'idle'"
        :data-tone="sessionStatusTone(status)"
      >
        {{ statusText }}
      </span>
    </div>
    <slot />
  </article>
</template>

<style scoped>
.host-card {
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  min-width: 0;
  padding: 12px 14px;
  border: 1px solid hsl(var(--border));
  border-radius: 12px;
  background: hsl(var(--background));
  color: hsl(var(--foreground));
  font-size: 12px;
}
.host-card:focus-within {
  border-color: hsl(var(--primary-text) / 0.65);
}
.card-heading,
.card-identity,
.host-system,
.host-status,
.host-tags {
  display: flex;
  align-items: center;
}
.card-heading {
  gap: 8px;
}
.card-identity,
.host-metadata {
  text-align: start;
  border-radius: 5px;
  min-width: 0;
}
.card-identity {
  flex: 1;
  gap: 10px;
  height: 40px;
}
.card-identity strong {
  font-size: 15px;
  line-height: 20px;
  font-weight: 600;
}
.card-identity:hover strong,
.host-metadata:hover .host-system {
  color: hsl(var(--primary-text));
  text-decoration: underline;
  text-underline-offset: 3px;
}
.host-marker {
  display: grid;
  flex: 0 0 36px;
  height: 36px;
  place-items: center;
  border-radius: 9px;
  background: hsl(var(--host-marker-color, var(--muted-foreground)) / 0.11);
  color: hsl(var(--host-marker-color, var(--muted-foreground)));
}
.host-address {
  display: block;
  line-height: 18px;
  color: hsl(var(--muted-foreground));
}
.card-metadata {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: start;
  column-gap: 8px;
}
.host-metadata {
  display: grid;
  grid-column: 1/-1;
  grid-row: 1;
  grid-template-columns: subgrid;
  row-gap: 6px;
}
.host-system,
.host-status {
  gap: 6px;
  min-width: 0;
  height: 20px;
  white-space: nowrap;
}
.host-system svg {
  flex-shrink: 0;
}
.host-status {
  grid-row: 1;
  grid-column: 2;
  position: relative;
  color: hsl(var(--muted-foreground));
}
.host-status::before {
  content: '';
  width: 7px;
  height: 7px;
  border: 1px solid currentColor;
  border-radius: 50%;
}
.host-status[data-tone='success'] {
  color: hsl(var(--status-success));
}
.host-status[data-status='connecting'] {
  color: hsl(var(--primary-text));
}
.host-status[data-tone='error'] {
  color: hsl(var(--destructive-text));
}
.host-status:is([data-tone='success'], [data-tone='error'], [data-status='connecting'])::before {
  background: currentColor;
}
.host-tags {
  grid-column: 1/-1;
  gap: 5px;
  min-width: 0;
}
.host-tag {
  overflow: hidden;
  padding-inline: 6px;
  border-radius: 4px;
  background: hsl(var(--muted));
  color: hsl(var(--muted-foreground));
  line-height: 20px;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.environment {
  color: hsl(var(--primary-text));
  background: hsl(var(--primary-text) / 0.09);
}
.repair {
  color: hsl(var(--destructive-text));
  background: hsl(var(--destructive-text) / 0.08);
}
.more-tags {
  flex-shrink: 0;
  color: hsl(var(--muted-foreground));
  font-variant-numeric: tabular-nums;
}
.host-card.touch .card-identity,
.host-card.touch .host-metadata {
  min-height: 44px;
}
</style>
