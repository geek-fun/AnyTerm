<template>
  <Dialog :open="show" @update:open="setOpen">
    <DialogContent
      :show-close="!pending"
      class="max-h-[calc(100dvh-2rem)] overflow-y-auto"
      @close-auto-focus="$emit('close-auto-focus', $event)"
    >
      <DialogHeader>
        <DialogTitle>
          <FileUp :size="18" aria-hidden="true" />
          {{ $t('hostLibrary.importHosts') }}
        </DialogTitle>
        <DialogDescription>{{ $t('hostLibrary.importDescription') }}</DialogDescription>
      </DialogHeader>
      <div class="grid gap-1.5">
        <Label for="host-import-source">{{ $t('hostLibrary.source') }}</Label>
        <Select v-model="source" :disabled="!!pending" @update:model-value="resetPreview">
          <SelectTrigger id="host-import-source"><SelectValue /></SelectTrigger>
          <SelectContent>
            <SelectItem v-for="entry in sources" :key="entry" :value="entry">
              {{ $t(`hostLibrary.sources.${entry}`) }}
            </SelectItem>
          </SelectContent>
        </Select>
      </div>
      <p class="text-xs text-muted-foreground">{{ $t(`hostLibrary.hints.${source}`) }}</p>
      <section v-if="archive" aria-labelledby="import-result" class="grid gap-2">
        <p id="import-result" role="status" class="text-sm font-medium">
          {{
            archive.hosts.length
              ? $t('hostLibrary.previewCount', { count: archive.hosts.length })
              : $t('hostLibrary.nothingToImport')
          }}
        </p>
        <ul v-if="archive.hosts.length" class="divide-y divide-border border-y border-border">
          <li v-for="host in archive.hosts.slice(0, 4)" :key="host.id" class="py-2 text-sm">
            <span class="block truncate font-medium">{{ host.name }}</span>
            <span class="block truncate text-xs text-muted-foreground">{{ host.host }}</span>
          </li>
        </ul>
        <p v-if="archive.hosts.length > 4" class="text-xs text-muted-foreground">
          {{ $t('hostLibrary.moreHosts', { count: archive.hosts.length - 4 }) }}
        </p>
      </section>
      <p v-if="error" role="alert" class="text-sm text-destructive-text">{{ error }}</p>
      <p class="sr-only" role="status">{{ pending ? $t(`hostLibrary.${pending}`) : '' }}</p>
      <DialogFooter class="flex-wrap">
        <Button variant="outline" :disabled="!!pending" @click="setOpen(false)">
          {{ $t('dialogOps.cancel') }}
        </Button>
        <Button
          variant="outline"
          :disabled="!!pending"
          :pending="pending === 'reading'"
          :pending-label="$t('hostLibrary.reading')"
          @click="preview"
        >
          {{ $t(nativeSource ? 'hostLibrary.preview' : 'hostLibrary.chooseFile') }}
        </Button>
        <Button
          :disabled="!!pending || !archive?.hosts.length"
          :pending="pending === 'importing'"
          :pending-label="$t('hostLibrary.importing')"
          @click="save"
        >
          {{ $t('hostLibrary.importHosts') }}
        </Button>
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

const emit = defineEmits<{
  'close-auto-focus': [event: Event];
  imported: [count: number];
}>();
const { t } = useLang();
import { touchTerminal } from '@/composables/usePlatform';
const defaultSource = touchTerminal ? 'openSshFile' : 'openSshDefault';
const store = useConnectionStore();
const show = ref(false);
const source = ref<HostImportSource>(defaultSource);
const puttyRegistry = ref(false);
const archive = shallowRef<HostArchive | null>(null);
const pending = ref<'reading' | 'importing'>();
const error = ref('');

const sources = computed<HostImportSource[]>(() => [
  ...(touchTerminal ? [] : (['openSshDefault'] as const)),
  'openSshFile',
  ...(puttyRegistry.value ? (['puttyRegistry'] as const) : []),
  'puttyFile',
  'anyTermFile',
]);
const nativeSource = computed(() => ['openSshDefault', 'puttyRegistry'].includes(source.value));

const resetPreview = () => {
  archive.value = null;
  error.value = '';
};

const setOpen = (open: boolean) => {
  if (!pending.value) show.value = open;
};

const open = () => {
  source.value = defaultSource;
  resetPreview();
  show.value = true;
  void getHostImportSources()
    .then(sources => (puttyRegistry.value = sources.puttyRegistry))
    .catch(() => {});
};

const reportError = (failure: unknown, fallback: string) => {
  const errors: Record<string, string> = {
    HOST_IMPORT_INVALID: 'hostLibrary.invalidFile',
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
    if (result) archive.value = result;
  } catch (failure) {
    archive.value = null;
    reportError(failure, 'hostLibrary.readFailed');
  } finally {
    pending.value = undefined;
  }
};

const save = async () => {
  if (pending.value || !archive.value?.hosts.length) return;
  const result = archive.value;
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
  }
};

defineExpose({ open });
</script>
