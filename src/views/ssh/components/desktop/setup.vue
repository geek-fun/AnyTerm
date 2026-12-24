<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useTemplateRef, watch } from 'vue';
import { invoke } from '@tauri-apps/api/core';
import { ulid } from 'ulidx';
import {
  Monitor,
  ShieldCheck,
  ChevronDown,
  FolderOpen,
  X,
  Eye,
  AlertTriangle,
} from 'lucide-vue-next';
import { useLang } from '@/lang';
import { SecretType, useConnectionStore, useSessionStore, useSecretStore } from '@/store';
import { accountStatus, accountErrorKey, refreshAccount } from '@/common/account';
import { vaultErrorKey } from '@/common/vault';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Switch } from '@/components/ui/switch';
import { SegmentedControl } from '@/components/ui/segmented-control';
import Certificates from './certificates.vue';
import { blank, type DesktopTerminationInfo, type Profile, type Target } from './profiles';

const props = defineProps<{
  active: boolean;
  initialSession: string;
  initialProfile?: Profile;
  initialViewOnly?: boolean;
  lockedTarget?: boolean;
  termination?: DesktopTerminationInfo;
  pending: boolean;
  error: string;
}>();
const emit = defineEmits<{
  connect: [target: Target, label: string];
  cancel: [];
  clear: [];
  'update:view-only': [enabled: boolean];
}>();
const { t, te } = useLang();
const sessions = useSessionStore();
const secrets = useSecretStore();
const hostStore = useConnectionStore();
const form = useTemplateRef('form');
const available = computed(() => sessions.sshSessions.filter(item => item.status === 'connected'));
const passwords = computed(() => secrets.secrets.filter(key => key.type === SecretType.PASSWORD));

const makeInitialDraft = (): Profile => {
  if (props.initialProfile) {
    const quickWithSsh = !props.lockedTarget && Boolean(props.initialSession);
    return {
      ...props.initialProfile,
      tls: quickWithSsh ? false : props.initialProfile.tls,
      preferences: {
        ...blank().preferences,
        ...props.initialProfile.preferences,
        viewOnly: props.initialViewOnly ?? props.initialProfile.preferences.viewOnly,
      },
    };
  }
  return {
    ...blank(),
    tls: !props.initialSession,
    preferences: {
      ...blank().preferences,
      viewOnly: Boolean(props.initialViewOnly),
    },
  };
};

const route = ref(props.initialSession);
const ssh = computed(() => available.value.find(item => item.id === route.value));
const draft = ref<Profile>(makeInitialDraft());
const expanded = ref(Boolean(draft.value.preferences.sound || draft.value.preferences.span));
const microphone = ref(false);
const folder = ref<{ name: string; token: string } | null>(null);
const picking = ref(false);
let disposed = false;

watch(
  () => props.initialProfile,
  profile => {
    if (!profile) return;
    draft.value = {
      ...profile,
      preferences: {
        ...blank().preferences,
        ...profile.preferences,
        viewOnly: props.initialViewOnly ?? profile.preferences.viewOnly,
      },
    };
    expanded.value = Boolean(draft.value.preferences.sound || draft.value.preferences.span);
    if (profile.sshHostId) {
      route.value =
        available.value.find(item => item.connection.id === profile.sshHostId)?.id ??
        props.initialSession ??
        'offline';
    }
  },
);

watch(
  () => props.initialSession,
  next => {
    if (next && (!route.value || route.value === 'offline')) route.value = next;
  },
);

watch(
  () => props.initialViewOnly,
  next => {
    if (next !== undefined) draft.value.preferences.viewOnly = next;
  },
);

const releaseFolder = (token?: string) => {
  if (token) void invoke('desktop_release_folder', { token }).catch(() => {});
};
watch(folder, (_, previous) => releaseFolder(previous?.token), { flush: 'sync' });
onBeforeUnmount(() => {
  disposed = true;
  releaseFolder(folder.value?.token);
});

