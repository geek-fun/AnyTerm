<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { basicSetup } from 'codemirror';
import { LanguageDescription } from '@codemirror/language';
import { languages } from '@codemirror/language-data';
import { openSearchPanel } from '@codemirror/search';
import { Compartment, EditorState } from '@codemirror/state';
import { oneDark } from '@codemirror/theme-one-dark';
import { EditorView } from '@codemirror/view';
import { Button } from '@/components/ui/button';
import {
  Dialog,
  DialogContent,
  DialogPageAction,
  DialogDescription,
  DialogFooter,
  DialogTitle,
} from '@/components/ui/dialog';
import { sftpError, type RemoteDocument } from '@/common/sftp';
import { useLang } from '@/lang';

const props = defineProps<{
  path: string;
  tab: string;
  blocked?: boolean;
  attachmentError?: string;
  retryable?: boolean;
  effectiveEndpoint?: string;
  routeSummary?: string;
  guardWrite: (operation: () => void) => void;
}>();
const emit = defineEmits<{ retry: []; close: []; saved: []; 'close-auto-focus': [event: Event] }>();
const { t, te, locale } = useLang();
const describe = (error: unknown) => sftpError(error, key => (te(key) ? t(key) : key));
const target = ref<HTMLElement>();
const loading = ref(false);
const saving = ref(false);
const error = ref('');
const dirty = ref(false);
const discard = ref(false);
const doc = shallowRef<RemoteDocument>();
const theme = new Compartment();
const editable = new Compartment();
let editor: EditorView | undefined;
let generation = 0;
let themeObserver: MutationObserver | undefined;

const themeExtension = () => (document.documentElement.classList.contains('dark') ? oneDark : []);
const searchPhrases = (): Record<string, string> => {
  if (locale.value !== 'zhCN') return {};
  return {
    Find: '查找',
    Replace: '替换',
    next: '下一个',
    previous: '上一个',
    all: '全部',
    'match case': '区分大小写',
    regexp: '正则表达式',
    'by word': '全字匹配',
    replace: '替换',
    'replace all': '全部替换',
    close: '关闭',
    'Go to line': '转到行',
    'go to line': '转到行',
    'Selection deleted': '选区已删除',
    'Fold line': '折叠行',
    'Unfold line': '展开行',
  };
};
const destroy = () => {
  editor?.destroy();
  editor = undefined;
  themeObserver?.disconnect();
};
const openDocument = async (path: string) => {
  const request = ++generation;
  destroy();
  doc.value = undefined;
  error.value = '';
  dirty.value = false;
  discard.value = false;
  loading.value = !!path;
  if (!path) return;
  try {
    const result = await invoke<RemoteDocument>('sftp_read_text', { tab: props.tab, path });
    if (request !== generation) return;
    doc.value = result;
    await nextTick();
    if (request !== generation || !target.value) return;
    const syntax = new Compartment();
    editor = new EditorView({
      parent: target.value,
      state: EditorState.create({
        doc: result.text,
        extensions: [
          basicSetup,
          syntax.of([]),
          theme.of(themeExtension()),
          editable.of([]),
          EditorState.phrases.of(searchPhrases()),
          EditorState.lineSeparator.of(result.text.includes('\r\n') ? '\r\n' : '\n'),
          EditorView.contentAttributes.of({
            'aria-label': t('files.editor'),
            'data-shortcut-input': 'true',
          }),
          EditorView.updateListener.of(update => {
            if (update.docChanged) dirty.value = update.state.sliceDoc() !== doc.value?.text;
          }),
        ],
      }),
    });
    const filename = path.slice(path.lastIndexOf('/') + 1);
    const language = LanguageDescription.matchFilename(languages, filename);
    if (language) {
      void language
        .load()
        .then(extension => {
          if (request === generation) editor?.dispatch({ effects: syntax.reconfigure(extension) });
        })
        .catch(() => {});
    }
    themeObserver = new MutationObserver(() =>
      editor?.dispatch({ effects: theme.reconfigure(themeExtension()) }),
    );
    themeObserver.observe(document.documentElement, { attributeFilter: ['class'] });
    editor.focus();
  } catch (cause) {
    if (request === generation) error.value = describe(cause);
  } finally {
    if (request === generation) loading.value = false;
  }
};
watch(
  () => props.path,
  path => void openDocument(path),
  { immediate: true },
);
onUnmounted(() => {
  generation++;
  destroy();
});
const search = () => {
  if (editor) openSearchPanel(editor);
};
const close = () => {
  if (saving.value) return;
  if (dirty.value) discard.value = true;
  else emit('close');
};
const save = () => {
  const request = generation;
  props.guardWrite(() => {
    if (request === generation && props.path) void saveConfirmed();
  });
};
const saveConfirmed = async () => {
  if (props.blocked || !editor || !doc.value || saving.value || !dirty.value) return;
  const request = generation;
  const text = editor.state.sliceDoc();
  saving.value = true;
  error.value = '';
  editor.dispatch({
    effects: editable.reconfigure([EditorView.editable.of(false), EditorState.readOnly.of(true)]),
  });
  try {
    const saved = await invoke<RemoteDocument>('sftp_save_text', {
      tab: props.tab,
      path: props.path,
      text,
      revision: doc.value.revision,
    });
    if (request !== generation) return;
    doc.value = saved;
    dirty.value = false;
    emit('saved');
  } catch (cause) {
    if (request === generation) error.value = describe(cause);
  } finally {
    saving.value = false;
    if (request === generation) editor?.dispatch({ effects: editable.reconfigure([]) });
  }
};
</script>

