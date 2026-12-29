<template>
  <Dialog :open="showModal" @update:open="value => (value ? (showModal = true) : closeModal())">
    <DialogContent
      mobile="page"
      track-edits
      class="grid-rows-[auto_minmax(0,1fr)]"
      :show-close="!saveLoading"
      :aria-describedby="undefined"
      @close-auto-focus="$emit('close-auto-focus', $event)"
    >
      <DialogHeader>
        <DialogTitle>
          <KeyRound :size="18" aria-hidden="true" />
          {{ modalTitle }}
        </DialogTitle>
      </DialogHeader>
      <form
        id="keychain-editor-form"
        ref="form"
        class="flex min-h-0 min-w-0 flex-col gap-4"
        :class="{ 'touch-form': touchTerminal }"
        @input="clearValidation"
        @submit.prevent="submitSaveSecret"
      >
        <div class="grid min-h-0 grid-cols-1 gap-4 overflow-y-auto overscroll-contain">
          <div class="grid gap-1.5">
            <Label for="secret-name">{{ $t('secret.name') }}</Label>
            <Input
              id="secret-name"
              v-model="formData.name"
              :placeholder="
                suggestedName || (loginContext ? $t('home.defaultCredentialName') : undefined)
              "
              :disabled="saveLoading"
              :aria-invalid="invalidField === 'name' || undefined"
              :aria-describedby="invalidField === 'name' ? 'secret-error' : undefined"
            />
          </div>
          <div v-if="!loginContext" class="grid gap-1.5">
            <Label for="secret-type">{{ $t('secret.type') }}</Label>
            <Select v-model="formData.type" :disabled="saveLoading" @update:open="focusTypeTrigger">
              <SelectTrigger id="secret-type" class="text-left">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem v-for="(label, type) in keychainTypeLabels" :key="type" :value="type">
                  {{ $t(label) }}
                </SelectItem>
              </SelectContent>
            </Select>
          </div>
          <div :key="formData.type" class="grid min-w-0 grid-cols-1 gap-4">
            <template v-if="formData.type === SecretType.SSH_KEY">
              <div class="grid gap-1.5">
                <Label for="secret-key-username">{{ $t('sshAuth.optionalUsername') }}</Label>
                <Input
                  id="secret-key-username"
                  v-model="formData.username"
                  :disabled="saveLoading"
                />
              </div>
              <label v-if="touchTerminal" class="flex gap-2 items-center min-h-10">
                <input
                  v-model="importFile"
                  class="ui-field"
                  type="checkbox"
                  :disabled="saveLoading"
                />
                {{ $t('sshAuth.importFile') }}
              </label>
              <div v-if="!importFile" class="grid gap-1.5">
                <Label for="secret-pri-key">{{ $t('secret.priKey') }}</Label>
                <textarea
                  id="secret-pri-key"
                  name="privateKey"
                  autocomplete="off"
                  spellcheck="false"
                  :disabled="saveLoading"
                  :aria-invalid="invalidField === 'priKey' || undefined"
                  :aria-describedby="invalidField === 'priKey' ? 'secret-error' : undefined"
                  class="ui-field flex min-h-20 w-full resize-y rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground"
                  :placeholder="keepMaterial ? $t('vault.keepPrivateKey') : undefined"
                />
              </div>
              <div v-if="!importFile" class="grid gap-1.5">
                <Label for="secret-pub-key">{{ $t('secret.pubKey') }}</Label>
                <textarea
                  id="secret-pub-key"
                  name="publicKey"
                  autocomplete="off"
                  spellcheck="false"
                  :disabled="saveLoading"
                  class="ui-field flex min-h-20 w-full resize-y rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground"
                />
              </div>
              <div class="grid gap-1.5">
                <Label for="secret-key-passphrase">{{ $t('sshAuth.optionalPassphrase') }}</Label>
                <input
                  id="secret-key-passphrase"
                  name="keyPassphrase"
                  type="password"
                  autocomplete="new-password"
                  class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
                  :disabled="saveLoading || clearPassphrase"
                  :placeholder="hasPassphrase ? $t('sshAuth.keepPassphrase') : undefined"
                />
                <label v-if="hasPassphrase" class="flex items-center gap-2 text-sm">
                  <input
                    v-model="clearPassphrase"
                    class="ui-field"
                    type="checkbox"
                    :disabled="saveLoading"
                  />
                  {{ $t('sshAuth.removePassphrase') }}
                </label>
              </div>
            </template>
            <template v-else-if="formData.type === SecretType.PASSWORD">
              <div class="grid gap-1.5">
                <Label for="secret-username">{{ $t('secret.username') }}</Label>
                <Input
                  id="secret-username"
                  v-model="formData.username"
                  :disabled="saveLoading"
                  :aria-invalid="invalidField === 'username' || undefined"
                  :aria-describedby="invalidField === 'username' ? 'secret-error' : undefined"
                />
              </div>
              <SavedPasswordField
                v-if="keepMaterial && original"
                :key="original.secretRef.id"
                ref="savedPassword"
                :saved="original"
                :active="showModal"
                :disabled="saveLoading"
              />
              <div v-else class="grid gap-1.5">
                <Label for="secret-password">{{ $t('secret.password') }}</Label>
                <input
                  id="secret-password"
                  name="password"
                  autocomplete="new-password"
                  class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
                  :disabled="saveLoading"
                  :aria-invalid="invalidField === 'password' || undefined"
                  :aria-describedby="invalidField === 'password' ? 'secret-error' : undefined"
                  type="password"
                />
              </div>
            </template>
            <template v-else-if="formData.type === SecretType.KEY_PASSPHRASE">
              <div class="grid gap-1.5">
                <Label for="secret-passphrase">{{ $t('sshAuth.passphrase') }}</Label>
                <input
                  id="secret-passphrase"
                  name="passphrase"
                  type="password"
                  autocomplete="new-password"
                  class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
                  :disabled="saveLoading"
                  :aria-invalid="invalidField === 'passphrase' || undefined"
                  :aria-describedby="invalidField === 'passphrase' ? 'secret-error' : undefined"
                  :placeholder="keepMaterial ? $t('sshAuth.keepPassphrase') : undefined"
                />
              </div>
            </template>
            <label
              v-if="formData.type === SecretType.PASSWORD"
              class="flex items-center gap-2 text-sm"
            >
              <input v-model="saveOtp" class="ui-field" type="checkbox" :disabled="saveLoading" />
              {{ $t('sshAuth.saveOtp') }}
            </label>
            <fieldset
              v-if="showOtp"
              class="m-0 grid min-w-0 gap-4 border-0 p-0"
              :disabled="saveLoading"
            >
              <div class="grid gap-1.5">
                <Label for="secret-otp-kind">{{ $t('sshAuth.otpType') }}</Label>
                <Select v-model="otpKind" :disabled="saveLoading">
                  <SelectTrigger id="secret-otp-kind" class="text-left">
                    <SelectValue />
                  </SelectTrigger>
                  <SelectContent>
                    <SelectItem value="totp">{{ $t('sshAuth.totp') }}</SelectItem>
                    <SelectItem value="hotp">{{ $t('sshAuth.hotp') }}</SelectItem>
                  </SelectContent>
                </Select>
              </div>
              <div class="grid gap-1.5">
                <Label for="secret-otp-seed">{{ $t('sshAuth.otpSeed') }}</Label>
                <input
                  id="secret-otp-seed"
                  name="otpSeed"
                  autocomplete="off"
                  spellcheck="false"
                  type="password"
                  class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
                  :aria-invalid="invalidField === 'otpSeed' || undefined"
                  :aria-describedby="invalidField === 'otpSeed' ? 'secret-error' : undefined"
                  :placeholder="keepOtp ? $t('sshAuth.keepOtp') : undefined"
                  @input="
                    event => (replacingOtp = !!(event.target as HTMLInputElement).value.trim())
                  "
                />
              </div>
              <div v-if="otpKind === 'hotp' && (!keepOtp || replacingOtp)" class="grid gap-1.5">
                <Label for="secret-otp-counter">{{ $t('sshAuth.otpCounter') }}</Label>
                <Input
                  id="secret-otp-counter"
                  v-model="otpCounter"
                  type="number"
                  min="0"
                  :max="Number.MAX_SAFE_INTEGER"
                  required
                />
              </div>
            </fieldset>
          </div>
        </div>
        <p
          v-if="invalidField || error"
          id="secret-error"
          class="text-sm text-destructive-text"
          role="alert"
        >
          {{ error || (invalidField && $t(requiredFields[invalidField].message)) }}
        </p>
        <p class="sr-only" role="status">{{ saveLoading ? $t('common.saving') : '' }}</p>
        <DialogFooter class="shrink-0">
          <Button
            type="button"
            variant="outline"
            data-page-cancel
            :disabled="saveLoading"
            @click="closeModal"
          >
            {{ $t('dialogOps.cancel') }}
          </Button>
          <DialogPageAction
            ><Button
              type="submit"
              form="keychain-editor-form"
              :disabled="saveLoading || savedPassword?.verifying"
              :pending="saveLoading"
              :pending-label="$t('common.saving')"
            >
              {{ $t('common.save') }}
            </Button></DialogPageAction
          >
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { KeyRound } from 'lucide-vue-next';
import SavedPasswordField from './saved-password-field.vue';
import {
  Dialog,
  DialogContent,
  DialogPageAction,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { keychainTypeLabels, SecretType, useSecretStore } from '@/store';
import type { KeychainInput, OtpKind, Secret } from '@/store';
import { useConnectionStore } from '@/store';
import { touchTerminal } from '@/composables/usePlatform';
import { saveKeychain } from '@/dataSource/secretDataSource';
import { vaultErrorKey } from '@/common/vault';
import { useLang } from '@/lang';
import { useVaultStore } from '@/store/vaultStore';

const emit = defineEmits<{ 'close-auto-focus': [event: Event]; saved: [id: string] }>();

const secretStore = useSecretStore();
const vault = useVaultStore();
const { t } = useLang();

const showModal = ref(false);
const modalTitle = ref('');
const importFile = ref(false);
const saveLoading = ref(false);
const requiredFields = {
  name: { id: 'secret-name', message: 'secret.formValidation.nameRequired' },
  username: { id: 'secret-username', message: 'secret.formValidation.usernameRequired' },
  password: { id: 'secret-password', message: 'secret.formValidation.passwordRequired' },
  priKey: { id: 'secret-pri-key', message: 'secret.formValidation.priKeyRequired' },
  passphrase: { id: 'secret-passphrase', message: 'sshAuth.passphraseRequired' },
  otpSeed: { id: 'secret-otp-seed', message: 'sshAuth.otpSeedRequired' },
} as const;
type CredentialField = keyof typeof requiredFields;
const invalidField = ref<CredentialField>();
const error = ref('');

const defaultFormData = (): Omit<KeychainInput, 'material'> => ({
  name: '',
  type: SecretType.PASSWORD,
  username: '',
});
const form = ref<HTMLFormElement>();
const original = shallowRef<Secret>();
const savedPassword = ref<InstanceType<typeof SavedPasswordField>>();
const formData = ref(defaultFormData());
const originalOtp = ref<OtpKind>();
const otpKind = ref<OtpKind>('totp');
const otpCounter = ref<number | string>(0);
const saveOtp = ref(false);
const replacingOtp = ref(false);
const storedPassphrase = ref(false);
const clearPassphrase = ref(false);
const showOtp = computed(
  () =>
    formData.value.type === SecretType.OTP_SEED ||
    (formData.value.type === SecretType.PASSWORD && saveOtp.value),
);
const keepMaterial = computed(() => original.value?.type === formData.value.type);
const keepOtp = computed(() => keepMaterial.value && originalOtp.value === otpKind.value);
const hasPassphrase = computed(() => keepMaterial.value && storedPassphrase.value);

const focusTypeTrigger = (open: boolean) => {
  // The previously focused field can disappear when the user changes credential type.
  if (open) document.getElementById('secret-type')?.focus({ preventScroll: true });
};

const clearValidation = (event: Event) => {
  error.value = '';
  const field = invalidField.value;
  const input = event.target as HTMLInputElement;
  if (
    field &&
    input.id === requiredFields[field].id &&
    (field === 'password' || field === 'passphrase' ? input.value : input.value.trim())
  ) {
    invalidField.value = undefined;
  }
};

watch(
  () => formData.value.type,
  () => {
    invalidField.value = undefined;
    error.value = '';
    replacingOtp.value = false;
  },
);

type LoginContext = { username: string; host: string };
const connections = useConnectionStore();
const loginContext = ref<LoginContext>();
const suggestedName = computed(() => {
  if (!loginContext.value || !formData.value.username.trim()) return '';
  const host = loginContext.value.host.trim();
  return formData.value.username.trim() + (host ? '@' + host : '');
});
const open = (secret?: Secret, type = SecretType.PASSWORD, login?: LoginContext) => {
  loginContext.value = login;
  importFile.value = false;
  invalidField.value = undefined;
  error.value = '';
  original.value = secret;
  originalOtp.value = secret?.otpKind ?? undefined;
  otpKind.value = originalOtp.value ?? 'totp';
  saveOtp.value = !!originalOtp.value;
  replacingOtp.value = false;
  otpCounter.value = 0;
  storedPassphrase.value = !!secret?.hasPassphrase;
  clearPassphrase.value = false;
  formData.value = secret
    ? { id: secret.id, name: secret.name, type: secret.type, username: secret.username }
    : { ...defaultFormData(), type, username: login?.username.trim() ?? '' };
  modalTitle.value = secret ? t('home.editKeychain') : t('home.addKeychain');
  showModal.value = true;
};

const closeModal = () => {
  if (saveLoading.value) return;
  savedPassword.value?.hide();
  showModal.value = false;
  form.value?.reset();
  formData.value = defaultFormData();
};

watch(
  () => vault.status?.locked,
  locked => {
    if (!locked || !showModal.value) return;
    form.value?.reset();
    closeModal();
  },
);

const submitSaveSecret = async () => {
  if (saveLoading.value || !form.value || savedPassword.value?.verifying) return;
  savedPassword.value?.hide();
  error.value = '';
  const fields = new FormData(form.value);
  const keychain: KeychainInput = {
    ...formData.value,
    name: formData.value.name.trim() || suggestedName.value,
  };
  const password = String(fields.get('password') ?? '');
  const privateKey = String(fields.get('privateKey') ?? '');
  const publicKey = String(fields.get('publicKey') ?? '');
  const passphrase = String(fields.get('passphrase') ?? '');
  const keyPassphrase = String(fields.get('keyPassphrase') ?? '');
  const otpSeed = String(fields.get('otpSeed') ?? '').trim();
  const isPassword = keychain.type === SecretType.PASSWORD;
  const isKey = keychain.type === SecretType.SSH_KEY;
  const missing = !keychain.name
    ? 'name'
    : isPassword && !keychain.username.trim()
      ? 'username'
      : isPassword && !keepMaterial.value && !password
        ? 'password'
        : isKey &&
            !importFile.value &&
            (!keepMaterial.value || publicKey.trim()) &&
            !privateKey.trim()
          ? 'priKey'
          : keychain.type === SecretType.KEY_PASSPHRASE && !keepMaterial.value && !passphrase
            ? 'passphrase'
            : showOtp.value && !keepOtp.value && !otpSeed
              ? 'otpSeed'
              : undefined;
  invalidField.value = missing;
  if (missing) {
    await nextTick();
    document.getElementById(requiredFields[missing].id)?.focus();
    return;
  }

  if (isPassword && password) {
    keychain.material = { kind: SecretType.PASSWORD, password };
  } else if (isKey && privateKey.trim()) {
    keychain.material = { kind: SecretType.SSH_KEY, privateKey, publicKey: publicKey || undefined };
  } else if (keychain.type === SecretType.KEY_PASSPHRASE && passphrase) {
    keychain.material = { kind: SecretType.KEY_PASSPHRASE, passphrase };
  }
  if (isKey && importFile.value) keychain.importFile = true;
  if (isKey && keyPassphrase) keychain.passphrase = keyPassphrase;
  if (isKey && clearPassphrase.value) keychain.clearPassphrase = true;
  if (showOtp.value && otpSeed) {
    keychain.otp = { kind: otpKind.value, seed: otpSeed };
    if (otpKind.value === 'hotp') keychain.otp.counter = Number(otpCounter.value);
  } else if (isPassword && keepMaterial.value && originalOtp.value && !saveOtp.value) {
    keychain.clearOtp = true;
  }
  if (!isPassword && !isKey) keychain.username = '';
  saveLoading.value = true;
  try {
    const saved = await saveKeychain(keychain);
    const previous = secretStore.secrets.find(entry => entry.id === saved.id);
    secretStore.upsertSecret(saved);
    if (previous && previous.username !== saved.username) {
      await connections.fetchConnections().catch(() => {});
    }
    emit('saved', saved.id);
    form.value.reset();
    showModal.value = false;
    formData.value = defaultFormData();
  } catch (failure) {
    if (String(failure) === 'SSH_AUTH_CANCELLED') return;
    if (String(failure) === 'SSH_OTP_INVALID') {
      invalidField.value = 'otpSeed';
      error.value = t('sshAuth.otpInvalid');
    } else {
      error.value = t(vaultErrorKey(failure, 'home.saveFailed'));
    }
  } finally {
    saveLoading.value = false;
    if (invalidField.value === 'otpSeed') {
      await nextTick();
      document.getElementById(requiredFields.otpSeed.id)?.focus();
    }
  }
};

defineExpose({ open });
</script>

<style scoped>
.touch-form :deep(#secret-password + button) {
  min-width: 44px;
  min-height: 44px;
}
.touch-form :deep(button),
.touch-form :deep(input:not([type='checkbox'])),
.touch-form label:has(input[type='checkbox']) {
  min-height: 42px;
}
</style>
