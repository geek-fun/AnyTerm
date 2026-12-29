<script setup lang="ts">
import { computed, nextTick, ref, useId } from 'vue';
import { Plus } from 'lucide-vue-next';
import { useLang } from '@/lang';
import { SecretType, useSecretStore } from '@/store';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import { SegmentedControl } from '@/components/ui/segmented-control';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import KeychainDialog from '@/views/secret/components/new-key-dialog.vue';

const props = defineProps<{
  host: string;
  protocol: 'ssh' | 'rdp' | 'vnc';
  fieldId?: string;
  disabled: boolean;
  needsUsername: boolean;
}>();
const { t } = useLang();
const store = useSecretStore();
const username = defineModel<string>('username', { required: true });
// null is prompt mode. The empty ID is an incomplete selection, never a fallback to prompt.
const credential = defineModel<string | null>('credential', { required: true });
const uid = useId();
const suffix = computed(() => props.fieldId ?? uid);
const dialog = ref<InstanceType<typeof KeychainDialog>>();
const passwords = computed(() =>
  store.secrets.filter(s => s.type === SecretType.PASSWORD && s.username.trim()),
);
const selected = computed(() => passwords.value.find(s => s.id === credential.value));
const chooseSource = (value: string) => {
  if (props.disabled || (value === 'ask') === (credential.value === null)) return;
  if (value === 'ask') {
    if (selected.value && !username.value.trim()) username.value = selected.value.username;
    credential.value = null;
  } else credential.value = '';
};
const chooseCredential = (id: string) => {
  if (!id || !passwords.value.some(s => s.id === id)) return;
  username.value = '';
  credential.value = id;
};
const create = () =>
  dialog.value?.open(undefined, SecretType.PASSWORD, {
    username: username.value,
    host: props.host,
  });
const returnFocus = async (event: Event) => {
  event.preventDefault();
  await nextTick();
  document.getElementById('create-key-' + suffix.value)?.focus({ preventScroll: true });
};
</script>
<template>
  <fieldset class="login-source grid min-w-0 gap-3" :disabled="disabled">
    <div class="grid min-w-0 gap-1.5">
      <span class="text-sm font-medium">{{ t('home.credentialSource') }}</span>
      <SegmentedControl
        :model-value="credential === null ? 'ask' : 'saved'"
        :aria-label="t('home.credentialSource')"
        :options="[
          { id: 'ask', label: t('home.askOnConnect') },
          { id: 'saved', label: t('home.useKeychain') },
        ]"
        @update:model-value="chooseSource"
      />
    </div>
    <template v-if="credential === null">
      <div v-if="needsUsername" class="grid min-w-0 gap-1">
        <Label :for="'conn-user-' + suffix">{{
          protocol === 'rdp'
            ? t('desktop.username')
            : protocol === 'vnc'
              ? t('desktop.vncUser')
              : t('secret.username')
        }}</Label>
        <Input
          :id="'conn-user-' + suffix"
          v-model="username"
          :disabled="disabled"
          :required="protocol !== 'vnc'"
          :placeholder="protocol === 'rdp' ? t('home.windowsUserHint') : undefined"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
        />
      </div>
      <slot
        ><p class="text-xs text-muted-foreground">{{ t('home.askPasswordHelp') }}</p></slot
      >
    </template>
    <div v-else class="grid min-w-0 gap-1.5">
      <Label :for="'conn-keychain-' + suffix">{{ t('home.keychain') }}</Label>
      <div class="flex min-w-0 items-center gap-2">
        <Select
          :model-value="credential"
          :disabled="disabled"
          @update:model-value="value => chooseCredential(String(value))"
        >
          <SelectTrigger :id="'conn-keychain-' + suffix" class="min-w-0 flex-1" name="credential">
            <SelectValue :placeholder="t('home.chooseCredential')" />
          </SelectTrigger>
          <SelectContent>
            <SelectItem v-for="key in passwords" :key="key.id" :value="key.id">
              {{ key.name }} · {{ key.username }}
            </SelectItem>
          </SelectContent>
        </Select>
        <Button
          :id="'create-key-' + suffix"
          type="button"
          variant="outline"
          class="shrink-0 gap-1 px-2"
          :disabled="disabled"
          :aria-label="t('home.addKeychain')"
          @click="create"
          ><Plus :size="15" aria-hidden="true" />{{ t('home.createCredential') }}</Button
        >
      </div>
      <p v-if="credential && !selected" role="alert" class="text-xs text-destructive-text">
        {{ t('desktop.missing') }}
      </p>
      <p v-else-if="selected" class="text-xs text-muted-foreground">
        {{ t(needsUsername ? 'home.linkedAccountHelp' : 'home.linkedPasswordHelp') }}
      </p>
    </div>
  </fieldset>
  <KeychainDialog ref="dialog" @saved="chooseCredential" @close-auto-focus="returnFocus" />
</template>
<style scoped>
.login-source :deep(.segmented) {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.login-source :deep(.segmented button) {
  font-size: 13px;
  min-height: 30px;
  padding: 4px;
  white-space: normal;
  line-height: 1.25;
}
.login-source :deep([role='combobox'] > span) {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
@media (pointer: coarse) {
  .login-source :deep(button),
  .login-source :deep(input) {
    min-height: 44px;
  }
}
</style>