const clearAccess = () => {
  folder.value = null;
  microphone.value = false;
};
const pick = async () => {
  if (picking.value) return;
  picking.value = true;
  try {
    const grant = await invoke<typeof folder.value>('desktop_pick_folder');
    if (disposed || !accountStatus.value?.ultimate) releaseFolder(grant?.token);
    else if (grant) {
      folder.value = grant;
      problem.value = '';
    }
  } catch {
    problem.value = 'desktop.errors.RDP_FOLDER';
  } finally {
    picking.value = false;
  }
};
const sharedDrive = String.raw`\\tsclient\Shared`;
const password = ref('');
const saving = ref(false);
const saved = ref(false);
const problem = ref('');
const rdp = computed(() => draft.value.protocol === 'rdp');
const rsa = computed(() => !rdp.value && draft.value.preferences.rsa !== 'off');
const trust = computed(() =>
  /^VNC_TRUST:[A-F0-9]{64}$/.test(props.error) ? props.error.slice(10) : '',
);
const missingSession = computed(() => !!route.value && !ssh.value);
const missingKey = computed(
  () => !!draft.value.keychainId && !passwords.value.some(key => key.id === draft.value.keychainId),
);
const disabled = computed(() => props.pending || saving.value || picking.value);
const endpoint = computed(
  () => (ssh.value?.connection.name ?? draft.value.host) + ':' + draft.value.port,
);
const terminationText = computed(() => {
  if (!props.termination) return '';
  const key = `desktop.termination.${props.termination.reason}`;
  return te(key) ? t(key) : t('desktop.termination.unknown');
});
const needsDeliberateReconnect = computed(() =>
  Boolean(
    props.termination &&
    ['localTakeover', 'serverEnded', 'permissionRevoked', 'tunnelLost'].includes(
      props.termination.reason,
    ),
  ),
);

const normalize = (): Profile => ({
  ...draft.value,
  host: route.value ? '127.0.0.1' : draft.value.host.trim(),
  port: Number(draft.value.port),
  preferences: { ...draft.value.preferences },
  username: rdp.value || rsa.value ? draft.value.username.trim() : '',
  tls: rdp.value || (!rsa.value && draft.value.tls),
  sshHostId: ssh.value?.connection.id ?? draft.value.sshHostId ?? null,
});

const feedback = computed(() => {
  if (problem.value) return t(problem.value);
  if (!props.error || trust.value) return '';
  if (props.error.startsWith('ACCOUNT_')) return t(accountErrorKey(props.error));
  if (rsa.value && props.error === 'VNC_CHANGED') return t('desktop.changedKey');
  const key = 'desktop.errors.' + props.error;
  return t(vaultErrorKey(props.error, te(key) ? key : 'desktop.errors.VNC_CLOSED'));
});

const clear = () => {
  problem.value = '';
  saved.value = false;
  emit('clear');
};
const clearPassword = () => {
  password.value = '';
};
const focus = async () => {
  await nextTick();
  if (!props.active) return;
  form.value
    ?.querySelector<HTMLElement>(
      trust.value
        ? 'button[type=submit]'
        : props.error.endsWith('_AUTH')
          ? 'input[type=password]'
          : 'input[name=address]:enabled, input[name=port]',
    )
    ?.focus();
  if (trust.value || feedback.value)
    form.value
      ?.querySelector<HTMLElement>(trust.value ? 'code' : '[role=alert]')
      ?.scrollIntoView({ block: 'nearest' });
};
defineExpose({ focus, clearPassword, clearAccess });

