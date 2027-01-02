<script lang="ts">
import anthropic from '@lobehub/icons-static-svg/icons/anthropic.svg';
import azure from '@lobehub/icons-static-svg/icons/azure-color.svg';
import deepseek from '@lobehub/icons-static-svg/icons/deepseek-color.svg';
import gemini from '@lobehub/icons-static-svg/icons/gemini-color.svg';
import grok from '@lobehub/icons-static-svg/icons/grok.svg';
import kimi from '@lobehub/icons-static-svg/icons/kimi.svg';
import lmStudio from '@lobehub/icons-static-svg/icons/lmstudio.svg';
import minimax from '@lobehub/icons-static-svg/icons/minimax-color.svg';
import mistral from '@lobehub/icons-static-svg/icons/mistral-color.svg';
import ollama from '@lobehub/icons-static-svg/icons/ollama.svg';
import openai from '@lobehub/icons-static-svg/icons/openai.svg';
import openrouter from '@lobehub/icons-static-svg/icons/openrouter.svg';
import qwen from '@lobehub/icons-static-svg/icons/qwen-color.svg';
import zhipu from '@lobehub/icons-static-svg/icons/zhipu-color.svg';

const logos = new Map([
  ['openai', { src: openai, dark: 'dark:invert' }],
  ['anthropic', { src: anthropic, dark: 'dark:invert' }],
  ['gemini', { src: gemini }],
  ['deepseek', { src: deepseek, dark: 'dark:brightness-125' }],
  ['kimi', { src: kimi, dark: 'dark:invert' }],
  ['qwen', { src: qwen, dark: 'dark:brightness-150 dark:contrast-60' }],
  ['zhipu', { src: zhipu, dark: 'dark:brightness-150' }],
  ['minimax', { src: minimax }],
  ['openrouter', { src: openrouter, dark: 'dark:invert' }],
  ['grok', { src: grok, dark: 'dark:invert' }],
  ['mistral', { src: mistral }],
  ['azure-openai', { src: azure }],
  ['ollama', { src: ollama, dark: 'dark:invert' }],
  ['lm-studio', { src: lmStudio, dark: 'dark:invert' }],
]);
</script>

<script setup lang="ts">
import { Cpu, Plug } from 'lucide-vue-next';
import { computed } from 'vue';

const props = defineProps<{ kind?: string }>();
const logo = computed(() => logos.get(props.kind?.trim().toLowerCase() ?? ''));
</script>

<template>
  <img
    v-if="logo"
    :src="logo.src"
    :class="logo.dark"
    class="provider-icon h-4 w-4 shrink-0"
    alt=""
    aria-hidden="true"
    draggable="false"
  />
  <component
    :is="kind ? Plug : Cpu"
    v-else
    class="provider-icon shrink-0"
    :size="16"
    aria-hidden="true"
  />
</template>
