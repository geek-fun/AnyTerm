<template>
  <Dialog v-model:open="show">
    <DialogContent class="max-w-lg">
      <DialogHeader>
        <DialogTitle>{{ $t(form.id ? 'home.editHost' : 'home.addHost') }}</DialogTitle>
        <DialogDescription>{{ $t('home.hostDescription') }}</DialogDescription>
      </DialogHeader>
      <form class="grid gap-4" @submit.prevent="save">
        <div class="grid gap-1.5">
          <Label for="conn-name">{{ $t('ssh.name') }}</Label>
          <Input id="conn-name" v-model="form.name" required />
        </div>
        <div class="grid grid-cols-[minmax(0,1fr)_6rem] gap-3">
          <div class="grid gap-1.5">
            <Label for="conn-host">{{ $t('ssh.host') }}</Label>
            <Input id="conn-host" v-model="form.host" required spellcheck="false" />
          </div>
          <div class="grid gap-1.5">
            <Label for="conn-port">{{ $t('ssh.port') }}</Label>
            <Input id="conn-port" v-model="form.port" type="number" min="1" max="65535" required />
          </div>
        </div>
        <div class="grid gap-1.5">
          <Label for="conn-keychain">{{ $t('home.keychain') }}</Label>
          <Select v-model="form.secretId">
            <SelectTrigger id="conn-keychain">
              <SelectValue :placeholder="$t('home.chooseKeychain')" />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="secret in secrets" :key="secret.id" :value="secret.id!">
                {{ secret.name }}
              </SelectItem>
            </SelectContent>
          </Select>
          <div v-if="!secrets.length">
            <Button type="button" variant="link" class="px-0" @click="$emit('add-keychain')">
              {{ $t('home.addKeychain') }}
            </Button>
          </div>
        </div>
        <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
        <DialogFooter class="host-dialog-actions">
          <Button type="button" variant="ghost" :disabled="busy || !valid" @click="test">
            {{ $t(testing ? 'home.testing' : 'ssh.test') }}
          </Button>
          <div class="flex gap-2">
            <Button type="button" variant="outline" :disabled="saving" @click="show = false">
              {{ $t('dialogOps.cancel') }}
            </Button>
            <Button type="submit" :disabled="busy || !valid">{{ $t('common.save') }}</Button>
          </div>
        </DialogFooter>
      </form>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { storeToRefs } from 'pinia';
import { toast } from 'vue-sonner';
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
import { sshErrorText, testSshConnection } from '@/common/ssh';
import { useConnectionStore, useSecretStore } from '@/store';
import type { Connection } from '@/store';
import { useLang } from '@/lang';

defineEmits<{ 'add-keychain': [] }>();
const store = useConnectionStore();
const { secrets } = storeToRefs(useSecretStore());
const { t } = useLang();

const defaults = (): Connection => ({ name: '', host: '', port: 22, username: '', secretId: '' });
const form = ref(defaults());
const show = ref(false);
const saving = ref(false);
const testing = ref(false);
const error = ref('');
const busy = computed(() => saving.value || testing.value);
const valid = computed(() => {
  const value = form.value;
  const port = Number(value.port);
  return !!(
    value.name.trim() &&
    value.host.trim() &&
    value.secretId &&
    Number.isInteger(port) &&
    port > 0 &&
    port <= 65535
  );
});

function open(connection?: Connection) {
  form.value = connection ? { ...connection } : defaults();
  error.value = '';
  show.value = true;
}

watch(
  () => secrets.value.length,
  (length, previous) => {
    if (show.value && !form.value.secretId && previous === 0 && length === 1) {
      form.value.secretId = secrets.value[0].id ?? '';
    }
  },
);

function payload(): Connection {
  return {
    ...form.value,
    name: form.value.name.trim(),
    host: form.value.host.trim(),
    port: Number(form.value.port),
  };
}

async function test() {
  if (!valid.value || busy.value) return;
  error.value = '';
  testing.value = true;
  try {
    const connection = payload();
    await testSshConnection(
      connection,
      secrets.value.find(secret => secret.id === connection.secretId),
    );
    if (show.value) toast.success(t('ssh.testSuccess'));
  } catch (failure) {
    if (show.value) error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    testing.value = false;
  }
}

async function save() {
  if (!valid.value || busy.value) return;
  error.value = '';
  saving.value = true;
  try {
    await store.saveConnection(payload());
    show.value = false;
  } catch {
    error.value = t('home.saveFailed');
  } finally {
    saving.value = false;
  }
}

defineExpose({ open });
</script>

<style scoped>
.host-dialog-actions {
  flex-wrap: wrap;
  justify-content: space-between;
}
</style>
