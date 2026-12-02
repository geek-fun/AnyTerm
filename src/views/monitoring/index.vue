<template>
  <section class="monitoring-page">
    <header class="page-header">
      <h1>{{ $t('navigation.monitoring') }}</h1>
      <div v-if="tracked.length" class="monitor-controls">
        <select v-model.number="range" class="ui-field" :aria-label="$t('monitoring.range')">
          <option :value="15">{{ $t('monitoring.last15') }}</option>
          <option :value="60">{{ $t('monitoring.lastHour') }}</option>
        </select>
        <select v-model.number="interval" class="ui-field" :aria-label="$t('monitoring.interval')">
          <option v-for="seconds in [5, 10, 30]" :key="seconds" :value="seconds">
            {{ $t('monitoring.seconds', { seconds }) }}
          </option>
        </select>
      </div>
    </header>

    <div v-if="!selected" class="empty-page">
      <Activity :size="23" aria-hidden="true" />
      <h2>{{ $t('monitoring.empty') }}</h2>
      <p>{{ $t('monitoring.emptyDescription') }}</p>
      <Button as-child>
        <RouterLink :to="{ name: 'Home' }">{{ $t('sessions.browseHosts') }}</RouterLink>
      </Button>
    </div>

    <div v-else class="monitor-content">
      <div class="section-heading monitor-heading">
        <div class="monitor-target">
          <h2>{{ selected.connection.name }}</h2>
          <span
            class="status"
            :data-tone="sampleError ? 'warning' : latest ? 'success' : undefined"
          >
            {{
              $t(
                sampleError
                  ? 'monitoring.unavailable'
                  : latest
                    ? 'monitoring.sampling'
                    : 'monitoring.starting',
              )
            }}
          </span>
        </div>
        <Button variant="outline" @click="openTerminal">{{ $t('monitoring.openTerminal') }}</Button>
      </div>

      <p v-if="sampleError" class="page-notice" role="status">{{ $t(sampleError) }}</p>
      <div class="monitor-chart">
        <figure class="cpu-chart">
          <figcaption>
            {{ $t('monitoring.cpu') }}
            <strong>{{ percent(latest?.cpu) }}</strong>
          </figcaption>
          <div class="chart-body">
            <div class="scale"><span>100%</span><span>50%</span><span>0%</span></div>
            <svg
              viewBox="0 0 600 144"
              preserveAspectRatio="none"
              role="img"
              :aria-label="$t('monitoring.cpuChart', { value: percent(latest?.cpu) })"
            >
              <path
                class="chart-grid"
                d="M0 4H600 M0 72H600 M0 140H600"
                vector-effect="non-scaling-stroke"
              />
              <polyline
                v-if="chartPoints.length > 1"
                class="chart-line"
                :points="chartPoints.join(' ')"
                vector-effect="non-scaling-stroke"
              />
              <circle
                v-else-if="latest"
                class="chart-point"
                cx="595"
                :cy="140 - latest.cpu * 1.36"
                r="3"
              />
            </svg>
          </div>
          <div class="chart-times">
            <span v-for="(time, index) in chartTimes" :key="index">{{ time }}</span>
          </div>
        </figure>
        <dl class="host-metrics">
          <div>
            <dt>{{ $t('monitoring.memory') }}</dt>
            <dd>{{ percent(latest?.memory) }}</dd>
          </div>
          <div>
            <dt>{{ $t('monitoring.disk') }}</dt>
            <dd>{{ percent(latest?.disk) }}</dd>
          </div>
          <div>
            <dt>{{ $t('monitoring.latency') }}</dt>
            <dd>
              {{ latest ? $t('monitoring.milliseconds', { value: latest.latencyMs }) : missing }}
            </dd>
          </div>
          <div>
            <dt>{{ $t('monitoring.uptime') }}</dt>
            <dd>{{ formatUptime(latest?.uptimeSeconds) }}</dd>
          </div>
        </dl>
      </div>

      <section class="fleet" aria-labelledby="monitored-heading">
        <div class="section-heading">
          <h2 id="monitored-heading">{{ $t('monitoring.hosts') }}</h2>
          <span class="subtle">{{ $t('home.linkedHosts', tracked.length) }}</span>
        </div>
        <table class="fleet-table">
          <thead>
            <tr>
              <th scope="col">{{ $t('ssh.host') }}</th>
              <th scope="col">{{ $t('monitoring.cpu') }}</th>
              <th scope="col">{{ $t('monitoring.memory') }}</th>
              <th scope="col">{{ $t('monitoring.disk') }}</th>
              <th scope="col">{{ $t('monitoring.status') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="session in tracked"
              :key="session.id"
              :data-selected="selected.id === session.id"
            >
              <td>
                <button
                  type="button"
                  class="host-link ui-pressable"
                  :aria-pressed="selected.id === session.id"
                  @click="selectHost(session.id)"
                >
                  {{ session.connection.name }}
                </button>
              </td>
              <td>{{ percent(latestFor(session.id)?.cpu) }}</td>
              <td>{{ percent(latestFor(session.id)?.memory) }}</td>
              <td>{{ percent(latestFor(session.id)?.disk) }}</td>
              <td>
                <span
                  class="status"
                  :data-tone="
                    errors[session.id] ? 'warning' : latestFor(session.id) ? 'success' : undefined
                  "
                >
                  {{
                    $t(
                      errors[session.id]
                        ? 'monitoring.unavailable'
                        : latestFor(session.id)
                          ? 'monitoring.sampling'
                          : 'monitoring.starting',
                    )
                  }}
                </span>
              </td>
            </tr>
          </tbody>
        </table>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { Activity } from 'lucide-vue-next';
import { invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { useSessionStore } from '@/store';
import type { TerminalSession } from '@/store';
import { useLang } from '@/lang';

type ResourceSample = {
  cpu: number;
  memory: number;
  disk: number;
  latencyMs: number;
  uptimeSeconds: number;
};
type TimedSample = ResourceSample & { at: number };

const hour = 60 * 60 * 1000;
const missing = '—';
defineOptions({ name: 'MonitoringView' });

const sessionStore = useSessionStore();
const router = useRouter();
const route = useRoute();
const { locale, t } = useLang();
const range = ref(15);
const interval = ref(10);
const histories = shallowRef<Record<string, TimedSample[]>>({});
const errors = shallowRef<Record<string, string>>({});
const requestedId = computed(() =>
  typeof route.query.session === 'string' ? route.query.session : '',
);
const tracked = computed(() => {
  const hosts = new Map<string, TerminalSession>();
  for (const session of sessionStore.sessions) {
    if (session.status !== 'connected') continue;
    const id = session.connection.id ?? session.id;
    if (!hosts.has(id) || session.id === requestedId.value) hosts.set(id, session);
  }
  return [...hosts.values()];
});
const selected = computed(
  () => tracked.value.find(session => session.id === requestedId.value) ?? tracked.value[0],
);
const latestFor = (id: string) => {
  const samples = histories.value[id];
  return samples?.[samples.length - 1];
};
const latest = computed(() => selected.value && latestFor(selected.value.id));
const sampleError = computed(() => (selected.value ? errors.value[selected.value.id] : undefined));
const clock = computed(() => latest.value?.at ?? Date.now());
const recentSamples = computed(() => {
  const samples = selected.value ? (histories.value[selected.value.id] ?? []) : [];
  return samples.filter(sample => sample.at >= clock.value - range.value * 60_000);
});
const chartStart = computed(() => {
  const rangeStart = clock.value - range.value * 60_000;
  const first = recentSamples.value[0]?.at ?? rangeStart;
  return Math.max(rangeStart, Math.min(first, clock.value - 60_000));
});
const chartPoints = computed(() => {
  return recentSamples.value.map(sample => {
    const x = (600 * (sample.at - chartStart.value)) / (clock.value - chartStart.value);
    return `${x.toFixed(1)},${(140 - sample.cpu * 1.36).toFixed(1)}`;
  });
});
const chartTimes = computed(() => {
  const format = new Intl.DateTimeFormat(locale.value === 'zhCN' ? 'zh-CN' : 'en', {
    hour: '2-digit',
    minute: '2-digit',
    second: clock.value - chartStart.value <= 120_000 ? '2-digit' : undefined,
    hour12: false,
  });
  return [chartStart.value, (chartStart.value + clock.value) / 2, clock.value].map(time =>
    format.format(time),
  );
});

let timer: ReturnType<typeof setTimeout> | undefined;
let sampling = false;
let visible = false;
let refreshPending = false;

function percent(value?: number) {
  return value === undefined ? missing : `${value}%`;
}

function formatUptime(seconds?: number) {
  if (seconds === undefined) return missing;
  const hours = Math.floor(seconds / 3600);
  if (hours >= 24)
    return t('monitoring.daysHours', { days: Math.floor(hours / 24), hours: hours % 24 });
  if (hours) return t('monitoring.hoursMinutes', { hours, minutes: Math.floor(seconds / 60) % 60 });
  return t('monitoring.minutes', { minutes: Math.floor(seconds / 60) });
}

function errorKey(reason: unknown) {
  switch (String(reason)) {
    case 'MONITOR_UNSUPPORTED':
      return 'monitoring.unsupported';
    case 'MONITOR_TIMEOUT':
      return 'monitoring.timeout';
    default:
      return 'monitoring.sampleFailed';
  }
}

async function poll() {
  clearTimeout(timer);
  if (!visible) return;
  if (sampling) {
    refreshPending = true;
    return;
  }
  if (!tracked.value.length) return;
  sampling = true;
  const targetIds = tracked.value.map(session => session.id);
  const results = await Promise.allSettled(
    targetIds.map(sessionId => invoke<ResourceSample>('ssh_sample_resources', { sessionId })),
  );
  sampling = false;
  if (!visible) return;
  const at = Date.now();
  const updated: typeof histories.value = {};
  const nextErrors: typeof errors.value = {};
  for (const session of tracked.value) {
    const id = session.id;
    updated[id] = (histories.value[id] ?? []).filter(sample => sample.at >= at - hour);
    const result = results[targetIds.indexOf(id)];
    if (result?.status === 'fulfilled') updated[id].push({ ...result.value, at });
    if (result?.status === 'rejected') nextErrors[id] = errorKey(result.reason);
  }
  histories.value = updated;
  errors.value = nextErrors;
  const delay = refreshPending ? 0 : interval.value * 1000;
  refreshPending = false;
  timer = setTimeout(poll, delay);
}

function selectHost(id: string) {
  return router.replace({ name: 'Monitoring', query: { session: id } });
}

function openTerminal() {
  if (!selected.value) return;
  sessionStore.activeId = selected.value.id;
  return router.push({ name: 'Terminal' });
}

onActivated(() => {
  visible = true;
  void poll();
});
watch(interval, poll);
watch(
  () => tracked.value.map(session => session.id).join(','),
  ids => {
    if (ids.split(',').some(id => id && !histories.value[id])) void poll();
  },
);
function stop() {
  visible = false;
  refreshPending = false;
  clearTimeout(timer);
}

onDeactivated(stop);
onUnmounted(stop);
</script>

<style scoped>
.monitor-content {
  padding: 18px var(--page-gutter) 25px;
}

.monitor-heading {
  margin-block-end: 13px;
}

.monitor-target,
.monitor-controls {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}

.monitor-controls select {
  min-height: 32px;
  border: 1px solid hsl(var(--input));
  border-radius: 6px;
  background: hsl(var(--background));
  padding: 4px 8px;
}

.monitor-chart {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(124px, 24%);
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
}

.cpu-chart {
  min-width: 0;
  padding: 13px 15px;
}

.cpu-chart figcaption {
  display: flex;
  align-items: baseline;
  gap: 8px;
  margin-block-end: 10px;
  font-weight: 550;
}

.cpu-chart figcaption strong {
  font-size: 19px;
  font-weight: 650;
  letter-spacing: -0.02em;
}

.chart-body {
  display: grid;
  grid-template-columns: 34px minmax(0, 1fr);
  gap: 5px;
}

.chart-body svg {
  width: 100%;
  height: 144px;
}

.scale,
.chart-times {
  display: flex;
  justify-content: space-between;
  color: hsl(var(--muted-foreground));
  font-variant-numeric: tabular-nums;
  font-size: 11px;
}

.scale {
  flex-direction: column;
}

.chart-times {
  margin: 5px 0 0 39px;
}

.chart-grid,
.chart-line {
  fill: none;
}

.chart-grid {
  stroke: hsl(var(--border));
  stroke-width: 1;
}

.chart-point {
  fill: hsl(var(--primary-text));
}

.chart-line {
  stroke: hsl(var(--primary-text));
  stroke-width: 2;
  stroke-linecap: round;
  stroke-linejoin: round;
}

.host-metrics {
  display: grid;
  grid-auto-rows: 1fr;
  border-inline-start: 1px solid hsl(var(--border));
}

.host-metrics div {
  padding: 7px 11px;
}

.host-metrics div + div {
  border-block-start: 1px solid hsl(var(--border));
}

.host-metrics dt,
.fleet-table th {
  color: hsl(var(--muted-foreground));
  font-weight: 500;
  font-size: 12px;
}

.host-metrics dd {
  font-weight: 650;
}

.host-metrics dd,
.fleet-table {
  font-variant-numeric: tabular-nums;
}

.fleet {
  margin-block-start: 21px;
}

.fleet-table {
  width: 100%;
  border-collapse: collapse;
}

.fleet-table :is(th, td) {
  border-block-end: 1px solid hsl(var(--border));
  padding: 8px 5px;
  text-align: start;
}

.fleet-table tr[data-selected='true'] {
  background: hsl(var(--surface));
}

.host-link {
  color: hsl(var(--primary-text));
  font-weight: 550;
  text-align: start;
  overflow-wrap: anywhere;
}

.host-link:hover {
  text-decoration: underline;
  text-underline-offset: 3px;
}

@media (max-width: 440px) {
  .monitor-chart {
    grid-template-columns: minmax(0, 1fr);
  }

  .host-metrics {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }

  .host-metrics div + div {
    border-block-start: 0;
  }
}
</style>
