<template>
  <form class="provider-form" @submit.prevent="save">
    <label class="provider-field" for="assistant-provider">
      <span>{{ $t('assistant.provider') }}</span>
      <select
        id="assistant-provider"
        v-model="kind"
        class="ui-field"
        :disabled="busy"
        @change="changeProvider"
      >
        <option v-for="(provider, id) in providerDefaults" :key="id" :value="id">
          {{ provider.label }}
        </option>
      </select>
    </label>
    <label class="provider-field" for="assistant-model">
      <span>{{ $t('assistant.model') }}</span>
      <Input id="assistant-model" v-model="model" required :disabled="busy" maxlength="200" />
    </label>
    <label v-if="kind !== 'ollama'" class="provider-field" for="assistant-api-key">
      <span>{{ $t('assistant.apiKey') }}</span>
      <Input
        id="assistant-api-key"
        v-model="apiKey"
        type="password"
        :disabled="busy"
        :required="assistantProvider?.kind !== kind"
        maxlength="1500"
      />
      <small v-if="assistantProvider?.kind === kind">{{ $t('assistant.keepKey') }}</small>
    </label>
    <p class="provider-endpoint">{{ providerDefaults[kind].endpoint }}</p>
    <p v-if="error" class="page-notice" role="alert">{{ $t(error) }}</p>
    <p v-else-if="status" role="status">{{ $t(status) }}</p>
    <div class="provider-actions">
      <Button type="submit" :disabled="busy">
        {{ $t(busy ? 'assistant.saving' : 'assistant.saveProvider') }}
      </Button>
      <Button
        v-if="assistantProvider"
        type="button"
        variant="outline"
        :disabled="busy"
        @click="clear"
      >
        {{ $t('assistant.clearProvider') }}
      </Button>
    </div>
  </form>
  <form class="provider-form command-rules" @submit.prevent="saveRules">
    <h3>{{ $t('assistant.commandRules') }}</h3>
    <label class="provider-field" for="assistant-command-rules">
      <span>{{ $t('assistant.blockedPatterns') }}</span>
      <textarea
        id="assistant-command-rules"
        v-model="blockedPatterns"
        class="ui-field"
        :disabled="savingRules"
        aria-describedby="assistant-rules-help"
        maxlength="6432"
        rows="4"
        spellcheck="false"
      ></textarea>
      <small id="assistant-rules-help">{{ $t('assistant.commandRulesHelp') }}</small>
    </label>
    <p v-if="rulesError" class="page-notice" role="alert">{{ $t(rulesError) }}</p>
    <p v-else-if="rulesSaved" role="status">{{ $t('assistant.commandRulesSaved') }}</p>
    <Button type="submit" variant="outline" class="justify-self-start" :disabled="savingRules">
      {{ $t(savingRules ? 'assistant.saving' : 'assistant.saveCommandRules') }}
    </Button>
  </form>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core';
import { Button } from '@/components/ui/button';
import { Input } from '@/components/ui/input';
import {
  assistantErrorKey,
  assistantProvider,
  loadAssistantProvider,
  providerDefaults,
  type ProviderKind,
  type ProviderSettings,
} from '@/common/assistant';

const kind = ref<ProviderKind>('openai');
const model = ref(providerDefaults.openai.model);
const apiKey = ref('');
const error = ref('');
const status = ref('');
const busy = ref(false);
const blockedPatterns = ref('');
const rulesError = ref('');
const rulesSaved = ref(false);
const savingRules = ref(false);

const changeProvider = () => {
  apiKey.value = '';
  error.value = '';
  status.value = '';
  model.value =
    assistantProvider.value?.kind === kind.value
      ? assistantProvider.value.model
      : providerDefaults[kind.value].model;
};

onMounted(async () => {
  busy.value = true;
  try {
    await loadAssistantProvider();
    kind.value = assistantProvider.value?.kind ?? 'openai';
    changeProvider();
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    busy.value = false;
  }
});

onMounted(async () => {
  savingRules.value = true;
  try {
    blockedPatterns.value = (await invoke<string[]>('get_assistant_command_rules')).join('\n');
  } catch {
    rulesError.value = 'assistant.commandRulesUnavailable';
  } finally {
    savingRules.value = false;
  }
});

const saveRules = async () => {
  if (savingRules.value) return;
  rulesError.value = '';
  rulesSaved.value = false;
  savingRules.value = true;
  try {
    const patterns = blockedPatterns.value
      .split('\n')
      .map(value => value.trim())
      .filter(Boolean);
    const saved = await invoke<string[]>('save_assistant_command_rules', { patterns });
    blockedPatterns.value = saved.join('\n');
    rulesSaved.value = true;
  } catch (failure) {
    rulesError.value = String(failure).includes('ASSISTANT_RULES_INVALID')
      ? 'assistant.commandRulesInvalid'
      : 'assistant.commandRulesUnavailable';
  } finally {
    savingRules.value = false;
  }
};

const save = async () => {
  if (busy.value || !model.value.trim()) return;
  error.value = '';
  status.value = '';
  busy.value = true;
  try {
    assistantProvider.value = await invoke<ProviderSettings>('save_assistant_provider', {
      kind: kind.value,
      model: model.value,
      apiKey: apiKey.value,
    });
    apiKey.value = '';
    status.value = 'assistant.providerSaved';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    busy.value = false;
  }
};

const clear = async () => {
  if (busy.value) return;
  error.value = '';
  status.value = '';
  busy.value = true;
  try {
    await invoke('clear_assistant_provider');
    assistantProvider.value = null;
    changeProvider();
    status.value = 'assistant.providerCleared';
  } catch (failure) {
    error.value = assistantErrorKey(failure);
  } finally {
    busy.value = false;
  }
};
</script>

<style scoped>
.provider-form {
  display: grid;
  gap: 14px;
  max-width: 440px;
  padding: 16px var(--page-gutter);
}
.provider-field {
  display: grid;
  gap: 6px;
}
.provider-field select {
  height: 32px;
  padding-inline: 9px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
}
.provider-field textarea {
  width: 100%;
  resize: vertical;
  padding: 8px;
  border: 1px solid hsl(var(--border));
  border-radius: 6px;
  background: hsl(var(--background));
}
.command-rules {
  border-block-start: 1px solid hsl(var(--border));
}
.provider-endpoint,
small {
  color: hsl(var(--muted-foreground));
  overflow-wrap: anywhere;
}
.provider-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
</style>
