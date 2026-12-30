<script setup lang="ts">
import { copyText } from '@/common/clipboard';
import { Check, Copy } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { setupVault, vaultErrorKey, type VaultMode } from '@/common/vault';
import { useVaultStore } from '@/store/vaultStore';

const props = defineProps<{ mode: VaultMode }>();
const emit = defineEmits<{ done: []; cancel: [] }>();
const vault = useVaultStore();
const field = ref<HTMLElement>();
const confirmed = ref(false);
const error = ref('');
const copying = ref(false);
const copied = ref(false);
const available = ref(false);
let password = '';

// Each 5-bit index selects one of 32 symbols, omitting I, O, 0 and 1.
const generatePassword = () => {
  const alphabet = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
  const bytes = crypto.getRandomValues(new Uint8Array(28));
  const chars = Array.from(bytes, byte => alphabet[byte & 31]);
  bytes.fill(0);
  return chars.join('').match(/.{4}/g)!.join('-');
};
const focus = async (id: string) => {
  await nextTick();
  document.getElementById(id)?.focus();
};
onMounted(() => {
  try {
    // Keep plaintext scoped to this step, outside reactive stores and status events.
    password = generatePassword();
    field.value!.textContent = password;
    available.value = true;
    void focus('vault-copy');
  } catch {
    error.value = 'vault.generateError';
    void focus('vault-choose-own');
  }
});
onBeforeUnmount(() => {
  password = '';
  if (field.value) field.value.textContent = '';
});

const copy = async () => {
  if (!field.value || !password || copying.value || vault.busy) return;
  error.value = '';
  copying.value = true;
  try {
    await copyText(password);
    copied.value = true;
  } catch {
    copied.value = false;
    error.value = 'vault.copyError';
    if (field.value) window.getSelection()?.selectAllChildren(field.value);
  } finally {
    copying.value = false;
    await focus('vault-copy');
  }
};
const submit = async () => {
  if (!password || !confirmed.value || copying.value || vault.busy) return;
  error.value = '';
  try {
    if (await vault.run(() => setupVault(props.mode, password))) emit('done');
  } catch (cause) {
    error.value = vaultErrorKey(cause, 'vault.unavailable');
    await focus('vault-create');
  }
};
</script>

<template>
  <form class="grid gap-4 min-w-0" @submit.prevent="submit">
    <div v-show="available" class="generated">
      <div class="flex items-center justify-between gap-2 flex-wrap">
        <strong id="generated-label">{{ $t('vault.passphrase') }}</strong>
        <Button
          id="vault-copy"
          type="button"
          size="sm"
          variant="outline"
          :disabled="vault.busy || copying"
          :pending="copying"
          :pending-label="$t('vault.working')"
          @click="copy"
        >
          <span class="inline-flex items-center gap-1 align-middle" aria-live="polite">
            <Check v-if="copied" :size="14" aria-hidden="true" />
            <Copy v-else :size="14" aria-hidden="true" />
            {{ $t(copied ? 'vault.copiedPassword' : 'vault.copyPassword') }}
          </span>
        </Button>
      </div>
      <code ref="field" dir="ltr" aria-labelledby="generated-label" translate="no"></code>
    </div>
    <p v-if="available" class="text-sm text-muted-foreground">{{ $t('vault.generatedHelp') }}</p>
    <Label v-if="available" class="flex items-center gap-2 cursor-pointer">
      <input
        v-model="confirmed"
        type="checkbox"
        class="ui-field"
        :disabled="vault.busy || copying"
      />
      {{ $t('vault.confirmSaved') }}
    </Label>
    <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ $t(error) }}</p>
    <div class="flex flex-wrap gap-2">
      <Button
        v-if="available"
        id="vault-create"
        type="submit"
        :disabled="!confirmed || vault.busy || copying"
        :pending="vault.busy"
        :pending-label="$t('vault.working')"
        >{{ $t('vault.create') }}</Button
      >
      <Button
        id="vault-choose-own"
        type="button"
        variant="outline"
        :disabled="vault.busy || copying"
        @click="emit('cancel')"
        >{{ $t('vault.chooseOwn') }}</Button
      >
    </div>
  </form>
</template>

<style scoped>
.generated {
  display: grid;
  gap: 12px;
  padding: 12px;
  border-radius: 8px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  font-size: 13px;
}
.generated code {
  font-size: clamp(13px, 3.65vw, 15px);
  text-wrap: balance;
  line-height: 1.6;
  overflow-wrap: anywhere;
  user-select: all;
  -webkit-user-select: all;
}
</style>
