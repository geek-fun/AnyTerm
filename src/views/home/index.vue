<template>
  <section class="home-page">
    <Teleport v-if="isPageActive" to="#app-main-bar-actions" defer>
      <div class="home-actions">
        <div class="search">
          <Search :size="14" aria-hidden="true" />
          <Input
            v-model="query"
            type="search"
            class="h-7 text-xs"
            :placeholder="$t('home.search')"
            :aria-label="$t('home.search')"
            aria-controls="home-hosts"
          />
        </div>
        <Button
          type="button"
          size="sm"
          variant="outline"
          class="keychains-toggle h-7 px-2.5 text-xs"
          :aria-label="$t('home.keychains')"
          :aria-describedby="!loading && !loadError ? 'home-keychain-count' : undefined"
          :aria-expanded="!app.keychainsCollapsed"
          :title="$t('home.keychains')"
          aria-controls="home-keychains"
          @click="toggleKeychains"
        >
          <KeyRound class="keychains-icon" :size="14" aria-hidden="true" />
          <span class="keychains-label">{{ $t('home.keychains') }}</span>
          <span
            v-if="!loading && !loadError"
            id="home-keychain-count"
            class="subtle keychain-count"
          >
            {{ secrets.length }}
          </span>
          <component
            :is="app.keychainsCollapsed ? ChevronRight : ChevronDown"
            class="keychains-chevron"
            :size="13"
            aria-hidden="true"
          />
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              id="home-add-item"
              type="button"
              size="icon-sm"
              class="add-menu-trigger h-7 w-7"
              :aria-label="$t('home.addItem')"
              :title="$t('hostLibrary.hostActions')"
            >
              <Plus :size="16" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" class="min-w-36">
            <DropdownMenuItem class="gap-2" @select="openHostDialog('home-add-item')">
              <Server :size="15" aria-hidden="true" />{{ $t('home.addHost') }}
            </DropdownMenuItem>
            <DropdownMenuItem class="gap-2" @select="openKeyDialog('home-add-item')">
              <KeyRound :size="15" aria-hidden="true" />{{ $t('home.addKeychain') }}
            </DropdownMenuItem>
            <DropdownMenuSeparator />
            <DropdownMenuItem class="gap-2" @select="importDialog?.open()">
              <FileUp :size="15" aria-hidden="true" />{{ $t('hostLibrary.importHosts') }}
            </DropdownMenuItem>
            <DropdownMenuItem
              class="gap-2"
              :disabled="exporting || loading || !connections.length"
              @select="exportConnections"
            >
              <FileDown :size="15" aria-hidden="true" />{{ $t('hostLibrary.exportHosts') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </Teleport>
    <div v-if="loadError" class="page-notice" role="alert">
      {{ $t('home.loadFailed') }}
      <Button
        variant="link"
        :disabled="loading"
        :pending="loading"
        :pending-label="$t('common.loading')"
        @click="load"
      >
        {{ $t('common.retry') }}
      </Button>
    </div>
    <div v-if="transferStatus || transferError || exporting" class="page-notice transfer-notice">
      <p v-if="transferError" class="text-destructive-text" role="alert">{{ transferError }}</p>
      <p v-else role="status" :class="{ 'transfer-complete': !exporting }">
        {{ exporting ? $t('hostLibrary.exporting') : transferStatus }}
      </p>
    </div>
    <div
      :class="compactHome ? 'home-columns' : 'home-body'"
      :data-keychains-collapsed="app.keychainsCollapsed || undefined"
    >
      <section
        id="home-hosts"
        class="home-section"
        :aria-label="$t('home.hosts')"
        :aria-busy="loading"
      >
        <div
          ref="hostViewport"
          class="host-viewport"
          :class="{ 'is-virtual': virtualized }"
          :tabindex="virtualized ? 0 : undefined"
          :aria-label="virtualized ? $t('home.hosts') : undefined"
          @scroll.passive="onHostScroll"
        >
          <table class="host-table" :aria-rowcount="inventory.length + 1">
            <colgroup>
              <col />
              <col class="host-session-col" />
              <col class="host-actions-col" />
            </colgroup>
            <thead>
              <tr aria-rowindex="1">
                <th scope="col">
                  {{ $t('ssh.host') }}
                  <span v-if="!loading && !loadError" class="subtle host-count" aria-live="polite">
                    {{
                      query.trim()
                        ? $t('hostLibrary.matchCount', {
                            count: filteredHosts.length,
                            total: connections.length,
                          })
                        : $t('home.savedCount', { count: connections.length })
                    }}
                  </span>
                </th>
                <th scope="col">{{ $t('home.session') }}</th>
                <th scope="col">
                  <span class="sr-only">{{ $t('common.actions') }}</span>
                </th>
              </tr>
            </thead>
            <tbody>
              <tr v-if="windowRows.before" aria-hidden="true" class="host-spacer">
                <td colspan="3" :style="{ height: `${windowRows.before}px` }" />
              </tr>
              <template v-for="row in windowRows.rows" :key="row.key">
                <tr v-if="row.kind === 'group'" class="host-group" :aria-rowindex="row.index + 2">
                  <th colspan="3" scope="row">
                    <div class="flex items-center gap-2">
                      <Folder :size="14" aria-hidden="true" />
                      <strong class="truncate" :title="row.label">{{ row.label }}</strong>
                      <span class="subtle">{{ row.count }}</span>
                    </div>
                  </th>
                </tr>
                <tr v-else class="host-row" :aria-rowindex="row.index + 2">
                  <td>
                    <div class="host-name">
                      <span
                        class="host-marker"
                        :data-host-color="row.host.color"
                        aria-hidden="true"
                      >
                        <component :is="hostIcon(row.host.icon)" :size="16" />
                      </span>
                      <div class="min-w-0">
                        <strong class="block truncate" :title="row.host.name">{{
                          row.host.name
                        }}</strong>
                        <span class="host-address subtle truncate" :title="hostAddress(row.host)">
                          {{ hostAddress(row.host) }}
                        </span>
                      </div>
                    </div>
                    <div
                      v-if="row.host.tags?.length"
                      class="host-tags"
                      :title="row.host.tags.join(', ')"
                    >
                      <span v-for="tag in row.host.tags" :key="tag" class="host-tag">{{
                        tag
                      }}</span>
                    </div>
                  </td>
                  <td>
                    <span
                      class="status"
                      :data-tone="sessionStatusTone(sessionsByHost.get(row.host.id)?.status)"
                    >
                      {{
                        $t(`sessions.status.${sessionsByHost.get(row.host.id)?.status ?? 'idle'}`)
                      }}
                    </span>
                  </td>
                  <td>
                    <div class="row-actions">
                      <Button
                        type="button"
                        variant="outline"
                        :aria-label="
                          $t(
                            sessionsByHost.has(row.host.id)
                              ? 'home.openNamed'
                              : 'home.connectNamed',
                            {
                              name: row.host.name,
                            },
                          )
                        "
                        @click="openHost(row.host)"
                      >
                        {{
                          $t(
                            sessionsByHost.has(row.host.id)
                              ? 'common.open'
                              : 'ssh.operations.connect',
                          )
                        }}
                      </Button>
                      <DropdownMenu>
                        <DropdownMenuTrigger as-child>
                          <Button
                            :id="`host-actions-${row.host.id}`"
                            type="button"
                            variant="ghost"
                            size="icon-sm"
                            :aria-label="$t('home.hostActions', { name: row.host.name })"
                          >
                            <Ellipsis :size="17" aria-hidden="true" />
                          </Button>
                        </DropdownMenuTrigger>
                        <DropdownMenuContent align="end">
                          <DropdownMenuItem
                            @select="openHostDialog(`host-actions-${row.host.id}`, row.host)"
                          >
                            {{ $t('ssh.operations.edit') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            @select="forwarding?.open(row.host, `host-actions-${row.host.id}`)"
                          >
                            {{ $t('forwarding.title') }}
                          </DropdownMenuItem>
                          <DropdownMenuItem v-if="row.host.id" @select="toggleHostWatch(row.host)">
                            {{
                              $t(
                                monitoring.watched.includes(row.host.id)
                                  ? 'monitoring.unwatchHost'
                                  : 'monitoring.watchHost',
                              )
                            }}
                          </DropdownMenuItem>
                          <DropdownMenuItem
                            class="text-destructive-text"
                            @select="
                              requestRemoval(`host-actions-${row.host.id}`, { host: row.host })
                            "
                          >
                            {{ $t('common.remove') }}
                          </DropdownMenuItem>
                        </DropdownMenuContent>
                      </DropdownMenu>
                    </div>
                  </td>
                </tr>
              </template>
              <tr v-if="windowRows.after" aria-hidden="true" class="host-spacer">
                <td colspan="3" :style="{ height: `${windowRows.after}px` }" />
              </tr>
            </tbody>
          </table>
        </div>
        <p v-if="loading" class="empty-row subtle" role="status">{{ $t('common.loading') }}</p>
        <p v-else-if="!filteredHosts.length" class="empty-row subtle">
          {{ $t(query.trim() ? 'home.noMatches' : 'home.noHosts') }}
        </p>
      </section>
      <Teleport v-if="isPageActive && !compactHome" to="#app-right-pane" defer>
        <section
          v-if="rightPane?.rendered.value"
          id="home-keychains"
          ref="keychainsPanel"
          class="keychain-section keychain-section--shell"
          :inert="app.keychainsCollapsed"
          aria-labelledby="keychains-heading"
          :aria-busy="loading"
        >
          <header
            class="keychains-shell-header"
            :class="{
              'keychains-shell-header--controls': rightPane?.showWindowControlsInPane.value,
            }"
            data-tauri-drag-region
          >
            <div class="flex items-center gap-2 min-w-0" data-tauri-drag-region>
              <h2 id="keychains-heading" class="text-sm font-semibold truncate">
                {{ $t('home.keychains') }}
              </h2>
              <span v-if="!loading && !loadError" class="subtle keychain-count">
                {{ secrets.length }}
              </span>
            </div>
            <WindowControls v-if="rightPane?.showWindowControlsInPane.value" />
          </header>
          <div class="keychains-content keychains-content--shell">
            <ul class="keychain-list keychain-list--shell">
              <li v-for="secret in secrets" :key="secret.id">
                <button
                  :id="`keychain-${secret.id}`"
                  type="button"
                  class="keychain-name ui-pressable"
                  @click="openKeyDialog(`keychain-${secret.id}`, secret)"
                >
                  <span class="keychain-icon">
                    <component
                      :is="secret.type === SecretType.PASSWORD ? LockKeyhole : KeyRound"
                      :size="15"
                      aria-hidden="true"
                    />
                  </span>
                  <span>
                    <strong>{{ secret.name }}</strong>
                    <small class="subtle">
                      {{ $t(keychainTypeLabels[secret.type]) }}
                      · {{ $t('home.linkedHosts', linkedHosts(secret).length) }}
                    </small>
                  </span>
                </button>
                <DropdownMenu>
                  <DropdownMenuTrigger as-child>
                    <Button
                      :id="`keychain-actions-${secret.id}`"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :aria-label="$t('home.keyActions', { name: secret.name })"
                    >
                      <Ellipsis :size="17" aria-hidden="true" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem
                      @select="openKeyDialog(`keychain-actions-${secret.id}`, secret)"
                    >
                      {{ $t('ssh.operations.edit') }}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                      class="text-destructive-text"
                      @select="requestRemoval(`keychain-actions-${secret.id}`, { key: secret })"
                    >
                      {{ $t('common.remove') }}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </li>
            </ul>
            <p v-if="loading && !secrets.length" class="empty-row subtle" role="status">
              {{ $t('common.loading') }}
            </p>
            <p v-else-if="!secrets.length" class="empty-row subtle">
              {{ $t('home.noKeychains') }}
            </p>
          </div>
        </section>
      </Teleport>
      <Transition v-if="compactHome" name="keychains">
        <section
          v-show="!app.keychainsCollapsed"
          id="home-keychains"
          ref="keychainsPanel"
          class="keychain-section"
          :inert="app.keychainsCollapsed"
          aria-labelledby="keychains-heading"
          :aria-busy="loading"
        >
          <div class="keychains-content">
            <div class="section-heading">
              <h2 id="keychains-heading">{{ $t('home.keychains') }}</h2>
            </div>
            <ul class="keychain-list">
              <li v-for="secret in secrets" :key="secret.id">
                <button
                  :id="`keychain-${secret.id}`"
                  type="button"
                  class="keychain-name ui-pressable"
                  @click="openKeyDialog(`keychain-${secret.id}`, secret)"
                >
                  <span class="keychain-icon">
                    <component
                      :is="secret.type === SecretType.PASSWORD ? LockKeyhole : KeyRound"
                      :size="15"
                      aria-hidden="true"
                    />
                  </span>
                  <span>
                    <strong>{{ secret.name }}</strong>
                    <small class="subtle">
                      {{ $t(keychainTypeLabels[secret.type]) }}
                      · {{ $t('home.linkedHosts', linkedHosts(secret).length) }}
                    </small>
                  </span>
                </button>
                <DropdownMenu>
                  <DropdownMenuTrigger as-child>
                    <Button
                      :id="`keychain-actions-${secret.id}`"
                      type="button"
                      variant="ghost"
                      size="icon-sm"
                      :aria-label="$t('home.keyActions', { name: secret.name })"
                    >
                      <Ellipsis :size="17" aria-hidden="true" />
                    </Button>
                  </DropdownMenuTrigger>
                  <DropdownMenuContent align="end">
                    <DropdownMenuItem
                      @select="openKeyDialog(`keychain-actions-${secret.id}`, secret)"
                    >
                      {{ $t('ssh.operations.edit') }}
                    </DropdownMenuItem>
                    <DropdownMenuItem
                      class="text-destructive-text"
                      @select="requestRemoval(`keychain-actions-${secret.id}`, { key: secret })"
                    >
                      {{ $t('common.remove') }}
                    </DropdownMenuItem>
                  </DropdownMenuContent>
                </DropdownMenu>
              </li>
            </ul>
            <p v-if="loading && !secrets.length" class="empty-row subtle" role="status">
              {{ $t('common.loading') }}
            </p>
            <p v-else-if="!secrets.length" class="empty-row subtle">
              {{ $t('home.noKeychains') }}
            </p>
          </div>
        </section>
      </Transition>
    </div>
    <HostDialog
      ref="hostDialog"
      @add-keychain="type => openKeyDialog('host-add-keychain', undefined, type)"
      @close-auto-focus="restoreDialogFocus($event, 'host')"
    />
    <KeychainDialog ref="keyDialog" @close-auto-focus="restoreDialogFocus($event, 'keychain')" />
    <HostImportDialog
      ref="importDialog"
      @close-auto-focus="restoreDialogFocus($event, 'transfer')"
      @imported="count => reportTransfer('hostLibrary.imported', count)"
    />
    <ForwardingDialog ref="forwarding" />
    <DestructiveConfirmDialog
      :open="!!pending"
      :loading="removing"
      :title="$t(pending && 'host' in pending ? 'home.removeHost' : 'home.removeKeychain')"
      :message="
        $t('home.removeDescription', {
          name: pending ? ('host' in pending ? pending.host.name : pending.key.name) : '',
        })
      "
      :confirm-label="$t('common.remove')"
      :loading-label="$t('common.removing')"
      @close-auto-focus="restoreDialogFocus($event, 'remove')"
      @update:open="
        open => {
          if (!open && !removing) pending = undefined;
        }
      "
      @confirm="remove"
    >
      <p v-if="removeError" class="text-destructive-text" role="alert">
        {{ removeError }}
      </p>
    </DestructiveConfirmDialog>
  </section>
</template>

<script setup lang="ts">
import {
  ChevronDown,
  ChevronRight,
  Ellipsis,
  FileDown,
  FileUp,
  Folder,
  KeyRound,
  LockKeyhole,
  Plus,
  Search,
  Server,
} from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { toast } from 'vue-sonner';
import { useElementSize, useMediaQuery, useWindowSize } from '@vueuse/core';
import { WindowControls } from '@/components/layout';
import { useRouteActive, useShellRightPane } from '@/composables';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import {
  keychainTypeLabels,
  SecretType,
  sessionStatusTone,
  useAppStore,
  useConnectionStore,
  useSecretStore,
  useSessionStore,
} from '@/store';
import type { Connection, Secret } from '@/store';
import { useMonitoringStore } from '@/store/monitoringStore';
import ForwardingDialog from '@/views/ssh/components/forwarding-dialog.vue';
import HostDialog from '@/views/ssh/components/ssh-dialog.vue';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';
import { useLang } from '@/lang';
import { exportHosts } from '@/common/hostTransfer';
import { hostIcon } from '@/common/hostMarkers';
import HostImportDialog from './host-import-dialog.vue';

const app = useAppStore();
const isPageActive = useRouteActive();
const compactHome = useMediaQuery('(max-width: 620px)');
const { width: windowWidth } = useWindowSize();
const rightPane = useShellRightPane();
const keychainsWidthPx = computed(() =>
  Math.min(380, Math.max(242, Math.round(windowWidth.value * 0.3))),
);
const syncHomeRightPane = () => {
  if (!rightPane || !isPageActive.value) return;
  if (compactHome.value) {
    rightPane.resetConfig('home');
    return;
  }
  rightPane.setConfig({
    owner: 'home',
    open: !app.keychainsCollapsed,
    widthCss: `${keychainsWidthPx.value}px`,
    gapPx: 4,
    trackClass: 'home-columns',
    keychainsCollapsed: app.keychainsCollapsed,
  });
};
watch(
  [isPageActive, compactHome, () => app.keychainsCollapsed, keychainsWidthPx],
  syncHomeRightPane,
  {
    immediate: true,
    flush: 'sync',
  },
);
onDeactivated(() => rightPane?.resetConfig('home'));
onBeforeUnmount(() => rightPane?.resetConfig('home'));
const hostStore = useConnectionStore();
const monitoring = useMonitoringStore();
const toggleHostWatch = (host: Connection) => host.id && monitoring.toggleWatch(host.id);
const keyStore = useSecretStore();
const sessionStore = useSessionStore();
const { connections } = storeToRefs(hostStore);
const { secrets } = storeToRefs(keyStore);
const router = useRouter();
const route = useRoute();
const { t } = useLang();
const forwarding = useTemplateRef<InstanceType<typeof ForwardingDialog>>('forwarding');
const hostDialog = ref<InstanceType<typeof HostDialog>>();
const keyDialog = ref<InstanceType<typeof KeychainDialog>>();
const keychainsPanel = ref<HTMLElement>();
const query = ref('');
const loading = ref(false);
const loadError = ref(false);
const removing = ref(false);
const removeError = ref('');
type Removal = { host: Connection } | { key: Secret };
type HomeDialog = 'host' | 'keychain' | 'remove' | 'transfer';
const pending = ref<Removal>();
const dialogOpeners: Partial<Record<HomeDialog, string>> = {};

const importDialog = useTemplateRef<InstanceType<typeof HostImportDialog>>('importDialog');
const exporting = ref(false);
const transferStatus = ref('');
const transferError = ref('');
const reportTransfer = (key: string, count: number) => {
  transferError.value = '';
  transferStatus.value = t(key, { count }, count);
};

const exportConnections = async () => {
  if (exporting.value) return;
  exporting.value = true;
  transferStatus.value = '';
  transferError.value = '';
  try {
    const count = await exportHosts();
    if (count !== null) reportTransfer('hostLibrary.exported', count);
  } catch {
    transferError.value = t('hostLibrary.exportFailed');
  } finally {
    exporting.value = false;
    document.getElementById('home-add-item')?.focus();
  }
};

const sessionsByHost = computed(() => {
  const sessions = new Map<string | undefined, (typeof sessionStore.sessions)[number]>();
  for (const session of sessionStore.sshSessions) {
    const id = session.connection.id;
    if (!sessions.has(id) || session.status === 'connected') sessions.set(id, session);
  }
  return sessions;
});

const searchIndex = computed(() => {
  const usernames = new Map(secrets.value.map(secret => [secret.id, secret.username]));
  return connections.value.map(host => ({
    host,
    fields: [
      host.name,
      host.host,
      host.username,
      host.group,
      host.secretId && usernames.get(host.secretId),
      String(host.port),
      ...(host.tags ?? []),
    ]
      .filter(Boolean)
      .join(' ')
      .toLocaleLowerCase(),
  }));
});

const filteredHosts = computed(() => {
  const terms = query.value.trim().toLocaleLowerCase().split(/\s+/);
  return searchIndex.value
    .filter(({ fields }) => terms.every(term => fields.includes(term)))
    .map(({ host }) => host);
});

type InventoryRow =
  | { kind: 'group'; key: string; label: string; count: number }
  | { kind: 'host'; key: string; host: Connection };

const groupHeight = 36;
const hostHeight = 66;
const inventory = computed(() => {
  const groups = new Map<string, Connection[]>();
  for (const host of filteredHosts.value) {
    const group = host.group ?? '';
    const entries = groups.get(group);
    if (entries) entries.push(host);
    else groups.set(group, [host]);
  }
  const names = [...groups.keys()].sort((a, b) => {
    if (!a || !b) return a ? -1 : 1;
    return a.localeCompare(b);
  });
  const rows: InventoryRow[] = [];
  for (const name of names) {
    const hosts = groups.get(name)!;
    if (name || names.length > 1) {
      rows.push({
        kind: 'group',
        key: `group-${name}`,
        label: name || t('hostLibrary.ungrouped'),
        count: hosts.length,
      });
    }
    rows.push(...hosts.map(host => ({ kind: 'host' as const, key: `host-${host.id}`, host })));
  }
  let offset = 0;
  return rows.map((row, index) => {
    const top = offset;
    offset += row.kind === 'group' ? groupHeight : hostHeight;
    return { ...row, index, top, end: offset };
  });
});

const hostViewport = useTemplateRef<HTMLDivElement>('hostViewport');
const { height: viewportHeight } = useElementSize(hostViewport);
const scrollTop = ref(0);
const onHostScroll = () => {
  scrollTop.value = hostViewport.value?.scrollTop ?? 0;
};
const virtualized = computed(() => inventory.value.length >= 50);
const windowRows = computed(() => {
  const rows = inventory.value;
  if (!virtualized.value) return { rows, before: 0, after: 0 };
  const overscan = 5 * hostHeight;
  const first = rows.findIndex(row => row.end > scrollTop.value - overscan);
  if (first < 0) return { rows: rows.slice(0, 15), before: 0, after: 0 };
  const next = rows.findIndex(row => row.top >= scrollTop.value + viewportHeight.value + overscan);
  const end = next < 0 ? rows.length : next;
  return {
    rows: rows.slice(first, end),
    before: rows[first].top,
    after: rows[rows.length - 1].end - rows[end - 1].end,
  };
});

const resetHostScroll = () => {
  if (hostViewport.value) hostViewport.value.scrollTop = 0;
  scrollTop.value = 0;
};
watch([query, virtualized], resetHostScroll);

const toggleKeychains = async () => {
  app.keychainsCollapsed = !app.keychainsCollapsed;
  if (app.keychainsCollapsed || !matchMedia('(max-width: 620px)').matches) return;
  await nextTick();
  const behavior = matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth';
  keychainsPanel.value?.scrollIntoView({ block: 'start', behavior });
};

const openHostDialog = (opener: string, host?: Connection) => {
  dialogOpeners.host = opener;
  hostDialog.value?.open(host);
};

const openRequestedHost = () => {
  if (route.name !== 'Home' || route.query.addHost !== '1') return;
  openHostDialog('home-add-item');
  void router.replace({ name: 'Home' });
};
onMounted(openRequestedHost);
watch(() => route.query.addHost, openRequestedHost, { flush: 'post' });

const openKeyDialog = (opener: string, key?: Secret, type?: SecretType) => {
  dialogOpeners.keychain = opener;
  keyDialog.value?.open(key, type);
};

const restoreDialogFocus = (event: Event, dialog: HomeDialog) => {
  event.preventDefault();
  const opener = dialogOpeners[dialog];
  const fallback = opener === 'host-add-keychain' ? 'conn-keychain' : 'home-add-item';
  const target = document.getElementById(opener ?? fallback) ?? document.getElementById(fallback);
  target?.focus();
};

const hostAddress = (host: Connection) => {
  const address = host.host.includes(':') ? `[${host.host}]` : host.host;
  return host.port === 22 ? host.host : `${address}:${host.port}`;
};

const linkedHosts = (secret: Secret) =>
  connections.value.filter(host => host.secretId === secret.id);

const openHost = async (host: Connection) => {
  if (sessionStore.open(host)) {
    await router.push({ name: 'Terminal' });
  } else {
    toast.error(t('sessions.limit'));
  }
};

const requestRemoval = (opener: string, target: Removal) => {
  if ('key' in target && linkedHosts(target.key).length) {
    toast.error(t('home.keychainInUse', { name: target.key.name }));
    return;
  }
  dialogOpeners.remove = opener;
  pending.value = target;
};

watch(pending, () => (removeError.value = ''));

const remove = async () => {
  if (!pending.value || removing.value) return;
  removing.value = true;
  removeError.value = '';
  try {
    if ('host' in pending.value) {
      await hostStore.removeConnection(pending.value.host);
    } else {
      await keyStore.removeSecret(pending.value.key);
    }
    pending.value = undefined;
  } catch (failure) {
    const failures: Record<string, string> = {
      SSH_JUMP_IN_USE: 'forwarding.jumpInUse',
      FORWARD_RULE_RUNNING: 'forwarding.hostRulesRunning',
    };
    const code = failure instanceof Error ? failure.message : String(failure);
    removeError.value = t(failures[code] ?? 'home.removeFailed');
  } finally {
    removing.value = false;
  }
};

const load = async () => {
  if (loading.value) return;
  loading.value = true;
  const results = await Promise.allSettled([hostStore.fetchConnections(), keyStore.loadSecrets()]);
  loadError.value = results.some(result => result.status === 'rejected');
  loading.value = false;
};

onMounted(load);
</script>

<style scoped>
.home-page {
  display: flex;
  min-height: 100%;
  flex-direction: column;
}

.home-actions {
  display: flex;
  min-width: 0;
  flex: 0 1 auto;
  align-items: center;
  gap: 6px;
}

.home-actions button {
  flex-shrink: 0;
}

.keychains-toggle {
  gap: 6px;
}

.keychains-toggle[aria-expanded='true'] {
  background: var(--list-active-bg, hsl(var(--selection)));
  color: hsl(var(--foreground));
}

.keychain-count {
  font-variant-numeric: tabular-nums;
}

.add-menu-trigger {
  inline-size: 28px;
}

.transfer-notice {
  color: hsl(var(--foreground));
}

.transfer-complete {
  color: hsl(var(--status-success));
}

.home-body {
  display: flex;
  flex: 1;
  min-width: 0;
  flex-direction: column;
}

.home-columns {
  --keychains-duration: 200ms;

  display: grid;
  grid-template-columns: minmax(0, 1.65fr) minmax(242px, 1fr);
  flex: 1;
}

.home-columns[data-keychains-collapsed='true'] {
  grid-template-columns: minmax(0, 1.65fr) minmax(0px, 0fr);
}

.home-section {
  min-width: 0;
  padding: 16px var(--page-gutter);
}

.keychain-section {
  min-width: 0;
  overflow: hidden;
  border-inline-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  background: hsl(var(--background));
}

.keychain-section--shell {
  display: flex;
  height: 100%;
  flex-direction: column;
  border-inline-start: 0;
}

.keychains-shell-header {
  position: relative;
  display: flex;
  height: 40px;
  flex: 0 0 auto;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding-inline: 16px 12px;
}

.keychains-shell-header::after {
  content: '';
  position: absolute;
  inset-inline: 0;
  bottom: 0;
  border-block-end: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
  pointer-events: none;
}

.keychains-shell-header--controls {
  padding-inline-end: 0;
}

.keychains-content {
  min-width: 242px;
  padding: 16px var(--page-gutter);
}

.keychains-content--shell {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 8px 16px 16px;
}

.keychain-list--shell {
  margin-block-start: 0;
  border-block-start: 0;
}

@media (min-width: 621px) and (prefers-reduced-motion: no-preference) {
  .home-columns {
    transition: grid-template-columns var(--keychains-duration) cubic-bezier(0.4, 0, 0.25, 1);
  }

  .keychains-enter-active,
  .keychains-leave-active {
    transition: opacity var(--keychains-duration) ease-out;
  }

  .keychains-enter-from,
  .keychains-leave-to {
    opacity: 0;
  }
}

.search {
  position: relative;
  min-width: 110px;
  width: clamp(130px, 24vw, 230px);
  flex: 1 1 130px;
}

.search svg {
  position: absolute;
  inset-block-start: 50%;
  inset-inline-start: 9px;
  transform: translateY(-50%);
  color: hsl(var(--muted-foreground));
  pointer-events: none;
}

.search input {
  padding-inline-start: 29px;
}

.host-table {
  width: 100%;
  table-layout: fixed;
  border-collapse: separate;
  border-spacing: 0;
  text-align: start;
}

.host-viewport {
  isolation: isolate;
}

.host-viewport.is-virtual {
  max-block-size: min(65dvh, 720px);
  overflow: auto;
  overflow-anchor: none;
  scrollbar-gutter: stable;
  scroll-padding-block-start: 38px;
}

.is-virtual .host-table thead {
  position: sticky;
  z-index: 1;
  inset-block-start: 0;
  background: hsl(var(--background));
}

.host-session-col {
  width: 7rem;
}

.host-actions-col {
  width: 7.5rem;
}

.host-table :is(th, td) {
  border-block-end: 1px solid hsl(var(--border));
  padding: 9px 6px;
  text-align: start;
}

.host-table :is(th, td):first-child {
  padding-inline-start: 0;
}

.host-table :is(th, td):last-child {
  padding-inline-end: 0;
}

.host-table th {
  color: hsl(var(--muted-foreground));
  font-size: 12px;
  font-weight: 500;
}

.host-count {
  margin-inline-start: 8px;
  white-space: nowrap;
}

.host-table .host-row td {
  height: 66px;
  padding-block: 3px;
}

.host-table .host-group th {
  height: 36px;
  padding: 0 8px;
  background: hsl(var(--surface));
}

.host-table .host-spacer td {
  padding: 0;
  border: 0;
}

.host-name {
  display: flex;
  align-items: center;
  gap: 8px;
}

.host-marker {
  display: grid;
  width: 29px;
  height: 29px;
  flex: 0 0 29px;
  place-items: center;
  border-radius: 6px;
  background: hsl(var(--host-marker-color, var(--muted-foreground)) / 0.12);
  color: hsl(var(--host-marker-color, var(--muted-foreground)));
}

.host-table strong,
.keychain-name strong {
  font-weight: 600;
}

.keychain-name strong {
  overflow-wrap: anywhere;
}

.host-address {
  display: block;
}

.host-tags {
  display: flex;
  overflow: hidden;
  gap: 4px;
  margin-block-start: 2px;
  margin-inline-start: 37px;
}

.host-tag {
  overflow: hidden;
  padding-inline: 5px;
  border-radius: 4px;
  background: hsl(var(--muted));
  color: hsl(var(--muted-foreground));
  font-size: 11px;
  line-height: 16px;
  text-overflow: ellipsis;
  white-space: nowrap;
}

@media (max-width: 515px) {
  .host-session-col {
    width: 5.5rem;
  }

  .host-actions-col {
    width: 6.5rem;
  }

  .host-marker {
    width: 23px;
    height: 23px;
    flex-basis: 23px;
  }

  .host-tags {
    margin-inline-start: 31px;
  }
}

.row-actions {
  display: flex;
  justify-content: end;
  align-items: center;
  gap: 2px;
}

.keychain-list {
  margin-block-start: 17px;
  border-block-start: 1px solid hsl(var(--border));
}

.keychain-list li {
  display: flex;
  min-height: 60px;
  align-items: center;
  gap: 5px;
  border-block-end: 1px solid hsl(var(--border));
}

.keychain-name {
  display: flex;
  flex: 1;
  min-width: 0;
  align-items: center;
  gap: 9px;
  border-radius: 5px;
  padding: 8px 2px;
  text-align: start;
}

.keychain-name:hover {
  background: var(--list-hover-bg);
}

.keychain-name small {
  display: block;
  margin-block-start: 2px;
}

.keychain-icon {
  display: grid;
  width: 29px;
  height: 29px;
  flex: 0 0 29px;
  place-items: center;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  color: hsl(var(--muted-foreground));
}

.empty-row {
  padding-block: 15px;
}

@media (max-width: 620px) {
  .home-columns,
  .home-columns[data-keychains-collapsed='true'] {
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    align-content: start;
  }

  .keychain-section {
    border-inline-start: 0;
    border-block-start: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
    scroll-margin-block-start: 16px;
  }
}

@media (max-width: 440px) {
  .keychains-toggle {
    padding-inline: 8px;
  }

  .keychains-label,
  .keychains-chevron {
    display: none;
  }

  .search {
    min-width: 96px;
    width: auto;
  }
}
</style>
