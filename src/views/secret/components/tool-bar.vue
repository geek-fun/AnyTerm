<template>
  <div class="h-full w-full flex items-center border-b border-border">
    <Button class="m-3 h-8" @click="addSecret">{{ $t('secret.new') }}</Button>
  </div>
</template>

<script setup lang="ts">
import { Button } from '@/components/ui/button';

const emit = defineEmits(['newSecretEmit']);

const addSecret = () => {
  emit('newSecretEmit');
};
</script>
