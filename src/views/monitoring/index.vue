<template>
  <section class="monitoring-page">
    <Teleport v-if="isPageActive && hosts.length" to="#app-main-bar-actions" defer>
      <div class="monitor-controls">
        <MonitorInterval v-model="monitoring.dashboardInterval" />
        <Button
          id="monitoring-run"
          type="button"
          size="sm"
          class="h-7 px-2.5 text-xs"
          @click="running = !running"
        >
          {{ $t(running ? 'monitoring.pause' : 'monitoring.start') }}
        </Button>
      </div>
    </Teleport>

    <p v-if="loadError" class="page-notice" role="alert">{{ $t('monitoring.loadFailed') }}</p>
    <div v-if="loading && !hosts.length" class="empty-page" role="status">
      {{ $t('monitoring.loadingHosts') }}
    </div>
    <div v-else-if="!hosts.length" class="empty-page">
      <Activity :size="23" aria-hidden="true" />
      <h2>{{ $t('monitoring.empty') }}</h2>
      <p>{{ $t('monitoring.emptyDescription') }}</p>
      <Button as-child>
        <RouterLink :to="{ name: 'Home' }">{{ $t('sessions.browseHosts') }}</RouterLink>
      </Button>
    </div>

    <div v-else class="monitor-content">
      <section v-if="selected" class="monitor-detail" aria-labelledby="monitored-host">
        <div class="section-heading monitor-heading">
          <div class="min-w-0">
            <h2 id="monitored-host">{{ selected.name }}</h2>
            <p class="truncate text-xs text-muted-foreground">
              {{
                [
                  selected.environment,
                  selected.username
                    ? `${selected.username}@${selected.host}:${selected.port}`
                    : `${selected.host}:${selected.port}`,
                ]
                  .filter(Boolean)
                  .join(' · ')
              }}
            </p>
          </div>
          <select
            v-model.number="range"
            class="ui-field chart-range"
            :aria-label="$t('monitoring.range')"
          >
            <option :value="15">{{ $t('monitoring.last15') }}</option>
            <option :value="60">{{ $t('monitoring.lastHour') }}</option>
          </select>
        </div>
        <div class="monitor-chart">
          <figure
            class="cpu-chart"
            :aria-label="$t('monitoring.cpuChart', { value: percent(latest?.cpu) })"
          >
            <figcaption>
              {{ $t('monitoring.cpu') }} <strong>{{ percent(latest?.cpu) }}</strong>
            </figcaption>
            <div class="chart-body">
              <div class="scale" aria-hidden="true">
                <span>100%</span><span>50%</span><span>0%</span>
              </div>
              <MetricChart :points="cpuPoints" :from="chartStart" :to="chartEnd" :gap="gap" grid />
            </div>
            <div class="chart-times">
              <span>{{ latest ? sampleTime(chartStart) : missing }}</span>
              <span>{{ latest ? sampleTime(chartEnd) : missing }}</span>
            </div>
          </figure>
          <MonitorMetrics class="detail-metrics" :sample="latest" show-latency />
        </div>
        <p v-if="selectedReading?.error" class="detail-error" role="status">
          {{ errorLabel(selectedReading.error) }}
        </p>
      </section>

      <section class="fleet" aria-labelledby="watched-hosts">
        <div class="section-heading monitor-heading">
          <h2 id="watched-hosts">{{ $t('monitoring.hosts') }}</h2>
        </div>
        <div class="fleet-scroll">
          <table class="fleet-table">
            <thead>
              <tr>
                <th scope="col">{{ $t('ssh.host') }}</th>
                <th scope="col">{{ $t('monitoring.cpu') }}</th>
                <th scope="col">{{ $t('monitoring.memory') }}</th>
                <th scope="col">{{ $t('monitoring.uptime') }}</th>
                <th scope="col">{{ $t('monitoring.status') }}</th>
                <th scope="col">
                  <span class="sr-only">{{ $t('monitoring.actions') }}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="host in rows" :key="host.id" :data-selected="selected?.id === host.id">
                <th scope="row">
                  <button
                    :id="`watched-host-${host.id}`"
                    type="button"
                    class="host-link ui-pressable"
                    :title="host.name"
                    :aria-pressed="selected?.id === host.id"
                    @click="selectedId = host.id"
                  >
                    {{ host.name }}
                  </button>
                </th>
                <td>
                  <div class="fleet-metric">
                    <span>{{ percent(host.sample?.cpu) }}</span>
                    <MetricChart :points="host.cpu" :gap="gap" />
                  </div>
                </td>
                <td>
                  <div class="fleet-metric">
                    <span>{{ percent(host.sample?.memory) }}</span>
                    <MetricChart :points="host.memory" :gap="gap" />
                  </div>
                </td>
                <td>{{ formatUptime(host.sample?.uptimeSeconds) }}</td>
                <td>
                  <span class="status fleet-status" :data-tone="statusTone(host.status)">
                    <span :title="$t(`monitoring.${host.status}`)">
                      {{ $t(`monitoring.${host.status}`) }}
                    </span>
                  </span>
                  <time
                    class="last-sample"
                    :aria-label="`${$t('monitoring.lastSample')} ${sampleTime(host.sample?.at)}`"
                    :datetime="host.sample ? new Date(host.sample.at).toISOString() : undefined"
                  >
                    {{ sampleTime(host.sample?.at) }}
                  </time>
                </td>
                <td>
                  <div class="row-actions">
                    <Button
                      v-if="running && statusTone(host.status) === 'warning'"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :title="$t('monitoring.retryNamed', { name: host.name })"
                      :aria-label="$t('monitoring.retryNamed', { name: host.name })"
                      @click="retryHost(host.id)"
                    >
                      <RotateCw :size="15" aria-hidden="true" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :title="$t('monitoring.openTerminalNamed', { name: host.name })"
                      :aria-label="$t('monitoring.openTerminalNamed', { name: host.name })"
                      @click="openTerminal(host)"
                    >
                      <Terminal :size="16" aria-hidden="true" />
                    </Button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { Activity, RotateCw, Terminal } from 'lucide-vue-next';
