<script setup lang="ts">
import { ref, useTemplateRef } from 'vue';
import { Button } from '@/components/ui/button';
import { keysym, scanCode, type InputEvent } from './protocol';

const emit = defineEmits<{
  input: [events: InputEvent[]];
  hardware: [event: KeyboardEvent];
  close: [];
}>();
const field = useTemplateRef('field');
const modifier = ref('');
const composing = ref(false);
const extraKeys = [
  ['Escape', 'Esc'],
  ['Tab', 'Tab'],
  ['Control', 'Ctrl'],
  ['Alt', 'Alt'],
  ['ArrowLeft', '←'],
  ['ArrowUp', '↑'],
  ['ArrowDown', '↓'],
  ['ArrowRight', '→'],
  ['Delete', 'Del'],
];
const stroke = (key: string, code = key): InputEvent[] => {
  const symbol = keysym({ key, location: 0 });
  if (!symbol) return [];
  return [true, false].map(down => ({ kind: 'key', keysym: symbol, scan: scanCode(code), down }));
};
const typeKey = (key: string) => {
  if (!key || key === 'Unidentified') return;
  const code = modifier.value && /^[a-z]$/i.test(key) ? 'Key' + key.toUpperCase() : key;
  const events = stroke(key, code);
  if (!events.length) return;
  if (modifier.value) {
    const [down, up] = stroke(modifier.value, modifier.value + 'Left');
    events.unshift(down);
    events.push(up);
    modifier.value = '';
  }
  emit('input', events);
};
const shortcut = (key: string) => {
  if (key === 'Control' || key === 'Alt') {
    modifier.value = key === modifier.value ? '' : key;
  } else typeKey(key);
  focus();
};
// The leading space lets the software keyboard delete even with no local draft.
const reset = () => {
  if (field.value) {
    field.value.value = ' ';
    field.value.setSelectionRange(1, 1);
  }
};
const focus = () => {
  reset();
  field.value?.focus({ preventScroll: true });
};
const commit = (text: string) => {
  for (const char of text) typeKey(char === '\n' ? 'Enter' : char);
  reset();
};
let lastComposition: string | undefined;
const input = (event: Event) => {
  const edit = event as globalThis.InputEvent;
  if (composing.value || edit.isComposing) return;
  // Some WebViews follow compositionend with a final non-composing input.
  // Chromium may normalize an unsupported inputType to the empty string.
  if (
    edit.inputType === 'insertFromComposition' ||
    edit.inputType === 'insertCompositionText' ||
    (!edit.inputType && edit.data === lastComposition && lastComposition !== undefined)
  ) {
    reset();
    return;
  }
  if (edit.inputType === 'deleteContentBackward' || !field.value?.value) {
    typeKey('Backspace');
    reset();
  } else commit(field.value.value.replace(/^ /, ''));
};
const beforeInput = (event: globalThis.InputEvent) => {
  if (composing.value || event.isComposing) return;
  if (event.inputType === 'insertFromPaste') event.preventDefault();
};
const compositionEnd = (event: CompositionEvent) => {
  composing.value = false;
  lastComposition = event.data;
  commit(event.data);
  queueMicrotask(() => {
    lastComposition = undefined;
  });
};
const keydown = (event: KeyboardEvent) => {
  if (composing.value || event.isComposing || event.keyCode === 229) return;
  if (
    event.ctrlKey ||
    event.altKey ||
    event.metaKey ||
    ['Control', 'Alt', 'Meta'].includes(event.key)
  ) {
    event.preventDefault();
    emit('hardware', event);
    return;
  }
  if (
    event.key === 'Backspace' ||
    event.key === 'Enter' ||
    extraKeys.some(([k]) => k === event.key)
  ) {
    event.preventDefault();
    shortcut(event.key);
  }
};
const keyup = (event: KeyboardEvent) => {
  // Only the parent knows which physical keys are still held after a modifier is released.
  if (!event.isComposing && !composing.value) emit('hardware', event);
};
defineExpose({ focus });
</script>
<template>
  <div class="remote-keys" data-shortcut-input>
    <textarea
      ref="field"
      rows="1"
      :aria-label="$t('desktop.remoteKeyboard')"
      autocomplete="off"
      autocorrect="off"
      autocapitalize="off"
      :spellcheck="false"
      @paste.prevent.stop
      @drop.prevent.stop
      @keydown.stop="keydown"
      @keyup.stop="keyup"
      @compositionstart="composing = true"
      @compositionend="compositionEnd"
      @beforeinput="beforeInput"
      @input="input"
      @blur="emit('close')"
    />
    <Button
      v-for="[key, label] in extraKeys"
      :key="key"
      type="button"
      variant="ghost"
      :aria-label="key"
      :aria-pressed="key === 'Control' || key === 'Alt' ? modifier === key : undefined"
      :class="{ selected: modifier === key }"
      @pointerdown.prevent
      @mousedown.prevent
      @click="shortcut(key)"
    >
      {{ label }}
    </Button>
  </div>
</template>
<style scoped>
.remote-keys {
  display: flex;
  background: hsl(var(--chrome));
  overflow-x: auto;
  flex: none;
  position: relative;
}
textarea {
  position: absolute;
  width: 1px;
  height: 1px;
  opacity: 0;
  font-size: 16px;
  padding: 0;
}
.remote-keys .ui-button {
  min-width: 44px;
  height: 44px;
  flex: 1;
}
.selected {
  background: hsl(var(--accent));
}
</style>
