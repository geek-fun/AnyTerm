<template>
  <div class="flex flex-col gap-8 max-w-xl">
    <div>
      <div class="font-semibold mb-3">{{ $t('setting.theme') }}</div>
      <div class="flex flex-wrap gap-3">
        <div
          v-for="item in themeTypeList"
          :key="item.type"
          class="w-32 cursor-pointer flex flex-col relative"
          @click="setThemeType(item.type)"
        >
          <div
            class="flex-center h-24 rounded-md border transition-shadow overflow-hidden"
            :class="activeType === item.type ? 'ring-2 ring-primary shadow-sm' : ''"
          >
            <component :is="item.icon" class="size-8 text-muted-foreground" />
          </div>
          <div
            class="h-8 leading-8 text-center text-sm"
            :class="activeType === item.type ? 'font-semibold' : ''"
          >
            {{ $t(`setting.${item.name}`) }}
            <span
              v-if="activeType === item.type"
              class="absolute top-1.5 right-1.5 flex-center size-5 rounded-full bg-primary"
            >
              <Check class="size-3.5 text-primary-foreground" />
            </span>
          </div>
        </div>
      </div>
    </div>
    <div>
      <div class="font-semibold mb-3">{{ $t('setting.language') }}</div>
      <RadioGroup v-model="langType" class="flex gap-6" @update:model-value="langTypeChange">
        <Label
          v-for="langItem in langTypeList"
          :key="langItem.type"
          class="flex items-center gap-2 font-normal cursor-pointer"
        >
          <RadioGroupItem :value="langItem.type" />
          {{ langItem.name === 'auto' ? $t('setting.auto') : langItem.name }}
        </Label>
      </RadioGroup>
    </div>
  </div>
</template>

<script setup lang="ts">
import { Monitor, Moon, Sun, Check } from 'lucide-vue-next';
import { RadioGroup, RadioGroupItem } from '@/components/ui/radio-group';
import { Label } from '@/components/ui/label';
import { useAppStore } from '../../../store';
import { lang } from '../../../lang';

const themeTypeList = [
  { type: 0, icon: Monitor, name: 'auto' },
  { type: 1, icon: Moon, name: 'dark' },
  { type: 2, icon: Sun, name: 'light' },
];
const langTypeList = [
  { type: 'auto', name: 'auto' },
  { type: 'zhCN', name: '简体中文' },
  { type: 'enUS', name: 'English' },
];

const appStore = useAppStore();
const activeType = ref(appStore.themeType);

const langType = ref(appStore.languageType);

const setThemeType = (type: number) => {
  activeType.value = type;
  appStore.setThemeType(type);
};

const langTypeChange = (value: unknown) => {
  const v = String(value);
  langType.value = v;
  appStore.setLanguageType(v);
  lang.global.locale.value = appStore.languageName;
};
</script>
