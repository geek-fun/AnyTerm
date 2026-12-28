<script setup lang="ts">
import { LockKeyhole } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { useVaultStore } from '@/store/vaultStore';
import VaultForm from '@/views/setting/components/vault-form.vue';

const vault = useVaultStore();
const recovering = ref(false);
const gate = ref<HTMLDialogElement>();
onMounted(() => {
  document.body.setAttribute('data-workspace-locked', '');
  const dialog = gate.value;
  if (!dialog) return;
  if (dialog.showModal) dialog.showModal();
  else dialog.setAttribute('open', '');
  dialog.querySelector('input')?.focus();
});
onBeforeUnmount(() => {
  document.body.removeAttribute('data-workspace-locked');
  gate.value?.close?.();
});
</script>

<template>
  <Teleport to="body">
    <dialog
      ref="gate"
      class="workspace-gate"
      aria-labelledby="workspace-locked"
      @cancel.prevent
      @keydown.stop
      @focusin.stop
      @pointerdown.stop
      @click.stop
    >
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
    </dialog>
  </Teleport>
</template>

<style scoped>
/* Body portals are siblings of the workspace. Keep their drafts mounted while
   the native modal makes all other content inert, including future portals. */
:global(body[data-workspace-locked] > :not(.workspace-gate)) {
  display: none !important;
}
.workspace-gate[open] {
  position: fixed;
  inset: 0;
  display: flex;
  width: 100%;
  height: 100%;
  max-width: none;
  max-height: none;
  border: 0;
  margin: 0;
  background: hsl(var(--background));
  color: inherit;
  pointer-events: auto;
  padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom);
}

.workspace-unlock {
  /* Keep the submit button still while WKWebView resizes for the keyboard. */
  margin-block-start: clamp(0px, 25svh - 120px, 180px);
}
.workspace-unlock :deep(:is(input, button)) {
  min-height: 44px;
}
</style>
