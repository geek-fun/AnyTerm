<template>
  <div class="flex flex-wrap gap-4 p-4">
    <Card
      v-for="connection in connections"
      :key="connection.id"
      class="w-72 cursor-pointer hover:border-primary transition-colors"
    >
      <CardHeader class="pb-2">
        <div class="flex items-center justify-between">
          <CardTitle class="text-base">{{ connection.name }}</CardTitle>
          <DropdownMenu>
            <DropdownMenuTrigger as-child>
              <Button variant="ghost" size="icon-sm">
                <MoreHorizontal class="size-4" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent>
              <DropdownMenuItem @click="establishConnect(connection)">
                {{ $t('ssh.operations.connect') }}
              </DropdownMenuItem>
              <DropdownMenuItem @click="editConnect(connection)">
                {{ $t('ssh.operations.edit') }}
              </DropdownMenuItem>
              <DropdownMenuItem class="text-destructive-text" @click="removeConnect(connection)">
                {{ $t('ssh.operations.remove') }}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </CardHeader>
    </Card>
    <DestructiveConfirmDialog
      :open="confirmOpen"
      :title="$t('dialogOps.warning')"
      :message="$t('dialogOps.removeNotice')"
      :confirm-label="$t('dialogOps.confirm')"
      @update:open="confirmOpen = $event"
      @confirm="handleConfirmRemove"
    />
  </div>
</template>

<script setup lang="ts">
import { storeToRefs } from 'pinia';
import { MoreHorizontal } from 'lucide-vue-next';
import { toast } from 'vue-sonner';
import { Button } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import { Connection, useConnectionStore } from '../../../store';
import { useLang } from '../../../lang';

const emits = defineEmits(['edit-connect', 'establish-connect']);

const { t } = useLang();

const connectionStore = useConnectionStore();
const { fetchConnections, removeConnection } = connectionStore;
const { connections } = storeToRefs(connectionStore);
fetchConnections();

const confirmOpen = ref(false);
let pendingRemove: Connection | null = null;

const establishConnect = (connection: Connection) => {
  emits('establish-connect', connection);
};

// edit connect info
const editConnect = (connection: Connection) => {
  emits('edit-connect', connection);
};
const removeConnect = (connection: Connection) => {
  pendingRemove = connection;
  confirmOpen.value = true;
};
const handleConfirmRemove = () => {
  if (!pendingRemove) return;
  removeConnection(pendingRemove);
  toast.success(t('dialogOps.removeSuccess'));
  confirmOpen.value = false;
  pendingRemove = null;
};
</script>
