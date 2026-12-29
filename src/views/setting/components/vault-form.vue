<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { RadioGroup } from '@/components/ui/radio-group';
import { RadioGroupItem, RadioGroupIndicator } from 'radix-vue';
import { Check } from 'lucide-vue-next';
import { useVaultStore } from '@/store/vaultStore';
import {
  changeVaultMode,
  recoverVault,
  setupVault,
  unlockVault,
  vaultErrorKey,
  type VaultMode,
} from '@/common/vault';

const props = defineProps<{
  initialMode?: VaultMode;
  action: 'setup' | 'recover' | 'unlock' | 'password' | 'mode';
}>();
const emit = defineEmits<{
  done: [];
  cancel: [];
  recover: [];
  generate: [mode: VaultMode];
}>();
const vault = useVaultStore();
const form = ref<HTMLFormElement>();
const passwordId = props.action === 'recover' ? 'vault-new-password' : 'vault-passphrase';
const confirmId = `vault-${props.action}-confirm`;
const helpId = `vault-${props.action}-help`;
const errorId = `vault-${props.action}-error`;
const startRecovery = () => {
  form.value?.reset();
  clear();
  emit('recover');
};
const current = props.action === 'mode' ? vault.status?.mode : undefined;
const mode = ref<VaultMode>(current ?? props.initialMode ?? 'standard');
const hasInput = ref(false);
const feedbackId = `vault-${props.action}-feedback`;
const feedback = ref<{ key: string; count?: number }>();
const ruleError = computed(() => !!feedback.value && feedback.value.key !== 'vault.passwordValid');

// Match the vault's Unicode scalar minimum and UTF-8 capacity without retaining
// the password in reactive state or asking users to calculate byte lengths.
const checkPassword = (value: string) => {
  if (!value && props.action === 'setup') return undefined;
  if (!value) return { key: 'vault.passphraseRequired' };
  if (!value.trim()) return { key: 'vault.passwordSpaces' };
  const { read } = new TextEncoder().encodeInto(value, new Uint8Array(1024));
  if (read < value.length) {
    return { key: 'vault.passwordLong', count: [...value.slice(read)].length };
  }
  const missing = 12 - [...value].length;
  return missing > 0
    ? { key: 'vault.passwordShort', count: missing }
    : { key: 'vault.passwordValid' };
};
const updateInput = (event: Event) => {
  const value = (event.target as HTMLInputElement).value;
  hasInput.value = !!value;
  if (!existingPassword.value && (event.type === 'blur' || feedback.value)) {
    feedback.value = checkPassword(value);
  }
};
const error = ref('');
const invalid = ref('');
const submitting = ref(false);
const switching = computed(() => props.action === 'mode' && mode.value !== current);
const needsPassword = computed(() => {
  if (props.action === 'mode') return switching.value && mode.value === 'hardened';
  return true;
});
const existingPassword = computed(
  () => props.action === 'unlock' || (props.action === 'mode' && vault.status?.hasPassphrase),
);
const replacing = computed(() => props.action === 'password' && vault.status?.hasPassphrase);
const actions = computed(() => ({
  setup: hasInput.value ? 'vault.create' : 'vault.generate',
  recover: 'vault.chooseRecovery',
  unlock: 'vault.unlock',
  mode: switching.value
    ? mode.value === 'standard'
      ? 'vault.enableStandard'
      : 'vault.enableHardened'
    : 'vault.apply',
  password: 'vault.savePassword',
}));
const focus = async (name: string) => {
  await nextTick();
  form.value?.querySelector<HTMLElement>(name ? `[name="${name}"]` : '[type="submit"]')?.focus();
};
const clear = () => {
  error.value = '';
  invalid.value = '';
};
watch(mode, () => {
  clear();
  feedback.value = undefined;
});
onMounted(() => {
  if (props.action !== 'setup' && props.action !== 'mode')
    void focus(replacing.value ? 'currentPassphrase' : needsPassword.value ? 'passphrase' : '');
});

