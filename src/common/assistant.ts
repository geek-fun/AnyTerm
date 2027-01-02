import type { McpTools } from './mcp';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { computed, ref } from 'vue';
import { vaultErrorKey } from './vault';

export type ProviderPresetGroup = 'cloud' | 'local' | 'custom';
export type ApiCompatibility = 'openai-compatible' | 'anthropic' | 'local';
export type ApiStyle = 'completions' | 'responses' | 'anthropic-messages';
export type AuthStyle = 'bearer' | 'api-key' | 'none';
export type ProxyMode = 'none' | 'system' | 'manual';
export type ReasoningEffort = 'auto' | 'off' | 'low' | 'medium' | 'high' | 'max';
export type CommandRiskLevel = 'safe' | 'elevated' | 'destructive';
export type AiAccessLevel = 'no_access' | 'read_only' | 'read_modify' | 'full_access' | 'custom';
export type ApprovalMode = 'Ask' | 'Auto';

export type ProviderPreset = {
  kind: string;
  label: string;
  group: ProviderPresetGroup;
  apiCompatibility: ApiCompatibility;
  apiStyle: ApiStyle;
  authStyle: AuthStyle;
  defaultBaseUrl: string;
  defaultModel: string;
  requiresApiKey: boolean;
  showBaseUrlInBasic: boolean;
};

export const providerPresets: readonly ProviderPreset[] = [
  {
    kind: 'openai',
    label: 'OpenAI',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.openai.com/v1',
    defaultModel: 'gpt-4o-mini',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'anthropic',
    label: 'Anthropic',
    group: 'cloud',
    apiCompatibility: 'anthropic',
    apiStyle: 'anthropic-messages',
    authStyle: 'api-key',
    defaultBaseUrl: 'https://api.anthropic.com/v1',
    defaultModel: 'claude-sonnet-4-6',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'gemini',
    label: 'Google Gemini',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://generativelanguage.googleapis.com/v1beta/openai',
    defaultModel: 'gemini-2.5-flash',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'deepseek',
    label: 'DeepSeek',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.deepseek.com/v1',
    defaultModel: 'deepseek-chat',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'kimi',
    label: 'Kimi',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.moonshot.cn/v1',
    defaultModel: 'kimi-k3',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'qwen',
    label: 'Qwen',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://dashscope.aliyuncs.com/compatible-mode/v1',
    defaultModel: 'qwen-plus',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'zhipu',
    label: 'Zhipu',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://open.bigmodel.cn/api/paas/v4',
    defaultModel: 'glm-5.3-flash',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'minimax',
    label: 'MiniMax',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.minimax.chat/v1',
    defaultModel: 'MiniMax-M3.1-Flash',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'openrouter',
    label: 'OpenRouter',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://openrouter.ai/api/v1',
    defaultModel: '',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'grok',
    label: 'Grok',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.x.ai/v1',
    defaultModel: 'grok-3',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'mistral',
    label: 'Mistral',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: 'https://api.mistral.ai/v1',
    defaultModel: 'mistral-large-latest',
    requiresApiKey: true,
    showBaseUrlInBasic: false,
  },
  {
    kind: 'azure-openai',
    label: 'Azure OpenAI',
    group: 'cloud',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'api-key',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresApiKey: true,
    showBaseUrlInBasic: true,
  },
  {
    kind: 'ollama',
    label: 'Ollama',
    group: 'local',
    apiCompatibility: 'local',
    apiStyle: 'completions',
    authStyle: 'none',
    defaultBaseUrl: 'http://127.0.0.1:11434/v1',
    defaultModel: '',
    requiresApiKey: false,
    showBaseUrlInBasic: true,
  },
  {
    kind: 'lm-studio',
    label: 'LM Studio',
    group: 'local',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'none',
    defaultBaseUrl: 'http://127.0.0.1:1234/v1',
    defaultModel: '',
    requiresApiKey: false,
    showBaseUrlInBasic: true,
  },
  {
    kind: 'custom-openai',
    label: 'Custom OpenAI-Compatible',
    group: 'custom',
    apiCompatibility: 'openai-compatible',
    apiStyle: 'completions',
    authStyle: 'bearer',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresApiKey: false,
    showBaseUrlInBasic: true,
  },
  {
    kind: 'custom-anthropic',
    label: 'Custom Anthropic-Compatible',
    group: 'custom',
    apiCompatibility: 'anthropic',
    apiStyle: 'anthropic-messages',
    authStyle: 'api-key',
    defaultBaseUrl: '',
    defaultModel: '',
    requiresApiKey: false,
    showBaseUrlInBasic: true,
  },
];

