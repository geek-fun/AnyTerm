<script setup lang="ts">
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';

defineProps<{ host: string; disabled: boolean; tunneled?: boolean }>();
const label = defineModel<string>('label', { required: true });
const address = defineModel<string | null | undefined>('address');
</script>

<template>
  <div class="grid gap-3 sm:grid-cols-2">
    <div class="grid gap-1.5">
      <Label for="connection-label">{{ $t('home.connectionLabel') }}</Label>
      <Input
        id="connection-label"
        v-model="label"
        :disabled="disabled"
        :placeholder="$t('home.connectionLabelPlaceholder')"
      />
    </div>
    <div class="grid gap-1.5">
      <Label for="connection-address">{{ $t('home.hostOverride') }}</Label>
      <Input
        id="connection-address"
        :model-value="tunneled ? '127.0.0.1' : (address ?? '')"
        :disabled="disabled || tunneled"
        :placeholder="host.trim() || $t('home.hostOverridePlaceholder')"
        spellcheck="false"
        @update:model-value="val => (address = String(val).trim() || null)"
      />
    </div>
  </div>
</template>
