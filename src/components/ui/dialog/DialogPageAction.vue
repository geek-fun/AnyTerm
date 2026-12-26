<script setup lang="ts">
import { inject } from 'vue';
import { pageBarKey } from './page';

const bar = inject(pageBarKey);
</script>

<template>
  <Teleport v-if="bar" defer :to="'#' + bar + '-action'"><slot /></Teleport>
  <slot v-else />
</template>
