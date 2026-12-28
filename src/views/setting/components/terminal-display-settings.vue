<script setup lang="ts">
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import { useAppStore } from '@/store';
import {
  displayDefaults,
  displayLimits,
  normalizeDisplay,
  terminalFont,
  defaultAnsi,
} from '@/common/terminalDisplay';

const app = useAppStore();
const display = computed(() => app.terminalDisplay);
const family = ref(display.value.family);
const invalid = computed(
  () => normalizeDisplay({ family: family.value }).family !== family.value.trim(),
);
const change = (key: keyof typeof displayLimits, value: string | number) => {
  const [min, max] = displayLimits[key];
  if (value !== '' && +value >= min && +value <= max)
    app.terminalDisplay = normalizeDisplay({ ...display.value, [key]: +value });
};
const reset = () => {
  family.value = '';
  app.terminalDisplay = { ...displayDefaults };
};
</script>

<template>
  <section class="preference-section" aria-labelledby="terminal-display">
    <div class="heading">
      <h3 id="terminal-display">{{ $t('terminalDisplay.title') }}</h3>
      <Button variant="ghost" size="sm" @click="reset">{{ $t('terminalDisplay.reset') }}</Button>
    </div>
    <div
      class="preview"
      aria-hidden="true"
      :style="{
        fontFamily: terminalFont(display.family),
        fontSize: display.fontSize + 'px',
        lineHeight: display.lineHeight,
        letterSpacing: display.letterSpacing + 'px',
      }"
    >
      <div>
        <span :style="{ color: defaultAnsi.green }">dev@lab</span>:<span
          :style="{ color: defaultAnsi.blue }"
          >~/src</span
        >$ git status
      </div>
      <div>0O 1lI · 中文 · 🦀 · <span :style="{ color: defaultAnsi.yellow }">main</span></div>
    </div>
    <label for="terminal-family">{{ $t('terminalDisplay.family') }}</label>
    <Input
      id="terminal-family"
      v-model="family"
      maxlength="80"
      :placeholder="$t('terminalDisplay.fallback')"
      :aria-invalid="invalid"
      aria-describedby="font-help"
      @update:model-value="
        v => {
          const name = String(v).trim();
          if (normalizeDisplay({ family: name }).family === name) app.terminalDisplay.family = name;
        }
      "
    />
    <p
      id="font-help"
      class="subtle"
      :role="invalid ? 'alert' : undefined"
      :class="{ 'text-destructive-text': invalid }"
    >
      {{ $t(invalid ? 'terminalDisplay.invalid' : 'terminalDisplay.help') }}
    </p>
    <div class="metrics">
      <label v-for="([min, max, step], key) of displayLimits" :key="key">
        {{ $t('terminalDisplay.' + key) }}
        <Input
          type="number"
          :min="min"
          :max="max"
          :step="step"
          :model-value="display[key]"
          @change="
            change(key, ($event.target as HTMLInputElement).value);
            ($event.target as HTMLInputElement).value = String(display[key]);
          "
        />
      </label>
    </div>
    <label class="heading">
      {{ $t('terminalDisplay.width') }}
      <select
        v-model="app.terminalDisplay.width"
        class="ui-field border rounded-md bg-background px-2 h-9"
      >
        <option value="15-graphemes">{{ $t('terminalDisplay.graphemes') }}</option>
        <option value="15">Unicode 15</option>
        <option value="6">Unicode 6</option>
      </select>
    </label>
    <p class="subtle">{{ $t('terminalDisplay.widthHelp') }}</p>
  </section>
</template>

<style scoped>
.heading {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}
h3 {
  font-weight: 600;
}
.metrics {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(132px, 100%), 1fr));
  gap: 12px;
}
.metrics label {
  display: grid;
  align-content: end;
  gap: 6px;
}
.preview {
  background: hsl(var(--terminal-background));
  color: hsl(var(--terminal-foreground));
  border-radius: 6px;
  padding: 14px;
  white-space: nowrap;
  overflow: auto;
  min-width: 0;
}
.subtle {
  font-size: 12px;
  color: hsl(var(--muted-foreground));
}
.subtle.text-destructive {
  color: hsl(var(--destructive));
}
</style>
