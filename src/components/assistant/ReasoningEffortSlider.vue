<template>
  <div
    ref="trackRef"
    role="slider"
    :tabindex="disabled ? -1 : 0"
    :aria-label="ariaLabel || $t('assistant.reasoning')"
    :aria-valuemin="0"
    :aria-valuemax="Math.max(0, orderedStops.length - 1)"
    :aria-valuenow="activeIndex >= 0 ? activeIndex : undefined"
    :aria-valuetext="valueText"
    :aria-disabled="disabled || undefined"
    class="reasoning-slider"
    :class="{
      'reasoning-slider--auto': isAuto,
      'reasoning-slider--disabled': disabled,
      'reasoning-slider--dragging': dragging,
    }"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="onPointerUp"
    @pointercancel="onPointerUp"
    @keydown="onKeydown"
  >
    <div class="reasoning-slider__track">
      <div
        v-if="!isAuto && activeIndex >= 0"
        class="reasoning-slider__fill"
        :style="{ width: fillWidth }"
      />
      <div class="reasoning-slider__dots" aria-hidden="true">
        <span
          v-for="(stop, idx) in orderedStops"
          :key="stop"
          class="reasoning-slider__dot"
          :class="{
            'reasoning-slider__dot--passed': !isAuto && idx < activeIndex,
            'reasoning-slider__dot--active': !isAuto && idx === activeIndex,
          }"
          :style="{ left: stopPercent(idx) }"
          :title="$t(reasoningEffortLabelKey(stop))"
        />
      </div>
      <span
        v-if="!isAuto && activeIndex >= 0"
        class="reasoning-slider__thumb"
        aria-hidden="true"
        :style="{ left: stopPercent(activeIndex) }"
      />
    </div>
  </div>
</template>

<script setup lang="ts">
import { computed, ref } from 'vue';
import { reasoningEffortLabelKey, type ReasoningEffort } from '@/common/assistant';
import { useLang } from '@/lang';

const props = withDefaults(
  defineProps<{
    modelValue: ReasoningEffort;
    stops: readonly ReasoningEffort[];
    disabled?: boolean;
    ariaLabel?: string;
  }>(),
  {
    disabled: false,
    ariaLabel: '',
  },
);

const emit = defineEmits<{
  'update:modelValue': [value: ReasoningEffort];
}>();

const { t } = useLang();
const trackRef = ref<HTMLElement | null>(null);
const dragging = ref(false);

const orderedStops = computed(() =>
  props.stops.filter((stop): stop is Exclude<ReasoningEffort, 'auto'> => stop !== 'auto'),
);
const isAuto = computed(() => props.modelValue === 'auto');
const activeIndex = computed(() =>
  isAuto.value ? -1 : orderedStops.value.findIndex(stop => stop === props.modelValue),
);

const valueText = computed(() =>
  isAuto.value ? t('assistant.reasoningAutoDefault') : t(reasoningEffortLabelKey(props.modelValue)),
);

const stopFraction = (index: number) => {
  const count = orderedStops.value.length;
  if (count <= 1) return 1;
  return index / (count - 1);
};

// Keep dots and thumb cleanly inset by 14px (half of the 28px pill track height)
const stopPercent = (index: number) => {
  const frac = stopFraction(index);
  return `calc(14px + (100% - 28px) * ${frac})`;
};

const fillWidth = computed(() => {
  if (activeIndex.value < 0) return '0px';
  const frac = stopFraction(activeIndex.value);
  return `calc(28px + (100% - 28px) * ${frac})`;
});

const selectFromClientX = (clientX: number) => {
  const el = trackRef.value;
  const count = orderedStops.value.length;
  if (!el || count === 0) return;
  const rect = el.getBoundingClientRect();
  const inset = 14;
  const usable = Math.max(1, rect.width - inset * 2);
  const ratio = Math.min(1, Math.max(0, (clientX - rect.left - inset) / usable));
  const index = count === 1 ? 0 : Math.round(ratio * (count - 1));
  const next = orderedStops.value[index];
  if (next && next !== props.modelValue) {
    emit('update:modelValue', next);
  }
};

