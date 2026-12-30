<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent
      mobile="page"
      :show-close="!pending"
      class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
      @close-auto-focus="onClose"
    >
      <DialogHeader>
        <DialogTitle>
          <FileUp :size="18" aria-hidden="true" />
          {{ $t('hostLibrary.importHosts') }}
        </DialogTitle>
        <DialogDescription>{{ $t('hostLibrary.importDescription') }}</DialogDescription>
      </DialogHeader>
      <div class="grid min-w-0 gap-1.5">
        <Label for="host-import-source">{{ $t('hostLibrary.source') }}</Label>
        <div class="flex flex-wrap items-center gap-2">
          <Select v-model="source" :disabled="!!pending" @update:model-value="resetPreview">
            <SelectTrigger id="host-import-source" class="min-w-0 flex-[1_1_13rem] text-left">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              <SelectItem v-for="entry in sources" :key="entry" :value="entry">
                {{ $t(`hostLibrary.sources.${entry}`) }}
              </SelectItem>
            </SelectContent>
          </Select>
          <Button
            id="host-import-preview"
            class="max-[395px]:flex-grow"
            variant="outline"
            :disabled="!!pending"
            :pending="pending === 'reading'"
            :pending-label="$t('hostLibrary.reading')"
            @click="preview"
          >
            {{ $t(nativeSource ? 'hostLibrary.preview' : 'hostLibrary.chooseFile') }}
          </Button>
        </div>
        <p class="text-xs text-muted-foreground">{{ $t(`hostLibrary.hints.${source}`) }}</p>
      </div>
      <HostImportPreview
        v-if="archive?.hosts.length"
        v-model="selected"
        :hosts="archive.hosts"
        :disabled="!!pending"
        @update:model-value="error = ''"
      />
      <p v-else-if="archive" role="status" class="text-sm text-muted-foreground">
        {{ $t('hostLibrary.nothingToImport') }}
      </p>
      <p
        v-if="missingJump"
        role="status"
        class="min-w-0 text-sm text-muted-foreground [overflow-wrap:anywhere]"
      >
        {{ $t('hostLibrary.selectJump', missingJump) }}
      </p>
      <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
      <p class="sr-only" role="status">{{ pending ? $t(`hostLibrary.${pending}`) : '' }}</p>
      <DialogFooter class="flex-wrap">
        <Button variant="outline" data-page-cancel :disabled="!!pending" @click="setOpen(false)">
          {{ $t('dialogOps.cancel') }}
        </Button>
        <DialogPageAction
          ><Button
            id="host-import-submit"
            :disabled="!!pending || !canImport"
            :pending="pending === 'importing'"
            :pending-label="$t('hostLibrary.importing')"
            @click="save"
          >
            {{ $t('hostLibrary.importHosts') }}
          </Button></DialogPageAction
        >
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<script setup lang="ts">
import { FileUp } from 'lucide-vue-next';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogPageAction,
  DialogDescription,
  DialogFooter,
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
import { getHostImportSources, previewHostImport } from '@/common/hostTransfer';
import type { HostArchive, HostImportSource } from '@/common/hostTransfer';
import { useConnectionStore } from '@/store';
import { useLang } from '@/lang';
import { sandboxed } from '@/composables/usePlatform';
import HostImportPreview from './host-import-preview.vue';

const emit = defineEmits<{
  'close-auto-focus': [event: Event];
  imported: [count: number];
}>();
const { t } = useLang();
const defaultSource = 'anyTermFile';
const store = useConnectionStore();
const show = ref(false);
const source = ref<HostImportSource>(defaultSource);
const puttyRegistry = ref(false);
const archive = shallowRef<HostArchive | null>(null);
const pending = ref<'reading' | 'importing'>();
const error = ref('');

const sources = computed<HostImportSource[]>(() => [
  'anyTermFile',
  'openSshFile',
  ...(sandboxed ? [] : (['openSshDefault'] as const)),
  'puttyFile',
  ...(puttyRegistry.value ? (['puttyRegistry'] as const) : []),
]);
const nativeSource = computed(() => ['openSshDefault', 'puttyRegistry'].includes(source.value));

const selected = shallowRef(new Set<string>());
const selectedHosts = computed(
  () => archive.value?.hosts.filter(host => selected.value.has(host.id)) ?? [],
);
const missingJump = computed(() => {
  const owners = new Map<string, HostArchive['hosts'][number]>();
  for (const host of archive.value?.hosts ?? []) {
    if (!host.connections?.length) owners.set(host.id, host);
    for (const conn of host.connections ?? []) {
      if (conn.protocol === 'ssh') owners.set(conn.id, host);
    }
  }
  for (const host of selectedHosts.value) {
    const dependencies = host.connections?.length
      ? host.connections.flatMap(conn => [
          ...(conn.routeHops ?? []),
          ...(conn.desktopSshConnectionId ? [conn.desktopSshConnectionId] : []),
        ])
      : (host.routeHops ?? []);
    for (const id of dependencies) {
      const jump = owners.get(id);
      if (!jump || !selected.value.has(jump.id)) return { host: host.name, jump: jump?.name ?? id };
    }
  }
  return null;
});
const canImport = computed(() => selectedHosts.value.length > 0 && !missingJump.value);

const resetPreview = () => {
  archive.value = null;
  selected.value = new Set();
  error.value = '';
};

const setOpen = (open: boolean) => {
  if (!pending.value) show.value = open;
};

const onClose = (event: Event) => {
  if (!show.value) resetPreview();
  emit('close-auto-focus', event);
};

const open = () => {
  if (!show.value) resetPreview();
  source.value = defaultSource;
  show.value = true;
  void getHostImportSources()
    .then(sources => (puttyRegistry.value = sources.puttyRegistry))
    .catch(() => {});
};

const reportError = (failure: unknown, fallback: string) => {
  const errors: Record<string, string> = {
    HOST_IMPORT_INVALID: 'hostLibrary.invalidFile',
    SSH_HOST_INVALID: 'hostLibrary.invalidFile',
    SSH_JUMP_CYCLE: 'forwarding.jumpCycle',
    DESKTOP_INVALID: 'hostLibrary.invalidDesktop',
    HOST_IMPORT_VERSION: 'hostLibrary.unsupportedVersion',
    HOST_IMPORT_TOO_LARGE: 'hostLibrary.importTooLarge',
  };
  const code = failure instanceof Error ? failure.message : String(failure);
  error.value = t(errors[code] ?? fallback);
};

const preview = async () => {
  if (pending.value) return;
  error.value = '';
  pending.value = 'reading';
  try {
    const result = await previewHostImport(source.value);
    if (result) {
      selected.value = new Set();
      archive.value = result;
    }
  } catch (failure) {
    resetPreview();
    reportError(failure, 'hostLibrary.readFailed');
  } finally {
    pending.value = undefined;
    await nextTick();
    document.getElementById('host-import-preview')?.focus();
  }
};

const save = async () => {
  if (pending.value || !archive.value || !canImport.value) return;
  const result = { ...archive.value, hosts: selectedHosts.value };
  error.value = '';
  pending.value = 'importing';
  try {
    await store.importConnections(result);
    show.value = false;
    emit('imported', result.hosts.length);
  } catch (failure) {
    reportError(failure, 'hostLibrary.importFailed');
  } finally {
    pending.value = undefined;
    if (show.value) {
      await nextTick();
      document.getElementById('host-import-submit')?.focus();
    }
  }
};

defineExpose({ open });
</script>
