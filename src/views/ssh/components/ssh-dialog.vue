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
          <Label for="conn-keychain">{{ $t('home.keychain') }}</Label>
          <Select v-model="form.secretId" :disabled="busy">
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
            <Button
              id="host-add-keychain"
              type="button"
              variant="link"
              class="px-0"
              :disabled="busy"
              @click="$emit('add-keychain')"
            >
              {{ $t('home.addKeychain') }}
            </Button>
          </div>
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
            <Button type="button" variant="outline" :disabled="saving" @click="setOpen(false)">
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
import { sshErrorText, testSshConnection } from '@/common';
import { useConnectionStore, useSecretStore } from '@/store';
import type { Connection } from '@/store';
import { useLang } from '@/lang';

defineEmits<{ 'add-keychain': []; 'close-auto-focus': [event: Event] }>();
const store = useConnectionStore();
const { secrets } = storeToRefs(useSecretStore());
const { t } = useLang();

const defaults = (): Connection => ({ name: '', host: '', port: 22, username: '', secretId: '' });
const form = ref(defaults());
const show = ref(false);
const saving = ref(false);
const testing = ref(false);
const testSucceeded = ref(false);
const error = ref('');
const busy = computed(() => saving.value || testing.value);
let testAttempt = 0;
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

const setOpen = (open: boolean) => {
  if (!open && saving.value) return;
  if (!open) {
    testAttempt += 1;
    testing.value = false;
  }
  show.value = open;
};

const open = (connection?: Connection) => {
  form.value = connection ? { ...connection } : defaults();
  error.value = '';
  testSucceeded.value = false;
  show.value = true;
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
  () => secrets.value.length,
  (length, previous) => {
    if (show.value && !form.value.secretId && previous === 0 && length === 1) {
      form.value.secretId = secrets.value[0].id ?? '';
    }
  },
);

const payload = (): Connection => ({
  ...form.value,
  name: form.value.name.trim(),
  host: form.value.host.trim(),
  port: Number(form.value.port),
});

const test = async () => {
  if (!valid.value || busy.value) return;
  const attempt = ++testAttempt;
  error.value = '';
  testSucceeded.value = false;
  testing.value = true;
  try {
    const connection = payload();
    await testSshConnection(
      connection,
      secrets.value.find(secret => secret.id === connection.secretId),
    );
    if (attempt === testAttempt) testSucceeded.value = true;
  } catch (failure) {
    if (attempt === testAttempt)
      error.value = sshErrorText(failure, (key, values) => t(key, values ?? {}));
  } finally {
    if (attempt === testAttempt) testing.value = false;
  }
};

const save = async () => {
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
};

defineExpose({ open });
</script>

<style scoped>
.host-dialog-actions {
  flex-wrap: wrap;
  justify-content: space-between;
}
</style>
