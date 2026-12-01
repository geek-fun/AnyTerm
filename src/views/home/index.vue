<template>
  <section class="home-page">
    <header class="page-header">
      <h1>{{ $t('navigation.home') }}</h1>
      <DropdownMenu>
        <DropdownMenuTrigger as-child>
          <Button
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
          <DropdownMenuItem class="gap-2" @select="hostDialog?.open()">
            <Server :size="15" aria-hidden="true" />{{ $t('home.addHost') }}
          </DropdownMenuItem>
          <DropdownMenuItem class="gap-2" @select="keyDialog?.open()">
            <KeyRound :size="15" aria-hidden="true" />{{ $t('home.addKeychain') }}
          </DropdownMenuItem>
        </DropdownMenuContent>
      </DropdownMenu>
    </header>
    <div v-if="loadError" class="page-notice" role="alert">
      {{ $t('home.loadFailed') }}
      <Button variant="link" @click="load">{{ $t('common.retry') }}</Button>
    </div>
    <div class="home-columns">
      <section class="home-section" aria-labelledby="hosts-heading" :aria-busy="loading">
        <div class="section-heading">
          <h2 id="hosts-heading">{{ $t('home.hosts') }}</h2>
          <span class="subtle">{{ $t('home.savedCount', { count: connections.length }) }}</span>
        </div>
        <div class="search">
          <Search :size="15" aria-hidden="true" />
          <Input
            v-model="query"
            type="search"
            :placeholder="$t('home.search')"
            :aria-label="$t('home.search')"
          />
        </div>
        <table class="host-table">
          <thead>
            <tr>
              <th scope="col">{{ $t('ssh.host') }}</th>
              <th scope="col">{{ $t('home.session') }}</th>
              <th scope="col">
                <span class="sr-only">{{ $t('common.actions') }}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="host in filteredHosts" :key="host.id">
              <td>
                <strong>{{ host.name }}</strong>
                <span class="host-address subtle">{{ hostAddress(host) }}</span>
              </td>
              <td>
                <span
                  class="status"
                  :data-tone="hostSession(host)?.status === 'connected' ? 'success' : undefined"
                >
                  {{ $t(`sessions.status.${hostSession(host)?.status ?? 'idle'}`) }}
                </span>
              </td>
              <td>
                <div class="row-actions">
                  <Button
                    type="button"
                    variant="outline"
                    :aria-label="
                      $t(hostSession(host) ? 'home.openNamed' : 'home.connectNamed', {
                        name: host.name,
                      })
                    "
                    @click="openHost(host)"
                  >
                    {{ $t(hostSession(host) ? 'common.open' : 'ssh.operations.connect') }}
                  </Button>
                  <DropdownMenu>
                    <DropdownMenuTrigger as-child>
                      <Button
                        type="button"
                        variant="ghost"
                        size="icon-sm"
                        :aria-label="$t('home.hostActions', { name: host.name })"
                      >
                        <Ellipsis :size="17" aria-hidden="true" />
                      </Button>
                    </DropdownMenuTrigger>
                    <DropdownMenuContent align="end">
                      <DropdownMenuItem @select="hostDialog?.open(host)">{{
                        $t('ssh.operations.edit')
                      }}</DropdownMenuItem>
                      <DropdownMenuItem class="text-destructive-text" @select="pending = { host }">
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
        <p v-else-if="!filteredHosts.length" class="empty-row subtle">
          {{ $t(query.trim() ? 'home.noMatches' : 'home.noHosts') }}
        </p>
      </section>
      <section
        class="home-section keychain-section"
        aria-labelledby="keychains-heading"
        :aria-busy="loading"
      >
        <div class="section-heading">
          <h2 id="keychains-heading">{{ $t('home.keychains') }}</h2>
        </div>
        <ul class="keychain-list">
          <li v-for="secret in secrets" :key="secret.id">
            <button type="button" class="keychain-name" @click="keyDialog?.open(secret)">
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
                  {{ $t(secret.type === SecretType.PASSWORD ? 'home.password' : 'home.sshKey') }}
                  · {{ $t('home.linkedHosts', linkedHosts(secret).length) }}
                </small>
              </span>
            </button>
            <DropdownMenu>
              <DropdownMenuTrigger as-child>
                <Button
                  type="button"
                  variant="ghost"
                  size="icon-sm"
                  :aria-label="$t('home.keyActions', { name: secret.name })"
                >
                  <Ellipsis :size="17" aria-hidden="true" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end">
                <DropdownMenuItem @select="keyDialog?.open(secret)">{{
                  $t('ssh.operations.edit')
                }}</DropdownMenuItem>
                <DropdownMenuItem class="text-destructive-text" @select="requestKeyRemoval(secret)">
                  {{ $t('common.remove') }}
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </li>
        </ul>
        <p v-if="!loading && !secrets.length" class="empty-row subtle">
          {{ $t('home.noKeychains') }}
        </p>
      </section>
    </div>
    <HostDialog ref="hostDialog" @add-keychain="keyDialog?.open()" />
    <KeychainDialog ref="keyDialog" />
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
      @update:open="
        open => {
          if (!open && !removing) pending = undefined;
        }
      "
      @confirm="remove"
    >
      <p v-if="removeError" class="text-destructive-text" role="alert">
        {{ $t('home.removeFailed') }}
      </p>
    </DestructiveConfirmDialog>
  </section>
