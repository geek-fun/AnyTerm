<template>
  <div class="min-w-0 text-xs">
    <strong>{{ $t(revision ? 'assistant.replaceFile' : 'assistant.createFile') }}</strong>
    <code class="block break-all">{{ path }}</code>
    <code v-if="revision" class="block break-all text-muted-foreground"
      >{{ $t('assistant.fileRevision') }} {{ revision }}</code
    >
    <p v-if="revision" class="mt-1 text-muted-foreground">
      {{ $t(diff === undefined ? 'tasks.replacement' : 'tasks.diff') }}
    </p>
    <pre
      v-if="diff || content"
      tabindex="0"
      :aria-label="$t('assistant.fileContents')"
      class="mt-1 max-h-40 overflow-auto rounded-md bg-muted p-2 font-mono focus-visible:ring-2 focus-visible:ring-ring"
      >{{ diff || content }}</pre>
    <strong v-if="!content" class="text-destructive">{{ $t('assistant.emptyFile') }}</strong>
  </div>
</template>

<script setup lang="ts">
import { computed } from 'vue';
import type { FileWrite } from '@/common/mcp';
const props = defineProps<FileWrite>();

// Show one contiguous change, including changes to the final newline. Avoid
// quadratic work when both versions approach the editor size limit.
const diff = computed(() => {
  if (!props.revision || props.previous === undefined) return;
  const before = props.previous.split('\n');
  const after = props.content.split('\n');
  const limit = Math.min(before.length, after.length);
  let start = 0,
    end = 0;
  while (start < limit && before[start] === after[start]) start++;
  while (end < limit - start && before[before.length - end - 1] === after[after.length - end - 1])
    end++;
  if (start === before.length && start === after.length) return;
  return [
    '@@ -' +
      (start + 1) +
      ',' +
      (before.length - start - end) +
      ' +' +
      (start + 1) +
      ',' +
      (after.length - start - end) +
      ' @@',
    ...before.slice(start, before.length - end).map(line => '- ' + line),
    ...after.slice(start, after.length - end).map(line => '+ ' + line),
  ].join('\n');
});
</script>