const submit = async () => {
  if (vault.busy || !form.value || (props.action === 'mode' && !switching.value)) return;
  clear();
  const fields = new FormData(form.value);
  const password = String(fields.get('passphrase') ?? '');
  const { action } = props;
  const current = String(fields.get('currentPassphrase') ?? '');
  if (replacing.value && !current) {
    invalid.value = 'currentPassphrase';
    error.value = 'vault.passphraseRequired';
    return focus(invalid.value);
  }
  if (action === 'setup') {
    if (!password && !fields.get('confirmation')) {
      emit('generate', mode.value);
      return;
    }
    // Password managers may fill the field without dispatching an input event.
    if (password) hasInput.value = true;
  }
  if (needsPassword.value) {
    if (!existingPassword.value) feedback.value = checkPassword(password);
    if (!password || ruleError.value) {
      if (existingPassword.value || !feedback.value) error.value = 'vault.passphraseRequired';
      invalid.value = 'passphrase';
    } else if (!existingPassword.value && password !== fields.get('confirmation')) {
      error.value = 'vault.passphraseMismatch';
      invalid.value = 'confirmation';
    }
    if (invalid.value) return focus(invalid.value);
  }
  try {
    submitting.value = true;
    const ok = await vault.run(() => {
      if (action === 'setup') return setupVault(mode.value, password);
      if (action === 'recover') return recoverVault(password);
      if (action === 'unlock') return unlockVault(password);
      const target = action === 'password' ? vault.status!.mode : mode.value;
      return changeVaultMode(target, password || undefined, current || undefined);
    });
    if (!ok) return focus('');
    form.value?.reset();
    emit('done');
  } catch (cause) {
    error.value = vaultErrorKey(cause, 'vault.unavailable');
    if (replacing.value && error.value === 'vault.invalidPassphrase') {
      invalid.value = 'currentPassphrase';
    } else if (
      error.value === 'vault.invalidPassphrase' ||
      error.value === 'vault.passphraseHelp'
    ) {
      invalid.value = 'passphrase';
    }
    await focus(invalid.value);
  } finally {
    submitting.value = false;
  }
};
</script>

