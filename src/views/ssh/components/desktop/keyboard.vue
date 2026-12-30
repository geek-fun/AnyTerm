<script setup lang="ts">
import { ref, watch } from 'vue';
import { Keyboard } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { keysym, scanCode, type InputEvent } from './protocol';

const props = defineProps<{ active: boolean; sharing: boolean; rdp: boolean }>();
const emit = defineEmits<{ input: [events: InputEvent[]] }>();
const open = ref(false);
const text = ref('');
const special = ['Escape', 'Tab', 'Backspace', 'Enter'];
const pair = (symbol: number, scan?: number): InputEvent[] =>
  [true, false].map(down => ({ kind: 'key', keysym: symbol, scan, down }));

watch(
  () => props.active,
  active => {
    if (!active) open.value = false;
  },
);
watch(open, value => {
  if (!value) text.value = '';
});
const press = (key: string) => {
  const symbol = keysym(new KeyboardEvent('keydown', { key }));
  if (props.active && symbol) emit('input', pair(symbol, scanCode(key)));
};
const send = () => {
  if (!props.active || !text.value || text.value.length > 256) return;
  const events = [...text.value].flatMap(key => {
    const symbol = keysym(new KeyboardEvent('keydown', { key }));
    return symbol ? pair(symbol) : [];
  });
  emit('input', events);
  text.value = '';
};
const latin1Only = () => [...text.value].every(c => c.codePointAt(0)! <= 255);
const copy = () => {
  if (!props.active || !props.sharing || !text.value) return;
  emit('input', [{ kind: 'clipboard', text: text.value }]);
  text.value = '';
};
</script>
<template>
  <Popover :open="active && open" @update:open="open = active && $event">
    <PopoverTrigger as-child>
      <Button
        variant="ghost"
        size="icon-sm"
        :disabled="!active"
        :aria-label="$t('desktop.keyboard')"
      >
        <Keyboard :size="16" aria-hidden="true" />
      </Button>
    </PopoverTrigger>
    <PopoverContent align="end" class="grid w-[min(360px,calc(100vw-16px))] gap-2 p-3">
      <Input
        v-model="text"
        :aria-label="$t('desktop.keyboard')"
        :placeholder="$t('desktop.typeText')"
        autocomplete="off"
        autocapitalize="off"
        :spellcheck="false"
        maxlength="256"
        @keydown.esc="open = false"
        @keydown.stop
      />
      <!-- Keep focus in the editor so ArkWeb does not resize the keyboard between taps. -->
      <div class="flex flex-wrap gap-1" @mousedown.prevent>
        <Button v-for="key in special" :key="key" variant="outline" size="sm" @click="press(key)">{{
          key === 'Escape' ? 'Esc' : key
        }}</Button>
      </div>
      <div class="flex flex-wrap justify-end gap-2" @mousedown.prevent>
        <Button
          v-if="sharing"
          variant="outline"
          :disabled="!text || (!rdp && !latin1Only())"
          @click="copy"
          >{{ $t('desktop.sendClipboard') }}</Button
        >
        <Button :disabled="!text" @click="send">{{ $t('desktop.sendText') }}</Button>
      </div>
    </PopoverContent>
  </Popover>
</template>
