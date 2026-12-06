import { invoke, isTauri } from '@tauri-apps/api/core';
import { shallowRef } from 'vue';
import { accountErrorKey } from './account';
import { vaultErrorKey } from './vault';

export const providerDefaults = {
  openai: { label: 'OpenAI', endpoint: 'https://api.openai.com', model: 'gpt-4o-mini' },
  anthropic: { label: 'Anthropic', endpoint: 'https://api.anthropic.com', model: '' },
  deepseek: { label: 'DeepSeek', endpoint: 'https://api.deepseek.com', model: 'deepseek-chat' },
  ollama: { label: 'Ollama', endpoint: 'http://127.0.0.1:11434', model: '' },
};
export type ProviderKind = keyof typeof providerDefaults;
export type ProviderSettings = {
  kind: ProviderKind;
  endpoint: string;
  model: string;
  hasKey?: boolean;
  legacyKeychainCleanupPending?: boolean;
};
export type Suggestion = { command: string; explanation: string };
export type ContextUsage = { usedTokens: number; capacity: number };
export type AssistantEvent =
  | { kind: 'delta'; content: string }
  | { kind: 'suggestion'; suggestion: Suggestion }
  | { kind: 'context'; usage: ContextUsage };

export const assistantProvider = shallowRef<ProviderSettings | null>();
let providerLoad: Promise<void> | undefined;

export const loadAssistantProvider = () => {
  if (!isTauri()) return Promise.resolve();
  providerLoad ??= invoke<ProviderSettings | null>('get_assistant_provider')
    .then(provider => {
      assistantProvider.value = provider;
    })
    .finally(() => {
      providerLoad = undefined;
    });
  return providerLoad;
};

export const assistantErrorKey = (error: unknown) => {
  const code = error instanceof Error ? error.message : String(error);
  if (code.startsWith('ACCOUNT_')) return accountErrorKey(error);
  if (code === 'VAULT_SECRET_MISSING') return 'assistant.keyRequired';
  if (code.startsWith('VAULT_') || code.startsWith('STORAGE_')) {
    return vaultErrorKey(error, 'vault.unavailable');
  }
  const errors: Record<string, string> = {
    ASSISTANT_BUSY: 'busyError',
    ASSISTANT_COMMAND_BLOCKED: 'commandBlocked',
    ASSISTANT_COMMAND_INVALID: 'commandBlocked',
    ASSISTANT_COMPACT_FAILED: 'compactFailed',
    ASSISTANT_INPUT_INVALID: 'invalidInput',
    ASSISTANT_KEYCHAIN_UNAVAILABLE: 'keychainUnavailable',
    ASSISTANT_KEY_REQUIRED: 'keyRequired',
    ASSISTANT_PASTE_UNAVAILABLE: 'pasteUnavailable',
    ASSISTANT_PROVIDER_INVALID: 'invalidProvider',
    ASSISTANT_PROVIDER_REQUIRED: 'providerRequired',
    SSH_SESSION_NOT_FOUND: 'sessionUnavailable',
  };
  return `assistant.${errors[code] ?? 'requestFailed'}`;
};
