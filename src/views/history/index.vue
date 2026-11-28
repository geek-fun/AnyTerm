<template>
  <div class="h-full w-full flex">
    <div class="w-52 flex flex-col border-r border-border">
      <HistoryEmpty />
    </div>
    <div class="flex-1 w-0">history</div>
  </div>
</template>

<script setup lang="ts">
import HistoryEmpty from './components/history-empty.vue';
</script>
