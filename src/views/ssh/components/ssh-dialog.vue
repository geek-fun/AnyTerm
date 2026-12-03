<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent :show-close="!saving" @close-auto-focus="$emit('close-auto-focus', $event)">
      <DialogHeader>
        <DialogTitle>
          <Server :size="18" aria-hidden="true" />
          {{ $t(form.id ? 'home.editHost' : 'home.addHost') }}
        </DialogTitle>
        <DialogDescription>{{ $t('home.hostDescription') }}</DialogDescription>
      </DialogHeader>
      <form class="grid gap-4" @submit.prevent="save">
        <div class="grid gap-1.5">
          <Label for="conn-name">{{ $t('ssh.name') }}</Label>
          <Input id="conn-name" v-model="form.name" :disabled="busy" required />
        </div>
        <div class="grid grid-cols-[minmax(0,1fr)_6rem] gap-3">
          <div class="grid gap-1.5">
            <Label for="conn-host">{{ $t('ssh.host') }}</Label>
            <Input
              id="conn-host"
              v-model="form.host"
              :disabled="busy"
              required
              spellcheck="false"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="conn-port">{{ $t('ssh.port') }}</Label>
            <Input
              id="conn-port"
              v-model="form.port"
              :disabled="busy"
              type="number"
              min="1"
              max="65535"
              required
            />
          </div>
        </div>
        <div class="grid gap-1.5">
          <Label for="conn-method">{{ $t('sshAuth.method') }}</Label>
          <Select :model-value="method" :disabled="busy" @update:model-value="changeMethod">
            <SelectTrigger id="conn-method"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem v-for="entry in sshAuthMethods" :key="entry" :value="entry">
                {{ $t(`sshAuth.${entry}`) }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
        <div v-if="method !== 'password'" class="grid gap-1.5">
          <Label for="conn-username">{{ $t('secret.username') }}</Label>
          <Input
            id="conn-username"
            v-model="form.username"
            :disabled="busy"
            :required="!selectedKeychain?.username"
            :placeholder="selectedKeychain?.username"
            spellcheck="false"
          />
        </div>
        <div v-if="method === 'keyFile'" class="grid gap-1.5">
          <Label for="conn-key-file">{{ $t('sshAuth.identityFile') }}</Label>
          <div class="flex gap-2">
            <Input
              id="conn-key-file"
              :model-value="form.identityFile ?? ''"
              :disabled="busy"
              required
              @update:model-value="value => (form.identityFile = String(value))"
            />
            <Button type="button" variant="outline" :disabled="busy" @click="browse">
              {{ $t('sshAuth.browse') }}
            </Button>
          </div>
        </div>
        <template v-if="method === 'agent'">
          <div class="grid gap-1.5">
            <Label for="conn-agent-socket">{{ $t('sshAuth.agentSocket') }}</Label>
            <Input
              id="conn-agent-socket"
              :model-value="form.agentSocket ?? ''"
              :placeholder="$t('sshAuth.systemAgent')"
              :disabled="busy"
              @update:model-value="changeAgentSocket"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="conn-agent-identity">{{ $t('sshAuth.agentIdentity') }}</Label>
            <div class="flex gap-2">
              <Select
                :model-value="form.agentIdentity || automatic"
                :disabled="busy"
                @update:model-value="
                  value => (form.agentIdentity = value === automatic ? null : value)
                "
              >
                <SelectTrigger id="conn-agent-identity" class="min-w-0 flex-1">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem :value="automatic">{{ $t('sshAuth.automatic') }}</SelectItem>
                  <SelectItem v-if="unlistedIdentity" :value="unlistedIdentity">
                    {{ unlistedIdentity }}
                  </SelectItem>
                  <SelectItem
                    v-for="key in identities"
                    :key="key.fingerprint"
                    :value="key.fingerprint"
                  >
                    {{ key.comment ? `${key.comment} (${key.fingerprint})` : key.fingerprint }}
                  </SelectItem>
                </SelectContent>
              </Select>
              <Button
                type="button"
                variant="outline"
                :disabled="busy"
                :pending="listingAgent"
                :pending-label="$t('common.loading')"
                @click="loadIdentities"
              >
                {{ $t('sshAuth.listKeys') }}
              </Button>
            </div>
            <p v-if="agentStatus" role="status" class="text-sm text-muted-foreground">
              {{ agentStatus }}
            </p>
          </div>
        </template>
        <div v-else class="grid gap-1.5">
          <Label for="conn-keychain">
            {{
              $t(
                method === 'keyFile'
                  ? 'sshAuth.passphraseKeychain'
                  : method === 'keyboardInteractive'
                    ? 'sshAuth.otpKeychain'
                    : 'home.keychain',
              )
            }}
          </Label>
          <Select
            :model-value="form.secretId || (needsKeychain ? undefined : automatic)"
            :disabled="busy"
            @update:model-value="value => (form.secretId = value === automatic ? null : value)"
          >
            <SelectTrigger id="conn-keychain">
              <SelectValue :placeholder="$t('home.chooseKeychain')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-if="!needsKeychain" :value="automatic">{{
                $t('sshAuth.none')
              }}</SelectItem>
              <SelectItem v-for="secret in matchingKeychains" :key="secret.id" :value="secret.id">
                {{ secret.name }}
              </SelectItem>
            </SelectContent>
          </Select>
          <div v-if="!matchingKeychains.length">
            <Button
              id="host-add-keychain"
              type="button"
              variant="link"
              class="px-0"
              :disabled="busy"
              @click="$emit('add-keychain', keychainType!)"
            >
              {{ $t('home.addKeychain') }}
            </Button>
          </div>
        </div>
        <div class="grid gap-1.5">
          <Label for="conn-jump-host">{{ $t('forwarding.jumpHost') }}</Label>
          <Select
            :model-value="form.jumpHostId ?? automatic"
            :disabled="busy"
            @update:model-value="value => (form.jumpHostId = value === automatic ? null : value)"
          >
            <SelectTrigger id="conn-jump-host"><SelectValue /></SelectTrigger>
            <SelectContent>
              <SelectItem :value="automatic">{{ $t('forwarding.direct') }}</SelectItem>
              <SelectItem v-for="host in jumpHosts" :key="host.id" :value="host.id!">
                {{ host.name }}
              </SelectItem>
            </SelectContent>
          </Select>
          <p class="text-xs text-muted-foreground">{{ $t('forwarding.jumpUltimate') }}</p>
        </div>
        <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
        <p v-if="testSucceeded" role="status" class="status" data-tone="success">
          {{ $t('ssh.testSuccess') }}
        </p>
        <p class="sr-only" role="status">
          {{ testing ? $t('home.testing') : saving ? $t('common.saving') : '' }}
        </p>
        <DialogFooter class="host-dialog-actions">
          <Button
            type="button"
            variant="ghost"
            :disabled="busy || !valid"
            :pending="testing"
            :pending-label="$t('home.testing')"
            @click="test"
          >
            {{ $t('ssh.test') }}
          </Button>
          <div class="flex gap-2">
            <Button
              id="host-test-cancel"
              type="button"
              variant="outline"
              :disabled="saving"
              @click="setOpen(false)"
            >
              {{ $t('dialogOps.cancel') }}
            </Button>
            <Button
              type="submit"
              :disabled="busy || !valid"
              :pending="saving"
              :pending-label="$t('common.saving')"
            >
              {{ $t('common.save') }}
            </Button>
          </div>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { Server } from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {
  createSshAuthentication,
  listSshAgentIdentities,
  pickSshKeyFile,
  sshErrorText,
  testSshConnection,
  type AgentIdentity,
} from '@/common/ssh';
import { SecretType, sshAuthMethods, useConnectionStore, useSecretStore } from '@/store';
import type { Connection, SshAuthMethod } from '@/store';
import { useLang } from '@/lang';

