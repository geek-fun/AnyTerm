<template>
  <div class="flex flex-wrap gap-4 p-4">
    <Card
      v-for="secret in secrets"
      :key="secret.id"
      class="w-72 cursor-pointer hover:border-primary transition-colors"
      @click="editSecret(secret)"
    >
      <CardHeader class="pb-2">
        <div class="flex items-center justify-between">
          <CardTitle class="text-base">{{ secret.name }}</CardTitle>
          <DropdownMenu>
            <DropdownMenuTrigger as-child @click.stop>
              <Button variant="ghost" size="icon-sm" @click.stop>
                <MoreHorizontal class="size-4" />
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent @click.stop>
              <DropdownMenuItem @click.stop="deleteSecret(secret)">
                {{ $t('secret.operations.remove') }}
              </DropdownMenuItem>
            </DropdownMenuContent>
          </DropdownMenu>
        </div>
      </CardHeader>
    </Card>
    <new-key-dialog ref="editKeyDialogRef" />
  </div>
</template>

<script setup lang="ts">
import { storeToRefs } from 'pinia';
import { MoreHorizontal } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import { Card, CardHeader, CardTitle } from '@/components/ui/card';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Secret, useSecretStore } from '../../../store';
import NewKeyDialog from './new-key-dialog.vue';

const secretStore = useSecretStore();

const { loadSecrets } = secretStore;
const { secrets } = storeToRefs(secretStore);

const editKeyDialogRef = ref();
const editSecret = (secret: Secret) => {
  editKeyDialogRef.value.showMedal(secret);
};
const deleteSecret = (secret: Secret) => {
  secretStore.removeSecret(secret);
};
loadSecrets();
</script>
