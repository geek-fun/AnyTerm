<template>
  <div class="min-w-0 text-xs">
    <strong>{{ $t(revision ? 'assistant.replaceFile' : 'assistant.createFile') }}</strong>
    <code class="block break-all">{{ path }}</code>
    <code v-if="revision" class="block break-all text-muted-foreground"
      >{{ $t('assistant.fileRevision') }} {{ revision }}</code
    >
    <pre
      v-if="content.length"
      tabindex="0"
      :aria-label="$t('assistant.fileContents')"
      class="mt-1 max-h-28 overflow-auto rounded-md bg-muted p-2 font-mono focus-visible:ring-2 focus-visible:ring-ring"
      >{{ content }}</pre>
    <strong v-else class="text-destructive">{{ $t('assistant.emptyFile') }}</strong>
  </div>
</template>

<script setup lang="ts">
import type { FileWrite } from '@/common/mcp';
defineProps<FileWrite>();
</script>
