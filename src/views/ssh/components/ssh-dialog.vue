<template>
  <Dialog v-model:open="showModal">
    <DialogContent class="max-w-xl">
      <DialogHeader>
        <DialogTitle>{{ modalTitle }}</DialogTitle>
      </DialogHeader>
      <div class="grid gap-4">
        <div class="grid gap-1.5">
          <Label for="conn-name">{{ $t('ssh.name') }}</Label>
          <Input id="conn-name" v-model="formData.name" :placeholder="$t('ssh.name')" />
        </div>
        <div class="grid grid-cols-5 gap-3">
          <div class="col-span-3 grid gap-1.5">
            <Label for="conn-host">{{ $t('ssh.host') }}</Label>
            <Input id="conn-host" v-model="formData.host" :placeholder="$t('ssh.host')" />
          </div>
          <div class="col-span-2 grid gap-1.5">
            <Label for="conn-port">{{ $t('ssh.port') }}</Label>
            <Input
              id="conn-port"
              type="number"
              :model-value="formData.port ? String(formData.port) : ''"
              :placeholder="$t('ssh.port')"
              @update:model-value="v => (formData.port = v ? Number(v) : 0)"
            />
          </div>
        </div>
        <div class="grid gap-1.5">
          <Label>{{ $t('ssh.secret') }}</Label>
          <Select v-model="formData.secretId">
            <SelectTrigger>
              <SelectValue :placeholder="$t('ssh.secret')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="secret in secrets" :key="secret.id" :value="secret.id!">
                {{ secret.name }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>
      </div>
      <DialogFooter class="mt-2">
        <div class="flex w-full justify-between">
          <Button variant="secondary" :disabled="testLoading" @click="testConnect">
            {{ $t('ssh.test') }}
          </Button>
          <div class="flex gap-2.5">
            <Button variant="outline" @click="closeModal">{{ $t('dialogOps.cancel') }}</Button>
            <Button :disabled="!validationPassed" @click="saveConnect">
              {{ $t('dialogOps.confirm') }}
            </Button>
          </div>
        </div>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { storeToRefs } from 'pinia';
import { toast } from 'vue-sonner';
import {
  Dialog,
  DialogContent,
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
import { CustomError } from '../../../common';
import { Connection, useConnectionStore, useSecretStore } from '../../../store';
import { useLang } from '../../../lang';

const { testConnection, saveConnection, fetchConnections } = useConnectionStore();
const { secrets } = storeToRefs(useSecretStore());
const lang = useLang();

const showModal = ref(false);
const modalTitle = ref('');
const testLoading = ref(false);

const defaultFormData = (): Connection => ({
  name: '',
  host: '',
  port: 22,
  username: '',
  secretId: '',
});
const formData = ref<Connection>(defaultFormData());

const validationPassed = computed(
  () =>
    !!formData.value.name &&
    !!formData.value.host &&
    !!formData.value.port &&
    !!formData.value.secretId,
);

const showMedal = (con: Connection | null) => {
  formData.value = con ? { ...con } : defaultFormData();
  modalTitle.value = con ? lang.t('ssh.edit') : lang.t('ssh.add');
  showModal.value = true;
};

const closeModal = () => {
  formData.value = defaultFormData();
  showModal.value = false;
};

const testConnect = async () => {
  testLoading.value = true;
  try {
    await testConnection({ ...formData.value });
    toast.success(lang.t('ssh.testSuccess'));
  } catch (e) {
    const error = e as CustomError;
    toast.error(`status: ${error.status}, details: ${error.details}`, {
      duration: 10000,
    });
  } finally {
    testLoading.value = false;
  }
};

const saveConnect = () => {
  saveConnection(formData.value);
  showModal.value = false;
};

defineExpose({ showMedal });

fetchConnections();
</script>
