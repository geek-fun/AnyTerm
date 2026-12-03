<template>
  <section class="home-page">
    <header class="page-header">
      <h1>{{ $t('navigation.home') }}</h1>
      <div class="home-actions">
        <div class="search">
          <Search :size="15" aria-hidden="true" />
          <Input
            v-model="query"
            type="search"
            :placeholder="$t('home.search')"
            :aria-label="$t('home.search')"
            aria-controls="home-hosts"
          />
        </div>
        <Button
          type="button"
          variant="outline"
          class="keychains-toggle"
          :aria-label="$t('home.keychains')"
          :aria-describedby="!loading && !loadError ? 'home-keychain-count' : undefined"
          :aria-expanded="!app.keychainsCollapsed"
          :title="$t('home.keychains')"
          aria-controls="home-keychains"
          @click="toggleKeychains"
        >
          <KeyRound class="keychains-icon" :size="15" aria-hidden="true" />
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
            :size="14"
            aria-hidden="true"
          />
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              id="home-add-item"
              type="button"
              size="icon"
              class="add-menu-trigger"
              :aria-label="$t('home.addItem')"
              :title="$t('home.addItem')"
            >
              <Plus :size="18" aria-hidden="true" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" class="min-w-36">
            <DropdownMenuItem class="gap-2" @select="openHostDialog('home-add-item')">
              <Server :size="15" aria-hidden="true" />{{ $t('home.addHost') }}
            </DropdownMenuItem>
            <DropdownMenuItem class="gap-2" @select="openKeyDialog('home-add-item')">
              <KeyRound :size="15" aria-hidden="true" />{{ $t('home.addKeychain') }}
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
    </header>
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
    <div class="home-columns" :data-keychains-collapsed="app.keychainsCollapsed">
      <section
        id="home-hosts"
        class="home-section"
        :aria-label="$t('home.hosts')"
        :aria-busy="loading"
      >
        <table class="host-table">
          <thead>
            <tr>
              <th scope="col">
                {{ $t('ssh.host') }}
                <span v-if="!loading && !loadError" class="subtle host-count">
                  {{ $t('home.savedCount', { count: connections.length }) }}
                </span>
              </th>
              <th scope="col">{{ $t('home.session') }}</th>
              <th scope="col">
                <span class="sr-only">{{ $t('common.actions') }}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="{ host, session } in hostRows" :key="host.id">
              <td>
                <strong>{{ host.name }}</strong>
                <span class="host-address subtle">{{ hostAddress(host) }}</span>
              </td>
              <td>
                <span class="status" :data-tone="sessionStatusTone(session?.status)">
                  {{ $t(`sessions.status.${session?.status ?? 'idle'}`) }}
                </span>
              </td>
              <td>
                <div class="row-actions">
                  <Button
                    type="button"
                    variant="outline"
                    :aria-label="
                      $t(session ? 'home.openNamed' : 'home.connectNamed', {
                        name: host.name,
                      })
                    "
                    @click="openHost(host)"
                  >
                    {{ $t(session ? 'common.open' : 'ssh.operations.connect') }}
                  </Button>
                  <DropdownMenu>
                    <DropdownMenuTrigger as-child>
                      <Button
                        :id="`host-actions-${host.id}`"
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="$t('home.hostActions', { name: host.name })"
                      >
                        <Ellipsis :size="17" aria-hidden="true" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuItem @select="openHostDialog(`host-actions-${host.id}`, host)">
                        {{ $t('ssh.operations.edit') }}
                      </DropdownMenuItem>
                      <DropdownMenuItem @select="forwarding?.open(host, `host-actions-${host.id}`)">
                        {{ $t('forwarding.title') }}
                      </DropdownMenuItem>
                      <DropdownMenuItem
                        class="text-destructive-text"
                        @select="requestRemoval(`host-actions-${host.id}`, { host })"
                      >
                        {{ $t('common.remove') }}
                      </DropdownMenuItem>
                    </DropdownMenuContent>
                  </DropdownMenu>
                </div>
              </td>
            </tr>
          </tbody>
        </table>
        <p v-if="loading" class="empty-row subtle" role="status">{{ $t('common.loading') }}</p>
        <p v-else-if="!hostRows.length" class="empty-row subtle">
          {{ $t(query.trim() ? 'home.noMatches' : 'home.noHosts') }}
        </p>
      </section>
      <Transition name="keychains">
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
  KeyRound,
  LockKeyhole,
  Plus,
  Search,
  Server,
} from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { toast } from 'vue-sonner';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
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
import ForwardingDialog from '@/views/ssh/components/forwarding-dialog.vue';
import HostDialog from '@/views/ssh/components/ssh-dialog.vue';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';
import { useLang } from '@/lang';

const app = useAppStore();
const hostStore = useConnectionStore();
const keyStore = useSecretStore();
const sessionStore = useSessionStore();
const { connections } = storeToRefs(hostStore);
const { secrets } = storeToRefs(keyStore);
const router = useRouter();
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
type HomeDialog = 'host' | 'keychain' | 'remove';
const pending = ref<Removal>();
const dialogOpeners: Partial<Record<HomeDialog, string>> = {};

const hostRows = computed(() => {
  const term = query.value.trim().toLowerCase();
  return connections.value
    .filter(host =>
      [host.name, host.host, host.username, String(host.port)].some(part =>
        part?.toLowerCase().includes(term),
      ),
    )
    .map(host => {
      const sessions = sessionStore.sessions.filter(session => session.connection.id === host.id);
      return {
        host,
        session: sessions.find(session => session.status === 'connected') ?? sessions[0],
      };
    });
});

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

.page-header {
  flex-wrap: nowrap;
}

.home-actions {
  display: flex;
  min-width: 0;
  flex: 0 1 440px;
  align-items: center;
  gap: 8px;
}

.home-actions button {
  flex-shrink: 0;
}

.keychains-toggle {
  gap: 7px;
}

.keychains-toggle[aria-expanded='true'] {
  background: hsl(var(--accent));
}

.keychain-count {
  font-variant-numeric: tabular-nums;
}

.add-menu-trigger {
  inline-size: 32px;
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
  padding: 20px var(--page-gutter);
}

.keychain-section {
  min-width: 0;
  overflow: hidden;
  border-inline-start: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
}

.keychains-content {
  min-width: 242px;
  padding: 20px var(--page-gutter);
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
  min-width: 0;
  flex: 1;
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
  padding-inline-start: 31px;
}

.host-table {
  width: 100%;
  border-collapse: collapse;
  text-align: start;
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

.host-table td {
  height: 63px;
}

.host-table strong,
.keychain-name strong {
  overflow-wrap: anywhere;
  font-weight: 600;
}

.host-address {
  display: block;
  margin-block-start: 3px;
  overflow-wrap: anywhere;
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
  background: hsl(var(--accent));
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
  .page-header {
    position: sticky;
    z-index: 1;
    inset-block-start: 0;
    background: hsl(var(--background));
  }

  .home-columns,
  .home-columns[data-keychains-collapsed='true'] {
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
    align-content: start;
  }

  .keychain-section {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
    scroll-margin-block-start: 86px;
  }
}

@media (max-width: 440px) {
  .page-header {
    column-gap: 8px;
  }

  .keychains-toggle {
    padding-inline: 8px;
  }

  .keychains-label,
  .keychains-chevron {
    display: none;
  }
}
</style>