export const getPreset = (kind: string): ProviderPreset =>
  providerPresets.find(preset => preset.kind === kind.toLowerCase()) ??
  providerPresets.find(preset => preset.kind === 'custom-openai')!;

export const providerDefaults = {
  openai: { label: 'OpenAI', endpoint: 'https://api.openai.com/v1', model: 'gpt-4o-mini' },
  anthropic: { label: 'Anthropic', endpoint: 'https://api.anthropic.com/v1', model: '' },
  deepseek: { label: 'DeepSeek', endpoint: 'https://api.deepseek.com/v1', model: 'deepseek-chat' },
  ollama: { label: 'Ollama', endpoint: 'http://127.0.0.1:11434/v1', model: '' },
};
export type ProviderKind = keyof typeof providerDefaults;

export type ProviderSettings = {
  kind: ProviderKind;
  endpoint: string;
  model: string;
  hasKey?: boolean;
  legacyKeychainCleanupPending?: boolean;
};

export type AssistantModelEntry = {
  providerId: string;
  name: string;
  displayName?: string | null;
  enabled: boolean;
  manual: boolean;
  supportsReasoning?: boolean | null;
  reasoningEffort: ReasoningEffort;
  reasoningStops: ReasoningEffort[];
  contextWindowOverride?: number | null;
  maxOutputTokens?: number | null;
  lastProbeStatus?: 'ok' | 'failed' | 'timeout' | null;
  lastProbeLatencyMs?: number | null;
  lastProbeError?: string | null;
  lastProbedAt?: number | null;
};

export type AssistantProviderProfile = {
  id: string;
  name: string;
  kind: string;
  apiCompatibility: ApiCompatibility;
  apiStyle: ApiStyle;
  authStyle: AuthStyle;
  baseUrl: string;
  modelsUrl?: string | null;
  proxyMode: ProxyMode;
  proxyUrl?: string | null;
  proxyUsername?: string | null;
  hasProxyPassword: boolean;
  skipTlsVerify: boolean;
  contextWindowOverride?: number | null;
  maxOutputTokens?: number | null;
  enabled: boolean;
  isDefault: boolean;
  selectedModel: string;
  hasKey: boolean;
  headerNames: string[];
  modelsRefreshedAt?: number | null;
  legacyKeychainCleanupPending: boolean;
  models: AssistantModelEntry[];
};

export type SaveAssistantProviderInput = {
  id?: string | null;
  name: string;
  kind: string;
  apiCompatibility?: ApiCompatibility;
  apiStyle?: ApiStyle;
  authStyle?: AuthStyle;
  baseUrl?: string | null;
  modelsUrl?: string | null;
  proxyMode?: ProxyMode;
  proxyUrl?: string | null;
  proxyUsername?: string | null;
  proxyPassword?: string | null;
  clearProxyPassword?: boolean;
  skipTlsVerify?: boolean;
  contextWindowOverride?: number | null;
  maxOutputTokens?: number | null;
  enabled?: boolean;
  isDefault?: boolean;
  selectedModel?: string | null;
  apiKey?: string | null;
  clearApiKey?: boolean;
  customHeaders?: Record<string, string> | null;
};

export type UpdateAssistantModelInput = {
  providerId: string;
  name: string;
  displayName?: string | null;
  enabled?: boolean;
  supportsReasoning?: boolean | null;
  reasoningEffort?: ReasoningEffort;
  contextWindowOverride?: number | null;
  maxOutputTokens?: number | null;
};

