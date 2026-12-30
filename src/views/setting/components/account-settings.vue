<template>
  <div class="account-settings">
    <p v-if="error" class="page-notice" role="alert">{{ $t(error) }}</p>
    <p v-if="!accountStatus && busy" role="status">{{ $t('account.checking') }}</p>
    <template v-else-if="accountStatus?.signedIn">
      <p role="status">{{ $t(accountStatus.ultimate ? 'account.active' : 'account.signedIn') }}</p>
      <p v-if="accountStatus.ultimate && accountStatus.expiresAt">
        {{
          $t('account.expires', { date: new Date(accountStatus.expiresAt).toLocaleDateString() })
        }}
      </p>
      <Button
        v-if="inAppAccount"
        variant="outline"
        class="justify-self-start"
        @click="showAccount($event, 'manage')"
        >{{ accountStatus.email || $t('mobileAccount.manage') }}</Button
      >
      <div class="account-actions">
        <Button variant="outline" type="button" :disabled="busy" @click="check">
          {{ $t(busy ? 'account.checking' : 'account.refresh') }}
        </Button>
        <Button variant="ghost" type="button" :disabled="busy" @click="signOut">
          {{ $t('account.signOut') }}
        </Button>
      </div>
    </template>
    <div v-else-if="inAppAccount" class="account-actions">
      <Button :disabled="busy" @click="showAccount($event, 'login')">{{
        $t('mobileAccount.login')
      }}</Button>
      <Button variant="outline" :disabled="busy" @click="showAccount($event, 'register')">{{
        $t('mobileAccount.register')
      }}</Button>
    </div>
    <template v-else>
      <p v-if="accountStatus?.signingIn" role="status">{{ $t('account.browserOpen') }}</p>
      <Button type="button" class="justify-self-start" :disabled="busy" @click="signIn">
        {{ $t(accountStatus?.signingIn ? 'account.openBrowser' : 'account.signIn') }}
      </Button>
    </template>
  </div>
</template>

<script setup lang="ts">
import { touchTerminal, isOhos } from '@/composables/usePlatform';
import { openAccount, signOutMobile, type AccountPage } from '@/mobile/account';
import { invoke } from '@tauri-apps/api/core';
import { accountErrorKey, accountStatus, refreshAccount } from '@/common/account';
import { Button } from '@/components/ui/button';

const inAppAccount = touchTerminal && !isOhos;
const showAccount = (event: MouseEvent, page: AccountPage) => {
  // WebKit does not focus buttons on tap. Give the dialog a return target.
  if (event.currentTarget instanceof HTMLElement)
    event.currentTarget.focus({ preventScroll: true });
  openAccount(page);
};

const busy = ref(false);
const localError = ref('');
const error = computed(() => {
  if (localError.value) return localError.value;
  return accountStatus.value?.error ? accountErrorKey(accountStatus.value.error) : '';
});

const action = async (work: () => Promise<void>) => {
  if (busy.value) return;
  busy.value = true;
  localError.value = '';
  try {
    await work();
  } catch (failure) {
    localError.value = accountErrorKey(failure);
  } finally {
    busy.value = false;
  }
};

const check = () => action(() => refreshAccount(true));
const signIn = () =>
  action(async () => {
    await invoke('start_anyterm_sign_in');
    await refreshAccount();
  });
const signOut = () =>
  action(async () => {
    if (inAppAccount) return signOutMobile(accountStatus.value?.handle);
    await invoke('sign_out_anyterm');
    await refreshAccount();
  });

onMounted(() => void action(() => refreshAccount()));
</script>

<style scoped>
.account-settings {
  display: grid;
  gap: 12px;
  max-width: 560px;
  padding: 16px var(--page-gutter);
}

.account-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
