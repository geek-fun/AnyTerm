<template>
  <Dialog :open="open" @update:open="handleOpenChange">
    <DialogContent
      mobile="page"
      track-edits
      class="max-h-[calc(100dvh-2rem)] overflow-y-auto sm:max-w-xl"
      :show-close="!saving"
      :aria-describedby="undefined"
    >
      <DialogHeader>
        <DialogTitle>
          {{ $t(editing ? 'assistant.editProviderTitle' : 'assistant.addProviderTitle') }}
        </DialogTitle>
      </DialogHeader>

      <form id="provider-editor-form" class="grid min-w-0 gap-4" @submit.prevent="submit">
        <div v-if="!editing" class="grid gap-1.5">
          <Label for="provider-preset">{{ $t('assistant.provider') }}</Label>
          <Select :model-value="kind" :disabled="busy" @update:model-value="changePreset">
            <SelectTrigger id="provider-preset">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectGroup v-for="group in presetGroups" :key="group.label">
                <SelectLabel>{{ $t(group.label) }}</SelectLabel>
                <SelectItem
                  v-for="preset in group.items"
                  :key="preset.kind"
                  :value="preset.kind"
                  :text-value="preset.label"
                >
                  <span class="flex min-w-0 items-center gap-2">
                    <ProviderIcon :kind="preset.kind" />
                    <span class="truncate">{{ preset.label }}</span>
                  </span>
                </SelectItem>
              </SelectGroup>
            </SelectContent>
          </Select>
        </div>

        <div class="grid gap-1.5">
          <Label for="provider-name">{{ $t('assistant.displayName') }}</Label>
          <Input
            id="provider-name"
            v-model="name"
            required
            maxlength="120"
            :disabled="busy"
            :placeholder="activePreset.label"
          />
        </div>

        <div v-if="showApiKeyField" class="grid gap-1.5">
          <Label for="provider-api-key">{{ $t('assistant.apiKey') }}</Label>
          <div class="flex items-center gap-2">
            <Input
              id="provider-api-key"
              v-model="apiKey"
              :type="showApiKey ? 'text' : 'password'"
              class="min-w-0 flex-1"
              maxlength="1500"
              :disabled="busy"
              :required="activePreset.requiresApiKey && authStyle !== 'none' && !hasSavedKey"
              :placeholder="hasSavedKey ? '••••••••••••' : ''"
              autocomplete="off"
              spellcheck="false"
            />
            <Button
              type="button"
              variant="outline"
              size="icon"
              class="w-8 shrink-0"
              :disabled="busy"
              :aria-label="$t(showApiKey ? 'assistant.hideSecret' : 'assistant.showSecret')"
              @click="showApiKey = !showApiKey"
            >
              <EyeOff v-if="showApiKey" :size="15" aria-hidden="true" />
              <Eye v-else :size="15" aria-hidden="true" />
            </Button>
          </div>
          <small v-if="hasSavedKey" class="text-xs text-muted-foreground">
            {{ $t('assistant.keepKey') }}
          </small>
        </div>

        <div v-if="activePreset.showBaseUrlInBasic" class="grid gap-1.5">
          <Label for="provider-base-url">{{ $t('assistant.baseUrl') }}</Label>
          <Input
            id="provider-base-url"
            v-model="baseUrl"
            type="url"
            required
            maxlength="2000"
            :disabled="busy"
            :placeholder="activePreset.defaultBaseUrl || 'https://llm.corp.internal/v1'"
            spellcheck="false"
          />
        </div>

        <div class="grid gap-1.5">
          <Label for="provider-model">{{ $t('assistant.defaultModelOptional') }}</Label>
          <Input
            id="provider-model"
            v-model="selectedModel"
            maxlength="200"
            :disabled="busy"
            :placeholder="activePreset.defaultModel || $t('assistant.modelAutoSyncPlaceholder')"
            spellcheck="false"
          />
          <small class="text-xs text-muted-foreground">
            {{ $t('assistant.defaultModelHelp') }}
          </small>
        </div>

        <details
          :open="advancedOpen"
          class="rounded-md border border-border bg-surface/60"
          @toggle="onAdvancedToggle"
        >
          <summary
            class="ui-pressable flex cursor-pointer items-center justify-between px-3 py-2 text-sm font-medium"
          >
            <span>{{ $t('assistant.advancedEnterprise') }}</span>
            <ChevronDown
              :size="15"
              class="text-muted-foreground motion-safe:transition-transform"
              :class="{ 'rotate-180': advancedOpen }"
              aria-hidden="true"
            />
          </summary>

          <div class="grid gap-3.5 border-t border-border p-3">
            <div v-if="!activePreset.showBaseUrlInBasic" class="grid gap-1.5">
              <Label for="provider-adv-base-url">{{ $t('assistant.baseUrl') }}</Label>
              <Input
                id="provider-adv-base-url"
                v-model="baseUrl"
                type="url"
                maxlength="2000"
                :disabled="busy"
                :placeholder="activePreset.defaultBaseUrl"
                spellcheck="false"
              />
            </div>

            <div class="grid gap-1.5">
              <Label for="provider-models-url">{{ $t('assistant.modelsUrl') }}</Label>
              <Input
                id="provider-models-url"
                v-model="modelsUrl"
                type="url"
                maxlength="2000"
                :disabled="busy"
                :placeholder="$t('assistant.modelsUrlPlaceholder')"
                spellcheck="false"
              />
            </div>

            <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <div class="grid gap-1.5">
                <Label for="provider-api-style">{{ $t('assistant.wireProtocol') }}</Label>
                <select
                  id="provider-api-style"
                  v-model="apiStyle"
                  class="ui-field provider-select"
                  :disabled="busy"
                >
                  <option value="completions">{{ $t('assistant.protocolCompletions') }}</option>
                  <option value="responses">{{ $t('assistant.protocolResponses') }}</option>
                  <option value="anthropic-messages">
                    {{ $t('assistant.protocolAnthropic') }}
                  </option>
                </select>
              </div>
              <div class="grid gap-1.5">
                <Label for="provider-auth-style">{{ $t('assistant.authHeader') }}</Label>
                <select
                  id="provider-auth-style"
                  v-model="authStyle"
                  class="ui-field provider-select"
                  :disabled="busy"
                >
                  <option value="bearer">{{ $t('assistant.authBearer') }}</option>
                  <option value="api-key">{{ $t('assistant.authApiKey') }}</option>
                  <option value="none">{{ $t('assistant.authNone') }}</option>
                </select>
              </div>
            </div>

            <div class="grid gap-2 border-t border-border pt-3">
              <div class="flex items-center justify-between gap-2">
                <Label>{{ $t('assistant.customHeaders') }}</Label>
                <Button
                  v-if="!editingHeaders && savedHeaderNames.length"
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-6 px-2 text-xs"
                  :disabled="busy"
                  @click="beginEditHeaders"
                >
                  {{ $t('assistant.replaceHeaders') }}
                </Button>
                <Button
                  v-else
                  type="button"
                  size="sm"
                  variant="ghost"
                  class="h-6 px-2 text-xs"
                  :disabled="busy"
                  @click="addHeaderRow"
                >
                  <Plus :size="13" aria-hidden="true" />
                  {{ $t('assistant.addHeader') }}
                </Button>
              </div>
              <p
                v-if="!editingHeaders && savedHeaderNames.length"
                class="text-xs text-muted-foreground"
              >
                {{
                  $t('assistant.savedHeadersHint', {
                    names: savedHeaderNames.join(', '),
                  })
                }}
              </p>
              <div v-else-if="headerRows.length" class="grid gap-2">
                <div
                  v-for="(row, index) in headerRows"
                  :key="index"
                  class="grid grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto] gap-2"
                >
                  <Input
                    v-model="row.key"
                    :placeholder="$t('assistant.headerNamePlaceholder')"
                    :aria-label="$t('assistant.headerNamePlaceholder')"
                    :disabled="busy"
                    spellcheck="false"
                  />
                  <Input
                    v-model="row.value"
                    type="password"
                    :placeholder="$t('assistant.headerValuePlaceholder')"
                    :aria-label="$t('assistant.headerValuePlaceholder')"
                    :disabled="busy"
                    autocomplete="off"
                    spellcheck="false"
                  />
                  <Button
                    type="button"
                    size="icon"
                    variant="ghost"
                    class="w-8 shrink-0"
                    :disabled="busy"
                    :aria-label="$t('assistant.removeHeader')"
                    @click="removeHeaderRow(index)"
                  >
                    <X :size="14" aria-hidden="true" />
                  </Button>
                </div>
              </div>
              <p v-else class="text-xs text-muted-foreground">
                {{ $t('assistant.customHeadersVaultNote') }}
              </p>
            </div>

            <div class="grid gap-2 border-t border-border pt-3">
              <Label>{{ $t('assistant.networkProxy') }}</Label>
              <SegmentedControl
                v-model="proxyMode"
                :options="proxyOptions"
                :aria-label="$t('assistant.networkProxy')"
              />
              <template v-if="proxyMode === 'manual'">
                <div class="grid gap-1.5">
                  <Label for="provider-proxy-url">{{ $t('assistant.proxyUrl') }}</Label>
                  <Input
                    id="provider-proxy-url"
                    v-model="proxyUrl"
                    required
                    maxlength="2000"
                    :disabled="busy"
                    placeholder="http://proxy.corp:8080 or socks5h://127.0.0.1:1080"
                    spellcheck="false"
                  />
                </div>
                <div class="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <div class="grid gap-1.5">
                    <Label for="provider-proxy-user">{{ $t('assistant.proxyUsername') }}</Label>
                    <Input
                      id="provider-proxy-user"
                      v-model="proxyUsername"
                      maxlength="200"
                      :disabled="busy"
                      spellcheck="false"
                    />
                  </div>
                  <div class="grid gap-1.5">
                    <Label for="provider-proxy-pass">{{ $t('assistant.proxyPassword') }}</Label>
                    <Input
                      id="provider-proxy-pass"
                      v-model="proxyPassword"
                      type="password"
                      maxlength="500"
                      :disabled="busy"
                      :placeholder="hasSavedProxyPassword ? '••••••••' : ''"
                      autocomplete="off"
                    />
                    <label
                      v-if="hasSavedProxyPassword"
                      class="flex items-center gap-1.5 text-xs text-muted-foreground"
                    >
                      <input v-model="clearProxyPassword" type="checkbox" :disabled="busy" />
                      {{ $t('assistant.clearProxyPassword') }}
                    </label>
                  </div>
                </div>
              </template>
            </div>

            <div class="grid gap-1.5 border-t border-border pt-3">
              <label class="flex items-start gap-2 text-sm">
                <input v-model="skipTlsVerify" type="checkbox" class="mt-0.5" :disabled="busy" />
                <span class="grid gap-0.5">
                  <span class="font-medium">{{ $t('assistant.skipTlsVerify') }}</span>
                  <span class="text-xs text-muted-foreground">
                    {{ $t('assistant.skipTlsWarning') }}
                  </span>
                </span>
              </label>
            </div>

            <div class="grid grid-cols-1 gap-3 border-t border-border pt-3 sm:grid-cols-2">
              <div class="grid gap-1.5">
                <Label for="provider-context-window">{{ $t('assistant.contextWindow') }}</Label>
                <Input
                  id="provider-context-window"
                  v-model="contextWindowOverride"
                  type="number"
                  min="1024"
                  max="10000000"
                  :disabled="busy"
                  :placeholder="$t('assistant.autoPlaceholder')"
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="provider-max-output">{{ $t('assistant.maxOutputTokens') }}</Label>
                <Input
                  id="provider-max-output"
                  v-model="maxOutputTokens"
                  type="number"
                  min="64"
                  max="1000000"
                  :disabled="busy"
                  :placeholder="$t('assistant.autoPlaceholder')"
                />
              </div>
            </div>
          </div>
        </details>

        <div
          v-if="testResult"
          role="status"
          class="rounded-md border border-border bg-surface px-3 py-2 text-xs"
        >
          <p v-if="testResult.valid" class="font-medium text-[hsl(var(--status-success))]">
            {{
              testResult.modelCount != null
                ? $t('assistant.testSuccessWithModels', {
                    ms: testResult.latencyMs,
                    count: testResult.modelCount,
                  })
                : $t('assistant.testSuccess', { ms: testResult.latencyMs })
            }}
          </p>
          <p v-else class="font-medium text-destructive-text">
            {{ $t(errorCategoryKey(testResult.errorCategory)) }}
            <span v-if="testResult.error" class="font-normal text-muted-foreground">
              — {{ testResult.error }}
            </span>
          </p>
        </div>

        <p v-if="error" role="alert" class="page-notice text-sm">
          <span>{{ $t(error) }}</span>
          <RouterLink
            v-if="error === 'vault.lockedHelp'"
            :to="{ name: 'Settings', query: { section: 'vault' } }"
            class="underline underline-offset-2"
            @click="handleOpenChange(false)"
          >
            {{ $t('vault.unlock') }}
          </RouterLink>
        </p>

        <DialogFooter class="flex flex-wrap items-center justify-between gap-2 pt-1">
          <Button
            type="button"
            variant="ghost"
            :disabled="busy"
            :pending="testing"
            :pending-label="$t('assistant.testing')"
            @click="runTest"
          >
            {{ $t('assistant.testConnection') }}
          </Button>
          <div class="flex items-center gap-2">
            <Button
              type="button"
              variant="outline"
              data-page-cancel
              :disabled="saving"
              @click="handleOpenChange(false)"
            >
              {{ $t('dialogOps.cancel') }}
            </Button>
            <DialogPageAction
              ><Button
                type="submit"
                form="provider-editor-form"
                :disabled="busy"
                :pending="saving"
                :pending-label="$t('assistant.saving')"
              >
                {{ $t('common.save') }}
              </Button></DialogPageAction
            >
          </div>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { ChevronDown, Eye, EyeOff, Plus, X } from 'lucide-vue-next';
