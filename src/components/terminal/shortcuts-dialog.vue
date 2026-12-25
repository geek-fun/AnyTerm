<template>
  <Dialog :open="open" @update:open="emit('update:open', $event)">
    <DialogContent
      mobile="page"
      class="shortcuts-dialog"
      @close-auto-focus="emit('restore-focus', $event)"
    >
      <DialogHeader>
        <DialogTitle>{{ $t('terminalExperience.shortcuts') }}</DialogTitle>
        <DialogDescription>{{ $t('terminalShortcuts.referenceHelp') }}</DialogDescription>
      </DialogHeader>
      <div class="shortcuts-reference">
        <section v-for="(actions, group) in shortcutGroups" :key="group">
          <h3>{{ $t(`terminalShortcuts.groups.${group}`) }}</h3>
          <dl>
            <div v-for="id in actions" :key="id" class="reference-row">
              <dt>{{ $t(shortcutActionKey(id)) }}</dt>
              <dd>
                <kbd
                  v-if="app.shortcutBindings[id]"
                  :aria-label="shortcutAria(app.shortcutBindings[id])"
                >
                  {{ shortcutLabel(app.shortcutBindings[id]) }}
                </kbd>
                <span v-else>{{ $t('terminalShortcuts.unassigned') }}</span>
              </dd>
            </div>
          </dl>
        </section>
      </div>
      <DialogFooter>
        <Button variant="outline" @click="edit">
          {{ $t('terminalShortcuts.edit') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  shortcutActionKey,
  shortcutAria,
  visibleShortcutGroups as shortcutGroups,
  shortcutLabel,
} from '@/common/terminalShortcuts';
import { useAppStore } from '@/store';

defineProps<{ open: boolean }>();
const emit = defineEmits<{
  'update:open': [open: boolean];
  'restore-focus': [event: Event];
  edit: [];
}>();
const app = useAppStore();
const edit = () => {
  emit('update:open', false);
  emit('edit');
};
</script>

<style scoped>
.shortcuts-dialog {
  width: min(480px, calc(100vw - 24px));
  max-height: calc(100dvh - 24px);
  grid-template-rows: auto minmax(0, 1fr) auto;
}

.shortcuts-reference {
  min-height: 0;
  overflow: auto;
  overscroll-behavior: contain;
}

.shortcuts-reference section + section {
  margin-block-start: 16px;
}

.shortcuts-reference h3 {
  margin-block-end: 4px;
  color: hsl(var(--muted-foreground));
  font-size: 13px;
  font-weight: 600;
}

.reference-row {
  display: flex;
  min-height: 32px;
  align-items: center;
  justify-content: space-between;
  gap: 8px 16px;
  border-block-start: 1px solid hsl(var(--border));
  padding-block: 4px;
}

.reference-row dd {
  flex: none;
  color: hsl(var(--muted-foreground));
}
</style>
