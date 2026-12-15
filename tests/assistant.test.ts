import {
  assistantErrorKey,
  defaultAssistantConfig,
  errorCategoryKey,
  getPreset,
  permissionPolicyForLevel,
  providerPresets,
  snapReasoningEffort,
} from '../src/common/assistant';

describe('assistant configuration domain helpers', () => {
  it('snaps reasoning effort cleanly and keeps Max at the ceiling', () => {
    const glmStops = ['low', 'high', 'max'] as const;
    expect(snapReasoningEffort('auto', glmStops)).toBe('auto');
    expect(snapReasoningEffort('max', glmStops)).toBe('max');
    expect(snapReasoningEffort('medium', glmStops)).toBe('high');
    expect(snapReasoningEffort('off', glmStops)).toBe('low');

    const binaryStops = ['off', 'max'] as const;
    expect(snapReasoningEffort('max', binaryStops)).toBe('max');
    expect(snapReasoningEffort('off', binaryStops)).toBe('off');
    expect(snapReasoningEffort('low', binaryStops)).toBe('off');
    expect(snapReasoningEffort('high', binaryStops)).toBe('max');

    expect(snapReasoningEffort('high', [])).toBe('auto');
  });

  it('places Base URL in Basic only for Local, Azure OpenAI, and Custom presets', () => {
    const inBasic = providerPresets.filter(p => p.showBaseUrlInBasic).map(p => p.kind);
    expect(inBasic.sort()).toEqual([
      'azure-openai',
      'custom-anthropic',
      'custom-openai',
      'lm-studio',
      'ollama',
    ]);
    expect(getPreset('openai').showBaseUrlInBasic).toBe(false);
    expect(getPreset('anthropic').showBaseUrlInBasic).toBe(false);
    expect(getPreset('zhipu').defaultBaseUrl).toContain('bigmodel.cn');
  });

  it('defaults AI permissions to read_modify matching DocKit and SQLKit', () => {
    const config = defaultAssistantConfig();
    expect(config.permissionDefaults.accessLevel).toBe('read_modify');
    expect(config.permissionDefaults.allowSafe).toBe(true);
    expect(config.permissionDefaults.allowElevated).toBe(true);
    expect(config.permissionDefaults.allowDestructive).toBe(false);

    const readOnly = permissionPolicyForLevel('read_only');
    expect(readOnly.allowSafe).toBe(true);
    expect(readOnly.allowElevated).toBe(false);

    const noAccess = permissionPolicyForLevel('no_access');
    expect(noAccess.allowSafe).toBe(false);
    expect(noAccess.mcpReadOutput).toBe(false);
  });

  it('maps error codes and categories to localized i18n keys', () => {
    expect(assistantErrorKey('VAULT_LOCKED')).toBe('vault.lockedHelp');
    expect(assistantErrorKey('ASSISTANT_HOST_ACCESS_DENIED')).toBe('assistant.hostAccessDenied');
    expect(assistantErrorKey('ASSISTANT_PROXY_INVALID')).toBe('assistant.proxyInvalid');
    expect(errorCategoryKey('tls')).toBe('assistant.errorTls');
    expect(errorCategoryKey('proxy')).toBe('assistant.errorProxy');
  });
});
