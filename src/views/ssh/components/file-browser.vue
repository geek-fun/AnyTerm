<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { isOhos } from '@/composables/usePlatform';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  AlertTriangle,
  Bookmark,
  ChevronRight,
  Ellipsis,
  File,
  Folder,
  FolderPlus,
  Link2,
  Plus,
  RefreshCw,
  Upload,
} from 'lucide-vue-next';
import { Badge } from '@/components/ui/badge';
import { Button } from '@/components/ui/button';
import { DestructiveConfirmDialog } from '@/components/ui/destructive-confirm-dialog';
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from '@/components/ui/dialog';
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu';
import { Input } from '@/components/ui/input';
import {
  formatBytes,
  sftpError,
  useTransfers,
  type FileTab,
  type RemoteDirectory,
  type RemoteEntry,
} from '@/common/sftp';
import type { TargetContextMatch } from '@/common/hosts';
import { useVaultStore } from '@/store/vaultStore';
import { useLang } from '@/lang';
const RemoteEditor = defineAsyncComponent(() => import('./remote-editor.vue'));

defineOptions({ inheritAttrs: false });
const props = defineProps<{
  tab: FileTab;
  offline?: boolean;
  attachmentError?: string;
  retryable?: boolean;
  active: boolean;
  cwd?: string;
  requestedFile?: { path: string };
  effectiveEndpoint?: string;
  routeSummary?: string;
  environment?: string | null;
  shellContext?: TargetContextMatch;
}>();
const emit = defineEmits<{ retry: []; 'configure-host': [hintHost: string] }>();
const vault = useVaultStore();
const blocked = computed(() => props.offline || vault.workspaceLocked);
const { t, te, locale } = useLang();
const describe = (error: unknown) => sftpError(error, key => (te(key) ? t(key) : key));
const { transfers, load } = useTransfers();
const root = ref<HTMLElement>();
const directory = shallowRef<RemoteDirectory>();
const bookmarks = ref<string[]>([]);
const pending = ref(false);
const error = ref('');
const drag = ref(false);
const staging = ref(false);
const bookmarking = ref(false);
const editPath = ref('');
const editorEnabled = ref(false);
const listingFailure = ref<{ target?: string; message: string }>();
const bookmarksUnavailable = ref(false);
const path = computed(() => directory.value?.path);
const saved = computed(() => !!path.value && bookmarks.value.includes(path.value));
const breadcrumbs = computed(() => {
  const parts = path.value?.split('/').filter(Boolean) ?? [];
  return [
    { name: '/', path: '/' },
    ...parts.map((name, index) => ({
      name,
      path: '/' + parts.slice(0, index + 1).join('/'),
    })),
  ];
});
const language = computed(() => (locale.value === 'zhCN' ? 'zh-CN' : 'en-US'));
const timeFormat = computed(
  () => new Intl.DateTimeFormat(language.value, { dateStyle: 'medium', timeStyle: 'short' }),
);
const rows = computed(() =>
  [...(directory.value?.entries ?? [])].sort(
    (a, b) =>
      Number(b.kind === 'directory') - Number(a.kind === 'directory') ||
      a.name.localeCompare(b.name, language.value, { numeric: true }),
  ),
);
const fullPath = (name: string) => `${(path.value ?? '').replace(/\/$/, '')}/${name}`;
const args = computed(() => ({ tab: props.tab.id }));

const browse = async (target?: string) => {
  if (blocked.value || pending.value) return;
  listingFailure.value = undefined;
  pending.value = true;
  error.value = '';
  try {
    directory.value = await invoke<RemoteDirectory>('sftp_list', { ...args.value, path: target });
  } catch (cause) {
    listingFailure.value = { target, message: describe(cause) };
  } finally {
    pending.value = false;
  }
};

