<template>
  <div class="keychain-controls">
    <Tooltip v-if="showAdd">
      <TooltipTrigger as-child>
        <Button
          id="home-add-keychain"
          type="button"
          variant="ghost"
          size="icon-sm"
          class="h-7 w-7 text-muted-foreground hover:text-foreground"
          :aria-label="$t('home.addKeychain')"
          @click="emit('add')"
        >
          <Plus :size="15" aria-hidden="true" />
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom">{{ $t('home.addKeychain') }}</TooltipContent>
    </Tooltip>
    <Tooltip>
      <TooltipTrigger as-child>
        <Button
          id="home-keychains-toggle"
          ref="toggleButton"
          type="button"
          variant="ghost"
          size="icon-sm"
          class="keychains-toggle relative h-7 w-7 text-muted-foreground hover:text-foreground"
          :aria-label="expanded ? $t('home.closeKeychains') : $t('home.keychains')"
          :aria-describedby="hasCountBadge ? 'home-keychain-count' : undefined"
          :aria-expanded="expanded"
          aria-controls="home-keychains"
          @click="emit('toggle', $event)"
        >
          <X v-if="expanded" :size="15" aria-hidden="true" />
          <KeyRound v-else :size="15" aria-hidden="true" />
          <span v-if="hasCountBadge" id="home-keychain-count" class="keychains-count-badge">
            {{ (count ?? 0) > 99 ? '99+' : count }}
          </span>
        </Button>
      </TooltipTrigger>
      <TooltipContent side="bottom">
        {{ expanded ? $t('home.closeKeychains') : $t('home.keychains') }}
      </TooltipContent>
    </Tooltip>
  </div>
</template>

<script setup lang="ts">
import { KeyRound, Plus, X } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Tooltip, TooltipContent, TooltipTrigger } from '@/components/ui/tooltip';

const props = defineProps<{
  expanded: boolean;
  showAdd?: boolean;
  count?: number;
  showCountBadge?: boolean;
}>();

const emit = defineEmits<{
  add: [];
  toggle: [event: MouseEvent];
}>();

const toggleButton = ref<InstanceType<typeof Button> | null>(null);

const hasCountBadge = computed(() => Boolean(props.showCountBadge && props.count));

const focusToggle = () => {
  (toggleButton.value?.$el as HTMLElement | undefined)?.focus();
};

defineExpose({ focusToggle });
</script>

<style scoped>
.keychain-controls {
  display: inline-flex;
  flex-shrink: 0;
  align-items: center;
  gap: 4px;
}

.keychains-count-badge {
  position: absolute;
  inset-block-start: 1px;
  inset-inline-end: 1px;
  display: inline-flex;
  min-width: 14px;
  height: 14px;
  padding-inline: 3px;
  border-radius: 9999px;
  align-items: center;
  justify-content: center;
  background: hsl(var(--secondary));
  border: 1px solid hsl(var(--border));
  color: hsl(var(--foreground));
  font-size: 10px;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
  line-height: 1;
  pointer-events: none;
}
</style>
