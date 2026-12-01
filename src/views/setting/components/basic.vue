<template>
  <div class="appearance-settings">
    <fieldset>
      <legend>{{ $t('setting.theme') }}</legend>
      <RadioGroup
        :model-value="String(appStore.themeType)"
        class="setting-options"
        @update:model-value="setTheme"
      >
        <Label v-for="item in themes" :key="item.value">
          <RadioGroupItem :value="item.value" />
          {{ $t(item.label) }}
        </Label>
      </RadioGroup>
    </fieldset>
    <fieldset>
      <legend>{{ $t('setting.language') }}</legend>
      <RadioGroup
        :model-value="appStore.languageType"
        class="setting-options"
        @update:model-value="setLanguage"
      >
        <Label v-for="item in languages" :key="item.value">
          <RadioGroupItem :value="item.value" />
          {{ item.label ?? $t('setting.auto') }}
        </Label>
      </RadioGroup>
    </fieldset>
  </div>
</template>

<script setup lang="ts">
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group';
import { Label } from '@/components/ui/label';
import { useAppStore } from '@/store';
import { lang } from '@/lang';

const appStore = useAppStore();
const themes = [
  { value: '0', label: 'setting.auto' },
  { value: '1', label: 'setting.dark' },
  { value: '2', label: 'setting.light' },
];
const languages = [
  { value: 'auto' },
  { value: 'zhCN', label: '简体中文' },
  { value: 'enUS', label: 'English' },
];

function setTheme(value: unknown) {
  appStore.setThemeType(Number(value));
}

function setLanguage(value: unknown) {
  appStore.setLanguageType(String(value));
  lang.global.locale.value = appStore.languageName;
}
</script>

<style scoped>
.appearance-settings {
  display: grid;
  gap: 20px;
}

.appearance-settings legend {
  margin-block-end: 10px;
  font-size: 15px;
  font-weight: 630;
}

.setting-options {
  display: flex;
  flex-wrap: wrap;
  gap: 7px 15px;
}

.setting-options label {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  padding-block: 3px;
  font-weight: 400;
}
</style>
