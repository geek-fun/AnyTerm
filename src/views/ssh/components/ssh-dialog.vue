<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent
      class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-xl"
      :show-close="!saving"
      :aria-describedby="undefined"
      @open-auto-focus="focusConnectionName"
      @close-auto-focus="$emit('close-auto-focus', $event)"
    >
      <DialogHeader>
        <DialogTitle>
          <Server :size="18" aria-hidden="true" />
          {{ $t(form.id ? 'home.editHost' : 'home.addHost') }}
        </DialogTitle>
      </DialogHeader>
      <Tabs v-model="activeTab" class="grid gap-3">
        <TabsList class="w-full">
          <TabsTrigger value="connection">{{ $t('sshRoute.connection') }}</TabsTrigger>
          <TabsTrigger value="organization">{{ $t('hostLibrary.organization') }}</TabsTrigger>
          <TabsTrigger value="route">{{ $t('sshRoute.title') }}</TabsTrigger>
          <TabsTrigger value="forwarding">{{ $t('forwarding.title') }}</TabsTrigger>
          <TabsTrigger value="ai">{{ $t('assistant.hostTab') }}</TabsTrigger>
        </TabsList>
        <TabsContent value="connection">
          <form id="host-connection-form" class="grid gap-4" @submit.prevent="save">
            <div v-if="!touchTerminal" class="grid gap-1.5">
              <Label for="conn-import">{{ $t('sshRoute.importHost') }}</Label>
              <Select :disabled="busy || !aliases.length" @update:model-value="importHost">
                <SelectTrigger id="conn-import">
                  <SelectValue :placeholder="$t('sshRoute.chooseAlias')" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="entry in aliases" :key="entry.host" :value="entry.host">
                    {{ entry.host }}
                  </SelectItem>
                </SelectContent>
              </Select>
              <p v-if="importError" role="status" class="text-xs text-muted-foreground">
                {{ importError }}
              </p>
            </div>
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
                <SelectTrigger
                  id="conn-method"
                  :aria-describedby="unsupported ? 'conn-desktop-auth' : undefined"
                >
                  <span v-if="unsupported">{{ $t('sshAuth.' + method) }}</span>
                  <SelectValue v-else />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="entry in availableMethods" :key="entry" :value="entry">
                    {{ $t(`sshAuth.${entry}`) }}
                  </SelectItem>
                </SelectContent>
              </Select>
              <p
                v-if="unsupported"
                id="conn-desktop-auth"
                role="status"
                class="text-sm text-muted-foreground"
              >
                {{ $t('sshAuth.desktopOnly') }}
              </p>
            </div>
            <div
              v-if="method !== 'password' || !selectedKeychain?.username.trim()"
              class="grid gap-1.5"
            >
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
            <div v-if="!touchTerminal && method === 'keyFile'" class="grid gap-1.5">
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
            <template v-if="!touchTerminal && method === 'agent'">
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
            <div v-else-if="!unsupported" class="grid gap-1.5">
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
              <div class="flex items-center gap-2">
                <Select
                  :model-value="form.secretId || (needsKeychain ? undefined : automatic)"
                  :disabled="busy"
                  @update:model-value="
                    value => (form.secretId = value === automatic ? null : value)
                  "
                >
                  <SelectTrigger id="conn-keychain" class="min-w-0 flex-1">
                    <SelectValue :placeholder="$t('home.chooseKeychain')" />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem v-if="!needsKeychain" :value="automatic">{{
                      $t(method === 'password' ? 'sshAuth.askForPassword' : 'sshAuth.none')
                    }}</SelectItem>
                    <SelectItem
                      v-for="secret in matchingKeychains"
                      :key="secret.id"
                      :value="secret.id"
                    >
                      {{ secret.name }}
                    </SelectItem>
                  </SelectContent>
                </Select>
                <Tooltip v-if="!matchingKeychains.length">
                  <TooltipTrigger as-child>
                    <Button
                      id="host-add-keychain"
                      type="button"
                      variant="outline"
                      size="icon"
                      class="w-8 shrink-0"
                      :aria-label="$t('home.addKeychain')"
                      :disabled="busy"
                      @click="$emit('add-keychain', keychainType!)"
                    >
                      <Plus :size="16" aria-hidden="true" />
                    </Button>
                  </TooltipTrigger>
                  <TooltipContent>{{ $t('home.addKeychain') }}</TooltipContent>
                </Tooltip>
              </div>
            </div>
            <p v-if="needsKeychain && !selectedKeychain" class="text-xs text-muted-foreground">
              {{ $t('hostLibrary.linkKeyToConnect') }}
            </p>
            <div class="grid gap-1.5">
              <Label for="conn-keepalive">{{ $t('hostLibrary.keepalive') }}</Label>
              <Input
                id="conn-keepalive"
                v-model="keepalive"
                type="number"
                min="5"
                max="4294967295"
                placeholder="30"
                :disabled="busy"
                :aria-invalid="!validKeepalive || undefined"
                aria-describedby="conn-keepalive-help"
              />
              <p id="conn-keepalive-help" class="text-xs text-muted-foreground">
                {{ $t('hostLibrary.keepaliveHelp') }}
              </p>
            </div>
            <details v-if="form.sshOptions?.length">
              <summary class="ui-pressable cursor-pointer text-sm font-medium">
                {{ $t('hostLibrary.sshOptions') }}
              </summary>
              <p class="my-2 text-xs text-muted-foreground">
                {{ $t('hostLibrary.sshOptionsHelp') }}
              </p>
              <pre
                class="max-h-36 overflow-auto whitespace-pre-wrap break-all rounded-md border border-border bg-muted p-2 text-xs"
                >{{ form.sshOptions.join('\n') }}</pre>
            </details>
            <div class="grid gap-1.5 border-t border-border pt-3">
              <p class="text-sm font-medium">{{ $t('sshRoute.hostKey') }}</p>
              <p class="break-all font-mono text-xs text-muted-foreground" aria-live="polite">
                {{
                  trustError ||
                  fingerprint ||
                  $t(touchTerminal ? 'sshAuth.firstUse' : 'sshRoute.hostKeyFirstUse')
                }}
              </p>
              <Button
                v-if="fingerprint"
                id="host-key-clear"
                type="button"
                class="justify-self-start px-0"
                variant="link"
                :disabled="busy"
                @click="confirmUnpin = true"
                >{{ $t('sshRoute.clearKey') }}</Button
              >
            </div>
            <button type="submit" hidden tabindex="-1" aria-hidden="true"></button>
          </form>
        </TabsContent>
        <TabsContent value="organization">
          <HostOrganization
            v-model:group="group"
            v-model:tags="tags"
            v-model:icon="icon"
            v-model:color="color"
            :groups="groups"
            :disabled="busy"
          />
        </TabsContent>
        <TabsContent value="route" class="grid gap-3">
          <label class="flex items-center gap-2 text-sm">
            <input
              v-model="form.useSystemProxy"
              type="checkbox"
              class="ui-field"
              :disabled="busy"
            />
            {{ $t('sshRoute.systemProxy') }}
          </label>
          <ol v-if="form.routeHops?.length" class="divide-y divide-border border-y border-border">
            <li
              v-for="(id, index) in form.routeHops"
              :key="id"
              class="flex items-center justify-between gap-2 py-1"
              :draggable="!busy"
              @dragstart="beginDrag($event, index)"
              @dragend="dragIndex = undefined"
              @dragover.prevent
              @drop.prevent="dropJump(index)"
            >
              <span class="truncate text-sm">{{ hostName(id) }}</span>
              <div class="flex items-center gap-1">
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  :aria-label="$t('sshRoute.moveUp', { host: hostName(id) })"
                  :disabled="busy || index === 0"
                  @click="moveJump(index, index - 1)"
                  ><ArrowUp :size="14" aria-hidden="true"
                /></Button>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  :aria-label="$t('sshRoute.moveDown', { host: hostName(id) })"
                  :disabled="busy || index === (form.routeHops?.length ?? 0) - 1"
                  @click="moveJump(index, index + 1)"
                  ><ArrowDown :size="14" aria-hidden="true"
                /></Button>
                <Button
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  :aria-label="$t('sshRoute.removeHop', { host: hostName(id) })"
                  :disabled="busy"
                  @click="form.routeHops = form.routeHops?.filter(hop => hop !== id)"
                  ><X :size="14" aria-hidden="true"
                /></Button>
              </div>
            </li>
          </ol>
          <div class="grid gap-1.5">
            <Label for="conn-jump-host">{{ $t('sshRoute.addHop') }}</Label>
            <div class="flex flex-wrap items-center gap-2">
              <Select v-model="selectedJump" :disabled="busy || !availableJumps.length">
                <SelectTrigger id="conn-jump-host" class="min-w-36 flex-1">
                  <SelectValue :placeholder="$t('forwarding.jumpHost')" />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem v-for="host in availableJumps" :key="host.id" :value="host.id!">{{
                    host.name
                  }}</SelectItem>
                </SelectContent>
              </Select>
              <Button
                type="button"
                variant="outline"
                :disabled="busy || !selectedJump"
                @click="addJump(false)"
                >{{ $t('sshRoute.add') }}</Button
              >
              <Button
                type="button"
                variant="ghost"
                :disabled="busy || !selectedRoute?.routeHops?.length"
                @click="addJump(true)"
              >
                {{ $t('sshRoute.expand') }}
              </Button>
            </div>
          </div>
          <p class="break-words text-sm text-muted-foreground">{{ routePreview }}</p>
        </TabsContent>
        <TabsContent value="forwarding">
          <ForwardingDialog v-if="savedHost" :inline-connection="savedHost" />
          <p v-else class="text-sm text-muted-foreground">{{ $t('sshRoute.saveForForwarding') }}</p>
        </TabsContent>
        <TabsContent value="ai" class="grid gap-4">
          <div class="grid gap-2">
            <p class="text-sm font-medium">{{ $t('assistant.hostPermissions') }}</p>
            <AccessLevelPicker
              v-model="hostAiPermissions"
              :allow-inherit="true"
              :inherited-policy="assistantConfig.permissionDefaults"
              :disabled="busy"
            />
          </div>
          <div class="grid gap-1.5 border-t border-border pt-3">
            <div class="flex items-center justify-between gap-2">
              <div class="flex items-center gap-2">
                <Label for="host-ai-prompt">{{ $t('assistant.hostPrompt') }}</Label>
                <Badge v-if="hostAiPrompt.trim()" variant="accent">
                  {{ $t('assistant.configured') }}
                </Badge>
              </div>
              <Button
                v-if="hostAiPrompt.trim()"
                type="button"
                size="sm"
                variant="ghost"
                class="h-6 px-2 text-xs"
                :disabled="busy"
                @click="hostAiPrompt = ''"
              >
                {{ $t('common.clear') }}
              </Button>
            </div>
            <textarea
              id="host-ai-prompt"
              v-model="hostAiPrompt"
              class="ui-field min-h-24 w-full resize-y rounded-md border border-border bg-background p-2 text-sm"
              maxlength="4000"
              rows="4"
              :disabled="busy"
              :placeholder="$t('assistant.hostPromptPlaceholder')"
            ></textarea>
            <p class="text-xs text-muted-foreground">
              {{ $t('assistant.hostPromptHelp') }}
            </p>
          </div>
        </TabsContent>
        <div class="grid gap-3">
          <p v-if="routeSkipped" role="status" class="text-sm">{{ $t('sshRoute.skipped') }}</p>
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
              :disabled="busy || !canTest"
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
                type="button"
                :disabled="busy || !valid"
                :pending="saving"
                :pending-label="$t('common.saving')"
                @click="save"
              >
                {{ $t('common.save') }}
              </Button>
            </div>
          </DialogFooter>
        </div>
      </Tabs>
      <DestructiveConfirmDialog
        :open="confirmUnpin"
        :title="$t('sshRoute.clearKey')"
        :message="$t('sshRoute.clearKeyMessage', { host: form.host })"
        :detail="fingerprint || undefined"
        :confirm-label="$t('sshRoute.clearKey')"
        :loading="unpinning"
        @confirm="clearKey"
        @update:open="confirmUnpin = $event"
        @close-auto-focus="restoreKeyFocus"
      >
        <p v-if="trustError" role="alert" class="text-sm text-destructive-text">{{ trustError }}</p>
      </DestructiveConfirmDialog>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { ArrowDown, ArrowUp, Plus, Server, X } from 'lucide-vue-next';