<template>
  <Dialog
    :open="!!path"
    @update:open="
      open => {
        if (!open) close();
      }
    "
  >
    <DialogContent
      mobile="page"
      class="remote-editor max-w-3xl"
      :show-close="!saving"
      @close-auto-focus="emit('close-auto-focus', $event)"
      @interact-outside.prevent
    >
      <DialogTitle>{{ t('files.editor') }}</DialogTitle>
      <DialogDescription class="break-all">
        <span>{{ path }}</span>
        <span v-if="effectiveEndpoint" class="block text-xs text-muted-foreground mt-0.5">
          {{ t('files.actualTarget') }}: {{ effectiveEndpoint }}
          <template v-if="routeSummary"> · {{ routeSummary }}</template>
        </span>
      </DialogDescription>
      <div v-show="doc" ref="target" class="remote-editor-content"></div>
      <div v-if="blocked" role="status" class="flex items-center gap-2">
        {{ attachmentError || t('sessions.status.connecting') }}
        <Button v-if="retryable" variant="outline" size="sm" @click="emit('retry')">{{
          t('common.retry')
        }}</Button>
      </div>
      <p v-if="loading" role="status">{{ t('common.loading') }}</p>
      <p v-if="error" role="alert" class="text-destructive-text">{{ error }}</p>
      <p v-if="discard" role="alert">{{ t('files.unsaved') }}</p>
      <DialogFooter class="gap-2">
        <template v-if="discard">
          <Button variant="outline" @click="discard = false">{{ t('files.keepEditing') }}</Button>
          <Button variant="destructive" @click="emit('close')">{{
            t('files.discardChanges')
          }}</Button>
        </template>
        <template v-else>
          <Button v-if="error && !doc && !blocked" variant="outline" @click="openDocument(path)">{{
            t('common.retry')
          }}</Button>
          <Button v-if="doc" variant="outline" :disabled="loading || saving" @click="search">{{
            t('files.findReplace')
          }}</Button>
          <DialogPageAction
            ><Button
              :disabled="blocked || !dirty || saving"
              :pending="saving"
              :pending-label="t('common.saving')"
              @click="save"
              >{{ t('common.save') }}</Button
            ></DialogPageAction
          >
        </template>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>

<style scoped>
.remote-editor {
  width: min(760px, calc(100vw - 24px));
}
.remote-editor-content {
  border: 1px solid hsl(var(--border));
  overflow: hidden;
  border-radius: 5px;
}
.remote-editor-content :deep(.cm-editor) {
  height: min(53vh, 460px);
}
.remote-editor-content :deep(.cm-editor.cm-focused) {
  outline: 2px solid hsl(var(--ring));
  outline-offset: -2px;
}
.remote-editor-content :deep(.cm-scroller) {
  font-family: monospace;
}
.remote-editor-content :deep(.cm-search) {
  white-space: normal;
}
</style>