import { toast } from 'vue-sonner';
import { Button } from '@/components/ui/button';
import { useRouteActive } from '@/composables';
import { useLang } from '@/lang';
import { useConnectionStore, useSessionStore, type Connection } from '@/store';
import { latestSample, useMonitoringStore, type MonitorStatus } from '@/store/monitoringStore';
import { useVaultStore } from '@/store/vaultStore';
import { missing, percent, statusTone, useMetricLabels } from './metrics';
import MetricChart from './metric-chart.vue';
import MonitorInterval from './monitor-interval.vue';
import MonitorMetrics from './monitor-metrics.vue';

defineOptions({ name: 'MonitoringView' });

const router = useRouter();
const route = useRoute();
const isPageActive = useRouteActive();
const { t } = useLang();
const { sampleTime, formatUptime, errorLabel } = useMetricLabels();
const connections = useConnectionStore();
const sessions = useSessionStore();
const vault = useVaultStore();
const monitoring = useMonitoringStore();
const running = ref(false);
const loading = ref(false);
const loadError = ref(false);
const selectedId = ref('');
const range = ref(15);
const hosts = computed(() => {
  const watched = new Set(monitoring.watched);
  return connections.connections.filter(
    (host): host is Connection & { id: string } => host.id !== undefined && watched.has(host.id),
  );
});
const selected = computed(
  () => hosts.value.find(host => host.id === selectedId.value) ?? hosts.value[0],
);
const selectedReading = computed(() =>
  selected.value ? monitoring.readings[selected.value.id] : undefined,
);
const latest = computed(() => latestSample(selectedReading.value));
const chartEnd = computed(() => latest.value?.at ?? 0);
const chartStart = computed(() => chartEnd.value - range.value * 60_000);
const cpuPoints = computed(() =>
  (selectedReading.value?.samples ?? [])
    .filter(sample => sample.at >= chartStart.value)
    .map(sample => ({ at: sample.at, value: sample.cpu })),
);
const gap = computed(() => monitoring.dashboardInterval * 2500);
const rows = computed(() =>
  hosts.value.map(host => {
    const reading = monitoring.readings[host.id];
    const recent = (reading?.samples ?? []).slice(-30);
    const status: MonitorStatus =
      vault.status?.locked && running ? 'authRequired' : (reading?.status ?? 'paused');
    return {
      ...host,
      status,
      sample: latestSample(reading),
      cpu: recent.map(sample => ({ at: sample.at, value: sample.cpu })),
      memory: recent.map(sample => ({ at: sample.at, value: sample.memory })),
    };
  }),
);

const targets = computed(() =>
  running.value && route.name === 'Monitoring' && monitoring.windowVisible && !vault.status?.locked
    ? hosts.value.map(host => ({ connectionId: host.id, interval: monitoring.dashboardInterval }))
    : [],
);
watch(targets, next => monitoring.setTargets('dashboard', next), {
  immediate: true,
  flush: 'sync',
});
onScopeDispose(() => monitoring.setTargets('dashboard', []));