import { storeToRefs } from 'pinia';
import { AccessLevelPicker } from '@/components/assistant';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import ForwardingDialog from './forwarding-dialog.vue';
import HostOrganization from './host-organization.vue';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { assistantConfig, type AiPermissionPolicy } from '@/common/assistant';
import {
  createSshAuthentication,
  listSshAgentIdentities,
  pickSshKeyFile,
  sshErrorText,
  testSshConnection,
  type AgentIdentity,
} from '@/common/ssh';
import { touchTerminal } from '@/composables/usePlatform';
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
  routeHops: [],
  useSystemProxy: false,
});
const form = ref(defaults());
const group = ref('');
const tags = ref('');
const color = ref('default');
const icon = ref('server');
const keepalive = ref<string | number>('');
const hostAiPrompt = ref('');
const hostAiPermissions = ref<AiPermissionPolicy | null>(null);
const groups = computed(() =>
  [...new Set(store.connections.flatMap(host => (host.group ? [host.group] : [])))].sort(),
);
const show = ref(false);
const activeTab = ref('connection');
const selectedJump = ref<string>();
const dragIndex = ref<number>();
const savedHost = shallowRef<Connection>();
const routeAllowed = ref(true);
const jumpHosts = computed(() =>
  store.connections.filter(host => host.id && host.id !== form.value.id),
);
const availableJumps = computed(() =>
  jumpHosts.value.filter(host => !form.value.routeHops?.includes(host.id!)),
);
const selectedRoute = computed(() => jumpHosts.value.find(host => host.id === selectedJump.value));
const hostName = (id: string) => jumpHosts.value.find(host => host.id === id)?.name ?? id;
const routeSkipped = computed(
  () => !routeAllowed.value && !!(form.value.useSystemProxy || form.value.routeHops?.length),
);
const routePreview = computed(() =>
  [
    ...(form.value.useSystemProxy ? [t('sshRoute.systemProxy')] : []),
    ...(form.value.routeHops ?? []).map(hostName),
    form.value.name || form.value.host || t('sshRoute.target'),
  ].join('  →  '),
);
const addJump = (expand: boolean) => {
  const host = selectedRoute.value;
  if (!host?.id) return;
  const expanded = expand ? (host.routeHops ?? []) : [];
  if (expanded.some(id => id === form.value.id || !jumpHosts.value.some(host => host.id === id))) {
    error.value = t('forwarding.jumpCycle');
    return;
  }
  form.value.routeHops = [...new Set([...(form.value.routeHops ?? []), ...expanded, host.id])];
  selectedJump.value = undefined;
  error.value = '';
};
const moveJump = (from: number, to: number) => {
  const hops = [...(form.value.routeHops ?? [])];
  if (from === to || !hops[from] || !hops[to]) return;
  const [hop] = hops.splice(from, 1);
  hops.splice(to, 0, hop);
  form.value.routeHops = hops;
};
const beginDrag = (event: DragEvent, index: number) => {
  dragIndex.value = index;
  event.dataTransfer?.setData('text/plain', String(index));
};
const dropJump = (to: number) => {
  if (dragIndex.value !== undefined) moveJump(dragIndex.value, to);
  dragIndex.value = undefined;
};