export type ErrorCategory =
  | 'auth'
  | 'tls'
  | 'proxy'
  | 'timeout'
  | 'network'
  | 'not_found'
  | 'rate_limit'
  | 'server'
  | 'context_length'
  | 'invalid_config'
  | 'unknown';

export type ConnectionTestResult = {
  valid: boolean;
  latencyMs: number;
  error?: string | null;
  errorCategory?: ErrorCategory | null;
  modelCount?: number | null;
};

export type ModelProbeResult = {
  model: string;
  status: 'ok' | 'failed' | 'timeout';
  latencyMs: number;
  error?: string | null;
  errorCategory?: ErrorCategory | null;
};

export type AiPermissionPolicy = {
  accessLevel: AiAccessLevel;
  allowSafe: boolean;
  allowElevated: boolean;
  allowDestructive: boolean;
  mcpTools?: McpTools;
  mcpReadOutput: boolean;
  mcpOpenSession: boolean;
  mcpRunCommand: boolean;
  capabilityOverrides?: Record<string, string>;
};

export type AssistantConfig = {
  autoCompact: boolean;
  maxIterations: number;
  wallClockBudgetMin: number;
  tokenBudget: number;
  contextLines: number;
  redactSecrets: boolean;
  archiveRetentionDays: number;
  permissionDefaults: AiPermissionPolicy;
  systemPrompt: string;
};

export type Suggestion = {
  command: string;
  explanation: string;
  riskLevel?: CommandRiskLevel;
};

export type ContextUsage = {
  usedTokens: number;
  capacity: number;
  modelWindow?: number;
  triggerAt?: number;
  autoCompact?: boolean;
  usagePercent?: number;
};

export type AssistantEvent =
  | { kind: 'delta'; content: string }
  | { kind: 'thinking'; content: string }
  | { kind: 'suggestion'; suggestion: Suggestion }
  | {
      kind: 'toolCall';
      requestId?: string;
      expiresAt?: number;
      target?: import('./agentTasks').TaskTarget;
      toolCallId: string;
      toolName: string;
      arguments: Record<string, unknown>;
      riskLevel: CommandRiskLevel;
      requiresConfirmation: boolean;
      allowAlwaysEligible: boolean;
      targetLabel: string;
      explanation?: string | null;
    }
  | {
      kind: 'toolRetry';
      toolCallId: string;
      toolName: string;
      attempt: number;
      maxAttempts: number;
      error: string;
    }
  | {
      kind: 'toolResult';
      arguments?: Record<string, unknown>;
      riskLevel?: CommandRiskLevel | 'unknown';
      toolCallId: string;
      toolName: string;
      summary: string;
      fullResult?: string | null;
      exitStatus?: number | null;
      durationMs: number;
      truncated: boolean;
      error: boolean;
      denied: boolean;
      policySource?: string | null;
    }
  | { kind: 'context'; usage: ContextUsage }
  | {
      kind: 'compacting';
      phase: string;
      preTokens?: number | null;
      postTokens?: number | null;
      summary?: string | null;
    }
  | {
      kind: 'summaryInjected';
      summary: string;
      preTokens?: number | null;
      postTokens?: number | null;
    }
  | {
      kind: 'usage';
      inputTokens: number;
      outputTokens: number;
      cachedTokens?: number | null;
      reasoningTokens?: number | null;
    }
  | { kind: 'outputTruncated'; finishReason: string }
  | { kind: 'iteration'; iteration: number; maxIterations: number }
  | { kind: 'waitingLlm'; iteration: number }
  | { kind: 'stepDone'; iteration: number; hasToolCalls: boolean }
  | { kind: 'warning'; code: string; message: string }
  | {
      kind: 'stopped';
      reason: string;
      message: string;
      iterations?: number | null;
      elapsedSecs?: number | null;
      tokensUsed?: number | null;
    }
  | { kind: 'error'; message: string; category: string }
  | { kind: 'done' };

export type AssistantSessionSummary = {
  id: string;
  title: string;
  status: string;
  scopeId?: string | null;
  permissionsMode: string;
  modelId?: string | null;
  pinnedAt?: number | null;
  archivedAt?: number | null;
  titleCustomized: boolean;
  createdAt: number;
  updatedAt: number;
  messageCount: number;
};

