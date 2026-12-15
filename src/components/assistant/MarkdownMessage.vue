<template>
  <div class="markdown-message">
    <template v-for="(block, index) in blocks" :key="index">
      <div v-if="block.kind === 'code'" class="md-code-block">
        <div class="md-code-header">
          <span class="md-code-lang">{{ block.lang || $t('assistant.codePlain') }}</span>
          <div class="md-code-actions">
            <Button
              v-if="connected && isRunnable(block.lang, block.code)"
              type="button"
              size="sm"
              variant="ghost"
              class="h-6 px-1.5 text-[11px]"
              :disabled="busy"
              :aria-label="$t('assistant.runCodeBlock')"
              @click="emit('run', block.code)"
            >
              <Play :size="11" aria-hidden="true" />
              {{ $t('assistant.run') }}
            </Button>
            <Button
              v-if="connected"
              type="button"
              size="sm"
              variant="ghost"
              class="h-6 px-1.5 text-[11px]"
              :disabled="busy"
              :aria-label="$t('assistant.insertCodeBlock')"
              @click="emit('insert', block.code)"
            >
              <CornerDownLeft :size="11" aria-hidden="true" />
              {{ $t('assistant.insert') }}
            </Button>
            <Button
              type="button"
              size="sm"
              variant="ghost"
              class="h-6 px-1.5 text-[11px]"
              :aria-label="$t('assistant.copyCodeBlock')"
              @click="emit('copy', block.code)"
            >
              <Copy :size="11" aria-hidden="true" />
              {{ $t('assistant.copy') }}
            </Button>
          </div>
        </div>
        <!-- eslint-disable-next-line vue/no-v-html -->
        <pre class="md-code-pre"><code class="hljs" v-html="block.highlighted" /></pre>
      </div>
      <!-- eslint-disable-next-line vue/no-v-html -->
      <div v-else class="md-prose" v-html="block.html" />
    </template>
  </div>
</template>

<script setup lang="ts">
import DOMPurify from 'dompurify';
import hljs from 'highlight.js/lib/core';
import bash from 'highlight.js/lib/languages/bash';
import diff from 'highlight.js/lib/languages/diff';
import dockerfile from 'highlight.js/lib/languages/dockerfile';
import ini from 'highlight.js/lib/languages/ini';
import javascript from 'highlight.js/lib/languages/javascript';
import json from 'highlight.js/lib/languages/json';
import nginx from 'highlight.js/lib/languages/nginx';
import python from 'highlight.js/lib/languages/python';
import shell from 'highlight.js/lib/languages/shell';
import sql from 'highlight.js/lib/languages/sql';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import yaml from 'highlight.js/lib/languages/yaml';
import MarkdownIt from 'markdown-it';
import { Copy, CornerDownLeft, Play } from 'lucide-vue-next';
import { computed } from 'vue';
import { Button } from '@/components/ui/button';

let languagesRegistered = false;
const ensureLanguages = () => {
  if (languagesRegistered) return;
  languagesRegistered = true;
  hljs.registerLanguage('bash', bash);
  hljs.registerLanguage('sh', bash);
  hljs.registerLanguage('zsh', bash);
  hljs.registerLanguage('shell', shell);
  hljs.registerLanguage('json', json);
  hljs.registerLanguage('yaml', yaml);
  hljs.registerLanguage('yml', yaml);
  hljs.registerLanguage('ini', ini);
  hljs.registerLanguage('toml', ini);
  hljs.registerLanguage('dockerfile', dockerfile);
  hljs.registerLanguage('nginx', nginx);
  hljs.registerLanguage('sql', sql);
  hljs.registerLanguage('python', python);
  hljs.registerLanguage('py', python);
  hljs.registerLanguage('typescript', typescript);
  hljs.registerLanguage('ts', typescript);
  hljs.registerLanguage('javascript', javascript);
  hljs.registerLanguage('js', javascript);
  hljs.registerLanguage('diff', diff);
  hljs.registerLanguage('xml', xml);
  hljs.registerLanguage('html', xml);
};

const md = new MarkdownIt({
  html: false,
  linkify: true,
  breaks: true,
});

const defaultLinkOpen =
  md.renderer.rules.link_open ??
  ((tokens, idx, options, _env, self) => self.renderToken(tokens, idx, options));

md.renderer.rules.link_open = (tokens, idx, options, env, self) => {
  tokens[idx].attrSet('target', '_blank');
  tokens[idx].attrSet('rel', 'noopener noreferrer');
  return defaultLinkOpen(tokens, idx, options, env, self);
};

const sanitize = (html: string) =>
  DOMPurify.sanitize(html, {
    ALLOWED_TAGS: [
      'p',
      'br',
      'strong',
      'em',
      'code',
      'pre',
      'ul',
      'ol',
      'li',
      'blockquote',
      'h1',
      'h2',
      'h3',
      'h4',
      'a',
      'table',
      'thead',
      'tbody',
      'tr',
      'th',
      'td',
      'hr',
      'span',
      'del',
    ],
    ALLOWED_ATTR: ['href', 'target', 'rel', 'class'],
  });