watch(
  () => props.active,
  active => {
    if (active) void secrets.loadSecrets().catch(() => {});
  },
  { immediate: true },
);
watch([draft, route], clear, { deep: true, flush: 'sync' });
watch(() => draft.value.keychainId, clearPassword);
watch(
  () => draft.value.preferences.viewOnly,
  enabled => emit('update:view-only', Boolean(enabled)),
);
watch(
  () => accountStatus.value?.ultimate,
  enabled => {
    if (!enabled) clearAccess();
  },
);
watch(
  [route, () => draft.value.host, () => draft.value.port, () => draft.value.protocol],
  clearAccess,
);
watch(
  () => props.error,
  code => {
    if (code === 'RDP_FOLDER') folder.value = null;
  },
);

const setProtocol = (value: string) => {
  if (disabled.value || props.lockedTarget || draft.value.protocol === value) return;
  clearPassword();
  draft.value = {
    ...draft.value,
    protocol: value === 'rdp' ? 'rdp' : 'vnc',
    port: value === 'rdp' ? 3389 : 5900,
    tls: value === 'rdp' || !route.value,
    preferences: { ...blank().preferences, viewOnly: draft.value.preferences.viewOnly },
    keychainId: null,
    username: '',
  };
};
const setRoute = (value: string) => {
  if (!value && draft.value.preferences.rsa === 'loginOnly')
    draft.value.preferences.rsa = 'encrypted';
  route.value = value;
  draft.value.tls = rdp.value || !route.value;
  draft.value.sshHostId = ssh.value?.connection.id ?? null;
};

const saveToHosts = async () => {
  if (disabled.value || missingSession.value || missingKey.value || !form.value?.reportValidity())
    return;
  clear();
  saving.value = true;
  const profile = normalize();
  profile.id ||= ulid();
  profile.name = profile.name.trim() || endpoint.value;
  try {
    await invoke('save_desktop_profile', { profile });
    draft.value = { ...profile, preferences: { ...profile.preferences } };
    saved.value = true;
    await hostStore.fetchConnections().catch(() => {});
  } catch (err) {
    const code = String(err);
    problem.value = vaultErrorKey(
      err,
      te('desktop.errors.' + code)
        ? 'desktop.errors.' + code
        : 'desktop.errors.STORAGE_UNAVAILABLE',
    );
  } finally {
    saving.value = false;
  }
};