export type HydratedToolCall = {
  id: string;
  messageId: string;
  toolName: string;
  arguments: string;
  status: string;
  fullResult?: string | null;
  createdAt: number;
};

export type HydratedMessage = {
  id: string;
  sessionId: string;
  role: string;
  content: string;
  createdAt: number;
  toolCalls: HydratedToolCall[];
};

export type ConfirmationRule = {
  id: string;
  sessionId: string;
  toolName: string;
  action: string;
  createdAt: number;
};

export type ConfirmationDecision =
  'allow_once' | 'allow_always' | 'insert_instead' | 'deny' | 'deny_always' | 'cancel';

export type DirectRunResult = {
  target?: import('./agentTasks').TaskTarget;
  expiresAt?: number;
  status: 'completed' | 'needs_confirmation' | 'denied' | 'error';
  riskLevel: CommandRiskLevel;
  output?: string | null;
  exitStatus?: number | null;
  durationMs?: number | null;
  reason?: string | null;
  policySource?: string | null;
  targetLabel: string;
  confirmationToken?: string | null;
};

export type AuditLogEntry = {
  id: string;
  timestampMs: number;
  actorKind: string;
  actorName: string;
  targetId?: string | null;
  targetLabel?: string | null;
  sessionId?: string | null;
  toolName: string;
  commandOrSummary: string;
  riskLevel: string;
  decision: string;
  exitStatus?: number | null;
  durationMs?: number | null;
  error?: string | null;
};

export const permissionPolicyForLevel = (level: AiAccessLevel): AiPermissionPolicy => {
  switch (level) {
    case 'no_access':
      return {
        accessLevel: level,
        allowSafe: false,
        allowElevated: false,
        allowDestructive: false,
        mcpReadOutput: false,
        mcpOpenSession: false,
        mcpRunCommand: false,
      };
    case 'read_only':
      return {
        accessLevel: level,
        allowSafe: true,
        allowElevated: false,
        allowDestructive: false,
        mcpReadOutput: true,
        mcpOpenSession: false,
        mcpRunCommand: false,
      };
    case 'full_access':
      return {
        accessLevel: level,
        allowSafe: true,
        allowElevated: true,
        allowDestructive: true,
        mcpReadOutput: true,
        mcpOpenSession: true,
        mcpRunCommand: true,
      };
    case 'custom':
      return {
        accessLevel: 'custom',
        allowSafe: true,
        allowElevated: true,
        allowDestructive: false,
        mcpReadOutput: true,
        mcpOpenSession: true,
        mcpRunCommand: false,
      };
    case 'read_modify':
    default:
      return {
        accessLevel: 'read_modify',
        allowSafe: true,
        allowElevated: true,
        allowDestructive: false,
        mcpReadOutput: true,
        mcpOpenSession: true,
        mcpRunCommand: false,
      };
  }
};

export const defaultAssistantConfig = (): AssistantConfig => ({
  autoCompact: true,
  maxIterations: 8,
  wallClockBudgetMin: 5,
  tokenBudget: 120_000,
  contextLines: 60,
  redactSecrets: true,
  archiveRetentionDays: 30,
  permissionDefaults: permissionPolicyForLevel('read_modify'),
  systemPrompt: '',
});

const EFFORT_RANK: Record<Exclude<ReasoningEffort, 'auto'>, number> = {
  off: 0,
  low: 1,
  medium: 2,
  high: 3,
  max: 4,
};

export const snapReasoningEffort = (
  requested: ReasoningEffort,
  stops: readonly ReasoningEffort[],
): ReasoningEffort => {
  const validStops = stops.filter(
    (stop): stop is Exclude<ReasoningEffort, 'auto'> => stop !== 'auto',
  );
  if (requested === 'auto' || !validStops.length) return 'auto';
  if (validStops.includes(requested)) return requested;
  if (requested === 'max') return validStops[validStops.length - 1];
  const targetRank = EFFORT_RANK[requested];
  return validStops.reduce((best, candidate) => {
    const bestDist = Math.abs(EFFORT_RANK[best] - targetRank);
    const candDist = Math.abs(EFFORT_RANK[candidate] - targetRank);
    if (candDist < bestDist) return candidate;
    if (candDist === bestDist && EFFORT_RANK[candidate] > EFFORT_RANK[best]) return candidate;
    return best;
  });
};

