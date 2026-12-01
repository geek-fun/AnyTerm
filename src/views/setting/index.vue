<template>
  <section>
    <header class="page-header">
      <h1>{{ $t('navigation.settings') }}</h1>
    </header>
    <div class="settings-content">
      <BasicSetting />
      <section class="about">
        <h2>{{ $t('setting.about') }}</h2>
        <Button variant="link" class="px-0" @click="openRepository">
          {{ $t('aside.github') }} <ArrowUpRight :size="14" aria-hidden="true" />
        </Button>
      </section>
    </div>
  </section>
</template>

<script setup lang="ts">
import { ArrowUpRight } from 'lucide-vue-next';
import { openUrl } from '@tauri-apps/plugin-opener';
import { Button } from '@/components/ui/button';
import BasicSetting from './components/basic.vue';

const openRepository = () => openUrl('https://github.com/geek-fun/AnyTerm');
</script>

<style scoped>
.settings-content {
  display: grid;
  max-width: 650px;
  gap: 24px;
  padding: 20px var(--page-gutter);
}

.about {
  border-block-start: 1px solid hsl(var(--border));
  padding-block-start: 16px;
}

.about h2 {
  font-size: 15px;
  font-weight: 630;
}
</style>