type Alias = {
  host: string;
  hostName?: string;
  port?: number;
  user?: string;
  identityFile?: string;
  keepaliveSeconds?: number;
  sshOptions?: string[];
};
const availableMethods: readonly SshAuthMethod[] = touchTerminal
  ? sshAuthMethods.filter(method => method !== 'agent' && method !== 'keyFile')
  : sshAuthMethods;
const aliases = ref<Alias[]>([]);
const importError = ref('');
const importHost = (alias: unknown) => {
  const entry = aliases.value.find(item => item.host === alias);
  if (!entry) return;
  const path = entry.identityFile;
  changeMethod(path ? 'keyFile' : 'agent');
  keepalive.value = entry.keepaliveSeconds ?? '';
  form.value = {
    ...form.value,
    name: form.value.name || entry.host,
    host: entry.hostName || entry.host,
    port: entry.port ?? 22,
    username: entry.user ?? form.value.username,
    identityFile: path ?? null,
    sshOptions: entry.sshOptions ?? [],
  };
};

const fingerprint = ref<string | null>();
const trustError = ref('');
const confirmUnpin = ref(false);
const unpinning = ref(false);
const trustAddress = computed(() => ({
  host: form.value.host.trim(),
  port: Number(form.value.port),
}));
const readFingerprint = async () => {
  const address = trustAddress.value;
  if (
    !show.value ||
    !address.host ||
    !Number.isInteger(address.port) ||
    address.port < 1 ||
    address.port > 65535
  )
    return;
  trustError.value = '';
  try {
    const key = await invoke<string | null>('ssh_host_fingerprint', address);
    if (show.value && trustAddress.value === address) fingerprint.value = key;
  } catch {
    if (show.value && trustAddress.value === address) trustError.value = t('sshRoute.trustError');
  }
};
watch([show, trustAddress], () => {
  fingerprint.value = undefined;
  trustError.value = '';
  void readFingerprint();
});
const clearKey = async () => {
  if (unpinning.value) return;
  unpinning.value = true;
  try {
    await invoke('unpin_ssh_host', trustAddress.value);
    confirmUnpin.value = false;
    await readFingerprint();
  } catch {
    trustError.value = t('sshRoute.clearFailed');
  } finally {
    unpinning.value = false;
  }
};
const restoreKeyFocus = (event: Event) => {
  event.preventDefault();
  (document.getElementById('host-key-clear') ?? document.getElementById('conn-import'))?.focus();
};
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
const unsupported = computed(() => !availableMethods.includes(method.value));
const needsKeychain = computed(() => method.value === 'savedKey');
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
const validKeepalive = computed(() => {
  const seconds = Number(keepalive.value);
  return (
    keepalive.value === '' || (Number.isInteger(seconds) && seconds >= 5 && seconds <= 4294967295)
  );
});
const valid = computed(() => {
  const value = form.value;
  const port = Number(value.port);
  return !!(
    !unsupported.value &&
    value.name.trim() &&
    value.host.trim() &&
    (value.username.trim() || selectedKeychain.value?.username.trim() || !!value.id) &&
    (value.id || !needsKeychain.value || selectedKeychain.value) &&
    (method.value !== 'keyFile' || value.identityFile?.trim()) &&
    validKeepalive.value &&
    Number.isInteger(port) &&
    port > 0 &&
    port <= 65535
  );
});