const connect = () => {
  if (disabled.value || missingSession.value || missingKey.value || !accountStatus.value?.ultimate)
    return;
  problem.value = '';
  if (rdp.value && !draft.value.keychainId && !password.value) {
    problem.value = 'desktop.errors.RDP_PASSWORD';
  } else if (!rdp.value && !rsa.value && new TextEncoder().encode(password.value).length > 8) {
    problem.value = 'desktop.errors.VNC_PASSWORD';
  }
  if (problem.value) {
    form.value?.querySelector<HTMLInputElement>('input[type=password]')?.focus();
    return;
  }
  const normalized = normalize();
  emit(
    'connect',
    {
      ...normalized,
      sshSession: route.value || null,
      password: draft.value.keychainId ? '' : password.value,
      trust: trust.value || null,
      microphone: rdp.value && !normalized.preferences.viewOnly && microphone.value,
      folder: rdp.value && !normalized.preferences.viewOnly ? (folder.value?.token ?? null) : null,
      viewOnly: Boolean(normalized.preferences.viewOnly),
    },
    endpoint.value,
  );
};
</script>
<template>
  <div class="setup flex flex-1 overflow-hidden p-4">
    <form ref="form" class="m-auto grid min-w-0 w-full gap-4 text-sm" @submit.prevent="connect">
      <div class="fields">
        <div class="flex items-center justify-between gap-2">
          <h2 class="flex items-center gap-2 text-base font-semibold">
            <Monitor :size="18" aria-hidden="true" />{{
              lockedTarget ? draft.name || t('desktop.open') : t('desktop.open')
            }}
          </h2>
          <Certificates />
        </div>
        <div
          v-if="terminationText"
          class="termination-banner"
          :role="termination?.reason === 'localTakeover' ? 'status' : 'alert'"
        >
          <AlertTriangle :size="15" aria-hidden="true" class="shrink-0 mt-0.5" />
          <span>{{ terminationText }}</span>
        </div>
        <div
          v-if="!accountStatus?.ultimate"
          class="flex flex-wrap items-center justify-between gap-2 rounded-md border border-border p-3"
        >
          <p class="text-xs">{{ t('desktop.ultimate') }}</p>
          <Button as-child variant="outline" size="sm"
            ><RouterLink :to="{ name: 'Settings', query: { section: 'account' } }">{{
              t('account.title')
            }}</RouterLink></Button
          >
          <Button
            type="button"
            variant="ghost"
            size="sm"
            @click="refreshAccount(true).catch(() => (problem = 'account.unavailable'))"
            >{{ t('account.refresh') }}</Button
          >
        </div>
        <div class="flex flex-wrap items-center justify-between gap-2">
          <p v-if="!lockedTarget" class="text-xs text-muted-foreground">
            {{ t('sessions.quickConnectNote') }}
          </p>
          <SegmentedControl
            v-if="!lockedTarget"
            :inert="disabled"
            :model-value="draft.protocol"
            :aria-label="t('desktop.protocol')"
            :options="[
              { id: 'vnc', label: 'VNC' },
              { id: 'rdp', label: 'RDP' },
            ]"
            @update:model-value="setProtocol"
          />
        </div>
        <fieldset class="grid min-w-0 gap-3" :disabled="disabled">
          <div class="pair">
            <label
              >{{ t('desktop.name')
              }}<Input
                v-model="draft.name"
                maxlength="80"
                :disabled="lockedTarget"
                :placeholder="t('desktop.nameHint')"
            /></label>
            <label
              >{{ t('desktop.route') }}
              <select
                class="ui-field"
                :value="route"
                :disabled="lockedTarget"
                @change="setRoute(($event.target as HTMLSelectElement).value)"
              >
                <option value="">{{ t('desktop.direct') }}</option>
                <option v-if="missingSession" :value="route" disabled>
                  {{ t('desktop.offline') }}
                </option>
                <option v-for="(item, index) of available" :key="item.id" :value="item.id">
                  SSH · {{ item.connection.name }} ({{ index + 1 }})
                </option>
              </select>
            </label>
          </div>
          <div class="grid grid-cols-[minmax(0,1fr)_104px] gap-3">
            <label
              >{{ t('desktop.host')
              }}<Input
                v-if="!route"
                v-model="draft.host"
                name="address"
                required
                maxlength="255"
                pattern="[^\s]+"
                :disabled="lockedTarget"
                placeholder="desktop.example.com" /><Input v-else model-value="127.0.0.1" disabled
            /></label>
            <label
              >{{ t('desktop.port')
              }}<Input
                v-model="draft.port"
                name="port"
                type="number"
                min="1"
                max="65535"
                :disabled="lockedTarget"
                required
            /></label>
          </div>
          <div v-if="rdp" class="pair">
            <label
              >{{ t('desktop.username')
              }}<Input v-model="draft.username" required maxlength="128" placeholder="DOMAIN\user"
            /></label>
            <label
              >{{ t('desktop.resolution')
              }}<select
                v-model="draft.resolution"
                :disabled="draft.preferences.span"
                class="ui-field"
              >
                <option
                  v-for="size in ['1280x720', '1600x900', '1920x1080', '2560x1440']"
                  :key="size"
                  :value="size"
                >
                  {{ size.replace('x', ' × ') }}
                </option>
              </select></label
            >
          </div>
          <div v-if="!rdp" class="pair">
            <label
              >{{ t('desktop.authMethod') }}
              <select v-model="draft.preferences.rsa" class="ui-field">
                <option value="off">{{ t('desktop.standard') }}</option>
                <option value="encrypted">RSA-AES</option>
                <option v-if="route" value="loginOnly">{{ t('desktop.loginOnly') }}</option>
              </select>
            </label>
            <label v-if="rsa"
              >{{ t('desktop.vncUser')
              }}<Input
                v-model="draft.username"
                maxlength="128"
                :placeholder="t('desktop.nameHint')"
            /></label>
            <label v-else class="tls self-end h-8"
              >{{ t('desktop.encryption')
              }}<Switch
                v-model:checked="draft.tls"
                :aria-label="t('desktop.encryption')"
                :disabled="disabled"
            /></label>
          </div>
          <div class="pair">
            <label
              >{{ t('desktop.credential')
              }}<select v-model="draft.keychainId" class="ui-field">
                <option :value="null">{{ t('desktop.manual') }}</option>
                <option v-if="missingKey" :value="draft.keychainId" disabled>
                  {{ t('desktop.missing') }}
                </option>
                <option v-for="key in passwords" :key="key.id" :value="key.id">
                  {{ key.name }}
                </option>
              </select></label
            >
            <label
              >{{ t('desktop.password')
              }}<Input
                v-model="password"
                type="password"
                :disabled="!!draft.keychainId"
                autocomplete="new-password"
                :aria-invalid="problem.endsWith('_PASSWORD')"
                :placeholder="
                  draft.keychainId
                    ? t('desktop.vault')
                    : rdp || rsa
                      ? t('desktop.notStored')
                      : t('desktop.optional')
                "
                @input="problem = ''"
            /></label>
          </div>
          <label class="tls">
            <span class="inline-flex items-center gap-1.5">
              <Eye :size="14" aria-hidden="true" />
              {{ t('desktop.viewOnly') }}
            </span>
            <Switch
              v-model:checked="draft.preferences.viewOnly"
              :aria-label="t('desktop.viewOnly')"
              :disabled="disabled"
            />
          </label>
          <p v-if="rsa" class="text-xs text-muted-foreground">
            {{ t(draft.preferences.rsa === 'loginOnly' ? 'desktop.loginHint' : 'desktop.rsaHint') }}
          </p>
          <div v-else-if="!rdp" class="grid gap-1">
            <p class="text-xs text-muted-foreground" :class="{ warning: !route && !draft.tls }">
              {{
                t(draft.tls ? 'desktop.tlsHint' : route ? 'desktop.sshHint' : 'desktop.plainHint')
              }}
            </p>
          </div>
          <p v-else class="text-xs text-muted-foreground">{{ t('desktop.nlaHint') }}</p>
          <div v-if="rdp" class="grid min-w-0 gap-2 border-t border-border pt-2">
            <Button
              variant="ghost"
              size="sm"
              type="button"
              class="justify-between"
              :aria-expanded="expanded"
              @click="expanded = !expanded"
            >
              {{ t('desktop.resources')
              }}<ChevronDown
                :size="15"
                aria-hidden="true"
                class="motion-safe:transition-transform"
                :class="{ 'rotate-180': expanded }"
              />
            </Button>
            <div v-show="expanded" class="grid gap-3 min-w-0 px-1">
              <label class="tls"
                >{{ t('desktop.sound')
                }}<Switch
                  v-model:checked="draft.preferences.sound"
                  :disabled="disabled"
                  :aria-label="t('desktop.sound')"
              /></label>
              <label class="tls"
                >{{ t('desktop.span')
                }}<Switch
                  v-model:checked="draft.preferences.span"
                  :disabled="disabled"
                  :aria-label="t('desktop.span')"
              /></label>
              <p class="text-xs text-muted-foreground">{{ t('desktop.once') }}</p>
              <label class="tls"
                >{{ t('desktop.mic')
                }}<Switch
                  v-model:checked="microphone"
                  :disabled="disabled || !accountStatus?.ultimate || draft.preferences.viewOnly"
                  :aria-label="t('desktop.mic')"
              /></label>
              <div class="flex min-w-0 items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="outline"
                  :pending="picking"
                  :pending-label="t('desktop.choosing')"
                  :disabled="disabled || !accountStatus?.ultimate || draft.preferences.viewOnly"
                  @click="pick"
                  ><span class="inline-flex items-center gap-1.5"
                    ><FolderOpen aria-hidden="true" :size="14" />{{
                      t('desktop.shareFolder')
                    }}</span
                  ></Button
                >
                <span v-if="folder" class="truncate" :title="folder.name">{{ folder.name }}</span>
                <Button
                  v-if="folder"
                  type="button"
                  size="icon-sm"
                  variant="ghost"
                  :aria-label="t('desktop.clearFolder')"
                  @click="folder = null"
                  ><X :size="14"
                /></Button>
              </div>
              <p class="text-xs" :class="folder ? 'warning' : 'text-muted-foreground'">
                {{ t('desktop.folderHint', { path: sharedDrive }) }}
              </p>
            </div>
            <p v-if="!expanded && (folder || microphone)" class="warning text-xs">
              {{ [microphone ? t('desktop.mic') : '', folder?.name].filter(Boolean).join(' · ') }}
            </p>
          </div>
        </fieldset>
        <div
          v-if="trust"
          class="grid gap-2 rounded-md border border-border bg-muted p-3 text-xs"
          role="status"
        >
          <strong class="flex items-center gap-2"
            ><ShieldCheck :size="15" aria-hidden="true" />
            {{ t('desktop.verify', { name: endpoint }) }}</strong
          >
          <p>{{ t(rsa ? 'desktop.checkKey' : 'desktop.check') }}</p>
          <code class="break-all select-text">SHA-256 {{ trust }}</code>
        </div>
        <p
          v-if="feedback || missingSession || missingKey"
          class="text-destructive-text"
          role="alert"
        >
          {{ feedback || t(missingSession ? 'desktop.errors.VNC_SSH' : 'desktop.missing') }}
        </p>
      </div>
      <div class="flex flex-wrap items-center gap-2">
        <Button
          v-if="!lockedTarget"
          type="button"
          variant="outline"
          :disabled="disabled || missingSession || missingKey"
          :pending="saving"
          :pending-label="t('desktop.saving')"
          @click="saveToHosts"
          >{{ t('sessions.saveToHosts') }}</Button
        >
        <span v-if="saved" role="status" class="text-xs text-muted-foreground">{{
          t('desktop.saved')
        }}</span>
        <span class="flex-1" />
        <Button v-if="pending || trust" type="button" variant="outline" @click="emit('cancel')">{{
          t('dialogOps.cancel')
        }}</Button>
        <Button
          type="submit"
          :disabled="disabled || missingSession || missingKey || !accountStatus?.ultimate"
          :pending="pending"
          :pending-label="t('desktop.connecting')"
          >{{
            t(
              trust
                ? 'desktop.trust'
                : needsDeliberateReconnect
                  ? 'desktop.deliberateReconnect'
                  : 'desktop.connect',
            )
          }}</Button
        >
      </div>
    </form>
  </div>
</template>
<style scoped>
form {
  max-width: 490px;
  max-height: 100%;
  grid-template-rows: minmax(0, 1fr) auto;
}
.fields {
  display: grid;
  gap: 16px;
  overflow: auto;
  margin: -4px;
  padding: 4px;
  align-content: start;
  scroll-padding: 4px;
}
.pair {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}
label {
  display: grid;
  gap: 4px;
  min-width: 0;
}
.tls {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
select {
  width: 100%;
  min-width: 0;
  height: 32px;
  border-radius: calc(var(--radius) - 2px);
  border: 1px solid hsl(var(--input));
  background: hsl(var(--background));
  padding: 0 8px;
  text-overflow: ellipsis;
}
.warning {
  color: hsl(var(--status-warning));
}
.termination-banner {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 8px 10px;
  border-radius: 6px;
  border: 1px solid hsl(var(--status-warning) / 0.45);
  background: hsl(var(--status-warning) / 0.1);
  font-size: 12px;
}
</style>