defineEmits<{ 'add-keychain': [type: SecretType]; 'close-auto-focus': [event: Event] }>();
const store = useConnectionStore();
const { secrets } = storeToRefs(useSecretStore());
const { t } = useLang();

const automatic = 'automatic';
const defaults = (): Connection => ({
  name: '',
  host: '',
  port: 22,
  username: '',
  secretId: null,
  authMethod: 'password',
});
const form = ref(defaults());
const jumpHosts = computed(() =>
  store.connections.filter(host => host.id && host.id !== form.value.id),
);
const show = ref(false);
const saving = ref(false);
const testing = ref(false);
const pickingFile = ref(false);
const listingAgent = ref(false);
const identities = ref<AgentIdentity[]>([]);
const agentStatus = ref('');
const testSucceeded = ref(false);
const error = ref('');
const busy = computed(
  () => saving.value || testing.value || pickingFile.value || listingAgent.value,
);
const method = computed(() => form.value.authMethod ?? 'password');
const needsKeychain = computed(() => method.value === 'password' || method.value === 'savedKey');
const keychainTypes = {
  password: SecretType.PASSWORD,
  savedKey: SecretType.SSH_KEY,
  keyFile: SecretType.KEY_PASSPHRASE,
  agent: undefined,
  keyboardInteractive: SecretType.OTP_SEED,
} as const;
const keychainType = computed(() => keychainTypes[method.value]);
const matchingKeychains = computed(() =>
  secrets.value.filter(
    secret =>
      secret.type === keychainType.value ||
      (method.value === 'keyboardInteractive' &&
        secret.type === SecretType.PASSWORD &&
        !!secret.otpKind),
  ),
);
const selectedKeychain = computed(() =>
  matchingKeychains.value.find(key => key.id === form.value.secretId),
);
const unlistedIdentity = computed(() => {
  const selected = form.value.agentIdentity;
  return selected && !identities.value.some(identity => identity.fingerprint === selected)
    ? selected
    : '';
});