const SHELL_LANGS = new Set(['', 'sh', 'bash', 'zsh', 'shell', 'console', 'cmd', 'powershell']);

const props = defineProps<{
  content: string;
  connected?: boolean;
  busy?: boolean;
}>();

const emit = defineEmits<{
  insert: [code: string];
  copy: [code: string];
  run: [code: string];
}>();

type RenderedBlock =
  | { kind: 'prose'; html: string }
  | { kind: 'code'; lang: string; code: string; highlighted: string };

const highlightCode = (code: string, lang: string): string => {
  ensureLanguages();
  const normalized = lang.trim().toLowerCase();
  try {
    if (normalized && hljs.getLanguage(normalized)) {
      return sanitize(hljs.highlight(code, { language: normalized, ignoreIllegals: true }).value);
    }
  } catch {
    // Fall back to escaped plain text.
  }
  return sanitize(md.utils.escapeHtml(code));
};

const isRunnable = (lang: string, code: string) => {
  const trimmed = code.trim();
  if (!trimmed || trimmed.includes('\n')) return false;
  return SHELL_LANGS.has(lang.trim().toLowerCase());
};

const blocks = computed<RenderedBlock[]>(() => {
  const text = props.content ?? '';
  if (!text) return [];
  const result: RenderedBlock[] = [];
  const fenceRegex = /```([a-zA-Z0-9_+-]*)\n([\s\S]*?)(?:```|$)/g;
  let lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = fenceRegex.exec(text)) !== null) {
    if (match.index > lastIndex) {
      const prose = text.slice(lastIndex, match.index).trim();
      if (prose) result.push({ kind: 'prose', html: sanitize(md.render(prose)) });
    }
    const lang = match[1] ?? '';
    const code = (match[2] ?? '').replace(/\n$/, '');
    result.push({
      kind: 'code',
      lang,
      code,
      highlighted: highlightCode(code, lang),
    });
    lastIndex = fenceRegex.lastIndex;
  }
  if (lastIndex < text.length) {
    const tail = text.slice(lastIndex).trim();
    if (tail) result.push({ kind: 'prose', html: sanitize(md.render(tail)) });
  }
  return result;
});
</script>

<style scoped>
.markdown-message {
  display: grid;
  gap: 8px;
  font-size: 13px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}

.md-prose :deep(p) {
  margin: 0 0 6px;
}

.md-prose :deep(p:last-child) {
  margin-bottom: 0;
}

.md-prose :deep(ul),
.md-prose :deep(ol) {
  margin: 4px 0 6px;
  padding-inline-start: 18px;
}

.md-prose :deep(li) {
  margin-block: 2px;
}

.md-prose :deep(h1),
.md-prose :deep(h2),
.md-prose :deep(h3),
.md-prose :deep(h4) {
  margin: 8px 0 4px;
  font-size: 13px;
  font-weight: 600;
}

.md-prose :deep(code) {
  border-radius: 4px;
  background: hsl(var(--surface));
  padding: 1px 4px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
}

.md-prose :deep(blockquote) {
  margin: 4px 0;
  border-inline-start: 2px solid hsl(var(--border));
  padding-inline-start: 10px;
  color: hsl(var(--muted-foreground));
}

.md-prose :deep(a) {
  color: hsl(var(--primary-text));
  text-decoration: underline;
}

.md-prose :deep(table) {
  width: 100%;
  border-collapse: collapse;
  font-size: 12px;
  margin-block: 6px;
}

.md-prose :deep(th),
.md-prose :deep(td) {
  border: 1px solid hsl(var(--border));
  padding: 4px 6px;
  text-align: start;
}

.md-code-block {
  overflow: hidden;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--surface));
}

.md-code-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  border-block-end: 1px solid hsl(var(--border));
  padding: 3px 6px 3px 10px;
  background: hsl(var(--card));
}

.md-code-lang {
  font-size: 11px;
  font-weight: 500;
  text-transform: lowercase;
  color: hsl(var(--muted-foreground));
}

.md-code-actions {
  display: flex;
  align-items: center;
  gap: 2px;
}

.md-code-pre {
  margin: 0;
  max-height: 18rem;
  overflow: auto;
  padding: 8px 10px;
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 12px;
  line-height: 1.45;
  white-space: pre;
  user-select: text;
}

.md-code-pre :deep(.hljs-keyword),
.md-code-pre :deep(.hljs-selector-tag) {
  color: hsl(var(--primary-text));
}

.md-code-pre :deep(.hljs-string),
.md-code-pre :deep(.hljs-attr) {
  color: hsl(var(--success-text, 142 70% 35%));
}

.md-code-pre :deep(.hljs-comment) {
  color: hsl(var(--muted-foreground));
}

.md-code-pre :deep(.hljs-number),
.md-code-pre :deep(.hljs-literal) {
  color: hsl(var(--warning-text, 35 80% 42%));
}
</style>