onActivated(async () => {
  loadError.value = false;
  loading.value = true;
  try {
    await connections.fetchConnections();
  } catch {
    loadError.value = true;
  } finally {
    loading.value = false;
  }
});

const retryHost = (id: string) => {
  const host = document.getElementById(`watched-host-${id}`) ?? undefined;
  monitoring.retry(id, host);
  host?.focus();
};

const openTerminal = (host: Connection) => {
  if (!sessions.open(host)) {
    toast.error(t('sessions.limit'));
    return;
  }
  void router.push({ name: 'Terminal' });
};
</script>

<style scoped>
.monitoring-page,
.monitor-content {
  display: grid;
  align-content: start;
  min-width: 0;
  gap: 16px;
}
.monitor-content {
  padding: 16px var(--page-gutter) 24px;
}
.monitor-controls,
.monitor-heading {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}
.monitor-controls button {
  min-width: 144px;
}
.monitor-detail,
.fleet {
  min-width: 0;
  border: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  border-radius: 8px;
  background: hsl(var(--card));
}
.monitor-heading {
  min-height: 44px;
  padding: 8px 14px;
  border-bottom: 1px solid hsl(var(--border));
}
.monitor-heading h2 {
  margin: 0;
  font-size: 0.9rem;
  font-weight: 600;
  overflow-wrap: anywhere;
}
.chart-range {
  height: 30px;
  padding-inline: 8px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
  font-size: 0.8125rem;
}
.monitor-chart {
  display: grid;
  grid-template-columns: minmax(0, 2fr) minmax(180px, 1fr);
  gap: 14px;
  padding: 12px 14px;
}
.cpu-chart {
  min-width: 0;
  margin: 0;
}
.cpu-chart figcaption {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 8px;
  font-size: 0.8125rem;
}
.chart-body {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr);
  height: 110px;
  gap: 6px;
}
.scale,
.chart-times,
.last-sample {
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
  font-variant-numeric: tabular-nums;
}
.scale,
.chart-times {
  display: flex;
  justify-content: space-between;
}
.scale {
  flex-direction: column;
  text-align: end;
}
.chart-times {
  margin: 5px 0 0 36px;
}
.detail-metrics {
  align-content: start;
  padding-inline-start: 14px;
  border-inline-start: 1px solid hsl(var(--border));
}
.detail-error {
  margin: 0 14px 12px;
  color: hsl(var(--muted-foreground));
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}
.fleet-scroll {
  overflow-x: auto;
}
.fleet-table {
  width: 100%;
  min-width: 528px;
  border-collapse: collapse;
  table-layout: fixed;
  font-size: 0.8125rem;
}
.fleet-table th:first-child {
  width: 24%;
}
.fleet-table th:nth-child(4) {
  width: 13%;
}
.fleet-table th:nth-child(5) {
  width: 22%;
}
.fleet-table th:last-child {
  width: 70px;
}
.fleet-table th,
.fleet-table td {
  height: 54px;
  padding: 5px 9px;
  border-bottom: 1px solid hsl(var(--border));
  text-align: start;
  font-variant-numeric: tabular-nums;
}
.fleet-table thead th {
  height: 32px;
  color: hsl(var(--muted-foreground));
  font-size: 0.75rem;
  font-weight: 500;
}
.fleet-table tbody tr:last-child > * {
  border-bottom: 0;
}
.fleet-table tbody tr {
  transition: background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
}
.fleet-table tbody tr:hover {
  background: var(--list-hover-bg);
}
.fleet-table tr[data-selected='true'],
.fleet-table tr[data-selected='true']:hover {
  background: hsl(var(--selection) / 0.65);
  box-shadow: inset 2px 0 0 hsl(var(--ring));
}
.host-link {
  display: block;
  width: 100%;
  padding: 4px;
  overflow: hidden;
  border-radius: 5px;
  text-align: start;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.fleet-metric {
  display: grid;
  grid-template-columns: 3.2ch minmax(16px, 76px);
  align-items: center;
  height: 22px;
  gap: 6px;
}
.fleet-status {
  max-width: 100%;
}
.fleet-status span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.last-sample {
  display: block;
  margin-top: 2px;
}
.row-actions {
  display: flex;
  justify-content: end;
}
@media (max-width: 760px) {
  .monitor-chart {
    grid-template-columns: minmax(0, 1fr);
  }
  .detail-metrics {
    padding: 10px 0 0;
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
