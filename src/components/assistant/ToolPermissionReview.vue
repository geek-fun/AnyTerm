<template>
  <section class="permission-review" role="region" :aria-label="$t('assistant.reviewPermissions')">
    <div class="permission-review-header">
      <div class="permission-review-title">
        <ShieldBan :size="14" aria-hidden="true" />
        <span>{{ $t('assistant.reviewPermissions') }}</span>
      </div>
      <Button
        type="button"
        size="icon-sm"
        variant="ghost"
        class="h-6 w-6"
        :aria-label="$t('common.close')"
        @click="emit('close')"
      >
        <X :size="13" aria-hidden="true" />
      </Button>
    </div>
    <p class="permission-review-body">{{ reason }}</p>
    <p class="permission-review-hint">{{ $t(hintKey) }}</p>
    <div class="permission-review-actions">
      <Button
        v-if="policySource === 'session_rule' && toolName"
        type="button"
        size="sm"
        variant="outline"
        @click="emit('clearSessionRule', toolName)"
      >
        {{ $t('assistant.clearSessionDenyRule') }}
      </Button>
      <Button v-else as-child size="sm" variant="outline">
        <RouterLink :to="{ name: 'Settings', query: { section: 'assistant' } }">
          {{ $t('assistant.openPermissionSettings') }}
        </RouterLink>
      </Button>
      <Button type="button" size="sm" variant="ghost" @click="emit('close')">
        {{ $t('common.close') }}
      </Button>
    </div>
  </section>
</template>

<script setup lang="ts">
import { ShieldBan, X } from 'lucide-vue-next';
import { computed } from 'vue';
import { Button } from '@/components/ui/button';

const props = defineProps<{
  toolName: string;
  reason: string;
  policySource: string;
}>();

const emit = defineEmits<{
  close: [];
  clearSessionRule: [toolName: string];
}>();

const hintKey = computed(() => {
  if (props.policySource === 'session_rule') return 'assistant.reviewSessionRuleHint';
  if (props.policySource === 'hard_guard') return 'assistant.reviewHardGuardHint';
  if (props.policySource === 'capability_override') return 'assistant.reviewOverrideHint';
  return 'assistant.reviewHostPolicyHint';
});
</script>

<style scoped>
.permission-review {
  display: grid;
  gap: 6px;
  border: 1px solid hsl(var(--border));
  border-radius: 8px;
  background: hsl(var(--card));
  padding: 10px 12px;
  font-size: 12px;
}

.permission-review-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.permission-review-title {
  display: flex;
  align-items: center;
  gap: 6px;
  font-weight: 600;
}

.permission-review-body {
  margin: 0;
  color: hsl(var(--foreground));
}

.permission-review-hint {
  margin: 0;
  color: hsl(var(--muted-foreground));
}

.permission-review-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin-top: 2px;
}
</style>
