<template>
  <div class="w-4/5 mx-auto pt-[15%] flex-col-center text-muted-foreground">
    <FileSearch class="size-12" />
    <div class="text-lg font-semibold my-2.5">{{ $t('history.empty') }}</div>
    <div class="text-center text-sm">{{ $t('history.emptyDesc') }}</div>
  </div>
</template>

<script lang="ts" setup>
import { FileSearch } from 'lucide-vue-next';
</script>