let revision = 0;
let authentication: ReturnType<typeof createSshAuthentication> | undefined;
const valid = computed(() => {
  const value = form.value;
  const port = Number(value.port);
  return !!(
    value.name.trim() &&
    value.host.trim() &&
    (value.username.trim() || selectedKeychain.value?.username.trim()) &&
    (!needsKeychain.value || selectedKeychain.value) &&
    (method.value !== 'keyFile' || value.identityFile?.trim()) &&
    Number.isInteger(port) &&
    port > 0 &&
    port <= 65535
  );
});

const setOpen = (open: boolean) => {
  if (!open && saving.value) return;
  if (!open) {
    revision++;
    authentication?.cancel();
    testing.value = false;
    listingAgent.value = false;
    pickingFile.value = false;
  }
  show.value = open;
};

const open = (connection?: Connection) => {
  form.value = connection ? { ...connection } : defaults();
  identities.value = [];
  agentStatus.value = '';
  error.value = '';
  testSucceeded.value = false;
  show.value = true;
};

const changeMethod = (value: string) => {
  form.value.authMethod = value as SshAuthMethod;
  form.value.secretId = null;
  identities.value = [];
  agentStatus.value = '';
};

const changeAgentSocket = (value: string | number) => {
  form.value.agentSocket = String(value);
  form.value.agentIdentity = null;
  identities.value = [];
  agentStatus.value = '';
};

const browse = async () => {
  if (busy.value) return;
  const attempt = revision;
  pickingFile.value = true;
  error.value = '';
  try {
    const path = await pickSshKeyFile();
    if (path && attempt === revision) form.value.identityFile = path;
  } catch (failure) {
    if (attempt === revision)
      error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    if (attempt === revision) pickingFile.value = false;
  }
};

const loadIdentities = async () => {
  if (busy.value) return;
  const attempt = revision;
  listingAgent.value = true;
  agentStatus.value = '';
  error.value = '';
  try {
    const keys = await listSshAgentIdentities(form.value.agentSocket ?? '');
    if (attempt !== revision) return;
    identities.value = [...new Map(keys.map(key => [key.fingerprint, key])).values()];
    agentStatus.value = identities.value.length
      ? t('sshAuth.agentKeyCount', { count: identities.value.length })
      : t('sshAuth.agentEmpty');
  } catch (failure) {
    if (attempt === revision)
      error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    if (attempt === revision) listingAgent.value = false;
  }
};

watch(
  form,
  () => {
    testSucceeded.value = false;
    error.value = '';
  },
  { deep: true },
);

watch(
  () => [...secrets.value],
  (current, previous) => {
    if (!show.value || form.value.secretId || current.length <= previous.length) return;
    const added = matchingKeychains.value.find(key => !previous.some(old => old.id === key.id));
    if (added) form.value.secretId = added.id;
  },
);

const payload = (): Connection => ({
  ...form.value,
  name: form.value.name.trim(),
  host: form.value.host.trim(),
  port: Number(form.value.port),
  username: form.value.username.trim(),
  authMethod: method.value,
  secretId: method.value === 'agent' ? null : form.value.secretId,
  identityFile: method.value === 'keyFile' ? form.value.identityFile?.trim() : null,
  agentSocket: method.value === 'agent' ? form.value.agentSocket?.trim() || null : null,
  agentIdentity: method.value === 'agent' ? form.value.agentIdentity : null,
});

const test = async () => {
  if (!valid.value || busy.value) return;
  const attempt = ++revision;
  error.value = '';
  testSucceeded.value = false;
  testing.value = true;
  const returnFocus = document.getElementById('host-test-cancel') ?? undefined;
  const request = createSshAuthentication(returnFocus);
  authentication = request;
  try {
    await testSshConnection(payload(), request.onAuth);
    if (attempt === revision) testSucceeded.value = true;
  } catch (failure) {
    if (attempt === revision)
      error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    request.finish();
    if (attempt === revision) testing.value = false;
  }
};

onUnmounted(() => authentication?.cancel());

const save = async () => {
  if (!valid.value || busy.value) return;
  error.value = '';
  saving.value = true;
  try {
    await store.saveConnection(payload());
    show.value = false;
  } catch (failure) {
    const code = String(failure);
    error.value =
      code === 'SSH_JUMP_CYCLE'
        ? sshErrorText(failure, (key, values) => t(key, values ?? {}))
        : t('home.saveFailed');
  } finally {
    saving.value = false;
  }
};

defineExpose({ open });
</script>

<style scoped>
.host-dialog-actions {
  flex-wrap: wrap;
  justify-content: space-between;
}
</style>