const onPointerDown = (event: PointerEvent) => {
  if (props.disabled || event.button !== 0) return;
  dragging.value = true;
  (event.currentTarget as HTMLElement)?.setPointerCapture?.(event.pointerId);
  selectFromClientX(event.clientX);
};

const onPointerMove = (event: PointerEvent) => {
  if (!dragging.value || props.disabled) return;
  selectFromClientX(event.clientX);
};

const onPointerUp = (event: PointerEvent) => {
  if (!dragging.value) return;
  dragging.value = false;
  try {
    (event.currentTarget as HTMLElement)?.releasePointerCapture?.(event.pointerId);
  } catch {
    // Pointer may already be released.
  }
};

const onKeydown = (event: KeyboardEvent) => {
  if (props.disabled || !orderedStops.value.length) return;
  const last = orderedStops.value.length - 1;
  if (event.key === 'ArrowRight' || event.key === 'ArrowUp') {
    event.preventDefault();
    const nextIdx = activeIndex.value < 0 ? 0 : Math.min(last, activeIndex.value + 1);
    emit('update:modelValue', orderedStops.value[nextIdx]);
  } else if (event.key === 'ArrowLeft' || event.key === 'ArrowDown') {
    event.preventDefault();
    const nextIdx = activeIndex.value < 0 ? last : Math.max(0, activeIndex.value - 1);
    emit('update:modelValue', orderedStops.value[nextIdx]);
  } else if (event.key === 'Home') {
    event.preventDefault();
    emit('update:modelValue', orderedStops.value[0]);
  } else if (event.key === 'End') {
    event.preventDefault();
    emit('update:modelValue', orderedStops.value[last]);
  } else if (event.key === 'Backspace' || event.key === 'Delete') {
    event.preventDefault();
    emit('update:modelValue', 'auto');
  }
};
</script>

<style scoped>
.reasoning-slider {
  position: relative;
  display: block;
  width: 100%;
  cursor: pointer;
  touch-action: none;
  user-select: none;
  border-radius: 9999px;
}

.reasoning-slider:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 2px;
}

.reasoning-slider--disabled {
  cursor: not-allowed;
  opacity: 0.5;
}

.reasoning-slider__track {
  position: relative;
  height: 28px;
  width: 100%;
  border-radius: 9999px;
  border: 1px solid hsl(var(--border));
  background: hsl(var(--muted));
  overflow: hidden;
}

.reasoning-slider__fill {
  position: absolute;
  inset-block: 0;
  inset-inline-start: 0;
  border-radius: 9999px;
  background: hsl(var(--ring));
}

.reasoning-slider__dots {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.reasoning-slider__dot {
  position: absolute;
  top: 50%;
  width: 5px;
  height: 5px;
  border-radius: 9999px;
  transform: translate(-50%, -50%);
  background: hsl(var(--muted-foreground) / 0.45);
}

.reasoning-slider__dot--passed {
  background: hsl(var(--background) / 0.55);
}

.reasoning-slider__dot--active {
  opacity: 0;
}

.reasoning-slider__thumb {
  position: absolute;
  top: 50%;
  width: 22px;
  height: 22px;
  border-radius: 9999px;
  transform: translate(-50%, -50%);
  background: hsl(var(--background));
  border: 1px solid hsl(var(--border));
  box-shadow: 0 1px 3px hsl(0 0% 0% / 0.22);
  pointer-events: none;
}

@media (prefers-reduced-motion: no-preference) {
  .reasoning-slider:not(.reasoning-slider--dragging) .reasoning-slider__fill {
    transition: width 120ms var(--motion-ease-out, ease-out);
  }
  .reasoning-slider:not(.reasoning-slider--dragging) .reasoning-slider__thumb {
    transition: left 120ms var(--motion-ease-out, ease-out);
  }
}
</style>