const canTest = computed(
  () =>
    valid.value &&
    !!(form.value.username.trim() || selectedKeychain.value?.username.trim()) &&
    (!needsKeychain.value || !!selectedKeychain.value),
);

const focusConnectionName = (event: Event) => {
  const name = document.getElementById('conn-name');
  if (!name) return;
  event.preventDefault();
  name.focus();
};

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
  form.value = connection
    ? { ...connection, routeHops: [...(connection.routeHops ?? [])] }
    : defaults();
  savedHost.value = connection;
  group.value = connection?.group ?? '';
  tags.value = connection?.tags?.join(', ') ?? '';
  icon.value = connection?.icon ?? 'server';
  color.value = connection?.color ?? 'default';
  keepalive.value = connection?.keepaliveSeconds ?? '';
  hostAiPrompt.value = connection?.aiPrompt ?? '';
  try {
    hostAiPermissions.value = connection?.aiPermissions
      ? (JSON.parse(connection.aiPermissions) as AiPermissionPolicy)
      : null;
  } catch {
    hostAiPermissions.value = null;
  }
  activeTab.value = 'connection';
  selectedJump.value = undefined;
  aliases.value = [];
  importError.value = '';
  if (!touchTerminal)
    void invoke<Alias[]>('list_ssh_config_hosts')
      .then(result => (aliases.value = result ?? []))
      .catch(() => (importError.value = t('sshRoute.importFailed')));
  void invoke<boolean>('ssh_route_allowed')
    .then(result => (routeAllowed.value = result !== false))
    .catch(() => {});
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

