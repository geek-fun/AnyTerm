<template>
  <div class="grid gap-4">
    <div class="grid gap-1.5">
      <Label for="conn-group">{{ $t('hostLibrary.group') }}</Label>
      <Input
        id="conn-group"
        v-model="group"
        list="conn-groups"
        :disabled="disabled"
        :placeholder="$t('hostLibrary.ungrouped')"
      />
      <datalist id="conn-groups">
        <option v-for="name in groups" :key="name" :value="name" />
      </datalist>
    </div>
    <div class="grid gap-1.5">
      <Label for="conn-tags">{{ $t('hostLibrary.tags') }}</Label>
      <Input
        id="conn-tags"
        v-model="tags"
        :disabled="disabled"
        :placeholder="$t('hostLibrary.tagsPlaceholder')"
        aria-describedby="conn-tags-help"
      />
      <p id="conn-tags-help" class="text-xs text-muted-foreground">
        {{ $t('hostLibrary.tagsHelp') }}
      </p>
    </div>
    <div class="grid grid-cols-2 gap-3">
      <div class="min-w-0 grid gap-1.5">
        <Label for="conn-icon">{{ $t('hostLibrary.icon') }}</Label>
        <Select v-model="icon" :disabled="disabled">
          <SelectTrigger id="conn-icon"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="(glyph, name) in hostIcons" :key="name" :value="name">
              <span class="inline-flex items-center gap-2">
                <component :is="glyph" :size="14" aria-hidden="true" />
                {{ $t(`hostLibrary.icons.${name}`) }}
              </span>
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
      <div class="min-w-0 grid gap-1.5">
        <Label for="conn-color">{{ $t('hostLibrary.color') }}</Label>
        <Select v-model="color" :disabled="disabled">
          <SelectTrigger id="conn-color"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem value="default">{{ $t('hostLibrary.defaultColor') }}</SelectItem>
            <SelectItem v-for="name in hostColors" :key="name" :value="name">
              <span class="inline-flex items-center gap-2">
                <span class="host-color-swatch" :data-host-color="name" aria-hidden="true" />
                {{ $t(`hostLibrary.colors.${name}`) }}
              </span>
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import { Input } from '@/components/ui/input';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { hostColors, hostIcons } from '@/common/hostMarkers';

defineProps<{ groups: string[]; disabled: boolean }>();
const group = defineModel<string>('group', { required: true });
const tags = defineModel<string>('tags', { required: true });
const color = defineModel<string>('color', { required: true });
const icon = defineModel<string>('icon', { required: true });
</script>