const loadBookmarks = async () => {
  if (!props.tab.hostId || bookmarking.value) return;
  bookmarking.value = true;
  try {
    bookmarks.value = await invoke<string[]>('sftp_bookmarks', { hostId: props.tab.hostId });
    bookmarksUnavailable.value = false;
  } catch {
    bookmarksUnavailable.value = true;
  } finally {
    bookmarking.value = false;
  }
};
const toggleBookmark = async () => {
  if (!path.value || bookmarking.value) return;
  if (!props.tab.hostId) {
    bookmarks.value = saved.value
      ? bookmarks.value.filter(item => item !== path.value)
      : [...bookmarks.value, path.value];
    return;
  }
  bookmarking.value = true;
  error.value = '';
  try {
    bookmarks.value = await invoke('sftp_set_bookmark', {
      hostId: props.tab.hostId,
      path: path.value,
      saved: !saved.value,
    });
  } catch (cause) {
    error.value = describe(cause);
  } finally {
    bookmarking.value = false;
  }
};

const transfer = async (command: 'transfer_upload' | 'transfer_download', payload: object) => {
  if (blocked.value) return;
  if (!path.value || pending.value || staging.value) return;
  staging.value = true;
  error.value = '';
  try {
    await invoke(command, { ...args.value, ...payload });
    await load();
  } catch (cause) {
    error.value = describe(cause);
  } finally {
    staging.value = false;
  }
};
const actualTargetLabel = computed(() => props.effectiveEndpoint || props.tab.name);
const isMismatch = computed(() => props.shellContext?.state === 'mismatch');
const isUnknownContext = computed(() => props.shellContext?.state === 'unknown');
const hintDisplay = computed(() =>
  [props.shellContext?.hintUser, props.shellContext?.hintHost].filter(Boolean).join('@'),
);
const confirmedTargetKey = ref('');
const targetContextKey = computed(
  () =>
    `${props.tab.id}:${props.tab.sessionId}:${blocked.value}:${actualTargetLabel.value}:${props.shellContext?.state ?? 'matched'}:${hintDisplay.value}`,
);
const requiresWriteConfirm = computed(
  () =>
    (isMismatch.value || isUnknownContext.value) &&
    confirmedTargetKey.value !== targetContextKey.value,
);
const pendingConfirmedAction = ref<(() => void) | null>(null);
const confirmDestination = () => {
  if (blocked.value) return;
  confirmedTargetKey.value = targetContextKey.value;
  const run = pendingConfirmedAction.value;
  pendingConfirmedAction.value = null;
  run?.();
};
const cancelDestinationConfirm = () => {
  pendingConfirmedAction.value = null;
};
const guardWrite = (operation: () => void) => {
  if (blocked.value) return;
  if (requiresWriteConfirm.value) {
    pendingConfirmedAction.value = operation;
    return;
  }
  operation();
};
watch(
  targetContextKey,
  () => {
    confirmedTargetKey.value = '';
    pendingConfirmedAction.value = null;
  },
  { flush: 'sync' },
);

const upload = (dropped?: string[]) =>
  guardWrite(() => void transfer('transfer_upload', { directory: path.value, dropped }));
watch(transfers, (jobs, previous) => {
  if (!path.value || pending.value) return;
  if (
    jobs.some(
      job =>
        job.hostId === props.tab.hostId &&
        (Boolean(job.hostId) || job.host === actualTargetLabel.value) &&
        job.direction === 'upload' &&
        job.status === 'complete' &&
        job.remote.slice(0, job.remote.lastIndexOf('/')) ===
          (path.value === '/' ? '' : path.value) &&
        !previous.some(prior => prior.id === job.id && prior.status === 'complete'),
    )
  ) {
    void browse(path.value);
  }
});

type Action = { kind: 'mkdir' | 'rename' | 'chmod' | 'remove'; name?: string };
const action = ref<Action>();
const value = ref('');
const saving = ref(false);
const actionError = ref('');
let opener: HTMLElement | null = null;
const rememberOpener = (element?: HTMLElement) => {
  opener =
    element ?? (document.activeElement instanceof HTMLElement ? document.activeElement : null);
};
const actionTitle = computed(() => (action.value ? t(`files.${action.value.kind}`) : ''));
const valueValid = computed(() => {
  if (action.value?.kind === 'chmod') return /^[0-7]{3,4}$/.test(value.value);
  return (
    value.value.length > 0 &&
    !['.', '..'].includes(value.value) &&
    !value.value.includes('/') &&
    !value.value.includes('\0')
  );
});
const menuButton = (name: string) =>
  Array.from(root.value?.querySelectorAll<HTMLElement>('[data-file-actions]') ?? []).find(
    element => element.dataset.fileActions === name,
  );