watch(keepalive, () => {
  testSucceeded.value = false;
  error.value = '';
});

const payload = (): Connection => ({
  ...form.value,
  name: form.value.name.trim(),
  host: form.value.host.trim(),
  port: Number(form.value.port),
  username: form.value.username.trim(),
  authMethod: method.value,
  group: group.value.trim() || null,
  tags:
    tags.value === (savedHost.value?.tags?.join(', ') ?? '')
      ? (savedHost.value?.tags ?? [])
      : [
          ...new Set(
            tags.value
              .split(/[,，]/)
              .map(tag => tag.trim())
              .filter(Boolean),
          ),
        ],
  color: color.value === 'default' ? null : color.value,
  icon: icon.value,
  keepaliveSeconds: keepalive.value === '' ? null : Number(keepalive.value),
  secretId: method.value === 'agent' ? null : form.value.secretId,
  identityFile: method.value === 'keyFile' ? form.value.identityFile?.trim() : null,
  agentSocket: method.value === 'agent' ? form.value.agentSocket?.trim() || null : null,
  agentIdentity: method.value === 'agent' ? form.value.agentIdentity : null,
  aiPrompt: hostAiPrompt.value.trim() || null,
  aiPermissions: hostAiPermissions.value ? JSON.stringify(hostAiPermissions.value) : null,
});

const test = async () => {
  if (!canTest.value || busy.value) return;
  const attempt = ++revision;
  error.value = '';
  testSucceeded.value = false;
  testing.value = true;
  const returnFocus = document.getElementById('host-test-cancel') ?? undefined;
  const request = createSshAuthentication(returnFocus);
  authentication = request;
  try {
    await testSshConnection(payload(), request.onAuth);
    if (attempt === revision) {
      testSucceeded.value = true;
      void readFingerprint();
    }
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
