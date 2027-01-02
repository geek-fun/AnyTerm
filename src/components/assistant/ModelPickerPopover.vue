<template>
  <Popover v-model:open="open">
    <PopoverTrigger as-child>
      <button
        type="button"
        class="model-trigger ui-pressable"
        :disabled="disabled"
        :aria-label="$t('assistant.chooseModel')"
        :title="selectionLabel"
        :aria-description="selectionLabel"
      >
        <ProviderIcon :kind="activeProvider?.kind" />
        <span class="model-trigger__name">{{ activeModelLabel }}</span>
        <span v-if="showReasoningSuffix" class="model-trigger__effort">
          {{ $t(reasoningEffortLabelKey(effectiveReasoning)) }}
        </span>
        <ChevronDown
          :size="12"
          class="model-trigger__arrow shrink-0 opacity-65"
          aria-hidden="true"
        />
      </button>
    </PopoverTrigger>
    <PopoverContent
      align="end"
      side="top"
      :side-offset="8"
      class="model-popover w-[300px] max-w-[calc(100vw-24px)] p-0"
    >
      <div class="model-popover__header">
        <span class="truncate text-xs font-medium text-foreground">
          {{ activeProvider?.name || $t('assistant.provider') }}
        </span>
        <RouterLink
          class="model-popover__manage"
          :to="{ name: 'Settings', query: { section: 'assistant' } }"
          @click="open = false"
        >
          {{ $t('assistant.manageProviders') }}
          <ChevronRight :size="13" aria-hidden="true" />
        </RouterLink>
      </div>

      <div class="model-popover__search">
        <Search :size="13" class="shrink-0 text-muted-foreground" aria-hidden="true" />
        <input
          v-model="search"
          type="search"
          class="model-popover__search-input"
          :placeholder="$t('assistant.searchModels')"
          :aria-label="$t('assistant.searchModels')"
        />
      </div>

      <div class="model-popover__list" role="listbox" :aria-label="$t('assistant.models')">
        <template v-if="recentEntries.length && !search.trim()">
          <p class="model-popover__group-label">{{ $t('assistant.recentModels') }}</p>
          <button
            v-for="item in recentEntries"
            :key="`recent-${item.provider.id}-${item.model.name}`"
            type="button"
            role="option"
            :aria-selected="isSelected(item.provider.id, item.model.name)"
            class="model-popover__item ui-pressable"
            :class="{
              'model-popover__item--active': isSelected(item.provider.id, item.model.name),
            }"
            @click="choose(item.provider.id, item.model.name)"
          >
            <ProviderIcon :kind="item.provider.kind" />
            <span class="min-w-0 flex-1 truncate">{{
              item.model.displayName || item.model.name
            }}</span>
            <span class="model-popover__item-meta">
              <span class="truncate text-[11px] text-muted-foreground">{{
                item.provider.name
              }}</span>
              <Check
                v-if="isSelected(item.provider.id, item.model.name)"
                :size="14"
                class="shrink-0 text-primary-text"
                aria-hidden="true"
              />
            </span>
          </button>
        </template>

        <template v-for="group in groupedProviders" :key="group.provider.id">
          <p class="model-popover__group-label">{{ group.provider.name }}</p>
          <button
            v-for="item in group.models"
            :key="`${group.provider.id}-${item.name}`"
            type="button"
            role="option"
            :aria-selected="isSelected(group.provider.id, item.name)"
            :aria-description="group.provider.name"
            class="model-popover__item ui-pressable"
            :class="{ 'model-popover__item--active': isSelected(group.provider.id, item.name) }"
            @click="choose(group.provider.id, item.name)"
          >
            <ProviderIcon :kind="group.provider.kind" />
            <span class="min-w-0 flex-1 truncate">{{ item.displayName || item.name }}</span>
            <Check
              v-if="isSelected(group.provider.id, item.name)"
              :size="14"
              class="shrink-0 text-primary-text"
              aria-hidden="true"
            />
          </button>
        </template>

        <p
          v-if="!groupedProviders.length && (search.trim() || !recentEntries.length)"
          class="px-3 py-4 text-center text-xs text-muted-foreground"
        >
          {{ $t('assistant.noMatchingModels') }}
        </p>
      </div>

      <div v-if="activeReasoningStops.length" class="model-popover__reasoning">
        <div class="model-popover__reasoning-header">
          <div class="flex items-baseline gap-1.5">
            <span class="text-xs text-muted-foreground">{{ $t('assistant.reasoning') }}</span>
            <span
              class="text-xs font-semibold"
              :class="effectiveReasoning === 'auto' ? 'text-muted-foreground' : 'text-primary-text'"
            >
              {{ $t(reasoningEffortLabelKey(effectiveReasoning)) }}
            </span>
          </div>
          <Tooltip>
            <TooltipTrigger as-child>
              <button
                type="button"
                class="model-popover__reset ui-pressable"
                :disabled="effectiveReasoning === 'auto'"
                :aria-label="$t('assistant.resetReasoning')"
                @click="updateReasoning('auto')"
              >
                <RotateCcw :size="13" aria-hidden="true" />
              </button>
            </TooltipTrigger>
            <TooltipContent>{{ $t('assistant.resetReasoning') }}</TooltipContent>
          </Tooltip>
        </div>
        <ReasoningEffortSlider
          :model-value="effectiveReasoning"
          :stops="activeReasoningStops"
          :aria-label="$t('assistant.reasoning')"
          @update:model-value="updateReasoning"
        />
      </div>
    </PopoverContent>
  </Popover>
