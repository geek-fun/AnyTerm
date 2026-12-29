<script setup lang="ts">
import { useEventListener } from '@vueuse/core';
import { Eye, EyeOff } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Label } from '@/components/ui/label';
import { vaultErrorKey } from '@/common/vault';
import { revealKeychainPassword } from '@/dataSource/secretDataSource';
import type { Secret } from '@/store';
import { useVaultStore } from '@/store/vaultStore';

const props = defineProps<{ saved: Secret; disabled: boolean; active: boolean }>();
const vault = useVaultStore();
const field = ref<HTMLInputElement>();
const proof = ref<HTMLInputElement>();
const change = ref<InstanceType<typeof Button>>();
const eye = ref<InstanceType<typeof Button>>();
const replacing = ref(false);
const verifying = ref(false);
const visible = ref(false);
const pending = ref(false);
const error = ref('');
let timer: ReturnType<typeof setTimeout> | undefined;
let request = 0;

// Neither the verification input nor the read-only display is a named form control.
// Only an explicit replacement can contribute a password to the parent save request.
const hide = () => {
  request++;
  clearTimeout(timer);
  if (field.value) field.value.value = '';
  if (proof.value) proof.value.value = '';
  visible.value = false;
  verifying.value = false;
  pending.value = false;
  error.value = '';
};
const dismiss = () => {
  hide();
  eye.value?.$el.focus();
};
const toggleChange = async () => {
  hide();
  replacing.value = !replacing.value;
  await nextTick();
  if (replacing.value) document.getElementById('secret-password')?.focus();
  else change.value?.$el.focus();
};
const toggleReveal = async () => {
  if (verifying.value || visible.value) return dismiss();
  verifying.value = true;
  await nextTick();
  proof.value?.focus();
};
const unavailable = computed(
  () => !props.active || props.disabled || vault.suspended || vault.status?.locked || !!vault.error,
);
const verify = async () => {
  const input = proof.value;
  if (!input || pending.value || unavailable.value || !verifying.value) return;
  if (!input.value) {
    error.value = 'vault.passphraseRequired';
    input.focus();
    return;
  }
  const attempt = ++request;
  error.value = '';
  pending.value = true;
  try {
    const result = revealKeychainPassword(props.saved, input.value);
    input.value = '';
    const password = await result;
    if (attempt !== request) return;
    if (unavailable.value || document.hidden || !field.value) return hide();
    field.value.value = password;
    visible.value = true;
    verifying.value = false;
    timer = setTimeout(hide, 15_000);
    eye.value?.$el.focus();
  } catch (cause) {
    if (attempt !== request) return;
    const key = vaultErrorKey(cause, 'vault.unavailable');
    error.value = key === 'vault.invalidPassphrase' ? 'secret.incorrectMaster' : key;
    await nextTick();
    if (attempt === request) input.focus();
  } finally {
    if (attempt === request) pending.value = false;
  }
};

watch(
  unavailable,
  blocked => {
    if (blocked) hide();
  },
  { flush: 'sync' },
);
useEventListener(window, 'blur', hide);
useEventListener(window, 'pagehide', hide);
useEventListener(document, 'visibilitychange', hide);
onBeforeUnmount(hide);
defineExpose({ verifying, hide });
</script>

<template>
  <div class="grid min-w-0 gap-1.5">
    <div class="flex flex-wrap items-center justify-between gap-1">
      <Label for="secret-password">{{ $t('secret.password') }}</Label>
      <span
        v-if="!replacing"
        id="password-status"
        role="status"
        class="text-xs text-muted-foreground"
      >
        {{ $t(visible ? 'secret.revealing' : 'secret.savedPassword') }}
      </span>
    </div>
    <div class="flex min-w-0 items-center gap-1.5">
      <input
        v-if="replacing"
        id="secret-password"
        name="password"
        autocomplete="new-password"
        type="password"
        :disabled="disabled"
        class="ui-field h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-3 text-sm"
      />
      <template v-else>
        <input
          id="secret-password"
          ref="field"
          readonly
          autocomplete="off"
          autocorrect="off"
          spellcheck="false"
          aria-describedby="password-status"
          placeholder="••••••••"
          class="ui-field h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-3 text-sm"
        />
        <Button
          ref="eye"
          type="button"
          variant="ghost"
          size="icon"
          class="shrink-0 min-w-8"
          :aria-label="
            $t(
              visible
                ? 'secret.hidePassword'
                : verifying
                  ? 'secret.cancelReveal'
                  : 'secret.showPassword',
            )
          "
          :aria-expanded="verifying || visible"
          :disabled="disabled"
          @click="toggleReveal"
        >
          <EyeOff v-if="visible || verifying" :size="16" aria-hidden="true" />
          <Eye v-else :size="16" aria-hidden="true" />
        </Button>
      </template>
      <Button
        ref="change"
        type="button"
        variant="outline"
        size="sm"
        :disabled="disabled"
        @click="toggleChange"
      >
        {{ $t(replacing ? 'secret.keepPassword' : 'secret.changePassword') }}
      </Button>
    </div>
    <div v-if="verifying" class="grid min-w-0 gap-1.5 pt-2" @keydown.esc.stop.prevent="dismiss">
      <template v-if="vault.status?.hasPassphrase">
        <Label for="reveal-proof">{{ $t('vault.passphrase') }}</Label>
        <div class="flex flex-wrap items-center gap-2">
          <input
            id="reveal-proof"
            ref="proof"
            type="password"
            autocomplete="off"
            class="ui-field h-8 min-w-0 flex-1 rounded-md border border-input bg-background px-3 text-sm"
            :readonly="pending"
            :aria-invalid="!!error || undefined"
            :aria-describedby="error ? 'reveal-error' : undefined"
            @input.stop="error = ''"
            @keydown.enter.prevent.stop="verify"
          />
          <Button
            type="button"
            size="sm"
            :disabled="pending"
            :pending="pending"
            :pending-label="$t('vault.working')"
            @click="verify"
          >
            {{ $t('secret.confirmReveal') }}
          </Button>
        </div>
        <p v-if="error" id="reveal-error" role="alert" class="text-sm text-destructive-text">
          {{ $t(error) }}
        </p>
      </template>
      <p v-else class="text-sm text-muted-foreground" role="status">
        {{ $t('secret.needsMaster') }}
      </p>
    </div>
  </div>
</template>