const openAction = (kind: Action['kind'], entry?: RemoteEntry) => {
  guardWrite(() => {
    rememberOpener(entry ? menuButton(entry.name) : undefined);
    action.value = { kind, name: entry?.name };
    value.value =
      kind === 'chmod' ? (entry?.mode?.toString(8).padStart(3, '0') ?? '') : (entry?.name ?? '');
    actionError.value = '';
  });
};
const closeAction = () => {
  if (!saving.value) action.value = undefined;
};
const focusBack = (event: Event) => {
  event.preventDefault();
  if (opener?.isConnected) opener.focus();
  else root.value?.focus();
};
const applyChange = async () => {
  if (blocked.value) return;
  const operation = action.value;
  if (
    !operation ||
    !path.value ||
    saving.value ||
    (operation.kind !== 'remove' && !valueValid.value)
  )
    return;
  if (requiresWriteConfirm.value) {
    guardWrite(() => {
      if (operation === action.value) void applyChange();
    });
    return;
  }
  saving.value = true;
  actionError.value = '';
  const entryPath = fullPath(operation.name ?? value.value);
  try {
    await invoke('sftp_change', {
      ...args.value,
      change: {
        kind: operation.kind,
        path: entryPath,
        name: value.value,
        mode: operation.kind === 'chmod' ? parseInt(value.value, 8) : undefined,
      },
    });
    if (operation.kind === 'remove' || operation.kind === 'rename') opener = null;
    action.value = undefined;
    await browse(path.value);
  } catch (cause) {
    actionError.value = describe(cause);
  } finally {
    saving.value = false;
  }
};
const openEntry = (entry: RemoteEntry, viaMenu = false) => {
  if (entry.kind === 'directory') void browse(fullPath(entry.name));
  if (entry.kind === 'file') {
    rememberOpener(viaMenu ? menuButton(entry.name) : undefined);
    editPath.value = fullPath(entry.name);
    editorEnabled.value = true;
  }
};

let followed = '';
let openedFile: typeof props.requestedFile;
const followTerminal = () => {
  // A click belongs to this visit. Never replay it after closing an editor or returning to Files.
  if (!props.active || editPath.value) {
    openedFile = props.requestedFile;
    return;
  }
  if (pending.value || saving.value || staging.value) return;
  if (props.requestedFile && openedFile !== props.requestedFile) {
    openedFile = props.requestedFile;
    editPath.value = openedFile.path;
    editorEnabled.value = true;
    return;
  }
  if (props.cwd && followed !== props.cwd && !isMismatch.value && !isUnknownContext.value) {
    followed = props.cwd;
    if (path.value !== followed) void browse(followed);
  }
};
watch(
  () => [
    props.active,
    props.cwd,
    props.requestedFile,
    pending.value,
    targetContextKey.value,
    editPath.value,
    saving.value,
    staging.value,
  ],
  followTerminal,
  { flush: 'post' },
);
watch(
  () => props.offline,
  (offline, previous) => {
    if (previous && !offline) void browse(path.value);
  },
);
let unmounted = false;
let stopDrag: (() => void) | undefined;
type FileDrag = { x: number; y: number; action: 'move' | 'leave' | 'drop'; ticket?: string };
const handleDrag = (phase: FileDrag['action'], x: number, y: number, files?: string[]) => {
  const hit = phase !== 'leave' && document.elementFromPoint(x, y);
  const eligible =
    props.active &&
    path.value &&
    hit &&
    root.value?.contains(hit) &&
    !editPath.value &&
    !action.value &&
    !blocked.value;
  drag.value = !!eligible && phase === 'move';
  if (eligible && phase === 'drop' && files?.length) void upload(files);
};
const listenForFiles = () => {
  if (isOhos)
    return listen<FileDrag>('ohos-file-drag', ({ payload: { action, x, y, ticket } }) => {
      handleDrag(action, x, y, ticket ? [ticket] : undefined);
    });
  return getCurrentWindow().onDragDropEvent(({ payload }) => {
    if (payload.type === 'leave') return handleDrag('leave', 0, 0);
    // Wry reports Cocoa/GTK coordinates in logical units and WebView2 in physical units.
    const point = navigator.platform.startsWith('Win')
      ? payload.position.toLogical(window.devicePixelRatio)
      : payload.position;
    if (payload.type === 'drop') handleDrag('drop', point.x, point.y, payload.paths);
    else handleDrag('move', point.x, point.y);
  });
};
onMounted(async () => {
  followed = isMismatch.value || isUnknownContext.value ? '' : (props.cwd ?? '');
  void browse(followed || undefined);
  void loadBookmarks();
  const stop = await Promise.resolve()
    .then(listenForFiles)
    .catch(() => undefined);
  if (unmounted) stop?.();
  else stopDrag = stop;
});
watch(
  () => props.active,
  active => {
    if (!active) drag.value = false;
  },
);
onUnmounted(() => {
  unmounted = true;
  stopDrag?.();
});
</script>