</template>

<script setup lang="ts">
import { Check, ChevronDown, ChevronRight, RotateCcw, Search } from 'lucide-vue-next';
import { computed, ref, watch } from 'vue';
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';
import ProviderIcon from './ProviderIcon.vue';
import ReasoningEffortSlider from './ReasoningEffortSlider.vue';
import {
  assistantProviders,
  reasoningEffortLabelKey,
  recentModels,
  rememberRecentModel,
  snapReasoningEffort,
  type AssistantModelEntry,
  type AssistantProviderProfile,
  type ReasoningEffort,
} from '@/common/assistant';
import { useLang } from '@/lang';

const props = withDefaults(
  defineProps<{
    providerId: string;
    model: string;
    reasoningEffort: ReasoningEffort;
    disabled?: boolean;
  }>(),
  {
    disabled: false,
  },
);

const emit = defineEmits<{
  select: [payload: { providerId: string; model: string; reasoningEffort: ReasoningEffort }];
  'update:reasoningEffort': [value: ReasoningEffort];
}>();

const { t } = useLang();
const open = ref(false);
const search = ref('');

const enabledProviders = computed(() =>
  assistantProviders.value.filter(provider => provider.enabled),
);

const activeProvider = computed(() =>
  props.providerId
    ? enabledProviders.value.find(provider => provider.id === props.providerId)
    : (enabledProviders.value.find(provider => provider.isDefault) ?? enabledProviders.value[0]),
);

const providerModels = (provider: AssistantProviderProfile): AssistantModelEntry[] => {
  const enabled = provider.models.filter(item => item.enabled);
  if (provider.models.length) return enabled;
  if (!provider.selectedModel) return [];
  return [
    {
      providerId: provider.id,
      name: provider.selectedModel,
      displayName: null,
      enabled: true,
      manual: true,
      supportsReasoning: null,
      reasoningEffort: 'auto',
      reasoningStops: [],
    },
  ];
};

const activeModelEntry = computed(() => {
  const provider = activeProvider.value;
  if (!provider) return null;
  const targetName = props.model || provider.selectedModel;
  return providerModels(provider).find(item => item.name === targetName) ?? null;
});

const activeModelLabel = computed(
  () =>
    activeModelEntry.value?.displayName ||
    activeModelEntry.value?.name ||
    t('assistant.chooseModel'),
);

const selectionLabel = computed(() =>
  activeProvider.value
    ? [activeProvider.value.name, activeModelLabel.value].join(' · ')
    : activeModelLabel.value,
);

const activeReasoningStops = computed<ReasoningEffort[]>(
  () => activeModelEntry.value?.reasoningStops ?? [],
);

const effectiveReasoning = computed<ReasoningEffort>(() =>
  snapReasoningEffort(props.reasoningEffort, activeReasoningStops.value),
);

const showReasoningSuffix = computed(
  () => activeReasoningStops.value.length > 0 && effectiveReasoning.value !== 'auto',
);

const groupedProviders = computed(() => {
  const query = search.value.trim().toLowerCase();
  return enabledProviders.value
    .map(provider => {
      const models = providerModels(provider).filter(item => {
        if (!query)
          return !recentEntries.value.some(
            recent => recent.provider.id === provider.id && recent.model.name === item.name,
          );
        return (
          item.name.toLowerCase().includes(query) ||
          (item.displayName?.toLowerCase().includes(query) ?? false) ||
          provider.name.toLowerCase().includes(query)
        );
      });
      return { provider, models };
    })
    .filter(group => group.models.length > 0);
});