import { computed, ref } from 'vue';
import { ProviderIcon } from '@/components/assistant';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogPageAction,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { SegmentedControl } from '@/components/ui/segmented-control';
import {
  Select,
  SelectContent,
  SelectGroup,
  SelectItem,
  SelectLabel,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import {
  assistantErrorKey,
  errorCategoryKey,
  getPreset,
  providerPresets,
  saveAssistantProviderProfile,
  syncAssistantProviderModels,
  testAssistantProvider,
  type ApiCompatibility,
  type ApiStyle,
  type AssistantProviderProfile,
  type AuthStyle,
  type ConnectionTestResult,
  type ProxyMode,
  type SaveAssistantProviderInput,
} from '@/common/assistant';
import { useLang } from '@/lang';

const emit = defineEmits<{
  saved: [profile: AssistantProviderProfile];
}>();

const { t } = useLang();
const open = ref(false);
const editingId = ref<string | null>(null);
const editing = computed(() => editingId.value !== null);

const kind = ref('openai');
const name = ref('OpenAI');
const apiCompatibility = ref<ApiCompatibility>('openai-compatible');
const apiStyle = ref<ApiStyle>('completions');
const authStyle = ref<AuthStyle>('bearer');
const baseUrl = ref('https://api.openai.com/v1');
const modelsUrl = ref('');
const selectedModel = ref('');
const apiKey = ref('');
const showApiKey = ref(false);
const hasSavedKey = ref(false);
const proxyMode = ref<ProxyMode>('system');
const proxyUrl = ref('');
const proxyUsername = ref('');
const proxyPassword = ref('');
const hasSavedProxyPassword = ref(false);
const clearProxyPassword = ref(false);
const skipTlsVerify = ref(false);
const contextWindowOverride = ref<string | number>('');
const maxOutputTokens = ref<string | number>('');
const savedHeaderNames = ref<string[]>([]);
const editingHeaders = ref(false);
const headerRows = ref<{ key: string; value: string }[]>([]);
const advancedOpen = ref(false);

const saving = ref(false);
const testing = ref(false);
const busy = computed(() => saving.value || testing.value);
const error = ref('');
const testResult = ref<ConnectionTestResult | null>(null);

const presetGroups = [
  { label: 'assistant.presetCloud', items: providerPresets.filter(p => p.group === 'cloud') },
  { label: 'assistant.presetLocal', items: providerPresets.filter(p => p.group === 'local') },
  { label: 'assistant.presetCustom', items: providerPresets.filter(p => p.group === 'custom') },
] as const;
const activePreset = computed(() => getPreset(kind.value));
const showApiKeyField = computed(() => authStyle.value !== 'none');
watch(showApiKeyField, show => {
  if (!show) {
    apiKey.value = '';
    showApiKey.value = false;
  }
});

const proxyOptions = computed(() => [
  { id: 'none', label: t('assistant.proxyNone') },
  { id: 'system', label: t('assistant.proxySystem') },
  { id: 'manual', label: t('assistant.proxyManual') },
]);

const applyPreset = (nextKind: string) => {
  // A preset starts a new draft. Never transfer credentials or network overrides.
  hasSavedKey.value = false;
  hasSavedProxyPassword.value = false;
  clearProxyPassword.value = false;
  apiKey.value = '';
  showApiKey.value = false;
  proxyMode.value = 'system';
  proxyUrl.value = '';
  proxyUsername.value = '';
  proxyPassword.value = '';
  skipTlsVerify.value = false;
  contextWindowOverride.value = '';
  maxOutputTokens.value = '';
  savedHeaderNames.value = [];
  editingHeaders.value = false;
  headerRows.value = [];
  const preset = getPreset(nextKind);
  kind.value = preset.kind;
  name.value = preset.label;
  apiCompatibility.value = preset.apiCompatibility;
  apiStyle.value = preset.apiStyle;
  authStyle.value = preset.authStyle;
  baseUrl.value = preset.defaultBaseUrl;
  selectedModel.value = preset.defaultModel;
  modelsUrl.value = '';
  error.value = '';
  testResult.value = null;
  advancedOpen.value = preset.group === 'custom' || preset.kind === 'azure-openai';
};

const changePreset = (value: unknown) => {
  if (typeof value === 'string' && value !== kind.value) applyPreset(value);
};

const openCreate = () => {
  editingId.value = null;
  applyPreset('openai');
  open.value = true;
};

const openEdit = (profile: AssistantProviderProfile) => {
  const preset = getPreset(profile.kind);
  editingId.value = profile.id;
  kind.value = profile.kind;
  name.value = profile.name;
  apiCompatibility.value = profile.apiCompatibility;
  apiStyle.value = profile.apiStyle;
  authStyle.value = profile.authStyle;
  baseUrl.value = profile.baseUrl;
  modelsUrl.value = profile.modelsUrl ?? '';
  selectedModel.value = profile.selectedModel;
  apiKey.value = '';
  showApiKey.value = false;
  hasSavedKey.value = profile.hasKey;
  proxyMode.value = profile.proxyMode;
  proxyUrl.value = profile.proxyUrl ?? '';
  proxyUsername.value = profile.proxyUsername ?? '';
  proxyPassword.value = '';
  hasSavedProxyPassword.value = profile.hasProxyPassword;
  clearProxyPassword.value = false;
  skipTlsVerify.value = profile.skipTlsVerify;
  contextWindowOverride.value = profile.contextWindowOverride ?? '';
  maxOutputTokens.value = profile.maxOutputTokens ?? '';
  savedHeaderNames.value = [...profile.headerNames];
  editingHeaders.value = false;
  headerRows.value = [];
  error.value = '';
  testResult.value = null;

  const hasEnterpriseFields =
    Boolean(profile.modelsUrl) ||
    profile.apiStyle !== preset.apiStyle ||
    profile.authStyle !== preset.authStyle ||
    profile.proxyMode !== 'system' ||
    profile.skipTlsVerify ||
    profile.headerNames.length > 0 ||
    profile.contextWindowOverride != null ||
    profile.maxOutputTokens != null ||
    (!preset.showBaseUrlInBasic && profile.baseUrl !== preset.defaultBaseUrl);
  advancedOpen.value =
    preset.group === 'custom' || preset.kind === 'azure-openai' || hasEnterpriseFields;
  open.value = true;
};

const handleOpenChange = (next: boolean) => {
  if (!next && saving.value) return;
  open.value = next;
};

const onAdvancedToggle = (event: Event) => {
  advancedOpen.value = (event.target as HTMLDetailsElement).open;
};

const beginEditHeaders = () => {
  editingHeaders.value = true;
  headerRows.value = savedHeaderNames.value.map(key => ({ key, value: '' }));
};

const addHeaderRow = () => {
  editingHeaders.value = true;
  headerRows.value = [...headerRows.value, { key: '', value: '' }];
};

const removeHeaderRow = (index: number) => {
  headerRows.value = headerRows.value.filter((_, idx) => idx !== index);
};

const parseOptionalInt = (raw: string | number): number | null => {
  if (raw === '' || raw === null || raw === undefined) return null;
  const num = Number(raw);
  return Number.isFinite(num) && num > 0 ? Math.floor(num) : null;
};

const buildPayload = (): SaveAssistantProviderInput => {
  const customHeaders = editingHeaders.value
    ? Object.fromEntries(
        headerRows.value
          .map(row => [row.key.trim(), row.value] as const)
          .filter(([k]) => Boolean(k)),
      )
    : null;

  return {
    id: editingId.value,
    name: name.value.trim() || activePreset.value.label,
    kind: kind.value,
    apiCompatibility:
      apiStyle.value === 'anthropic-messages'
        ? 'anthropic'
        : kind.value === 'ollama'
          ? 'local'
          : 'openai-compatible',
    apiStyle: apiStyle.value,
    authStyle: authStyle.value,
    baseUrl: baseUrl.value.trim() || activePreset.value.defaultBaseUrl,
    modelsUrl: modelsUrl.value.trim() || null,
    proxyMode: proxyMode.value,
    proxyUrl: proxyMode.value === 'manual' ? proxyUrl.value.trim() || null : null,
    proxyUsername: proxyMode.value === 'manual' ? proxyUsername.value.trim() || null : null,
    proxyPassword: proxyMode.value === 'manual' && proxyPassword.value ? proxyPassword.value : null,
    clearProxyPassword: clearProxyPassword.value,
    skipTlsVerify: skipTlsVerify.value,
    contextWindowOverride: parseOptionalInt(contextWindowOverride.value),
    maxOutputTokens: parseOptionalInt(maxOutputTokens.value),
    selectedModel: selectedModel.value.trim() || null,
    apiKey: showApiKeyField.value ? apiKey.value.trim() || null : null,
    clearApiKey: !showApiKeyField.value && hasSavedKey.value,
    customHeaders,
  };
};

let testRevision = 0;
watch(
  [open, buildPayload],
  () => {
    ++testRevision;
    testResult.value = null;
    testing.value = false;
  },
  { flush: 'sync' },
);

const runTest = async () => {
  if (busy.value) return;
  error.value = '';
  testResult.value = null;
  const revision = ++testRevision;
  testing.value = true;
  try {
    const result = await testAssistantProvider(buildPayload());
    if (revision === testRevision) testResult.value = result;
  } catch (failure) {
    if (revision === testRevision) error.value = assistantErrorKey(failure);
  } finally {
    if (revision === testRevision) testing.value = false;
  }
};

const submit = async () => {
  if (busy.value) return;
  error.value = '';
  saving.value = true;
  const isNew = !editing.value;
  const hadExplicitModel = Boolean(selectedModel.value.trim());
  try {
    const saved = await saveAssistantProviderProfile(buildPayload());
    emit('saved', saved);
    open.value = false;
    if (isNew && !hadExplicitModel) {
      void syncAssistantProviderModels(saved.id).catch(() => {});
    }
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    saving.value = false;
  }
};

defineExpose({ openCreate, openEdit });
</script>

<style scoped>
.provider-select {
  height: 32px;
  width: 100%;
  border-radius: 6px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--background));
  padding-inline: 9px;
  font-size: 13px;
}
</style>