</template>

<script setup lang="ts">
import { Ellipsis, KeyRound, LockKeyhole, Plus, Search, Server } from 'lucide-vue-next';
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
import { SecretType, useConnectionStore, useSecretStore } from '@/store';
import type { Connection, Secret } from '@/store';
import { useSessionStore } from '@/store/sessionStore';
import HostDialog from '@/views/ssh/components/ssh-dialog.vue';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';
import { useLang } from '@/lang';

const hostStore = useConnectionStore();
const keyStore = useSecretStore();
const sessionStore = useSessionStore();
const { connections } = storeToRefs(hostStore);
const { secrets } = storeToRefs(keyStore);
const router = useRouter();
const { t } = useLang();
const hostDialog = ref<InstanceType<typeof HostDialog>>();
const keyDialog = ref<InstanceType<typeof KeychainDialog>>();
const query = ref('');
const loading = ref(true);
const loadError = ref(false);
const removing = ref(false);
const removeError = ref(false);
const pending = ref<{ host: Connection } | { key: Secret }>();

const filteredHosts = computed(() => {
  const term = query.value.trim().toLowerCase();
  return connections.value.filter(host =>
    [host.name, host.host, host.username, String(host.port)].some(part =>
      part?.toLowerCase().includes(term),
    ),
  );
});

function hostAddress(host: Connection) {
  const address = host.host.includes(':') ? `[${host.host}]` : host.host;
  return host.port === 22 ? host.host : `${address}:${host.port}`;
}

function hostSession(host: Connection) {
  const sessions = sessionStore.sessions.filter(session => session.connection.id === host.id);
  return sessions.find(session => session.status === 'connected') ?? sessions[0];
}

function linkedHosts(secret: Secret) {
  return connections.value.filter(host => host.secretId === secret.id);
}

async function openHost(host: Connection) {
  if (sessionStore.open(host)) {
    await router.push({ name: 'Terminal' });
  } else {
    toast.error(t('sessions.limit'));
  }
}

function requestKeyRemoval(secret: Secret) {
  if (linkedHosts(secret).length) {
    toast.error(t('home.keychainInUse', { name: secret.name }));
  } else {
    pending.value = { key: secret };
  }
}

watch(pending, () => (removeError.value = false));

async function remove() {
  if (!pending.value || removing.value) return;
  removing.value = true;
  removeError.value = false;
  try {
    if ('host' in pending.value) {
      await hostStore.removeConnection(pending.value.host);
    } else {
      await keyStore.removeSecret(pending.value.key);
    }
    pending.value = undefined;
  } catch {
    removeError.value = true;
  } finally {
    removing.value = false;
  }
}

async function load() {
  loading.value = true;
  loadError.value = false;
  const results = await Promise.allSettled([hostStore.fetchConnections(), keyStore.loadSecrets()]);
  loadError.value = results.some(result => result.status === 'rejected');
  loading.value = false;
}

onMounted(load);
</script>

<style scoped>
.home-page {
  display: flex;
  min-height: 100%;
  flex-direction: column;
}

.add-menu-trigger {
  inline-size: 32px;
}

.home-columns {
  display: grid;
  grid-template-columns: minmax(0, 1.65fr) minmax(242px, 1fr);
  flex: 1;
}

.home-section {
  min-width: 0;
  padding: 20px var(--page-gutter);
}

.keychain-section {
  border-inline-start: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
}

.search {
  position: relative;
  margin-block: 12px;
}

.search svg {
  position: absolute;
  inset-block-start: 9px;
  inset-inline-start: 9px;
  color: hsl(var(--muted-foreground));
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
  .home-columns {
    grid-template-columns: minmax(0, 1fr);
    min-height: 0;
  }

  .keychain-section {
    border-inline-start: 0;
    border-block-start: 1px solid hsl(var(--border));
  }
}
</style>
