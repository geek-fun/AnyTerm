<template>
  <Dialog :open="showModal" @update:open="value => (value ? (showModal = true) : closeModal())">
    <DialogContent :show-close="!saveLoading" @close-auto-focus="$emit('close-auto-focus', $event)">
      <DialogHeader>
        <DialogTitle>
          <KeyRound :size="18" aria-hidden="true" />
          {{ modalTitle }}
        </DialogTitle>
        <DialogDescription>{{ $t('home.keychainDescription') }}</DialogDescription>
      </DialogHeader>
      <form
        ref="form"
        class="grid gap-4"
        @input="clearValidation"
        @submit.prevent="submitSaveSecret"
      >
        <div class="grid gap-4">
          <div class="grid gap-1.5">
            <Label for="secret-name">{{ $t('secret.name') }}</Label>
            <Input
              id="secret-name"
              v-model="formData.name"
              :disabled="saveLoading"
              :aria-invalid="invalidField === 'name' || undefined"
              :aria-describedby="invalidField === 'name' ? 'secret-error' : undefined"
              :placeholder="$t('secret.name')"
            />
          </div>
        </div>
        <Tabs
          :model-value="formData.type"
          class="mt-2"
          @update:model-value="value => (formData.type = value as SecretType)"
        >
          <TabsList class="w-full">
            <TabsTrigger value="SSH_KEY" class="flex-1" :disabled="saveLoading">
              {{ $t('home.sshKey') }}
            </TabsTrigger>
            <TabsTrigger value="PASSWORD" class="flex-1" :disabled="saveLoading">
              {{ $t('home.password') }}
            </TabsTrigger>
          </TabsList>
          <TabsContent value="SSH_KEY" class="grid gap-4">
            <div class="grid gap-1.5">
              <Label for="secret-pri-key">{{ $t('secret.priKey') }}</Label>
              <textarea
                id="secret-pri-key"
                name="privateKey"
                autocomplete="off"
                spellcheck="false"
                :disabled="saveLoading"
                :aria-invalid="invalidField === 'priKey' || undefined"
                :aria-describedby="invalidField === 'priKey' ? 'secret-error' : undefined"
                class="ui-field flex min-h-20 w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground"
                :placeholder="keepMaterial ? $t('vault.keepPrivateKey') : $t('secret.priKey')"
              />
            </div>
            <div class="grid gap-1.5">
              <Label for="secret-pub-key">{{ $t('secret.pubKey') }}</Label>
              <textarea
                id="secret-pub-key"
                name="publicKey"
                autocomplete="off"
                spellcheck="false"
                :disabled="saveLoading"
                class="ui-field flex min-h-20 w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground"
                :placeholder="$t('secret.pubKey')"
              />
            </div>
          </TabsContent>
          <TabsContent value="PASSWORD" class="grid gap-4">
            <div class="grid gap-1.5">
              <Label for="secret-username">{{ $t('secret.username') }}</Label>
              <Input
                id="secret-username"
                v-model="formData.username"
                :disabled="saveLoading"
                :aria-invalid="invalidField === 'username' || undefined"
                :aria-describedby="invalidField === 'username' ? 'secret-error' : undefined"
                :placeholder="$t('secret.username')"
              />
            </div>
            <div class="grid gap-1.5">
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
                :placeholder="keepMaterial ? $t('vault.keepPassword') : $t('secret.password')"
              />
            </div>
          </TabsContent>
        </Tabs>
        <p
          v-if="invalidField || error"
          id="secret-error"
          class="text-sm text-destructive-text"
          role="alert"
        >
          {{ invalidField ? $t(requiredFields[invalidField].message) : error }}
        </p>
        <p class="sr-only" role="status">{{ saveLoading ? $t('common.saving') : '' }}</p>
        <DialogFooter class="mt-2">
          <Button type="button" variant="outline" :disabled="saveLoading" @click="closeModal">
            {{ $t('dialogOps.cancel') }}
          </Button>
          <Button
            type="submit"
            :disabled="saveLoading"
            :pending="saveLoading"
            :pending-label="$t('common.saving')"
          >
            {{ $t('common.save') }}
          </Button>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { KeyRound } from 'lucide-vue-next';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { SecretType, useSecretStore } from '@/store';
import type { KeychainInput, Secret } from '@/store';
import { saveKeychain } from '@/dataSource/secretDataSource';
import { vaultErrorKey } from '@/common/vault';
import { useLang } from '@/lang';
import { useVaultStore } from '@/store/vaultStore';

defineEmits<{ 'close-auto-focus': [event: Event] }>();

const secretStore = useSecretStore();
const vault = useVaultStore();
const { t } = useLang();

const showModal = ref(false);
const modalTitle = ref('');
const saveLoading = ref(false);
const requiredFields = {
  name: { id: 'secret-name', message: 'secret.formValidation.nameRequired' },
  username: { id: 'secret-username', message: 'secret.formValidation.usernameRequired' },
  password: { id: 'secret-password', message: 'secret.formValidation.passwordRequired' },
  priKey: { id: 'secret-pri-key', message: 'secret.formValidation.priKeyRequired' },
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
const originalType = ref<SecretType>();
const formData = ref(defaultFormData());
const keepMaterial = computed(() => originalType.value === formData.value.type);

const clearValidation = (event: Event) => {
  const field = invalidField.value;
  const input = event.target as HTMLInputElement;
  if (
    field &&
    input.id === requiredFields[field].id &&
    (field === 'password' ? input.value : input.value.trim())
  ) {
    invalidField.value = undefined;
  }
};

watch(
  () => formData.value.type,
  () => (invalidField.value = undefined),
);

const open = (secret?: Secret) => {
  invalidField.value = undefined;
  error.value = '';
  originalType.value = secret?.type;
  formData.value = secret
    ? { id: secret.id, name: secret.name, type: secret.type, username: secret.username }
    : defaultFormData();
  modalTitle.value = secret ? t('home.editKeychain') : t('home.addKeychain');
  showModal.value = true;
};

const closeModal = () => {
  if (saveLoading.value) return;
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
  if (saveLoading.value || !form.value) return;
  error.value = '';
  const fields = new FormData(form.value);
  const keychain: KeychainInput = { ...formData.value, name: formData.value.name.trim() };
  const password = String(fields.get('password') ?? '');
  const privateKey = String(fields.get('privateKey') ?? '');
  const publicKey = String(fields.get('publicKey') ?? '');
  const isPassword = keychain.type === SecretType.PASSWORD;
  const missing = !keychain.name
    ? 'name'
    : isPassword && !keychain.username.trim()
      ? 'username'
      : isPassword && !keepMaterial.value && !password
        ? 'password'
        : !isPassword && (!keepMaterial.value || publicKey.trim()) && !privateKey.trim()
          ? 'priKey'
          : undefined;
  invalidField.value = missing;
  if (missing) {
    await nextTick();
    document.getElementById(requiredFields[missing].id)?.focus();
    return;
  }

  if (isPassword && password) {
    keychain.material = { kind: SecretType.PASSWORD, password };
  } else if (!isPassword && privateKey.trim()) {
    keychain.material = { kind: SecretType.SSH_KEY, privateKey, publicKey: publicKey || undefined };
  }
  saveLoading.value = true;
  try {
    secretStore.upsertSecret(await saveKeychain(keychain));
    form.value.reset();
    showModal.value = false;
    formData.value = defaultFormData();
  } catch (failure) {
    error.value = t(vaultErrorKey(failure, 'home.saveFailed'));
  } finally {
    saveLoading.value = false;
  }
};

defineExpose({ open });
</script>
