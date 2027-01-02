<template>
  <section class="monitoring-page">
    <MonitorPicker
      v-if="picking && isPageActive"
      @select="monitoring.startWatching"
      @close="closePicker"
    />

    <div v-if="loadError" class="page-notice flex items-center gap-3" role="alert">
      {{ $t('monitoring.loadFailed') }}
      <Button variant="outline" size="sm" :disabled="loading" @click="loadHosts">{{
        $t('common.retry')
      }}</Button>
    </div>
    <div v-if="loading && !hosts.length" class="empty-page" role="status">
      {{ $t('monitoring.loadingHosts') }}
    </div>
    <div v-else-if="!loadError && !hosts.length" class="empty-page">
      <Activity :size="23" aria-hidden="true" />
      <h2>{{ $t('monitoring.empty') }}</h2>
      <p>
        {{ $t(connections.connections.length ? 'monitoring.emptyDescription' : 'home.noSshHosts') }}
      </p>
      <Button v-if="connections.connections.length" id="monitoring-add" @click="picking = true">
        <Plus :size="16" />{{ $t('monitoring.add') }}
      </Button>
      <Button v-else as-child>
        <RouterLink
          :to="{ name: 'Home', query: { addHost: '1', addProtocol: 'ssh', from: 'monitoring' } }"
          >{{ $t('monitoring.addSshHost') }}</RouterLink
        >
      </Button>
    </div>

    <div v-else-if="hosts.length" class="monitor-content">
      <div class="monitor-controls">
        <Button
          id="monitoring-add"
          variant="outline"
          size="sm"
          :disabled="hosts.length === connections.connections.length"
          @click="picking = true"
        >
          <Plus :size="15" />{{ $t('monitoring.add') }}
        </Button>
        <div class="flex items-center gap-2">
          <MonitorInterval v-model="monitoring.dashboardInterval" />
          <Button
            id="monitoring-run"
            :disabled="!eligibleIds.length"
            size="sm"
            class="monitor-run"
            @click="toggleAll"
          >
            {{ $t(running ? 'monitoring.pause' : 'monitoring.start') }}
          </Button>
        </div>
      </div>
      <section v-if="selected" class="monitor-detail" aria-labelledby="monitored-host">
        <div class="section-heading monitor-heading">
          <div class="min-w-0">
            <h2 id="monitored-host">{{ selected.name }}</h2>
            <p class="truncate text-xs text-muted-foreground">
              {{
                [selected.environment, endpoint(selected), selected.operatingSystem]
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
            class="metric-figure"
            :aria-label="
              $t('monitoring.chart', {
                metric: $t('monitoring.' + metric),
                value: formatMetric(latest?.[metric]),
              })
            "
          >
            <figcaption>
              <select
                v-model="metric"
                class="ui-field chart-range"
                :aria-label="$t('monitoring.metric')"
              >
                <option v-for="key in metrics" :key="key" :value="key">
                  {{ $t('monitoring.' + key) }}
                </option>
              </select>
              <strong>{{ formatMetric(latest?.[metric]) }}</strong>
            </figcaption>
            <div class="chart-body">
              <div class="scale" aria-hidden="true">
                <span>{{ formatMetric(ceiling) }}</span><span>{{ formatMetric(ceiling / 2) }}</span
                ><span>{{ formatMetric(0) }}</span>
              </div>
              <MetricChart
                :points="points"
                :maximum="ceiling"
                :from="chartStart"
                :to="chartEnd"
                :gap="gap"
                grid
              />
            </div>
            <div class="chart-times">
              <span>{{ latest ? sampleTime(chartStart) : missing }}</span>
              <span>{{ latest ? sampleTime(chartEnd) : missing }}</span>
            </div>
          </figure>
          <MonitorMetrics
            class="detail-metrics"
            :sample="latest"
            :omit="metric"
            show-cpu
            show-latency
          />
        </div>
        <p v-if="selected.repairIssue" class="detail-error" role="status">
          {{ $t('home.repairHelp', { issue: selected.repairIssue }) }}
          <RouterLink
            v-if="repairHostId"
            class="ms-2 underline"
            :to="{
              name: 'Home',
              query: { editHost: repairHostId, conn: selected.id, from: 'monitoring' },
            }"
            >{{ $t('common.edit') }}</RouterLink
          >
        </p>
        <p v-else-if="selectedReading?.error" class="detail-error" role="status">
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
              <tr
                v-for="host in rows"
                :key="host.id"
                :data-selected="selected?.id === host.id"
                @click="monitoring.selectedId = host.id"
              >
                <th scope="row">
                  <button
                    :id="`watched-host-${host.id}`"
                    type="button"
                    class="host-link ui-pressable"
                    :title="host.name"
                    :aria-pressed="selected?.id === host.id"
                    :aria-description="endpoint(host)"
                  >
                    {{ host.name }}
                    <small
                      v-if="duplicates.has(host.name)"
                      class="block truncate text-muted-foreground"
                      >{{ endpoint(host) }}</small
                    >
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
                    <span v-if="host.repairIssue">{{ $t('home.needsRepair') }}</span>
                    <span v-else :title="$t(`monitoring.${host.status}`)">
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
                  <div class="row-actions" @click.stop>
                    <Button
                      v-if="host.running && statusTone(host.status) === 'warning'"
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
                      v-if="hosts.length > 1"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :disabled="!!host.repairIssue"
                      :aria-label="
                        $t(host.running ? 'monitoring.pauseNamed' : 'monitoring.resumeNamed', {
                          name: host.name,
                        })
                      "
                      :title="
                        $t(host.running ? 'monitoring.pauseNamed' : 'monitoring.resumeNamed', {
                          name: host.name,
                        })
                      "
                      @click="
                        host.running
                          ? monitoring.pause(host.id)
                          : monitoring.startWatching([host.id])
                      "
                    >
                      <Pause v-if="host.running" :size="14" />
                      <Play v-else :size="14" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :disabled="!!host.repairIssue"
                      :title="$t('monitoring.openTerminalNamed', { name: host.name })"
                      :aria-label="$t('monitoring.openTerminalNamed', { name: host.name })"
                      @click="openTerminal(host)"
                    >
                      <Terminal :size="16" aria-hidden="true" />
                    </Button>
                    <Button
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :aria-label="$t('monitoring.removeNamed', { name: host.name })"
                      :title="$t('monitoring.removeNamed', { name: host.name })"
                      @click="removeHost(host.id)"
                      ><X :size="15" />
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
import { Activity, Pause, Play, Plus, RotateCw, Terminal, X } from 'lucide-vue-next';
import { toast } from 'vue-sonner';
import { Button } from '@/components/ui/button';
import { useRouteActive } from '@/composables';
import { useLang } from '@/lang';
import { buildTargetSummary } from '@/common/hosts';
import { useConnectionStore, useSecretStore, useSessionStore, type Connection } from '@/store';
import { latestSample, useMonitoringStore, type MonitorStatus } from '@/store/monitoringStore';
import { useVaultStore } from '@/store/vaultStore';
import { missing, percent, statusTone, useMetricLabels } from './metrics';
import MonitorPicker from './monitor-picker.vue';
import MetricChart from './metric-chart.vue';
import MonitorInterval from './monitor-interval.vue';
import MonitorMetrics from './monitor-metrics.vue';

defineOptions({ name: 'MonitoringView' });

const router = useRouter();
const secrets = useSecretStore();
const isPageActive = useRouteActive();
const { t } = useLang();
const { sampleTime, formatUptime, formatRate, errorLabel } = useMetricLabels();
const connections = useConnectionStore();
const sessions = useSessionStore();
const vault = useVaultStore();
const monitoring = useMonitoringStore();
const picking = ref(false);
const closePicker = async () => {
  picking.value = false;
  await nextTick();
  const add = document.getElementById('monitoring-add');
  (add?.matches(':disabled') ? document.getElementById('monitoring-run') : add)?.focus();
};
const endpoints = computed(
  () =>
    new Map(
      connections.allConnections
        .filter(
          ({ connection }) =>
            connection.protocol === 'ssh' && monitoring.watched.includes(connection.id),
        )
        .map(({ host, connection }) => {
          const summary = buildTargetSummary(
            host,
            connection,
            connections.hostRecords,
            secrets.secrets,
          );
          const label = [
            summary.effectiveEndpoint,
            summary.routeSummary === 'Direct' ? null : summary.routeSummary,
          ]
            .filter(Boolean)
            .join(' · ');
          return [connection.id, label] as const;
        }),
    ),
);
const endpoint = (host: Connection & { id: string }) => endpoints.value.get(host.id);
const loading = ref(false);
const loadError = ref(false);

const range = ref(15);
const hosts = computed(() => {
  const watched = new Set(monitoring.watched);
  return connections.connections.filter(
    (host): host is Connection & { id: string } => host.id !== undefined && watched.has(host.id),
  );
});
const duplicates = computed(() => {
  const seen = new Set<string>();
  const repeated = new Set<string>();
  for (const host of hosts.value) {
    if (seen.has(host.name)) repeated.add(host.name);
    seen.add(host.name);
  }
  return repeated;
});
const eligibleIds = computed(() =>
  hosts.value.filter(host => !host.repairIssue).map(host => host.id),
);
const running = computed(() => eligibleIds.value.some(id => monitoring.runningIds.includes(id)));
const toggleAll = () => {
  monitoring.runningIds = running.value ? [] : [...eligibleIds.value];
};
const selected = computed(
  () => hosts.value.find(host => host.id === monitoring.selectedId) ?? hosts.value[0],
);
const selectedReading = computed(() =>
  selected.value ? monitoring.readings[selected.value.id] : undefined,
);
const latest = computed(() => latestSample(selectedReading.value));
const chartEnd = computed(() => latest.value?.at ?? 0);
// Fill the timeline as history arrives instead of compressing the first
// few readings into the last pixels of an empty hour.
const chartStart = computed(() => {
  const earliest = selectedReading.value?.samples[0]?.at ?? chartEnd.value;
  const warmup = monitoring.dashboardInterval * 6_000;
  return Math.max(
    chartEnd.value - range.value * 60_000,
    Math.min(earliest, chartEnd.value - warmup),
  );
});
const metrics = [
  'cpu',
  'memory',
  'disk',
  'rxBytesPerSecond',
  'txBytesPerSecond',
  'latencyMs',
] as const;
const metric = ref<(typeof metrics)[number]>('cpu');
const points = computed(() =>
  (selectedReading.value?.samples ?? []).flatMap(sample => {
    const value = sample[metric.value];
    return sample.at >= chartStart.value && value !== null ? [{ at: sample.at, value }] : [];
  }),
);
const percentage = computed(() => ['cpu', 'memory', 'disk'].includes(metric.value));
const ceiling = computed(() =>
  percentage.value
    ? 100
    : Math.max(2, ...points.value.map(point => Math.ceil(point.value / 2) * 2)),
);
const formatMetric = (value?: number | null) => {
  if (value == null) return missing;
  if (percentage.value) return percent(value);
  return metric.value === 'latencyMs' ? t('monitoring.milliseconds', { value }) : formatRate(value);
};
const gap = computed(() => monitoring.dashboardInterval * 2500);
const rows = computed(() =>
  hosts.value.map(host => {
    const reading = monitoring.readings[host.id];
    const recent = (reading?.samples ?? []).slice(-30);
    const running = monitoring.runningIds.includes(host.id);
    const status: MonitorStatus = !running
      ? 'paused'
      : vault.status?.locked
        ? 'authRequired'
        : (reading?.status ?? 'warmingUp');
    return {
      ...host,
      running,
      status,
      sample: latestSample(reading),
      cpu: recent.map(sample => ({ at: sample.at, value: sample.cpu })),
      memory: recent.map(sample => ({ at: sample.at, value: sample.memory })),
    };
  }),
);

const removeHost = async (id: string) => {
  monitoring.unwatch(id);
  await nextTick();
  const next = selected.value;
  document.getElementById(next ? 'watched-host-' + next.id : 'monitoring-add')?.focus();
};

const repairHostId = computed(() =>
  selected.value?.repairIssue
    ? connections.findConnectionById(selected.value.id)?.host.id
    : undefined,
);

const loadHosts = async () => {
  if (loading.value) return;
  loadError.value = false;
  loading.value = true;
  try {
    await connections.fetchConnections();
  } catch {
    loadError.value = true;
  } finally {
    loading.value = false;
  }
};
onActivated(loadHosts);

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
.monitor-run {
  min-width: 9rem;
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
  grid-template-columns: minmax(0, 2fr) minmax(220px, 1fr);
  gap: 14px;
  padding: 12px 14px;
}
.metric-figure {
  min-width: 0;
  margin: 0;
}
.metric-figure figcaption {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  align-items: center;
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
  min-width: 660px;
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
  width: 134px;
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
  cursor: pointer;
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
@media (max-width: 680px) {
  .fleet-table {
    min-width: 0;
  }
  .fleet-table tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: center;
    padding: 6px;
    border-bottom: 1px solid hsl(var(--border));
  }
  .fleet-table thead,
  .fleet-table td:is(:nth-child(2), :nth-child(3), :nth-child(4)) {
    display: none;
  }
  .fleet-table tbody tr > *,
  .fleet-table tbody th:first-child {
    width: auto;
    height: auto;
    border: 0;
    min-width: 0;
    padding: 3px;
  }
  .fleet-table td:last-child {
    grid-column: 2;
    grid-row: 1 / 3;
  }
  .row-actions button {
    width: 44px;
    height: 44px;
  }
  .monitor-run {
    min-width: 0;
  }
  .monitor-controls {
    gap: 10px;
  }
}
</style>
