<template>
  <div class="h-full w-full flex">
    <the-aside />
    <div class="flex-1 w-0">
      <router-main />
    </div>
  </div>
</template>

<script setup lang="ts">
import TheAside from './components/the-aside.vue';
import RouterMain from '../components/RouterMain.vue';
</script>