const recentEntries = computed(() => {
  const items: { provider: AssistantProviderProfile; model: AssistantModelEntry }[] = [];
  for (const recent of recentModels.value) {
    const provider = enabledProviders.value.find(p => p.id === recent.providerId);
    if (!provider) continue;
    const model = providerModels(provider).find(m => m.name === recent.model);
    if (model) items.push({ provider, model });
  }
  return items.length >= 2 ? items.slice(0, 4) : [];
});

const isSelected = (providerId: string, modelName: string) =>
  (props.providerId || activeProvider.value?.id) === providerId &&
  (props.model || activeProvider.value?.selectedModel) === modelName;

const choose = (providerId: string, modelName: string) => {
  const provider = enabledProviders.value.find(p => p.id === providerId);
  const entry = provider ? providerModels(provider).find(m => m.name === modelName) : null;
  if (!entry) return;
  const nextStops = entry.reasoningStops ?? [];
  const baseEffort =
    props.reasoningEffort !== 'auto'
      ? snapReasoningEffort(props.reasoningEffort, nextStops)
      : (entry?.reasoningEffort ?? 'auto');
  rememberRecentModel(providerId, modelName);
  emit('select', { providerId, model: modelName, reasoningEffort: baseEffort });
  open.value = false;
};

const updateReasoning = (value: ReasoningEffort) => {
  emit('update:reasoningEffort', value);
};

watch(open, isOpen => {
  if (!isOpen) search.value = '';
});
</script>

<style scoped>
.model-trigger {
  display: inline-flex;
  min-width: 0;
  max-width: 36%;
  height: var(--action-size);
  flex: 0 0 auto;
  align-items: center;
  justify-content: center;
  gap: 4px;
  border-radius: 8px;
  padding-inline: 6px;
  color: hsl(var(--foreground));
}
.model-trigger:hover:not(:disabled) {
  background: var(--list-hover-bg);
}
.model-trigger:disabled {
  opacity: 0.55;
}
.model-trigger__name {
  max-width: 180px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-weight: 500;
}
.model-trigger__effort {
  color: hsl(var(--muted-foreground));
  white-space: nowrap;
}
@container assistant (max-width: 519px) {
  .model-trigger {
    max-width: min(30%, 88px);
    padding-inline: 4px;
  }
  .model-trigger__effort {
    display: none;
  }
}
@container assistant (max-width: 339px) {
  .model-trigger {
    width: var(--action-size);
  }
  .model-trigger__name,
  .model-trigger__arrow {
    display: none;
  }
}

.model-popover {
  overflow: hidden;
}

.model-popover__header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-bottom: 1px solid hsl(var(--border));
  padding: 9px 12px;
}

.model-popover__manage {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  font-size: 12px;
  color: hsl(var(--primary-text));
  white-space: nowrap;
}

.model-popover__manage:hover {
  text-decoration: underline;
  text-underline-offset: 2px;
}

.model-popover__search {
  display: flex;
  align-items: center;
  gap: 6px;
  border-bottom: 1px solid hsl(var(--border));
  padding: 7px 12px;
}

.model-popover__search-input {
  width: 100%;
  border: 0;
  background: transparent;
  font-size: 12px;
  color: hsl(var(--foreground));
  outline: none;
}

.model-popover__search-input::placeholder {
  color: hsl(var(--muted-foreground));
}

.model-popover__list {
  max-height: 220px;
  overflow-y: auto;
  padding: 4px;
}

.model-popover__group-label {
  overflow-wrap: anywhere;
  padding: 6px 8px 3px;
  font-size: 11px;
  font-weight: 600;
  color: hsl(var(--muted-foreground));
}

.model-popover__item {
  display: flex;
  width: 100%;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  border-radius: 6px;
  padding: 6px 8px;
  font-size: 12.5px;
  text-align: start;
  color: hsl(var(--foreground));
}

.model-popover__item:hover {
  background: var(--list-hover-bg);
}

.model-popover__item--active {
  background: var(--list-active-bg);
  font-weight: 550;
}

.model-popover__item-meta {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 110px;
}

.model-popover__reasoning {
  display: grid;
  gap: 8px;
  border-top: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  padding: 10px 12px 12px;
}

.model-popover__reasoning-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.model-popover__reset {
  display: inline-flex;
  height: 22px;
  width: 22px;
  align-items: center;
  justify-content: center;
  border-radius: 5px;
  color: hsl(var(--muted-foreground));
}

.model-popover__reset:hover:not(:disabled) {
  background: hsl(var(--accent));
  color: hsl(var(--foreground));
}

.model-popover__reset:disabled {
  opacity: 0.35;
  cursor: default;
}

.model-popover__reset:focus-visible {
  outline: 2px solid hsl(var(--ring));
  outline-offset: 1px;
}
</style>