<template>
  <div v-if="offline" class="flex items-center gap-2 p-2 text-sm" role="status">
    {{ attachmentError || t('sessions.status.connecting') }}
    <Button v-if="retryable" variant="outline" size="sm" @click="emit('retry')">{{
      t('common.retry')
    }}</Button>
  </div>
  <section
    v-bind="$attrs"
    ref="root"
    :inert="blocked"
    class="file-browser"
    tabindex="-1"
    :aria-label="t('files.forHost', { name: tab.name })"
    :data-drop="drag"
  >
    <div class="file-target-bar">
      <span class="file-target-label">{{ t('files.actualTarget') }}:</span>
      <strong class="truncate" :title="actualTargetLabel">{{ actualTargetLabel }}</strong>
      <span v-if="routeSummary" class="file-target-route truncate" :title="routeSummary">
        · {{ routeSummary }}
      </span>
      <Badge v-if="environment" variant="outline" class="text-[11px] shrink-0">
        {{ environment }}
      </Badge>
    </div>
    <div v-if="isMismatch" class="file-context-warning" role="alert">
      <div class="file-context-warning-text">
        <AlertTriangle :size="15" aria-hidden="true" class="shrink-0" />
        <div>
          <strong>{{ t('files.mismatchTitle') }}</strong>
          <p>
            {{
              t('files.mismatchDetail', {
                hint: hintDisplay || '—',
                actual: actualTargetLabel,
              })
            }}
          </p>
        </div>
      </div>
      <div class="file-context-warning-actions">
        <Button
          v-if="shellContext?.hintHost && !shellContext.hintHost.includes(':')"
          size="sm"
          variant="outline"
          @click="emit('configure-host', shellContext.hintHost)"
        >
          <Plus :size="14" aria-hidden="true" />
          {{ t('files.configureHintHost', { host: shellContext.hintHost }) }}
        </Button>
        <Button
          v-if="requiresWriteConfirm"
          size="sm"
          variant="secondary"
          @click="confirmDestination"
        >
          {{ t('files.confirmDestination', { actual: actualTargetLabel }) }}
        </Button>
      </div>
    </div>
    <div
      v-else-if="isUnknownContext && requiresWriteConfirm"
      class="file-context-warning"
      role="status"
    >
      <div class="file-context-warning-text">
        <AlertTriangle :size="15" aria-hidden="true" class="shrink-0" />
        <div>
          <strong>{{ t('files.unknownTargetTitle') }}</strong>
          <p>{{ t('files.unknownTargetDetail', { actual: actualTargetLabel }) }}</p>
        </div>
      </div>
      <Button size="sm" variant="secondary" @click="confirmDestination">
        {{ t('files.confirmDestination', { actual: actualTargetLabel }) }}
      </Button>
    </div>
    <div class="file-toolbar">
      <nav class="file-crumbs" :aria-label="t('files.remotePath')">
        <template v-if="path">
          <template v-for="(part, index) in breadcrumbs" :key="part.path">
            <ChevronRight v-if="index" :size="13" aria-hidden="true" />
            <span v-if="part.path === path" aria-current="location">{{ part.name }}</span>
            <Button
              v-else
              variant="ghost"
              size="sm"
              :disabled="pending"
              @click="browse(part.path)"
              >{{ part.name }}</Button
            >
          </template>
        </template>
      </nav>
      <div class="file-controls">
        <Button
          size="icon-sm"
          variant="ghost"
          :disabled="pending"
          :title="t('files.refresh')"
          :aria-label="t('files.refresh')"
          @click="browse(path)"
        >
          <RefreshCw :size="16" aria-hidden="true" />
        </Button>
        <DropdownMenu>
          <DropdownMenuTrigger as-child>
            <Button
              size="icon-sm"
              variant="ghost"
              :title="t('files.bookmarks')"
              :aria-label="t('files.bookmarks')"
            >
              <Bookmark :size="16" aria-hidden="true" :fill="saved ? 'currentColor' : 'none'" />
            </Button>
          </DropdownMenuTrigger>
          <DropdownMenuContent align="end" class="max-w-[min(380px,85vw)] max-h-70 overflow-auto">
            <DropdownMenuItem
              :disabled="!path || pending || bookmarking || bookmarksUnavailable"
              @select="toggleBookmark"
            >
              {{ t(saved ? 'files.removeBookmark' : 'files.addBookmark') }}
            </DropdownMenuItem>
            <DropdownMenuItem
              v-for="bookmark in bookmarks"
              :key="bookmark"
              :disabled="pending"
              @select="browse(bookmark)"
            >
              <span class="truncate" :title="bookmark">{{ bookmark }}</span>
            </DropdownMenuItem>
          </DropdownMenuContent>
        </DropdownMenu>
        <Button
          size="icon-sm"
          variant="ghost"
          :disabled="!path || pending"
          :title="t('files.mkdir')"
          :aria-label="t('files.mkdir')"
          @click="openAction('mkdir')"
        >
          <FolderPlus :size="16" aria-hidden="true" />
        </Button>
        <Button
          size="sm"
          variant="outline"
          :disabled="!path || pending || staging"
          :pending="staging"
          @click="upload()"
        >
          <Upload :size="15" aria-hidden="true" />{{ t('files.upload') }}
        </Button>
      </div>
    </div>
    <div
      v-if="pending || staging || drag || error || listingFailure || bookmarksUnavailable"
      class="file-feedback"
    >
      <span role="status">{{
        pending
          ? t('common.loading')
          : staging
            ? t('files.preparingTransfer')
            : drag
              ? t('files.dropFiles')
              : ''
      }}</span>
      <div v-if="error" role="alert" class="text-destructive-text">{{ error }}</div>
      <div v-if="listingFailure" role="alert" class="text-destructive-text">
        {{ listingFailure.message }}
        <Button
          variant="ghost"
          size="sm"
          :disabled="pending || blocked"
          @click="browse(listingFailure.target)"
          >{{ t('common.retry') }}</Button
        >
      </div>
      <div v-if="bookmarksUnavailable" role="alert" class="text-destructive-text">
        {{ t('files.bookmarksUnavailable') }}
        <Button
          variant="ghost"
          size="sm"
          :disabled="bookmarking || blocked"
          @click="loadBookmarks"
          >{{ t('common.retry') }}</Button
        >
      </div>
    </div>
    <div class="file-list" :aria-busy="pending">
      <table>
        <thead>
          <tr>
            <th scope="col">{{ t('files.name') }}</th>
            <th scope="col" class="file-size">{{ t('files.size') }}</th>
            <th scope="col">{{ t('files.mode') }}</th>
            <th scope="col">{{ t('files.modified') }}</th>
            <th scope="col">
              <span class="sr-only">{{ t('common.actions') }}</span>
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="entry in rows" :key="entry.name">
            <td>
              <component
                :is="entry.kind === 'directory' || entry.kind === 'file' ? 'button' : 'span'"
                class="file-name"
                :class="{ 'ui-pressable': entry.kind === 'directory' || entry.kind === 'file' }"
                :type="entry.kind === 'directory' || entry.kind === 'file' ? 'button' : undefined"
                :disabled="pending || staging"
                :title="entry.name"
                @click="openEntry(entry)"
              >
                <component
                  :is="entry.kind === 'directory' ? Folder : entry.kind === 'link' ? Link2 : File"
                  :size="15"
                  aria-hidden="true"
                />
                <span>{{ entry.name }}</span>
              </component>
            </td>
            <td class="file-size">
              {{
                entry.kind !== 'directory' && entry.size !== null
                  ? formatBytes(entry.size, locale)
                  : '—'
              }}
            </td>
            <td class="file-mode">{{ entry.mode?.toString(8).padStart(3, '0') ?? '—' }}</td>
            <td>{{ entry.modified !== null ? timeFormat.format(entry.modified * 1000) : '—' }}</td>
            <td>
              <DropdownMenu>
                <DropdownMenuTrigger as-child>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    :data-file-actions="entry.name"
                    :aria-label="t('files.actionsFor', { name: entry.name })"
                    :disabled="pending || staging"
                    ><Ellipsis :size="16" aria-hidden="true"
                  /></Button>
                </DropdownMenuTrigger>
                <DropdownMenuContent align="end">
                  <DropdownMenuItem v-if="entry.kind === 'file'" @select="openEntry(entry, true)">{{
                    t('files.edit')
                  }}</DropdownMenuItem>
                  <DropdownMenuItem
                    v-if="entry.kind === 'file'"
                    @select="transfer('transfer_download', { path: fullPath(entry.name) })"
                    >{{ t('files.download') }}</DropdownMenuItem
                  >
                  <DropdownMenuItem @select="openAction('rename', entry)">{{
                    t('files.rename')
                  }}</DropdownMenuItem>
                  <DropdownMenuItem
                    v-if="entry.kind !== 'link'"
                    @select="openAction('chmod', entry)"
                    >{{ t('files.chmod') }}</DropdownMenuItem
                  >
                  <DropdownMenuItem @select="openAction('remove', entry)">{{
                    t('files.remove')
                  }}</DropdownMenuItem>
                </DropdownMenuContent>
              </DropdownMenu>
            </td>
          </tr>
        </tbody>
      </table>
      <p v-if="directory && !rows.length && !pending" class="file-empty">
        {{ t('files.emptyFolder') }}
      </p>
    </div>
    <Dialog
      :open="!!action && action.kind !== 'remove'"
      @update:open="
        open => {
          if (!open) closeAction();
        }
      "
    >
      <DialogContent mobile="sheet" :show-close="!saving" @close-auto-focus="focusBack">
        <DialogTitle>{{ actionTitle }}</DialogTitle>
        <DialogDescription>{{
          action?.kind === 'chmod' ? t('files.modeHelp') : (action?.name ?? path)
        }}</DialogDescription>
        <form class="grid gap-3" @submit.prevent="applyChange">
          <label class="grid gap-1.5">
            <span>{{ action?.kind === 'chmod' ? t('files.mode') : t('files.name') }}</span>
            <Input
              v-model="value"
              :disabled="saving"
              :aria-invalid="!!actionError"
              autocomplete="off"
            />
          </label>
          <p v-if="actionError" role="alert" class="text-destructive-text">{{ actionError }}</p>
          <DialogFooter>
            <Button variant="outline" :disabled="saving" @click="closeAction">{{
              t('common.close')
            }}</Button>
            <Button
              type="submit"
              :disabled="saving || !valueValid"
              :pending="saving"
              :pending-label="t('common.saving')"
            >
              {{ t('common.save') }}
            </Button>
          </DialogFooter>
        </form>
      </DialogContent>
    </Dialog>
    <DestructiveConfirmDialog
      :open="action?.kind === 'remove'"
      :title="t('files.remove')"
      :message="t('files.removeConfirm', { name: action?.name })"
      :detail="actionError"
      :loading="saving"
      :confirm-label="t('files.remove')"
      @confirm="applyChange"
      @cancel="closeAction"
      @close-auto-focus="focusBack"
    />
    <RemoteEditor
      v-if="editorEnabled"
      :blocked="blocked"
      :attachment-error="attachmentError"
      :retryable="retryable"
      :path="editPath"
      :tab="tab.id"
      :effective-endpoint="actualTargetLabel"
      :route-summary="routeSummary"
      :guard-write="guardWrite"
      @retry="emit('retry')"
      @close="editPath = ''"
      @close-auto-focus="focusBack"
      @saved="browse(path)"
    />
    <Dialog
      v-if="pendingConfirmedAction"
      :open="true"
      @update:open="
        open => {
          if (!open) cancelDestinationConfirm();
        }
      "
    >
      <DialogContent>
        <DialogTitle>{{
          t(isMismatch ? 'files.mismatchTitle' : 'files.unknownTargetTitle')
        }}</DialogTitle>
        <DialogDescription>
          {{
            isMismatch
              ? t('files.mismatchDetail', {
                  hint: hintDisplay || '—',
                  actual: actualTargetLabel,
                })
              : t('files.unknownTargetDetail', { actual: actualTargetLabel })
          }}
        </DialogDescription>
        <DialogFooter>
          <Button variant="outline" @click="cancelDestinationConfirm">
            {{ t('dialogOps.cancel') }}
          </Button>
          <Button @click="confirmDestination">
            {{ t('files.confirmDestination', { actual: actualTargetLabel }) }}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </section>