export const reasoningEffortLabelKey = (effort: ReasoningEffort) => {
  const keys: Record<ReasoningEffort, string> = {
    auto: 'assistant.reasoningAuto',
    off: 'assistant.reasoningOff',
    low: 'assistant.reasoningLow',
    medium: 'assistant.reasoningMedium',
    high: 'assistant.reasoningHigh',
    max: 'assistant.reasoningMax',
  };
  return keys[effort] ?? 'assistant.reasoningAuto';
};

export const assistantProviders = ref<AssistantProviderProfile[]>([]);
export const assistantConfig = ref<AssistantConfig>(defaultAssistantConfig());
export const assistantProvidersLoaded = ref(false);

const RECENT_MODELS_KEY = 'anyterm.assistant.recentModels';
export type RecentModelEntry = { providerId: string; model: string };

const readRecentModels = (): RecentModelEntry[] => {
  try {
    const raw = localStorage.getItem(RECENT_MODELS_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed
      .filter(
        item =>
          item &&
          typeof item.providerId === 'string' &&
          typeof item.model === 'string' &&
          item.providerId.trim() &&
          item.model.trim(),
      )
      .slice(0, 6);
  } catch {
    return [];
  }
};

export const recentModels = ref<RecentModelEntry[]>(readRecentModels());

export const rememberRecentModel = (providerId: string, model: string) => {
  if (!providerId.trim() || !model.trim()) return;
  const next = [
    { providerId, model },
    ...recentModels.value.filter(
      entry => !(entry.providerId === providerId && entry.model === model),
    ),
  ].slice(0, 6);
  recentModels.value = next;
  try {
    localStorage.setItem(RECENT_MODELS_KEY, JSON.stringify(next));
  } catch {
    // Ignore storage quota restrictions.
  }
};

export const activeAssistantProvider = computed<AssistantProviderProfile | null>(() => {
  const enabled = assistantProviders.value.filter(provider => provider.enabled);
  return enabled.find(provider => provider.isDefault) ?? enabled[0] ?? null;
});

/** Backwards-compatible computed view of the active assistant provider. */
export const assistantProvider = computed<AssistantProviderProfile | null>(
  () => activeAssistantProvider.value,
);

const profileFromLegacy = (legacy: ProviderSettings): AssistantProviderProfile => {
  const preset = getPreset(legacy.kind);
  return {
    id: 'default',
    name: preset.label,
    kind: legacy.kind,
    apiCompatibility: preset.apiCompatibility,
    apiStyle: preset.apiStyle,
    authStyle: preset.authStyle,
    baseUrl: legacy.endpoint || preset.defaultBaseUrl,
    modelsUrl: null,
    proxyMode: 'system',
    proxyUrl: null,
    proxyUsername: null,
    hasProxyPassword: false,
    skipTlsVerify: false,
    contextWindowOverride: null,
    maxOutputTokens: null,
    enabled: true,
    isDefault: true,
    selectedModel: legacy.model,
    hasKey: legacy.hasKey ?? legacy.kind !== 'ollama',
    headerNames: [],
    modelsRefreshedAt: null,
    legacyKeychainCleanupPending: legacy.legacyKeychainCleanupPending ?? false,
    models: legacy.model
      ? [
          {
            providerId: 'default',
            name: legacy.model,
            displayName: null,
            enabled: true,
            manual: true,
            supportsReasoning: null,
            reasoningEffort: 'auto',
            reasoningStops: [],
            contextWindowOverride: null,
            maxOutputTokens: null,
            lastProbeStatus: null,
            lastProbeLatencyMs: null,
            lastProbeError: null,
            lastProbedAt: null,
          },
        ]
      : [],
  };
};

let providerLoad: Promise<void> | undefined;

export const loadAssistantProvider = () => {
  if (!isTauri()) return Promise.resolve();
  providerLoad ??= (async () => {
    try {
      const profiles = await invoke<AssistantProviderProfile[]>('list_assistant_providers');
      if (Array.isArray(profiles)) {
        assistantProviders.value = profiles;
      } else {
        const legacy = await invoke<ProviderSettings | null>('get_assistant_provider');
        assistantProviders.value = legacy ? [profileFromLegacy(legacy)] : [];
      }
    } catch {
      const legacy = await invoke<ProviderSettings | null>('get_assistant_provider');
      assistantProviders.value = legacy ? [profileFromLegacy(legacy)] : [];
    }
    try {
      const config = await invoke<AssistantConfig>('get_assistant_config');
      if (config && typeof config === 'object') {
        assistantConfig.value = { ...defaultAssistantConfig(), ...config };
      }
    } catch {
      // Keep defaults if config command is unavailable in legacy mocks.
    }
    assistantProvidersLoaded.value = true;
  })().finally(() => {
    providerLoad = undefined;
  });
  return providerLoad;
};

export const upsertLocalProvider = (profile: AssistantProviderProfile) => {
  const cloned: AssistantProviderProfile = {
    ...profile,
    models: profile.models.map(item => ({ ...item, reasoningStops: [...item.reasoningStops] })),
  };
  const existing = assistantProviders.value.some(item => item.id === cloned.id);
  const next = existing
    ? assistantProviders.value.map(item =>
        item.id === cloned.id ? cloned : cloned.isDefault ? { ...item, isDefault: false } : item,
      )
    : [
        ...(cloned.isDefault
          ? assistantProviders.value.map(item => ({ ...item, isDefault: false }))
          : assistantProviders.value),
        cloned,
      ];
  assistantProviders.value = next;
};

export const saveAssistantProviderProfile = async (
  input: SaveAssistantProviderInput,
): Promise<AssistantProviderProfile> => {
  const saved = await invoke<AssistantProviderProfile>('save_assistant_provider_profile', {
    input,
  });
  upsertLocalProvider(saved);
  return saved;
};

export const deleteAssistantProviderProfile = async (id: string) => {
  await invoke('delete_assistant_provider_profile', { id });
  await loadAssistantProvider();
};

export const setActiveAssistantProvider = async (providerId: string, model?: string) => {
  const updated = await invoke<AssistantProviderProfile>('set_active_assistant_provider', {
    providerId,
    model: model ?? null,
  });
  upsertLocalProvider(updated);
  if (model) rememberRecentModel(providerId, model);
  return updated;
};

export const toggleAssistantProviderEnabled = async (providerId: string, enabled: boolean) => {
  const updated = await invoke<AssistantProviderProfile>('toggle_assistant_provider_enabled', {
    providerId,
    enabled,
  });
  upsertLocalProvider(updated);
  return updated;
};

export const testAssistantProvider = (input: SaveAssistantProviderInput) =>
  invoke<ConnectionTestResult>('test_assistant_provider', { input });

export const syncAssistantProviderModels = async (providerId: string) => {
  const updated = await invoke<AssistantProviderProfile>('sync_assistant_provider_models', {
    providerId,
  });
  upsertLocalProvider(updated);
  return updated;
};

export const addAssistantModel = async (providerId: string, name: string, displayName?: string) => {
  const updated = await invoke<AssistantProviderProfile>('add_assistant_model', {
    providerId,
    name,
    displayName: displayName ?? null,
  });
  upsertLocalProvider(updated);
  return updated;
};

export const deleteAssistantModel = async (providerId: string, name: string) => {
  const updated = await invoke<AssistantProviderProfile>('delete_assistant_model', {
    providerId,
    name,
  });
  upsertLocalProvider(updated);
  return updated;
};

export const updateAssistantModel = async (input: UpdateAssistantModelInput) => {
  const updated = await invoke<AssistantProviderProfile>('update_assistant_model', { input });
  upsertLocalProvider(updated);
  return updated;
};

export const probeAssistantModel = async (
  providerId: string,
  model: string,
  timeoutMs = 10_000,
) => {
  const result = await invoke<ModelProbeResult>('probe_assistant_model', {
    providerId,
    model,
    timeoutMs,
  });
  assistantProviders.value = assistantProviders.value.map(provider =>
    provider.id !== providerId
      ? provider
      : {
          ...provider,
          models: provider.models.map(item =>
            item.name !== model
              ? item
              : {
                  ...item,
                  lastProbeStatus: result.status,
                  lastProbeLatencyMs: result.latencyMs,
                  lastProbeError: result.error ?? null,
                  lastProbedAt: Math.floor(Date.now() / 1000),
                },
          ),
        },
  );
  return result;
};

export const saveAssistantConfig = async (config: AssistantConfig) => {
  const saved = await invoke<AssistantConfig>('save_assistant_config', { config });
  assistantConfig.value = saved;
  return saved;
};

export const assistantHistoryRevision = ref(0);
export const clearAssistantHistory = async () => {
  await invoke<void>('clear_assistant_history');
  assistantHistoryRevision.value++;
};

export const listAssistantSessions = (scopeId?: string | null, includeArchived = false) =>
  invoke<AssistantSessionSummary[]>('list_assistant_sessions', {
    scopeId: scopeId ?? null,
    includeArchived,
  });

export const createAssistantSession = (params: {
  scopeId?: string | null;
  title?: string;
  permissionsMode?: ApprovalMode;
  modelId?: string | null;
}) =>
  invoke<AssistantSessionSummary>('create_assistant_session', {
    scopeId: params.scopeId ?? null,
    title: params.title ?? null,
    permissionsMode: params.permissionsMode ?? 'Ask',
    modelId: params.modelId ?? null,
  });

export const getAssistantSessionMessages = (scopeId: string, threadId: string) =>
  invoke<HydratedMessage[]>('get_assistant_session_messages', { scopeId, threadId });

export const renameAssistantSession = (threadId: string, title: string, scopeId: string) =>
  invoke<AssistantSessionSummary | null>('rename_assistant_session', {
    threadId,
    title,
    scopeId,
  });

export const setAssistantSessionMode = (
  threadId: string,
  permissionsMode: ApprovalMode,
  scopeId: string,
) =>
  invoke<AssistantSessionSummary | null>('set_assistant_session_mode', {
    threadId,
    permissionsMode,
    scopeId,
  });

export const pinAssistantSession = (threadId: string, pinned: boolean, scopeId: string) =>
  invoke<AssistantSessionSummary | null>('pin_assistant_session', {
    threadId,
    pinned,
    scopeId,
  });

export const archiveAssistantSession = (threadId: string, archived: boolean, scopeId: string) =>
  invoke<AssistantSessionSummary | null>('archive_assistant_session', {
    threadId,
    archived,
    scopeId,
  });

export const deleteAssistantSession = (threadId: string, scopeId: string) =>
  invoke<void>('delete_assistant_session', { threadId, scopeId });

export const rewindAssistantSession = (scopeId: string, threadId: string, messageId: string) =>
  invoke<number>('rewind_assistant_session', { scopeId, threadId, messageId });

export const exportAssistantSessionMarkdown = (scopeId: string, threadId: string) =>
  invoke<string>('export_assistant_session_markdown', { scopeId, threadId });

export const confirmAssistantToolCall = (args: {
  requestId?: string;
  toolCallId: string;
  threadId: string;
  toolName: string;
  riskLevel?: string;
  decision: ConfirmationDecision;
}) => invoke<void>('confirm_assistant_tool_call', { args });

export const runAssistantCommandDirect = (args: {
  connectionId: string;
  sessionId: string;
  threadId?: string | null;
  command: string;
  approvalMode?: ApprovalMode;
  confirmed?: boolean;
  confirmationToken?: string | null;
  declined?: 'deny' | 'insert_instead' | 'cancel';
}) => invoke<DirectRunResult>('run_assistant_command_direct', { args });

export const listAssistantConfirmationRules = (threadId: string, scopeId: string) =>
  invoke<ConfirmationRule[]>('list_assistant_confirmation_rules', {
    threadId,
    scopeId,
  });

export const deleteAssistantConfirmationRule = (
  threadId: string,
  toolName: string,
  scopeId: string,
) =>
  invoke<void>('delete_assistant_confirmation_rule', {
    threadId,
    toolName,
    scopeId,
  });

export const listAiAuditLog = (filters?: {
  actorKind?: string | null;
  targetId?: string | null;
  riskLevel?: string | null;
  limit?: number;
}) =>
  invoke<AuditLogEntry[]>('list_ai_audit_log', {
    actorKind: filters?.actorKind ?? null,
    targetId: filters?.targetId ?? null,
    riskLevel: filters?.riskLevel ?? null,
    limit: filters?.limit ?? 200,
  });

export const exportAiAuditLog = (
  format: 'json' | 'csv',
  filters?: {
    actorKind?: string | null;
    targetId?: string | null;
    riskLevel?: string | null;
  },
) =>
  invoke<string>('export_ai_audit_log', {
    format,
    actorKind: filters?.actorKind ?? null,
    targetId: filters?.targetId ?? null,
    riskLevel: filters?.riskLevel ?? null,
  });

export type StagedTerminalSelection = {
  prompt?: string;
  sessionId: string;
  text: string;
  seq: number;
};

let selectionSeq = 0;
export const stagedTerminalSelection = ref<StagedTerminalSelection | null>(null);

export const stageTerminalSelection = (sessionId: string, text: string, prompt?: string) => {
  const trimmed = text.trim();
  if (!trimmed) return;
  selectionSeq += 1;
  stagedTerminalSelection.value = { sessionId, prompt, text: trimmed, seq: selectionSeq };
};

export const errorCategoryKey = (category?: ErrorCategory | string | null) => {
  const map: Record<string, string> = {
    auth: 'assistant.errorAuth',
    tls: 'assistant.errorTls',
    proxy: 'assistant.errorProxy',
    timeout: 'assistant.errorTimeout',
    network: 'assistant.errorNetwork',
    not_found: 'assistant.errorNotFound',
    rate_limit: 'assistant.errorRateLimit',
    server: 'assistant.errorServer',
    context_length: 'assistant.errorContextLength',
    invalid_config: 'assistant.errorInvalidConfig',
    unknown: 'assistant.requestFailed',
  };
  return category && map[category] ? map[category] : 'assistant.requestFailed';
};

export const assistantErrorKey = (error: unknown) => {
  const code = error instanceof Error ? error.message : String(error);
  if (code === 'VAULT_SECRET_MISSING') return 'assistant.keyRequired';
  if (code.startsWith('VAULT_') || code.startsWith('STORAGE_')) {
    return vaultErrorKey(error, 'vault.unavailable');
  }
  const errors: Record<string, string> = {
    ASSISTANT_BUSY: 'busyError',
    ASSISTANT_COMMAND_BLOCKED: 'commandBlocked',
    ASSISTANT_COMMAND_INVALID: 'commandBlocked',
    ASSISTANT_COMPACT_FAILED: 'compactFailed',
    ASSISTANT_CONFIG_INVALID: 'configInvalid',
    ASSISTANT_HOST_ACCESS_DENIED: 'hostAccessDenied',
    ASSISTANT_INPUT_INVALID: 'invalidInput',
    ASSISTANT_KEYCHAIN_UNAVAILABLE: 'keychainUnavailable',
    ASSISTANT_KEY_REQUIRED: 'keyRequired',
    ASSISTANT_BASE_URL_REQUIRED: 'baseUrlRequired',
    ASSISTANT_PROXY_INVALID: 'proxyInvalid',
    ASSISTANT_MODEL_INVALID: 'modelInvalid',
    ASSISTANT_MODEL_REQUIRED: 'modelRequired',
    ASSISTANT_PASTE_UNAVAILABLE: 'pasteUnavailable',
    ASSISTANT_PROVIDER_INVALID: 'invalidProvider',
    ASSISTANT_PROVIDER_NOT_FOUND: 'providerNotFound',
    ASSISTANT_PROVIDER_REQUIRED: 'providerRequired',
    SSH_SESSION_NOT_FOUND: 'sessionUnavailable',
  };
  return `assistant.${errors[code] ?? 'requestFailed'}`;
};
