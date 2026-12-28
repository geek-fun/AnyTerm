<template>
  <Dialog :open="show" @update:open="val => !moving && (show = val)">
    <DialogContent
      :show-close="!moving"
      mobile="page"
      class="sm:max-w-md"
      :aria-describedby="undefined"
      @close-auto-focus="emit('closeAutoFocus', $event)"
    >
      <DialogHeader>
        <DialogTitle>{{ $t('home.moveConnection') }}</DialogTitle>
      </DialogHeader>
      <div class="grid gap-3">
        <div class="grid gap-1.5">
          <Label for="move-source-conn">{{ $t('home.connections') }}</Label>
          <Select v-model="selectedConnectionId" :disabled="moving || !sourceConnections.length">
            <SelectTrigger id="move-source-conn">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="conn in sourceConnections" :key="conn.id" :value="conn.id">
                {{ conn.protocol.toUpperCase() }} ·
                {{ conn.label || conn.username || conn.effectiveHost }}
              </SelectItem>
            </SelectContent>
          </Select>
        </div>

        <div class="grid gap-1.5">
          <Label for="move-target-host">{{ $t('home.moveTargetHost') }}</Label>
          <Select v-model="selectedTargetHostId" :disabled="moving || !targetHosts.length">
            <SelectTrigger id="move-target-host">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="host in targetHosts" :key="host.id" :value="host.id">
                {{ host.name }} ({{ host.address }})
              </SelectItem>
            </SelectContent>
          </Select>
        </div>

        <div
          v-if="preview"
          class="grid gap-2 rounded-md border border-border bg-surface p-3 text-xs"
        >
          <p class="font-medium">{{ $t('home.movePreservesId') }}</p>
          <p v-if="sourceConnections.length === 1 && !sourceHost?.address.trim()">
            {{
              $t('home.moveRetainsAddress', {
                host: sourceHost?.name,
                address: preview.effectiveHostBefore,
              })
            }}
          </p>
          <p class="font-mono text-muted-foreground">
            {{ preview.effectiveHostBefore }} →
            {{
              keepEffectiveAddress ? preview.effectiveHostBefore : preview.effectiveHostAfterInherit
            }}
          </p>
          <label
            v-if="preview.inheritsHostAddress && preview.trustScopeChanges"
            class="flex items-center gap-2"
          >
            <input
              v-model="keepEffectiveAddress"
              type="checkbox"
              class="ui-field"
              :disabled="moving"
            />
            {{ $t('home.keepEffectiveAddress', { address: preview.effectiveHostBefore }) }}
          </label>
          <p
            v-if="preview.trustScopeChanges && !keepEffectiveAddress"
            class="text-[hsl(var(--status-warning))]"
          >
            {{ $t('home.moveTrustNotice') }}
          </p>
          <p v-for="jump in preview.dependentJumps" :key="jump.connectionId">
            {{ $t('home.dependentJump', { name: jump.hostName }) }}
          </p>
          <p v-for="desktop in preview.dependentDesktops" :key="desktop.connectionId">
            {{ $t('home.dependentDesktop', { name: desktop.hostName }) }}
          </p>
          <p v-if="preview.forwardingRuleCount > 0" class="text-muted-foreground">
            {{ $t('home.moveForwards', { count: preview.forwardingRuleCount }) }}
          </p>
        </div>

        <p v-if="error" class="text-xs text-destructive-text" role="alert">{{ error }}</p>
      </div>
      <DialogFooter class="gap-2">
        <Button
          data-page-cancel
          type="button"
          variant="outline"
          :disabled="moving"
          @click="show = false"
        >
          {{ $t('dialogOps.cancel') }}
        </Button>
        <DialogPageAction
          ><Button
            type="button"
            :disabled="moving || !preview || !selectedConnectionId || !selectedTargetHostId"
            :pending="moving"
            :pending-label="$t('common.saving')"
            @click="confirmMove"
          >
            {{ $t('common.save') }}
          </Button></DialogPageAction
        >
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import type { ConnectionRecord, HostRecord, MoveConnectionPreview } from '@/common/hosts';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogFooter,
  DialogPageAction,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog';
import { Label } from '@/components/ui/label';
import {
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from '@/components/ui/select';
import { useConnectionStore } from '@/store';

import { useLang } from '@/lang';
const { t } = useLang();
const emit = defineEmits<{ closeAutoFocus: [event: Event] }>();
const moveError = (error: unknown) =>
  t(
    ['SSH_HOST_INVALID', 'DESKTOP_INVALID'].includes(String(error))
      ? 'home.addressRequired'
      : 'home.saveFailed',
  );
const connectionStore = useConnectionStore();
const show = ref(false);
const moving = ref(false);
const error = ref('');
const sourceHost = ref<HostRecord | null>(null);
const selectedConnectionId = ref('');
const selectedTargetHostId = ref('');
const keepEffectiveAddress = ref(true);
const preview = ref<MoveConnectionPreview | null>(null);

const sourceConnections = computed<ConnectionRecord[]>(() => sourceHost.value?.connections ?? []);
const targetHosts = computed(() =>
  connectionStore.hostRecords.filter(h => h.id !== sourceHost.value?.id),
);

watch(
  [show, selectedConnectionId, selectedTargetHostId],
  async ([visible, connId, targetId], _, onCleanup) => {
    preview.value = null;
    keepEffectiveAddress.value = true;
    error.value = '';
    if (!visible || !connId || !targetId) return;
    let current = true;
    onCleanup(() => {
      current = false;
    });
    try {
      const result = await connectionStore.previewMoveConnection(connId, targetId);
      if (current) preview.value = result;
    } catch (err) {
      if (current) error.value = moveError(err);
    }
  },
);

const confirmMove = async () => {
  if (!preview.value || !selectedConnectionId.value || !selectedTargetHostId.value || moving.value)
    return;
  moving.value = true;
  error.value = '';
  try {
    await connectionStore.moveConnectionToHost(
      selectedConnectionId.value,
      selectedTargetHostId.value,
      keepEffectiveAddress.value,
    );
    show.value = false;
  } catch (err) {
    error.value = moveError(err);
  } finally {
    moving.value = false;
  }
};

const open = (host: HostRecord, initialConnectionId?: string) => {
  sourceHost.value = host;
  selectedConnectionId.value = initialConnectionId ?? host.connections[0]?.id ?? '';
  selectedTargetHostId.value = connectionStore.hostRecords.find(h => h.id !== host.id)?.id ?? '';
  keepEffectiveAddress.value = true;
  preview.value = null;
  error.value = '';
  show.value = true;
};

defineExpose({ open });
</script>