</template>

<style scoped>
.file-browser {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
}
.file-browser[data-drop='true'] {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}
.file-target-bar {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 28px;
  padding: 3px 10px;
  border-bottom: 1px solid hsl(var(--border));
  background: hsl(var(--surface));
  font-size: 12px;
}
.file-target-label,
.file-target-route {
  color: hsl(var(--muted-foreground));
}
.file-context-warning {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 10px;
  border-bottom: 1px solid hsl(var(--status-warning) / 0.4);
  background: hsl(var(--status-warning) / 0.1);
  font-size: 12px;
}
.file-context-warning-text {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  min-width: 0;
  flex: 1;
}
.file-context-warning-text p {
  margin: 2px 0 0;
  color: hsl(var(--muted-foreground));
}
.file-context-warning-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.file-toolbar {
  display: flex;
  align-items: center;
  gap: 4px 12px;
  min-height: 36px;
  padding: 3px 10px;
  border-bottom: var(--workspace-divider-width, 1px) solid var(--workspace-divider);
}
.file-crumbs,
.file-controls {
  display: flex;
  align-items: center;
  gap: 3px;
}
.file-crumbs {
  min-width: 0;
  flex: 1;
  overflow: auto;
  white-space: nowrap;
}
.file-crumbs > * {
  flex: none;
}
.file-crumbs > span {
  padding: 0 7px;
  font-weight: 600;
}
.file-controls {
  margin-inline-start: auto;
  flex: none;
}
.file-feedback {
  min-height: 22px;
  padding: 2px 12px;
  font-size: 12px;
  color: hsl(var(--muted-foreground));
  overflow-wrap: anywhere;
}
.file-list {
  min-height: 0;
  flex: 1;
  overflow: auto;
}
.file-list table {
  width: 100%;
  min-width: 510px;
  table-layout: fixed;
  text-align: start;
  border-collapse: separate;
  border-spacing: 0;
}
.file-list th {
  position: sticky;
  top: 0;
  z-index: 1;
  background: hsl(var(--surface));
  text-align: start;
  color: hsl(var(--muted-foreground));
  font-weight: 600;
}
.file-list th,
.file-list td {
  padding: 4px 10px;
  border-bottom: 1px solid hsl(var(--border));
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.file-list th:nth-child(2) {
  width: 90px;
}
.file-list th:nth-child(3) {
  width: 112px;
}
.file-list th:nth-child(4) {
  width: 200px;
}
.file-list th:last-child {
  width: 48px;
}
.file-list tr td {
  transition: background-color var(--motion-fast, 150ms) var(--motion-ease-out, ease-out);
}
.file-list tr:hover td {
  background: hsl(var(--surface));
}
.file-list .file-size {
  text-align: end;
}
.file-size,
.file-mode {
  font-variant-numeric: tabular-nums;
}
.file-mode {
  font-family: monospace;
}
.file-name {
  display: flex;
  width: 100%;
  height: 28px;
  align-items: center;
  gap: 7px;
  padding: 0 3px;
  border-radius: 4px;
  text-align: start;
}
.file-name > svg {
  flex: none;
  color: hsl(var(--muted-foreground));
}
.file-name > span {
  overflow: hidden;
  text-overflow: ellipsis;
}
button.file-name:hover {
  background: hsl(var(--accent));
}
.file-empty {
  padding: 24px 12px;
  color: hsl(var(--muted-foreground));
}
@media (max-width: 640px) {
  .file-toolbar {
    flex-wrap: wrap;
  }
  .file-crumbs {
    flex-basis: 100%;
    min-height: 29px;
  }
  .file-controls {
    margin-inline-start: 0;
  }
  .file-list th:nth-child(4) {
    width: 142px;
  }
}
</style>
