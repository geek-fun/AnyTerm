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
      <form class="grid gap-4" @submit.prevent="submitSaveSecret">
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
                v-model="formData.priKey"
                :disabled="saveLoading"
                :aria-invalid="invalidField === 'priKey' || undefined"
                :aria-describedby="invalidField === 'priKey' ? 'secret-error' : undefined"
                class="ui-field flex min-h-20 w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground"
                :placeholder="$t('secret.priKey')"
              />
            </div>
            <div class="grid gap-1.5">
              <Label for="secret-pub-key">{{ $t('secret.pubKey') }}</Label>
              <textarea
                id="secret-pub-key"
                v-model="formData.pubKey"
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
              <Input
                id="secret-password"
                v-model="formData.password"
                :disabled="saveLoading"
                :aria-invalid="invalidField === 'password' || undefined"
                :aria-describedby="invalidField === 'password' ? 'secret-error' : undefined"
                type="password"
                :placeholder="$t('secret.password')"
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
import type { Secret } from '@/store';
import { useLang } from '@/lang';

defineEmits<{ 'close-auto-focus': [event: Event] }>();

const secretStore = useSecretStore();
const { saveSecret } = secretStore;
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

const defaultFormData = (): Secret => ({
  name: '',
  type: SecretType.PASSWORD,
  priKey: '',
  pubKey: '',
  username: '',
  password: '',
});
const formData = ref<Secret>(defaultFormData());
const hasValue = (secret: Secret, field: CredentialField) =>
  field === 'password' ? !!secret.password : !!secret[field]?.trim();

watch(
  formData,
  () => {
    if (invalidField.value && hasValue(formData.value, invalidField.value)) {
      invalidField.value = undefined;
    }
  },
  { deep: true },
);
watch(
  () => formData.value.type,
  () => (invalidField.value = undefined),
);

const open = (secret?: Secret) => {
  invalidField.value = undefined;
  error.value = '';
  formData.value = secret ? { ...defaultFormData(), ...secret } : defaultFormData();
  modalTitle.value = secret ? t('home.editKeychain') : t('home.addKeychain');
  showModal.value = true;
};

const closeModal = () => {
  if (saveLoading.value) return;
  showModal.value = false;
  formData.value = defaultFormData();
};

const submitSaveSecret = async () => {
  if (saveLoading.value) return;
  error.value = '';
  const secret = { ...formData.value, name: formData.value.name.trim() };
  const fields: CredentialField[] =
    secret.type === SecretType.PASSWORD ? ['name', 'username', 'password'] : ['name', 'priKey'];
  const missing = fields.find(field => !hasValue(secret, field));
  invalidField.value = missing;
  if (missing) {
    await nextTick();
    document.getElementById(requiredFields[missing].id)?.focus();
    return;
  }
  saveLoading.value = true;
  try {
    await saveSecret(secret);
    showModal.value = false;
    formData.value = defaultFormData();
  } catch {
    error.value = t('home.saveFailed');
  } finally {
    saveLoading.value = false;
  }
};

defineExpose({ open });
</script>
