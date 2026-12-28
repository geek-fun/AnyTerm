<script setup lang="ts">
import { LockKeyhole } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { useVaultStore } from '@/store/vaultStore';
import VaultForm from '@/views/setting/components/vault-form.vue';

const vault = useVaultStore();
const recovering = ref(false);
</script>

<template>
  <section class="flex min-h-0 flex-1 overflow-auto p-4" aria-labelledby="workspace-locked">
    <div class="workspace-unlock mx-auto grid w-full max-w-sm self-start gap-4">
      <h2 id="workspace-locked" class="flex items-center gap-2 text-base font-semibold">
        <LockKeyhole :size="18" aria-hidden="true" />
        {{ $t(vault.status?.locked && !vault.suspended ? 'vault.locked' : 'vault.title') }}
      </h2>
      <template v-if="vault.error">
        <p role="alert" class="text-sm text-destructive-text">{{ $t('vault.unavailable') }}</p>
        <Button
          variant="outline"
          :disabled="vault.loading"
          :pending="vault.loading"
          :pending-label="$t('common.loading')"
          @click="vault.refresh()"
          >{{ $t('common.retry') }}</Button
        >
      </template>
      <p v-else-if="vault.suspended || !vault.status" role="status" class="text-sm">
        {{ $t('common.loading') }}
      </p>
      <template v-else-if="recovering">
        <p class="text-sm text-muted-foreground">{{ $t('vault.recoverHelp') }}</p>
        <VaultForm action="recover" @cancel="recovering = false" @done="recovering = false" />
      </template>
      <VaultForm
        v-else-if="vault.status?.hasPassphrase"
        action="unlock"
        @recover="recovering = true"
      />
      <Button v-else as-child>
        <RouterLink :to="{ name: 'Settings', query: { section: 'vault' } }">
          {{ $t('vault.unlock') }}
        </RouterLink>
      </Button>
    </div>
  </section>
</template>

<style scoped>
.workspace-unlock {
  /* Keep the submit button still while WKWebView resizes for the keyboard. */
  margin-block-start: clamp(0px, 25svh - 120px, 180px);
}
.workspace-unlock :deep(:is(input, button)) {
  min-height: 44px;
}
</style>
