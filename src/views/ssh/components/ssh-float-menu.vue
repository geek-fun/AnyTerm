<template>
  <Button
    class="fixed bottom-10 right-10 size-10 rounded-full shadow-lg"
    size="icon"
    @click="addSsh"
  >
    <Plus class="size-5" />
  </Button>
</template>

<script setup lang="ts">
import { Plus } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';

const emits = defineEmits(['add-ssh']);
const addSsh = () => {
  emits('add-ssh');
};
</script>