<template>
  <form ref="form" class="vault-form" @submit.prevent="submit" @input="clear">
    <template v-if="action === 'setup' || action === 'mode'">
      <RadioGroup
        v-model="mode"
        :disabled="vault.busy"
        :aria-label="$t('vault.method')"
        orientation="vertical"
      >
        <RadioGroupItem
          v-for="option in ['standard', 'hardened'] as const"
          :key="option"
          :value="option"
          class="vault-choice ui-pressable"
        >
          <span class="choice-mark"
            ><RadioGroupIndicator><Check :size="14" aria-hidden="true" /></RadioGroupIndicator
          ></span>
          <span class="flex-1">
            <span class="flex flex-wrap items-center justify-between gap-1">
              <strong>{{ $t('vault.' + option) }}</strong>
              <span v-if="current === option" class="current-mode">{{
                $t('vault.currentMode')
              }}</span>
            </span>
            <span class="hint">{{
              $t(option === 'standard' ? 'vault.standardHelp' : 'vault.hardenedHelp')
            }}</span></span
          >
        </RadioGroupItem>
      </RadioGroup>
    </template>
    <p v-if="switching" class="hint" role="status">
      {{
        $t(
          mode === 'standard'
            ? 'vault.switchStandardHelp'
            : existingPassword
              ? 'vault.confirmHardened'
              : 'vault.switchHardenedHelp',
        )
      }}
    </p>
    <div v-if="replacing" class="vault-field">
      <Label for="vault-current">{{ $t('vault.currentPassword') }}</Label>
      <input
        id="vault-current"
        name="currentPassphrase"
        :placeholder="$t('vault.enterCurrent')"
        type="password"
        class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
        autocomplete="off"
        :disabled="vault.busy"
        :aria-invalid="invalid === 'currentPassphrase' || undefined"
        :aria-describedby="invalid === 'currentPassphrase' ? errorId : undefined"
      />
    </div>
    <template v-if="needsPassword">
      <div class="vault-field">
        <div class="flex flex-wrap items-baseline justify-between gap-x-2">
          <Label :for="passwordId">{{
            $t(
              action === 'recover' || action === 'password'
                ? 'vault.newPassword'
                : 'vault.passphrase',
            )
          }}</Label>
          <span
            v-if="feedback && !existingPassword"
            :id="feedbackId"
            class="text-xs"
            :class="ruleError ? 'text-destructive-text' : 'valid-password'"
            :role="ruleError ? 'alert' : 'status'"
          >
            {{ feedback.count ? $t(feedback.key, feedback.count) : $t(feedback.key) }}
          </span>
        </div>
        <p v-if="!existingPassword" :id="helpId" class="hint">
          {{ $t('vault.passphraseHelp') }}
        </p>
        <input
          :id="passwordId"
          :placeholder="
            action === 'setup'
              ? $t('vault.generateHint')
              : existingPassword
                ? $t('vault.enterCurrent')
                : $t('vault.enterNew')
          "
          name="passphrase"
          type="password"
          class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
          autocomplete="off"
          :disabled="vault.busy"
          :aria-invalid="invalid === 'passphrase' || ruleError || undefined"
          :aria-describedby="
            invalid === 'passphrase' && error
              ? errorId
              : feedback
                ? feedbackId
                : !existingPassword
                  ? helpId
                  : undefined
          "
          @input="updateInput"
          @blur="updateInput"
        />
      </div>
      <div v-if="!existingPassword && (action !== 'setup' || hasInput)" class="vault-field">
        <Label :for="confirmId">{{ $t('vault.confirmPassphrase') }}</Label>
        <input
          :id="confirmId"
          name="confirmation"
          :placeholder="$t('vault.repeatPassword')"
          type="password"
          class="ui-field h-8 w-full rounded-md border border-input bg-background px-3 text-sm"
          autocomplete="off"
          :disabled="vault.busy"
          :aria-invalid="invalid === 'confirmation' || undefined"
          :aria-describedby="invalid === 'confirmation' ? errorId : undefined"
        />
      </div>
    </template>
    <p v-if="error" :id="errorId" class="text-sm text-destructive-text" role="alert">
      {{ $t(error) }}
    </p>
    <div class="flex flex-wrap items-center gap-2">
      <Button
        type="submit"
        :disabled="vault.busy || (action === 'mode' && !switching)"
        :pending="submitting"
        :pending-label="$t('vault.working')"
        >{{ $t(actions[action]) }}</Button
      >
      <Button
        v-if="action === 'unlock' && vault.status?.recoveryAvailable"
        id="vault-recover"
        type="button"
        variant="ghost"
        :disabled="vault.busy"
        @click="startRecovery"
        >{{ $t('vault.useRecovery') }}</Button
      >
      <Button
        v-else-if="action !== 'unlock' && action !== 'setup'"
        data-page-cancel
        type="button"
        variant="outline"
        :disabled="vault.busy"
        @click="emit('cancel')"
        >{{ $t('dialogOps.cancel') }}</Button
      >
    </div>
  </form>
</template>

<style scoped>
.vault-form,
.vault-field {
  display: grid;
  gap: 14px;
  min-width: 0;
}
.vault-field {
  gap: 6px;
}
.vault-choice {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  text-align: start;
  padding: 12px;
  border: 1px solid hsl(var(--input));
  border-radius: 7px;
  font-size: 14px;
}
.valid-password,
.current-mode {
  font-size: 12px;
  font-weight: 550;
  color: hsl(var(--status-success));
}
.vault-choice:hover {
  background: var(--list-hover-bg);
}
.vault-choice[data-state='checked'] {
  border-color: hsl(var(--ring));
  background: hsl(var(--selection));
}
.choice-mark {
  display: grid;
  place-items: center;
  width: 17px;
  height: 17px;
  margin-top: 2px;
  flex: none;
  border: 1px solid hsl(var(--muted-foreground));
  border-radius: 50%;
}
[data-state='checked'] > .choice-mark {
  color: hsl(var(--background));
  background: hsl(var(--ring));
  border-color: transparent;
}
.hint {
  display: block;
  margin-top: 3px;
  font-size: 13px;
  line-height: 1.45;
  color: hsl(var(--muted-foreground));
}
</style>
