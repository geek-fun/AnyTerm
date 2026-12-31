<template>
  <AppProvider>
    <RouterView />
    <SshAuthDialog />
    <MobileAccount v-if="PLATFORM_ACCOUNT_ENABLED && touchTerminal && !isOhos" />
  </AppProvider>
</template>

<script setup lang="ts">
import { PLATFORM_ACCOUNT_ENABLED } from '@/common/account';
import { useMobileNavigation } from '@/composables/useMobileNavigation';
import { touchTerminal, isOhos } from '@/composables/usePlatform';
import MobileAccount from '@/mobile/MobileAccount.vue';
import { useI18n } from 'vue-i18n';
import { toast } from 'vue-sonner';
import { useUpdateStore } from '@/store/updateStore';
import SshAuthDialog from '@/views/ssh/components/ssh-auth-dialog.vue';
import AppProvider from './components/AppProvider.vue';

useMobileNavigation();
const { t } = useI18n();
const route = useRoute();
const router = useRouter();
const updater = useUpdateStore();

watch(
  () => updater.update?.version,
  version => {
    if (!version) {
      toast.dismiss('app-update');
      return;
    }
    if (route.name === 'Settings' && route.query.section === 'about') return;

    toast.info(t('updates.available', { version }), {
      id: 'app-update',
      action: {
        label: t('updates.view'),
        onClick: () => void router.push({ name: 'Settings', query: { section: 'about' } }),
      },
    });
  },
);
</script>
