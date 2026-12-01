<template>
  <Dialog v-model:open="showModal">
    <DialogContent class="max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ modalTitle }}</DialogTitle>
        <DialogDescription>{{ $t('home.keychainDescription') }}</DialogDescription>
      </DialogHeader>
      <div class="grid gap-4">
        <div class="grid gap-1.5">
          <Label for="secret-name">{{ $t('secret.name') }}</Label>
          <Input id="secret-name" v-model="formData.name" :placeholder="$t('secret.name')" />
          <p v-if="submitted && !formData.name" class="text-xs text-destructive-text">
            {{ $t('secret.formValidation.nameRequired') }}
          </p>
        </div>
      </div>
      <Tabs
        :model-value="formData.type"
        class="mt-2"
        @update:model-value="value => (formData.type = value as SecretType)"
      >
        <TabsList class="w-full">
          <TabsTrigger value="SSH_KEY" class="flex-1">{{ $t('home.sshKey') }}</TabsTrigger>
          <TabsTrigger value="PASSWORD" class="flex-1">{{ $t('home.password') }}</TabsTrigger>
        </TabsList>
        <TabsContent value="SSH_KEY" class="grid gap-4">
          <div class="grid gap-1.5">
            <Label for="secret-pri-key">{{ $t('secret.priKey') }}</Label>
            <textarea
              id="secret-pri-key"
              v-model="formData.priKey"
              class="flex min-h-20 w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
              :placeholder="$t('secret.priKey')"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="secret-pub-key">{{ $t('secret.pubKey') }}</Label>
            <textarea
              id="secret-pub-key"
              v-model="formData.pubKey"
              class="flex min-h-20 w-full rounded-md border border-input bg-transparent px-3 py-2 text-sm placeholder:text-muted-foreground focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-ring"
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
              :placeholder="$t('secret.username')"
            />
          </div>
          <div class="grid gap-1.5">
            <Label for="secret-password">{{ $t('secret.password') }}</Label>
            <Input
              id="secret-password"
              v-model="formData.password"
              type="password"
              :placeholder="$t('secret.password')"
            />
          </div>
        </TabsContent>
      </Tabs>
      <p v-if="error" class="text-sm text-destructive-text" role="alert">{{ error }}</p>
      <DialogFooter class="mt-2">
        <Button variant="outline" @click="closeModal">{{ $t('dialogOps.cancel') }}</Button>
        <Button :disabled="saveLoading" @click="submitSaveSecret">
          {{ $t('common.save') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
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
import { Secret, SecretType, useSecretStore } from '../../../store';
import { useLang } from '../../../lang';

const secretStore = useSecretStore();
const { saveSecret } = secretStore;
const { t } = useLang();

const showModal = ref(false);
const modalTitle = ref('');
const saveLoading = ref(false);
const submitted = ref(false);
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

const open = (secret?: Secret) => {
  submitted.value = false;
  error.value = '';
  formData.value = secret ? { ...defaultFormData(), ...secret } : defaultFormData();
  modalTitle.value = secret ? t('home.editKeychain') : t('home.addKeychain');
  showModal.value = true;
};

const closeModal = () => {
  formData.value = defaultFormData();
  showModal.value = false;
};

const submitSaveSecret = async () => {
  if (saveLoading.value) return;
  submitted.value = true;
  error.value = '';
  const secret = { ...formData.value, name: formData.value.name.trim() };
  if (!secret.name) return;
  if (secret.type === SecretType.PASSWORD && !secret.username?.trim()) {
    error.value = t('secret.formValidation.usernameRequired');
    return;
  }
  if (secret.type === SecretType.PASSWORD && !secret.password) {
    error.value = t('secret.formValidation.passwordRequired');
    return;
  }
  if (secret.type === SecretType.SSH_KEY && !secret.priKey?.trim()) {
    error.value = t('secret.formValidation.priKeyRequired');
    return;
  }
  saveLoading.value = true;
  try {
    await saveSecret(secret);
    closeModal();
  } catch {
    error.value = t('home.saveFailed');
  } finally {
    saveLoading.value = false;
  }
};

defineExpose({ open });
</script>
