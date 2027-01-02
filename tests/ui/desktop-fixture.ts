type Fixture = {
  setTasks: (_tasks: unknown[]) => void;
  setReview: (_items: unknown[]) => void;
  androidBack: () => void;
  calls: string[];
  updateChecks: boolean[];
  setUpdate: (_update: { rid: number; version: string; notes: string } | null) => void;
  arguments: [string, unknown][];
  defer: (_command: string) => void;
  settle: (_command: string, _failure?: string) => void;
  requestCommand: (_fileWrite?: { path: string; content: string; revision?: string }) => void;
  configureAssistantTurn: (_cfg: {
    confirmTool?: {
      toolName: string;
      command: string;
      riskLevel: string;
      explanation: string;
      arguments?: Record<string, unknown>;
    };
    standaloneDenial?: boolean;
    markdown?: string;
  }) => void;
  lockVault: () => void;
  setLocalShells: (_shells: { id: string; name: string; wsl?: boolean }[]) => void;
  setClipboard: (_text: string | null) => void;
  localExit: (_pane: number) => void;
  terminalOutput: (_text: string, _pane?: number) => void;
  emitSessionEvent: (_event: string, _pane: number) => void;
  terminalRecordingError: (_pane: number) => void;
  desktopPacket: (_bytes: number[], _index?: number) => void;
  emitEvent: (_event: string, _payload: unknown) => void;
  setMcpShared: (_sessionIds: string[]) => void;
};

declare global {
  interface Window {
    anytermFixture: Fixture;
  }
}

export const installDesktopFixture = ({
  failInitialHostLoad = false,
  assistant = false,
  directReviewTtl = 300000,
  assistantConfig = undefined as
    | {
        kind: 'openai' | 'anthropic' | 'deepseek' | 'ollama';
        model: string;
        hasKey?: boolean;
        legacyKeychainCleanupPending?: boolean;
      }
    | undefined,
  hardenedVault = false,
  freshVault = false,
  deferVaultStatus = false,
  autoUnlockError = null as string | null,
  hasVaultPassword = hardenedVault,
  hasRecovery = false,
  recoveryDownloaded = hasRecovery,
  keychainCleanupPending = false,
  ultimate = false,
  signedIn = ultimate,
  mobileProfile = false,
  importedAuth = undefined as 'keyFile' | 'agent' | undefined,
  mobileGoogle = false,
  sshAuthentication = undefined as 'keyboardInteractive' | 'passphrase' | 'hostKey' | undefined,
  jumpHost = false,
  largeHostLibrary = false,
  testedSystem = null as string | null,
  importHostCount = 1,
  importArchive = null as unknown,
  importWithJump = false,
  echoTerminalInput = false,
  mcpListening = true,
  localCursorReport = false,
  monitoringHosts = 0,
  backgroundJob = false,
  platform = undefined as 'macos' | 'windows' | 'linux' | undefined,
  initialTransfers = [] as unknown[],
  initialHostRecords = undefined as unknown[] | undefined,
}) => {
  let profileEmail = 'demo@example.test';
  let requestedEmail = '';
  const hosts = new Map<string, unknown>([
    [
      'host-1',
      {
        id: 'host-1',
        name: 'Example host',
        host: 'ssh.example.test',
        port: 22,
        username: '',
        secretId: 'key-1',
        ...(importedAuth
          ? {
              authMethod: importedAuth,
              identityFile: importedAuth === 'keyFile' ? '/example/id_test' : undefined,
              username: 'demo',
              secretId: null,
            }
          : {}),
      },
    ],
  ]);
  for (let index = 1; index <= monitoringHosts; index++) {
    const id = `monitor-${index}`;
    hosts.set(id, {
      id,
      name: `Worker ${index}`,
      host: `${id}.example.test`,
      port: 22,
      username: 'fixture',
      secretId: 'key-1',
    });
  }
  if (jumpHost) {
    hosts.set('jump-2', {
      id: 'jump-2',
      name: 'Second jump',
      host: 'jump2.example.test',
      port: 22,
      username: '',
      secretId: 'key-1',
    });
    hosts.set('jump-1', {
      id: 'jump-1',
      name: 'Fixture jump',
      host: 'jump.example.test',
      port: 22,
      username: '',
      secretId: 'key-1',
    });
  }
  if (largeHostLibrary) {
    for (let i = 0; i < 240; i++) {
      const id = `node-${i}`;
      hosts.set(id, {
        id,
        name: `Worker ${i}`,
        host: `${id}.example.test`,
        port: 22,
        username: 'deploy',
        secretId: null,
        authMethod: 'agent',
        group: i < 120 ? 'Production' : 'Staging',
        tags: [i % 2 ? 'queue' : 'database'],
        color: 'teal',
        icon: 'cloud',
      });
    }
  }
  type FixtureConn = {
    id: string;
    hostId: string;
    label: string;
    protocol: 'ssh' | 'rdp' | 'vnc';
    hostOverride?: string | null;
    effectiveHost: string;
    port: number;
    username: string;
    secretId: string | null;
    authMethod: string;
    identityFile?: string | null;
    agentSocket?: string | null;
    agentIdentity?: string | null;
    routeHops: string[];
    useSystemProxy: boolean;
    keepaliveSeconds?: number | null;
    sshOptions: string[];
    aiPrompt?: string | null;
    aiPermissions?: string | null;
    desktopTls: boolean;
    desktopResolution: string;
    desktopSshConnectionId?: string | null;
    desktopPreferences: { rsa: string; sound: boolean; span: boolean; viewOnly: boolean };
    repairIssue?: string | null;
    revision: number;
    updatedAt: number;
  };
  type FixtureHostRecord = {
    id: string;
    name: string;
    address: string;
    environment?: string | null;
    operatingSystem?: string | null;
    group?: string | null;
    tags: string[];
    color?: string | null;
    icon?: string | null;
    favorite: boolean;
    managedDeviceId?: string | null;
    revision: number;
    updatedAt: number;
    connections: FixtureConn[];
  };
  const legacyToRecord = (raw: Record<string, unknown>): FixtureHostRecord => {
    const id = String(raw.id);
    const hostAddr = String(raw.host ?? '');
    return {
      id,
      name: String(raw.name ?? hostAddr),
      address: hostAddr,
      environment: (raw.environment as string | null) ?? null,
      operatingSystem: (raw.operatingSystem as string | null) ?? null,
      group: (raw.group as string | null) ?? null,
      tags: Array.isArray(raw.tags) ? (raw.tags as string[]) : [],
      color: (raw.color as string | null) ?? null,
      icon: (raw.icon as string | null) ?? null,
      favorite: Boolean(raw.favorite),
      managedDeviceId: null,
      revision: 1,
      updatedAt: 1,
      connections: [
        {
          id,
          hostId: id,
          label: String(raw.label ?? ''),
          protocol: 'ssh',
          hostOverride: null,
          effectiveHost: hostAddr,
          port: Number(raw.port ?? 22),
          username: String(raw.username ?? ''),
          secretId: (raw.secretId as string | null) ?? null,
          authMethod: String(raw.authMethod ?? 'password'),
          identityFile: (raw.identityFile as string | null) ?? null,
          agentSocket: (raw.agentSocket as string | null) ?? null,
          agentIdentity: (raw.agentIdentity as string | null) ?? null,
          routeHops: Array.isArray(raw.routeHops) ? (raw.routeHops as string[]) : [],
          useSystemProxy: Boolean(raw.useSystemProxy),
          keepaliveSeconds: (raw.keepaliveSeconds as number | null) ?? null,
          sshOptions: Array.isArray(raw.sshOptions) ? (raw.sshOptions as string[]) : [],
          aiPrompt: (raw.aiPrompt as string | null) ?? null,
          aiPermissions: (raw.aiPermissions as string | null) ?? null,
          desktopTls: false,
          desktopResolution: '1920x1080',
          desktopSshConnectionId: null,
          desktopPreferences: { rsa: 'off', sound: false, span: false, viewOnly: false },
          repairIssue: (raw.repairIssue as string | null) ?? null,
          revision: 1,
          updatedAt: 1,
        },
      ],
    };
  };
  const hostRecords = new Map<string, FixtureHostRecord>();
  const syncLegacyHostsFromRecords = () => {
    hosts.clear();
    for (const record of hostRecords.values()) {
      for (const conn of record.connections) {
        if (conn.protocol !== 'ssh') continue;
        hosts.set(conn.id, {
          id: conn.id,
          hostId: record.id,
          hostName: record.name,
          label: conn.label || undefined,
          environment: record.environment ?? null,
          repairIssue: conn.repairIssue ?? null,
          name: conn.label.trim() ? `${record.name} (${conn.label.trim()})` : record.name,
          host: conn.hostOverride?.trim() || record.address || conn.effectiveHost,
          port: conn.port,
          username: conn.username,
          secretId: conn.secretId,
          authMethod: conn.authMethod,
          identityFile: conn.identityFile ?? null,
          agentSocket: conn.agentSocket ?? null,
          agentIdentity: conn.agentIdentity ?? null,
          routeHops: [...conn.routeHops],
          useSystemProxy: conn.useSystemProxy,
          keepaliveSeconds: conn.keepaliveSeconds ?? null,
          operatingSystem: record.operatingSystem ?? null,
          group: record.group ?? null,
          tags: [...record.tags],
          color: record.color ?? null,
          icon: record.icon ?? null,
          sshOptions: [...conn.sshOptions],
          aiPrompt: conn.aiPrompt ?? null,
          aiPermissions: conn.aiPermissions ?? null,
        });
      }
    }
  };
  const cloneJson = <T>(value: T): T => JSON.parse(JSON.stringify(value));
  if (initialHostRecords && initialHostRecords.length) {
    for (const item of initialHostRecords as FixtureHostRecord[]) {
      hostRecords.set(item.id, cloneJson(item));
    }
    syncLegacyHostsFromRecords();
  } else {
    for (const [id, raw] of hosts.entries()) {
      hostRecords.set(id, legacyToRecord(raw as Record<string, unknown>));
    }
  }
  const desktopRuntime = new Map<
    string,
    {
      viewOnly: boolean;
      sshSession: string | null;
      output?: { onmessage: (_bytes: ArrayBuffer) => void };
    }
  >();
  const sharedMcpSessions = new Set<string>();
  const computeConnDeps = (connId: string, hostId: string) => {
    const dependentJumps: unknown[] = [];
    const dependentDesktops: unknown[] = [];
    for (const h of hostRecords.values()) {
      for (const c of h.connections) {
        if (c.id === connId) continue;
        if (c.protocol === 'ssh' && c.routeHops.includes(connId)) {
          dependentJumps.push({
            connectionId: c.id,
            hostId: h.id,
            hostName: h.name,
            label: c.label,
            protocol: c.protocol,
          });
        }
        if (c.protocol !== 'ssh' && c.desktopSshConnectionId === connId) {
          dependentDesktops.push({
            connectionId: c.id,
            hostId: h.id,
            hostName: h.name,
            label: c.label,
            protocol: c.protocol,
          });
        }
      }
    }
    const forwardingRuleCount = Array.from(forwardingRules.values()).filter(
      r => r.connectionId === connId,
    ).length;
    const conn = hostRecords.get(hostId)?.connections.find(c => c.id === connId);
    return {
      connectionId: connId,
      label: conn?.label ?? '',
      protocol: conn?.protocol ?? 'ssh',
      dependentJumps,
      dependentDesktops,
      forwardingRuleCount,
      blocked: dependentJumps.length > 0 || dependentDesktops.length > 0,
    };
  };
  type Rule = { id: string; bindPort: number; autoStart: boolean };
  const forwardingRules = new Map<string, { connectionId: string; rule: Rule }>();
  const runningForwards = new Map<string, string>();
  let localShells = [{ id: 'zsh', name: 'zsh' }] as { id: string; name: string; wsl?: boolean }[];
  const sshTabs = new Map<string, string>();
  const sampleCounts = new Map<string, number>();
  const monitoringAuthentication = new Set<string>();
  const terminalChannels = new Map<string, { id: number; index: number }>();
  const writeTerminal = (sessionId: string, text: string) => {
    const channel = terminalChannels.get(sessionId);
    if (!channel) return;
    const data = new TextEncoder().encode(text);
    callbacks.get(channel.id)?.({
      index: channel.index++,
      message: btoa(String.fromCharCode(...data)),
    });
  };
  type Snippet = { id: string; name: string; command: string };
  const snippets: Snippet[] = JSON.parse(sessionStorage.getItem('fixture-snippets') ?? '[]');
  const terminalHistory: { id: number; hostName: string; hostId?: string; command: string }[] =
    JSON.parse(sessionStorage.getItem('fixture-history') ?? '[]');
  let fingerprint: string | null = 'SHA256:fixture-host-key';
  const keychains = new Map<string, unknown>([
    [
      'key-1',
      {
        id: 'key-1',
        name: 'Example keychain',
        type: 'PASSWORD',
        username: 'example',
        secretRef: { id: 'vault-password-1', kind: 'PASSWORD', createdAt: 1 },
      },
    ],
  ]);
  const calls: string[] = [];
  const updateChecks: boolean[] = [];
  let update: { rid: number; version: string; notes: string } | null = null;
  const argumentsList: [string, unknown][] = [];
  const deferred = new Map<string, Promise<void>>();
  const desktopPins = [
    { endpoint: 'rdp/direct/desktop.example.test/3389', fingerprint: 'AB'.repeat(32) },
  ];
  let clipboard: string | null = '';
  const settlers = new Map<string, (_failure?: string) => void>();
  const callbacks = new Map<number, (_payload: unknown) => void>();
  const listeners = new Map<string, Set<number>>();
  type AuthAnswer = { values: string[]; otpIndex?: number };
  const sshAnswers = new Map<string, (_answer: AuthAnswer | null) => void>();
  let authId = 0;
  const requestAuthentication = async (channelId: number, target: string) => {
    let retry = false;
    let index = 0;
    while (true) {
      const id = `challenge-${++authId}`;
      const received = new Promise<AuthAnswer | null>(resolve => sshAnswers.set(id, resolve));
      const round =
        sshAuthentication === 'hostKey'
          ? { kind: 'hostKey', fingerprint: 'SHA256:fixture-key' }
          : sshAuthentication === 'passphrase'
            ? { kind: 'passphrase', retry }
            : {
                kind: 'keyboardInteractive',
                name: 'Two-factor sign-in',
                instructions: 'Enter both values to continue.',
                prompts: [
                  { label: 'Remote password', echo: false },
                  { label: 'Verification code', echo: false },
                ],
                otpAvailable: true,
              };
      callbacks.get(channelId)?.({ index: index++, message: { id, target, ...round } });
      const response = await received;
      if (!response) throw new Error('SSH_AUTH_CANCELLED');
      if (sshAuthentication === 'passphrase' && response.values[0] !== 'correct passphrase') {
        retry = true;
        continue;
      }
      return;
    }
  };

  let callbackId = 0;
  let failHostLoad = failInitialHostLoad;
  let hasUltimate = ultimate;
  let signingIn = false;
  let usedTokens = 30;
  const providerEndpoints: Record<string, string> = {
    openai: 'https://api.openai.com/v1',
    anthropic: 'https://api.anthropic.com/v1',
    deepseek: 'https://api.deepseek.com/v1',
    ollama: 'http://127.0.0.1:11434/v1',
    zhipu: 'https://open.bigmodel.cn/api/paas/v4',
    'custom-openai': 'https://llm.corp.internal/v1',
  };
  type FixtureModel = {
    providerId: string;
    name: string;
    displayName: string | null;
    enabled: boolean;
    manual: boolean;
    supportsReasoning: boolean | null;
    reasoningEffort: 'auto' | 'off' | 'low' | 'medium' | 'high' | 'max';
    reasoningStops: ('off' | 'low' | 'medium' | 'high' | 'max')[];
    contextWindowOverride: number | null;
    maxOutputTokens: number | null;
    lastProbeStatus: string | null;
    lastProbeLatencyMs: number | null;
    lastProbeError: string | null;
    lastProbedAt: number | null;
  };
  type FixtureProviderProfile = {
    id: string;
    name: string;
    kind: string;
    apiCompatibility: string;
    apiStyle: string;
    authStyle: string;
    baseUrl: string;
    modelsUrl: string | null;
    proxyMode: string;
    proxyUrl: string | null;
    proxyUsername: string | null;
    hasProxyPassword: boolean;
    skipTlsVerify: boolean;
    contextWindowOverride: number | null;
    maxOutputTokens: number | null;
    enabled: boolean;
    isDefault: boolean;
    selectedModel: string;
    hasKey: boolean;
    headerNames: string[];
    modelsRefreshedAt: number | null;
    legacyKeychainCleanupPending: boolean;
    models: FixtureModel[];
  };
  const stopsForModel = (
    name: string,
    override?: boolean | null,
  ): ('off' | 'low' | 'medium' | 'high' | 'max')[] => {
    if (override === false) return [];
    const lower = name.toLowerCase();
    if (
      lower.startsWith('gpt-5.4') ||
      lower.startsWith('gpt-5.2') ||
      lower.startsWith('claude-sonnet-4-6')
    )
      return ['off', 'low', 'medium', 'high', 'max'];
    if (lower.startsWith('glm-5.3') || lower.startsWith('glm-5.4')) return ['low', 'high', 'max'];
    if (lower.startsWith('o4') || lower.startsWith('o3')) return ['low', 'medium', 'max'];
    return override === true ? ['off', 'low', 'medium', 'high', 'max'] : [];
  };
  const makeModel = (providerId: string, name: string, manual = true): FixtureModel => ({
    providerId,
    name,
    displayName: null,
    enabled: true,
    manual,
    supportsReasoning: null,
    reasoningEffort: 'auto',
    reasoningStops: stopsForModel(name),
    contextWindowOverride: null,
    maxOutputTokens: null,
    lastProbeStatus: null,
    lastProbeLatencyMs: null,
    lastProbeError: null,
    lastProbedAt: null,
  });
  let providerProfiles: FixtureProviderProfile[] = assistantConfig
    ? [
        {
          id: 'default',
          name: assistantConfig.kind === 'openai' ? 'OpenAI' : assistantConfig.kind,
          kind: assistantConfig.kind,
          apiCompatibility:
            assistantConfig.kind === 'anthropic'
              ? 'anthropic'
              : assistantConfig.kind === 'ollama'
                ? 'local'
                : 'openai-compatible',
          apiStyle: assistantConfig.kind === 'anthropic' ? 'anthropic-messages' : 'completions',
          authStyle:
            assistantConfig.kind === 'anthropic'
              ? 'api-key'
              : assistantConfig.kind === 'ollama'
                ? 'none'
                : 'bearer',
          baseUrl: providerEndpoints[assistantConfig.kind] ?? 'https://api.openai.com/v1',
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
          selectedModel: assistantConfig.model,
          hasKey: assistantConfig.hasKey ?? assistantConfig.kind !== 'ollama',
          headerNames: [],
          modelsRefreshedAt: null,
          legacyKeychainCleanupPending: assistantConfig.legacyKeychainCleanupPending ?? false,
          models: assistantConfig.model ? [makeModel('default', assistantConfig.model)] : [],
        },
      ]
    : assistant
      ? [
          {
            id: 'default',
            name: 'Ollama',
            kind: 'ollama',
            apiCompatibility: 'local',
            apiStyle: 'completions',
            authStyle: 'none',
            baseUrl: providerEndpoints.ollama,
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
            selectedModel: 'fixture',
            hasKey: false,
            headerNames: [],
            modelsRefreshedAt: null,
            legacyKeychainCleanupPending: false,
            models: [
              makeModel('default', 'fixture'),
              makeModel('default', 'glm-5.3-flash'),
              makeModel('default', 'gpt-5.4'),
            ],
          },
        ]
      : [];
  let assistantBehaviorConfig = {
    autoCompact: true,
    maxIterations: 8,
    wallClockBudgetMin: 5,
    tokenBudget: 120_000,
    contextLines: 60,
    redactSecrets: true,
    archiveRetentionDays: 30,
    permissionDefaults: {
      accessLevel: 'read_modify',
      allowSafe: true,
      allowElevated: true,
      allowDestructive: false,
      mcpReadOutput: true,
      mcpOpenSession: true,
      mcpRunCommand: false,
    },
    systemPrompt: '',
  };
  const cloneProfile = (p: FixtureProviderProfile): FixtureProviderProfile => ({
    ...p,
    models: p.models.map(m => ({ ...m, reasoningStops: [...m.reasoningStops] })),
  });
  const activeProfile = () =>
    providerProfiles.find(p => p.enabled && p.isDefault) ??
    providerProfiles.find(p => p.enabled) ??
    null;
  let commandRules: string[] = [];
  let vault = {
    mode: hardenedVault ? 'hardened' : 'standard',
    locked: hardenedVault || freshVault || !!autoUnlockError,
    needsSetup: freshVault,
    hasPassphrase: hasVaultPassword,
    autoLock: hardenedVault,
    autoUnlockError,
    recoveryAvailable: hasRecovery,
    recoverySavedAt: (hasRecovery && recoveryDownloaded ? 1753401600 : null) as number | null,
    keychainCleanupPending,
  };
  const announceVault = () => {
    listeners
      .get('credential-vault-status')
      ?.forEach(id => callbacks.get(id)?.({ payload: vault }));
  };
  let access = { enabled: false, hosts: {} };
  let revision = 0;
  let requests: unknown[] = [];
  let tracked: unknown[] | undefined;
  let paused = false;
  let blocked: string[] = [];
  const audit: unknown[] = [];
  const aiAuditLog: Record<string, unknown>[] = [];
  const assistantSessions = new Map<
    string,
    {
      id: string;
      title: string;
      status: string;
      scopeId: string | null;
      permissionsMode: string;
      modelId: string | null;
      pinnedAt: number | null;
      archivedAt: number | null;
      titleCustomized: boolean;
      createdAt: number;
      updatedAt: number;
      messageCount: number;
    }
  >();
  const assistantMessages = new Map<string, Record<string, unknown>[]>();
  let pendingToolConfirmResolver: ((_decision: string) => void) | null = null;
  let standaloneDenial = false;
  let confirmNextToolCall: {
    arguments?: Record<string, unknown>;
    toolName: string;
    command: string;
    riskLevel: string;
    explanation: string;
  } | null = null;
  let streamMarkdownResponse: string | null = null;
  const announceMcp = () => {
    revision++;
    listeners.get('mcp-state-changed')?.forEach(id => callbacks.get(id)?.({ payload: null }));
  };
  const mcpStatus = () => ({
    revision,
    access,
    port: access.enabled && mcpListening ? 9122 : null,
    shared: Array.from(sharedMcpSessions),
    requests,
  });

  let backListener: { id: number; index: number } | undefined;
  window.anytermFixture = {
    androidBack: () => {
      if (!backListener) throw new Error('No Android back listener');
      callbacks.get(backListener.id)?.({
        index: backListener.index++,
        message: { canGoBack: false },
      });
    },
    calls,
    updateChecks,
    setUpdate: value => {
      update = value;
    },
    arguments: argumentsList,
    defer: command => {
      deferred.set(
        command,
        new Promise((resolve, reject) => {
          settlers.set(command, failure => (failure ? reject(new Error(failure)) : resolve()));
        }),
      );
    },
    settle: (command, failure) => {
      settlers.get(command)?.(failure);
      settlers.delete(command);
    },
    setLocalShells: shells => {
      localShells = shells;
    },
    setClipboard: text => {
      clipboard = text;
    },
    localExit: pane => {
      const sessionId = Array.from(terminalChannels.keys())[pane];
      const channel = terminalChannels.get(sessionId);
      if (!channel) return;
      callbacks.get(channel.id)?.({ index: channel.index++, message: null });
      terminalChannels.delete(sessionId);
    },
    terminalOutput: (text, pane = 0) => {
      const sessionId = Array.from(terminalChannels.keys())[pane];
      if (sessionId) writeTerminal(sessionId, text);
    },
    emitSessionEvent: (event, pane) => {
      const payload = Array.from(terminalChannels.keys())[pane];
      listeners.get(event)?.forEach(id => callbacks.get(id)?.({ payload }));
    },
    desktopPacket: (bytes, index) => {
      const openCalls = argumentsList.filter(([cmd]) => cmd === 'desktop_open');
      const targetCall = index === undefined ? openCalls[openCalls.length - 1] : openCalls[index];
      if (!targetCall) return;
      const { output } = targetCall[1] as {
        output?: { onmessage: (_bytes: ArrayBuffer) => void };
      };
      output?.onmessage(new Uint8Array(bytes).buffer);
    },
    emitEvent: (event, payload) => {
      if (event === 'host-system-detected') {
        const update = payload as {
          hostId: string;
          operatingSystem: string;
          revision: number;
          updatedAt: number;
        };
        const record = hostRecords.get(update.hostId);
        if (record && record.revision < update.revision) {
          record.operatingSystem = update.operatingSystem;
          record.revision = update.revision;
          record.updatedAt = update.updatedAt;
        }
      }
      listeners.get(event)?.forEach(id => callbacks.get(id)?.({ payload }));
    },
    setMcpShared: sessionIds => {
      sharedMcpSessions.clear();
      for (const id of sessionIds) sharedMcpSessions.add(id);
      announceMcp();
    },
    terminalRecordingError: pane => {
      const payload = Array.from(terminalChannels.keys())[pane];
      if (!payload) return;
      listeners.get('terminal-recording-error')?.forEach(id => callbacks.get(id)?.({ payload }));
    },
    lockVault: () => {
      vault = { ...vault, locked: true };
      announceVault();
    },
    setTasks: items => {
      tracked = items;
    },
    setReview: items => {
      requests = items;
      announceMcp();
    },
    requestCommand: fileWrite => {
      requests = [
        {
          id: 'approval-1',
          name: fileWrite ? 'anyterm__sftp_write' : 'anyterm__run_command',
          client: 'Fixture MCP',
          connectionId: 'host-1',
          hostLabel: 'ssh.example.test:22',
          sessionId: 'fixture-terminal',
          command: fileWrite ? undefined : 'pwd',
          fileWrite,
        },
      ];
      announceMcp();
    },
    configureAssistantTurn: cfg => {
      standaloneDenial = cfg.standaloneDenial ?? false;
      confirmNextToolCall = cfg.confirmTool ?? null;
      streamMarkdownResponse = cfg.markdown ?? null;
    },
  };

  if (deferVaultStatus) window.anytermFixture.defer('vault_status');

  Object.assign(window, {
    isTauri: true,
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    __TAURI_INTERNALS__: {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback: (callback: (_payload: unknown) => void) => {
        ++callbackId;
        callbacks.set(callbackId, callback);
        return callbackId;
      },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke: async (
        command: string,
        args: {
          id?: string;
          threadId?: string;
          messageId?: string;
          args?: {
            sessionId: string;
            connectionId: string;
            shellId?: string;
            routeHops?: string[];
            useSystemProxy?: boolean;
          };
          connectionId?: string;
          sessionId?: string;
          ruleId?: string;
          rule?: Rule;
          running?: boolean;
          transfer?: boolean;
          rid?: number;
          host?: { id: string };
          target?: { connectionId: string; sessionId?: string; runId: string };
          archive?: { hosts: { id: string }[] };
          keychain?: {
            id: string;
            type: string;
            material?: unknown;
            passphrase?: string;
            clearPassphrase?: boolean;
            otp?: { kind: string; seed: string; counter?: number };
            clearOtp?: boolean;
          };
          mode?: string;
          passphrase?: string;
          kind?: string;
          model?: string;
          apiKey?: string;
          providerId?: string;
          enabled?: boolean;
          name?: string;
          displayName?: string | null;
          input?: Record<string, unknown>;
          config?: typeof assistantBehaviorConfig;
          patterns?: string[];
          diagnostics?: boolean;
          handler?: number;
          channelId?: number;
          event?: string;
          approvedSessionId?: string | null;
          access?: typeof access;
          onEvent?: { id: number };
          onAuth?: { id: number };
          answer?: AuthAnswer | null;
          data?: string;
          text?: string;
          command?: string;
          snippet?: Snippet;
        },
      ) => {
        calls.push(command);
        argumentsList.push([command, args]);
        const byHost =
          command === 'ssh_sample_resources' && args.target
            ? `${command}:${args.target.connectionId}`
            : command;
        const deferredKey = deferred.has(byHost) ? byHost : command;
        const pending = deferred.get(deferredKey);
        deferred.delete(deferredKey);
        if (pending && command !== 'local_open' && command !== 'desktop_open') await pending;

        switch (command) {
          case 'desktop_release_folder':
            return;
          case 'desktop_pick_folder':
            return { name: 'Reports', token: 'session-grant' };
          case 'desktop_offer':
            return true;
          case 'plugin:window|available_monitors':
            return [-1280, 0].map(x => {
              const size = { width: 1280, height: 800 };
              const position = { x, y: 0 };
              return { position, size, scaleFactor: 1, workArea: { position, size } };
            });
          case 'plugin:window|is_decorated':
            return true;
          case 'plugin:window|inner_size':
            return { width: 1024, height: 720 };
          case 'plugin:window|outer_position':
            return { x: 40, y: 20 };
          case 'plugin:window|set_size':
          case 'plugin:window|set_position':
          case 'plugin:window|set_decorations':
          case 'plugin:window|set_fullscreen':
            return;
          case 'desktop_profiles':
            return [];
          case 'desktop_certificates':
            return desktopPins.slice();
          case 'remove_desktop_certificate':
            desktopPins.splice(0, 1);
            return;
          case 'desktop_open': {
            const target = (
              args as {
                target?: { viewOnly?: boolean; sshSession?: string | null };
                output?: { onmessage: (_bytes: ArrayBuffer) => void };
              }
            ).target;
            if (args.id) {
              desktopRuntime.set(args.id, {
                viewOnly: Boolean(target?.viewOnly),
                sshSession: target?.sshSession ?? null,
                output: (args as { output?: { onmessage: (_bytes: ArrayBuffer) => void } }).output,
              });
            }
            return pending;
          }
          case 'desktop_close':
            if (args.id) desktopRuntime.delete(args.id);
            return;
          case 'desktop_input': {
            const rt = args.id ? desktopRuntime.get(args.id) : undefined;
            const evs = (args as { events?: { kind: string }[] }).events ?? [];
            if (
              rt?.viewOnly &&
              evs.some(ev =>
                ['key', 'pointer', 'clipboard', 'sharing', 'microphone', 'receiveFiles'].includes(
                  ev.kind,
                ),
              )
            ) {
              throw new Error('DESKTOP_VIEW_ONLY');
            }
            return;
          }
          case 'desktop_set_view_only': {
            const rt = args.id ? desktopRuntime.get(args.id) : undefined;
            const next = Boolean(args.enabled);
            if (rt) {
              rt.viewOnly = next;
              const payload = new TextEncoder().encode(JSON.stringify({ viewOnly: next }));
              const packet = new Uint8Array(1 + payload.length);
              packet[0] = 10;
              packet.set(payload, 1);
              rt.output?.onmessage(packet.buffer);
            }
            return next;
          }
          case 'plugin:window|title':
            return 'Studio PC';
          case 'desktop_attach_view': {
            const { output } = args as { output: { onmessage: (_bytes: ArrayBuffer) => void } };
            // Native attach replays cached packets before returning.
            output.onmessage(new Uint8Array([1, 5, 0, 3, 32]).buffer);
            const state = new TextEncoder().encode(JSON.stringify({ viewOnly: true }));
            output.onmessage(new Uint8Array([10, ...state]).buffer);
            return;
          }
          case 'desktop_detach_view':
          case 'desktop_update_window_mode':
            return;
          case 'desktop_open_window': {
            const a = args as { sessionId?: string; displayId?: number | null };
            return a.displayId != null
              ? `desktop-${a.sessionId ?? 'win'}-d${a.displayId}`
              : `desktop-${a.sessionId ?? 'win'}`;
          }
          case 'desktop_return_to_workspace': {
            const a = args as { windowLabel?: string; sessionId?: string };
            listeners.get('desktop-window-returned')?.forEach(id =>
              callbacks.get(id)?.({
                payload: {
                  windowLabel: a.windowLabel ?? '',
                  sessionId: a.sessionId ?? '',
                  displayId: null,
                },
              }),
            );
            return;
          }
          case 'desktop_recover_windows':
            return 1;
          case 'save_desktop_profile': {
            const prof = (args as { profile?: Record<string, unknown> }).profile;
            if (prof) {
              const id = String(prof.id || `desktop-${Date.now()}`);
              const protocol = prof.protocol === 'rdp' ? 'rdp' : 'vnc';
              const hostAddr = String(prof.host ?? '');
              const existingHost = Array.from(hostRecords.values()).find(h =>
                h.connections.some(c => c.id === id),
              );
              const hostId = existingHost?.id ?? `host-${id}`;
              const conn: FixtureConn = {
                id,
                hostId,
                label: String(prof.name ?? ''),
                protocol,
                hostOverride: null,
                effectiveHost: hostAddr,
                port: Number(prof.port ?? (protocol === 'rdp' ? 3389 : 5900)),
                username: String(prof.username ?? ''),
                secretId: (prof.keychainId as string | null) ?? null,
                authMethod: 'password',
                routeHops: [],
                useSystemProxy: false,
                sshOptions: [],
                desktopTls: Boolean(prof.tls),
                desktopResolution: String(prof.resolution ?? '1920x1080'),
                desktopSshConnectionId: (prof.sshHostId as string | null) ?? null,
                desktopPreferences: {
                  rsa: String((prof.preferences as Record<string, unknown>)?.rsa ?? 'off'),
                  sound: Boolean((prof.preferences as Record<string, unknown>)?.sound),
                  span: Boolean((prof.preferences as Record<string, unknown>)?.span),
                  viewOnly: Boolean((prof.preferences as Record<string, unknown>)?.viewOnly),
                },
                repairIssue: null,
                revision: 1,
                updatedAt: Date.now(),
              };
              if (existingHost) {
                existingHost.connections = existingHost.connections.map(c =>
                  c.id === id ? conn : c,
                );
              } else {
                hostRecords.set(hostId, {
                  id: hostId,
                  name: String(prof.name || hostAddr || 'Desktop'),
                  address: hostAddr,
                  environment: null,
                  group: null,
                  tags: [],
                  color: null,
                  icon: null,
                  favorite: false,
                  managedDeviceId: null,
                  revision: 1,
                  updatedAt: Date.now(),
                  connections: [conn],
                });
              }
            }
            return;
          }
          case 'remove_desktop_profile':
          case 'use_webview_clipboard_shortcuts':
            return;
          case 'transfer_list':
            return initialTransfers;
          case 'list_host_records':
            if (failHostLoad) {
              failHostLoad = false;
              throw new Error('Fixture could not load hosts');
            }
            return Array.from(hostRecords.values()).map(h => cloneJson(h));
          case 'save_host_record': {
            const rec = (args as { host?: FixtureHostRecord }).host;
            if (!rec) throw new Error('HOST_INVALID');
            const copy = cloneJson(rec);
            const { confirmedRepairs = [] } = args as { confirmedRepairs?: string[] };
            for (const connection of copy.connections) {
              const saved = hostRecords.get(copy.id)?.connections.find(c => c.id === connection.id);
              connection.repairIssue = confirmedRepairs.includes(connection.id)
                ? null
                : saved?.repairIssue;
            }
            copy.revision = (hostRecords.get(copy.id)?.revision ?? 0) + 1;
            copy.updatedAt = Date.now();
            hostRecords.set(copy.id, copy);
            syncLegacyHostsFromRecords();
            return cloneJson(copy);
          }
          case 'remove_host_record': {
            const id = String(args.id ?? '');
            const existing = hostRecords.get(id);
            if (existing) {
              const blocked = existing.connections.some(c => computeConnDeps(c.id, id).blocked);
              if (blocked) throw new Error('HOST_DEPENDENCIES_EXIST');
              hostRecords.delete(id);
              syncLegacyHostsFromRecords();
            }
            return;
          }
          case 'preview_host_impact': {
            const rec = (args as { host?: FixtureHostRecord }).host;
            if (!rec)
              return { addressChanged: false, affectedConnections: [], removedConnections: [] };
            const prev = hostRecords.get(rec.id);
            const addressChanged = Boolean(prev && prev.address !== rec.address);
            const nextIds = new Set(rec.connections.map(c => c.id));
            const affectedConnections = addressChanged
              ? rec.connections
                  .filter(c => !c.hostOverride && !c.desktopSshConnectionId)
                  .map(c => ({
                    connectionId: c.id,
                    label: c.label,
                    protocol: c.protocol,
                    account: c.username,
                    inheritsHostAddress: true,
                    previousHost: prev!.address,
                    nextHost: rec.address,
                    port: c.port,
                  }))
              : [];
            const removedConnections = (prev?.connections ?? [])
              .filter(c => !nextIds.has(c.id))
              .map(c => computeConnDeps(c.id, rec.id));
            return { addressChanged, affectedConnections, removedConnections };
          }
          case 'preview_remove_host': {
            const id = String(args.id ?? '');
            const existing = hostRecords.get(id);
            return (existing?.connections ?? []).map(c => computeConnDeps(c.id, id));
          }
          case 'preview_move_connection': {
            const a = args as { connectionId?: string; targetHostId?: string };
            const cid = String(a.connectionId ?? '');
            const targetHost = hostRecords.get(String(a.targetHostId ?? ''));
            let sourceHost: FixtureHostRecord | undefined;
            let conn: FixtureConn | undefined;
            for (const h of hostRecords.values()) {
              const found = h.connections.find(c => c.id === cid);
              if (found) {
                sourceHost = h;
                conn = found;
                break;
              }
            }
            if (!sourceHost || !conn || !targetHost) throw new Error('SSH_HOST_NOT_FOUND');
            const deps = computeConnDeps(cid, sourceHost.id);
            const before = conn.hostOverride?.trim() || sourceHost.address;
            const after = targetHost.address;
            return {
              connectionId: cid,
              fromHostId: sourceHost.id,
              fromHostName: sourceHost.name,
              toHostId: targetHost.id,
              toHostName: targetHost.name,
              preservesId: true,
              inheritsHostAddress: !conn.hostOverride,
              effectiveHostBefore: before,
              effectiveHostAfterInherit: after,
              trustScopeChanges: before !== after,
              dependentJumps: deps.dependentJumps,
              dependentDesktops: deps.dependentDesktops,
              forwardingRuleCount: deps.forwardingRuleCount,
            };
          }
          case 'move_connection_to_host': {
            const a = args as {
              connectionId?: string;
              targetHostId?: string;
              keepEffectiveAddress?: boolean;
            };
            const cid = String(a.connectionId ?? '');
            const targetHost = hostRecords.get(String(a.targetHostId ?? ''));
            for (const h of hostRecords.values()) {
              const idx = h.connections.findIndex(c => c.id === cid);
              if (idx >= 0 && targetHost) {
                const [moved] = h.connections.splice(idx, 1);
                const before = moved.hostOverride?.trim() || h.address;
                moved.hostId = targetHost.id;
                if (a.keepEffectiveAddress && before !== targetHost.address) {
                  moved.hostOverride = before;
                }
                moved.effectiveHost = moved.hostOverride?.trim() || targetHost.address;
                targetHost.connections.push(moved);
                syncLegacyHostsFromRecords();
                break;
              }
            }
            return;
          }
          case 'set_host_favorite': {
            const a = args as { id?: string; favorite?: boolean };
            const h = hostRecords.get(String(a.id ?? ''));
            if (h) h.favorite = Boolean(a.favorite);
            return;
          }
          case 'list_migration_map':
            return [];
          case 'import_host_records': {
            const archive = (args as { archive?: { hosts?: Record<string, unknown>[] } }).archive;
            for (const item of archive?.hosts ?? []) {
              const id = String(item.id);
              const record: FixtureHostRecord =
                'connections' in item && Array.isArray(item.connections)
                  ? cloneJson(item as unknown as FixtureHostRecord)
                  : legacyToRecord(item);
              hostRecords.set(id, record);
            }
            syncLegacyHostsFromRecords();
            return Array.from(hostRecords.values()).map(h => cloneJson(h));
          }
          case 'ssh_session_dependents': {
            const sid = String(args.sessionId ?? '');
            const tunneledDesktops = Array.from(desktopRuntime.entries())
              .filter(([, rt]) => rt.sshSession === sid)
              .map(([sessionId]) => sessionId);
            const forwardingCount = Array.from(runningForwards.values()).filter(
              owner => owner === sid,
            ).length;
            return {
              tunneledDesktops,
              runningForwards: forwardingCount,
              sharedMcp: sharedMcpSessions.has(sid),
            };
          }
          case 'share_mcp_terminal': {
            if (!args.connectionId) throw new Error('SSH_HOST_NOT_FOUND');
            const a = args as { sessionId?: string; shared?: boolean };
            if (a.sessionId) {
              if (a.shared) sharedMcpSessions.add(a.sessionId);
              else sharedMcpSessions.delete(a.sessionId);
            }
            revision++;
            announceMcp();
            return mcpStatus();
          }
          case 'desktop_read_text':
          case 'read_terminal_clipboard':
            return clipboard;
          case 'write_terminal_clipboard':
            clipboard = args.text ?? '';
            return;
          case 'list_hosts':
            if (failHostLoad) {
              failHostLoad = false;
              throw new Error('Fixture could not load hosts');
            }
            return Array.from(hosts.values());
          case 'host_import_sources':
            return { puttyRegistry: true };
          case 'preview_host_import':
            if (importArchive) return cloneJson(importArchive);
            return {
              version: 1,
              hosts: Array.from({ length: importHostCount }, (_, index) =>
                index
                  ? {
                      id: `node-${index}`,
                      name: `Node ${index}`,
                      host: `node-${index}.example.test`,
                      port: 22,
                      username: 'demo',
                      authMethod: 'password',
                      routeHops: importWithJump && index === 1 ? ['node-2'] : [],
                    }
                  : {
                      id: 'imported',
                      name: 'Build runner',
                      host: 'runner.example.test',
                      port: 2222,
                      username: 'build',
                      authMethod: 'keyFile',
                      identityFile: '~/.ssh/build_key',
                      keepaliveSeconds: 45,
                      sshOptions: ['FutureDirective preserved'],
                    },
              ),
            };
          case 'import_hosts':
            for (const host of args.archive?.hosts ?? []) {
              hosts.set(host.id, { ...host, secretId: null });
              hostRecords.set(
                host.id,
                legacyToRecord({ ...(host as Record<string, unknown>), secretId: null }),
              );
            }
            return Array.from(hosts.values());
          case 'export_hosts':
            return hosts.size;
          case 'save_host':
            if (args.host) {
              hosts.set(args.host.id, args.host);
              hostRecords.set(args.host.id, legacyToRecord(args.host as Record<string, unknown>));
            }
            return;
          case 'remove_host':
            if (args.id) {
              hosts.delete(args.id);
              hostRecords.delete(args.id);
            }
            return;
          case 'list_keychains':
            return Array.from(keychains.values());
          case 'reveal_keychain_password':
            if (
              args.id !== 'key-1' ||
              args.expectedSecretId !== 'vault-password-1' ||
              args.passphrase !== 'test fixture passphrase' ||
              vault.locked
            ) {
              throw new Error('VAULT_INVALID_PASSPHRASE');
            }
            return 'fixture saved password';
          case 'save_keychain': {
            if (!args.keychain) return;
            const {
              material: _,
              passphrase,
              clearPassphrase,
              otp,
              clearOtp,
              ...metadata
            } = args.keychain;
            const previous = keychains.get(metadata.id) as
              { hasPassphrase?: boolean; otpKind?: string } | undefined;
            const saved = {
              ...metadata,
              hasPassphrase: !clearPassphrase && (!!passphrase || !!previous?.hasPassphrase),
              otpKind: clearOtp ? null : (otp?.kind ?? previous?.otpKind ?? null),
              secretRef: { id: `vault-${metadata.id}`, kind: metadata.type, createdAt: 1 },
            };
            keychains.set(metadata.id, saved);
            return saved;
          }
          case 'remove_keychain':
            if (args.id) keychains.delete(args.id);
            return;
          case 'vault_status':
            return vault;
          case 'vault_retry_device':
            vault = { ...vault, locked: false, autoUnlockError: null };
            announceVault();
            return vault;
          case 'vault_retry_keychain_cleanup':
            vault = { ...vault, keychainCleanupPending: false };
            providerProfiles = providerProfiles.map(p => ({
              ...p,
              legacyKeychainCleanupPending: false,
            }));
            announceVault();
            return vault;
          case 'vault_verify_recovery':
            return vault;
          case 'vault_save_recovery':
            vault = { ...vault, recoveryAvailable: true, recoverySavedAt: 1767312000 };
            announceVault();
            return vault;
          case 'vault_recover':
            vault = {
              ...vault,
              locked: false,
              needsSetup: false,
              mode: 'hardened',
              autoUnlockError: null,
              recoveryAvailable: true,
              hasPassphrase: true,
              autoLock: true,
            };
            announceVault();
            return vault;
          case 'vault_set_auto_lock':
            vault = { ...vault, autoLock: !!args.enabled };
            announceVault();
            return vault;
          case 'vault_setup':
          case 'vault_change_mode':
            if (args.mode) {
              vault = {
                ...vault,
                mode: args.mode,
                locked: false,
                needsSetup: false,
                hasPassphrase: !!args.passphrase || vault.hasPassphrase,
                autoLock: args.mode === 'hardened',
              };
              announceVault();
            }
            return vault;
          case 'vault_lock':
            window.anytermFixture.lockVault();
            return vault;
          case 'vault_unlock':
            if (args.passphrase !== 'test fixture passphrase') {
              throw new Error('VAULT_INVALID_PASSPHRASE');
            }
            vault = { ...vault, locked: false, autoUnlockError: null };
            announceVault();
            return vault;
          case 'ssh_host_fingerprint':
            return fingerprint;
          case 'unpin_ssh_host':
            fingerprint = null;
            return;
          case 'ssh_test_connection':
            if (sshAuthentication && args.onAuth) {
              await requestAuthentication(args.onAuth.id, 'example@ssh.example.test:22');
            }
            return testedSystem;
          case 'ssh_auth_answer': {
            const receive = sshAnswers.get(args.id!);
            if (!receive) throw new Error('SSH_AUTH_EXPIRED');
            sshAnswers.delete(args.id!);
            receive(args.answer ?? null);
            return;
          }
          case 'ssh_pick_key_file':
            return '/fixtures/id_ed25519';
          case 'load_ssh_agent_key':
            return 'SHA256:fixture';
          case 'clear_ssh_agent':
            return;
          case 'ssh_agent_identities':
            return [{ comment: 'Fixture agent key', fingerprint: 'SHA256:fixture' }];
          case 'list_forwarding_rules':
            return Array.from(forwardingRules.values())
              .filter(entry => entry.connectionId === args.connectionId)
              .map(({ rule }) => {
                const owner = runningForwards.get(rule.id);
                const running = !!owner;
                return {
                  ...rule,
                  status: {
                    ownerSessionId: owner,
                    listeningPort: running ? rule.bindPort || 43123 : null,
                    bytes: running ? 128 : 0,
                    error: null,
                  },
                };
              });
          case 'save_forwarding_rule':
            forwardingRules.set(args.rule!.id, {
              connectionId: args.connectionId!,
              rule: args.rule!,
            });
            return;
          case 'remove_forwarding_rule':
            forwardingRules.delete(args.ruleId!);
            return;
          case 'set_forwarding_running': {
            const rule = args.ruleId!;
            const owner = runningForwards.get(rule);
            if (args.running) {
              if (owner && owner !== args.sessionId && !args.transfer)
                throw new Error(`FORWARD_RULE_RUNNING_ELSEWHERE: ${owner}`);
              runningForwards.set(rule, args.sessionId!);
            } else {
              runningForwards.delete(rule);
            }
            return;
          }
          case 'ssh_disconnect': {
            const tab = args.sessionId!;
            const host = sshTabs.get(tab);
            sshTabs.delete(tab);
            terminalChannels.delete(tab);
            const next = Array.from(sshTabs).find(([, id]) => id === host)?.[0];
            for (const [rule, owner] of runningForwards) {
              if (owner !== tab) continue;
              if (next && forwardingRules.get(rule)?.rule.autoStart)
                runningForwards.set(rule, next);
              else runningForwards.delete(rule);
            }
            return;
          }
          case 'list_terminal_schemes':
            return [];
          case 'import_terminal_scheme':
            return {
              id: 'xresources:Fixture.Xresources',
              name: 'Fixture scheme',
              colors: { background: '#0f2538', foreground: '#ffffff' },
            };
          case 'list_terminal_snippets':
            return [...snippets];
          case 'save_terminal_snippet': {
            const snippet = args.snippet!;
            const index = snippets.findIndex(entry => entry.id === snippet.id);
            if (index < 0) snippets.push(snippet);
            else snippets[index] = snippet;
            sessionStorage.setItem('fixture-snippets', JSON.stringify(snippets));
            return [...snippets];
          }
          case 'remove_terminal_snippet': {
            const index = snippets.findIndex(entry => entry.id === args.id);
            if (index >= 0) snippets.splice(index, 1);
            sessionStorage.setItem('fixture-snippets', JSON.stringify(snippets));
            return [...snippets];
          }
          case 'ssh_tmux_sessions':
            return [{ name: 'build', server: 123, id: 7, created: 123456, attached: 0 }];
          case 'terminal_jobs':
            return backgroundJob
              ? [
                  {
                    job_id: 'job1',
                    session_id: sshTabs.keys().next().value,
                    target: 'Example host',
                    command: 'make test',
                    status: 'running',
                    source: 'assistant',
                    output: 'Running tests',
                    bytes: 13,
                    duration_ms: 3001,
                  },
                ]
              : [];
          case 'cancel_terminal_job':
            backgroundJob = false;
            return;
          case 'request_terminal_notifications':
          case 'notify_terminal_completion':
            return;
          case 'redact_terminal_block':
            return (args as { text: string }).text.replace('token=hidden', 'token=[redacted]');
          case 'list_terminal_history':
            return [...terminalHistory];
          case 'remember_terminal_command':
            terminalHistory.unshift({
              id: terminalHistory.length + 1,
              hostName: 'Example host',
              hostId: args.connectionId,
              command: args.command!,
            });
            sessionStorage.setItem('fixture-history', JSON.stringify(terminalHistory));
            return;
          case 'clear_terminal_history':
            terminalHistory.length = 0;
            sessionStorage.removeItem('fixture-history');
            return;
          case 'start_terminal_recording':
            return '/fixture/session.log';
          case 'stop_terminal_recording':
            return;
          case 'list_local_shells':
            return localShells;
          case 'local_open': {
            if (args.args && args.onEvent) {
              const { sessionId, shellId } = args.args;
              if (shellId !== 'default' && !localShells.some(shell => shell.id === shellId))
                throw 'LOCAL_SHELL_NOT_FOUND';
              terminalChannels.set(sessionId, { id: args.onEvent.id, index: 0 });
              if (localCursorReport) writeTerminal(sessionId, '\x1b[6n');
              writeTerminal(sessionId, '\x1b[?2004hlocal$ ');
            }
            await pending;
            return;
          }
          case 'local_disconnect':
            terminalChannels.delete(args.sessionId!);
            return;
          case 'local_write':
          case 'ssh_write':
            if (echoTerminalInput && args.sessionId && args.data) {
              const data = args.data.startsWith('\x1b[200~') ? args.data.slice(6, -6) : args.data;
              writeTerminal(args.sessionId, data === '\r' ? '\r\nfixture$ ' : data);
            }
            return;
          case 'ssh_monitor_start':
          case 'ssh_monitor_stop':
            return;
          case 'ssh_sample_resources': {
            const id = args.target?.connectionId ?? '';
            const count = (sampleCounts.get(id) ?? 0) + 1;
            sampleCounts.set(id, count);
            if (
              args.target &&
              !args.target.sessionId &&
              sshAuthentication &&
              args.onAuth &&
              !monitoringAuthentication.has(args.target.runId)
            ) {
              await requestAuthentication(args.onAuth.id, 'example@ssh.example.test:22');
              monitoringAuthentication.add(args.target.runId);
            }
            return {
              cpu: 29 + count,
              memory: 52,
              disk: 26,
              uptimeSeconds: 86_100,
              latencyMs: 4,
              rxBytesPerSecond: 512,
              txBytesPerSecond: 3072,
            };
          }
          case 'local_resize':
          case 'ssh_resize':
          case 'validate_assistant_suggestion':
          case 'plugin:event|unlisten':
            return;
          case 'plugin:event|listen':
            if (args.event && args.handler !== undefined) {
              const registered = listeners.get(args.event) ?? new Set<number>();
              registered.add(args.handler);
              listeners.set(args.event, registered);
            }
            return args.handler;
          case 'ssh_connect': {
            if (sshAuthentication && args.onAuth) {
              await requestAuthentication(args.onAuth.id, 'example@ssh.example.test:22');
            }
            if (args.args && args.onEvent) {
              sshTabs.set(args.args.sessionId, args.args.connectionId);
              terminalChannels.set(args.args.sessionId, { id: args.onEvent.id, index: 0 });
              writeTerminal(args.args.sessionId, '\x1b[?2004hfixture$ ');
            }
            for (const { connectionId, rule } of forwardingRules.values()) {
              if (
                rule.autoStart &&
                args.args?.connectionId === connectionId &&
                !runningForwards.has(rule.id)
              ) {
                runningForwards.set(rule.id, args.args.sessionId);
              }
            }
            return 'example';
          }
          case 'list_assistant_providers':
            return providerProfiles.map(cloneProfile);
          case 'save_assistant_provider_profile': {
            const input = (args.input ?? {}) as Record<string, unknown>;
            const kind = String(input.kind ?? 'openai');
            const id = String(input.id || `provider-${providerProfiles.length + 1}`);
            const existing = providerProfiles.find(p => p.id === id);
            const key = String(input.apiKey ?? '').trim();
            const authStyle = String(input.authStyle ?? (kind === 'ollama' ? 'none' : 'bearer'));
            const requiresKey =
              kind !== 'ollama' && kind !== 'lm-studio' && !kind.startsWith('custom-');
            const needsVault = Boolean(key) || (requiresKey && authStyle !== 'none');
            if (needsVault && vault.locked) throw new Error('VAULT_LOCKED');
            if (requiresKey && authStyle !== 'none' && !key && !existing?.hasKey)
              throw new Error('ASSISTANT_KEY_REQUIRED');
            const selectedModel = String(
              input.selectedModel ?? existing?.selectedModel ?? '',
            ).trim();
            const existingModels = existing?.models ?? [];
            const models =
              selectedModel && !existingModels.some(m => m.name === selectedModel)
                ? [...existingModels, makeModel(id, selectedModel)]
                : existingModels;
            const isDefault =
              typeof input.isDefault === 'boolean'
                ? input.isDefault
                : (existing?.isDefault ?? providerProfiles.length === 0);
            const saved: FixtureProviderProfile = {
              id,
              name: String(input.name ?? existing?.name ?? kind),
              kind,
              apiCompatibility: String(input.apiCompatibility ?? 'openai-compatible'),
              apiStyle: String(input.apiStyle ?? 'completions'),
              authStyle,
              baseUrl: String(
                input.baseUrl ||
                  existing?.baseUrl ||
                  providerEndpoints[kind] ||
                  'https://api.openai.com/v1',
              ),
              modelsUrl: (input.modelsUrl as string | null) ?? null,
              proxyMode: String(input.proxyMode ?? 'system'),
              proxyUrl: (input.proxyUrl as string | null) ?? null,
              proxyUsername: (input.proxyUsername as string | null) ?? null,
              hasProxyPassword:
                Boolean(input.proxyPassword) ||
                (!input.clearProxyPassword && Boolean(existing?.hasProxyPassword)),
              skipTlsVerify: Boolean(input.skipTlsVerify),
              contextWindowOverride: (input.contextWindowOverride as number | null) ?? null,
              maxOutputTokens: (input.maxOutputTokens as number | null) ?? null,
              enabled:
                typeof input.enabled === 'boolean' ? input.enabled : (existing?.enabled ?? true),
              isDefault,
              selectedModel,
              hasKey: Boolean(key) || Boolean(existing?.hasKey),
              headerNames:
                input.customHeaders && typeof input.customHeaders === 'object'
                  ? Object.keys(input.customHeaders as Record<string, string>)
                  : (existing?.headerNames ?? []),
              modelsRefreshedAt: existing?.modelsRefreshedAt ?? null,
              legacyKeychainCleanupPending: existing?.legacyKeychainCleanupPending ?? false,
              models,
            };
            providerProfiles = isDefault
              ? providerProfiles.map(p => ({ ...p, isDefault: false }))
              : providerProfiles;
            const idx = providerProfiles.findIndex(p => p.id === id);
            if (idx < 0) providerProfiles.push(saved);
            else providerProfiles[idx] = saved;
            return cloneProfile(saved);
          }
          case 'delete_assistant_provider_profile': {
            const target = providerProfiles.find(p => p.id === args.id);
            if (target?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            providerProfiles = providerProfiles.filter(p => p.id !== args.id);
            if (target?.isDefault && providerProfiles[0]) providerProfiles[0].isDefault = true;
            return;
          }
          case 'set_active_assistant_provider': {
            providerProfiles = providerProfiles.map(p => ({
              ...p,
              isDefault: p.id === args.providerId,
              enabled: p.id === args.providerId ? true : p.enabled,
              selectedModel: p.id === args.providerId && args.model ? args.model : p.selectedModel,
            }));
            const updated = providerProfiles.find(p => p.id === args.providerId);
            return updated ? cloneProfile(updated) : undefined;
          }
          case 'toggle_assistant_provider_enabled': {
            providerProfiles = providerProfiles.map(p =>
              p.id === args.providerId ? { ...p, enabled: Boolean(args.enabled) } : p,
            );
            const updated = providerProfiles.find(p => p.id === args.providerId);
            return updated ? cloneProfile(updated) : undefined;
          }
          case 'test_assistant_provider':
            return { valid: true, latencyMs: 142, error: null, errorCategory: null, modelCount: 3 };
          case 'sync_assistant_provider_models': {
            const target = providerProfiles.find(p => p.id === args.providerId);
            if (!target) throw new Error('ASSISTANT_PROVIDER_NOT_FOUND');
            for (const name of ['gpt-5.4', 'glm-5.3-flash', 'gpt-4.1-mini']) {
              if (!target.models.some(m => m.name === name))
                target.models.push(makeModel(target.id, name, false));
            }
            if (!target.selectedModel) target.selectedModel = 'gpt-5.4';
            target.modelsRefreshedAt = Math.floor(Date.now() / 1000);
            return cloneProfile(target);
          }
          case 'add_assistant_model': {
            const target = providerProfiles.find(p => p.id === args.providerId);
            if (!target) throw new Error('ASSISTANT_PROVIDER_NOT_FOUND');
            const name = String(args.name ?? '').trim();
            if (name && !target.models.some(m => m.name === name))
              target.models.push(makeModel(target.id, name, true));
            if (!target.selectedModel) target.selectedModel = name;
            return cloneProfile(target);
          }
          case 'delete_assistant_model': {
            const target = providerProfiles.find(p => p.id === args.providerId);
            if (!target) throw new Error('ASSISTANT_PROVIDER_NOT_FOUND');
            target.models = target.models.filter(m => m.name !== args.name);
            return cloneProfile(target);
          }
          case 'update_assistant_model': {
            const input = (args.input ?? {}) as Record<string, unknown>;
            const target = providerProfiles.find(p => p.id === input.providerId);
            if (!target) throw new Error('ASSISTANT_PROVIDER_NOT_FOUND');
            target.models = target.models.map(m => {
              if (m.name !== input.name) return m;
              const supportsReasoning =
                input.supportsReasoning !== undefined
                  ? (input.supportsReasoning as boolean | null)
                  : m.supportsReasoning;
              return {
                ...m,
                enabled: typeof input.enabled === 'boolean' ? input.enabled : m.enabled,
                reasoningEffort:
                  typeof input.reasoningEffort === 'string'
                    ? (input.reasoningEffort as FixtureModel['reasoningEffort'])
                    : m.reasoningEffort,
                supportsReasoning,
                reasoningStops: stopsForModel(m.name, supportsReasoning),
              };
            });
            return cloneProfile(target);
          }
          case 'probe_assistant_model':
            return {
              model: args.model ?? '',
              status: 'ok',
              latencyMs: 240,
              error: null,
              errorCategory: null,
            };
          case 'get_assistant_config':
            return assistantBehaviorConfig;
          case 'save_assistant_config':
            if (args.config) assistantBehaviorConfig = args.config;
            return assistantBehaviorConfig;
          case 'clear_assistant_history':
            return;
          case 'get_assistant_provider': {
            const active = activeProfile();
            return active
              ? {
                  kind: active.kind,
                  model: active.selectedModel,
                  endpoint: active.baseUrl,
                  hasKey: active.hasKey,
                  legacyKeychainCleanupPending: active.legacyKeychainCleanupPending,
                }
              : null;
          }
          case 'save_assistant_provider': {
            const kind = args.kind ?? 'openai';
            const model = (args.model ?? '').trim();
            const key = (args.apiKey ?? '').trim();
            if (!model) throw new Error('ASSISTANT_PROVIDER_INVALID');
            const active = activeProfile();
            const needsVault = kind !== 'ollama' || Boolean(active?.hasKey);
            if (needsVault && vault.locked) throw new Error('VAULT_LOCKED');
            const keep = active?.kind === kind && active.hasKey;
            if (kind !== 'ollama' && !key && !keep) throw new Error('ASSISTANT_KEY_REQUIRED');
            providerProfiles = [
              {
                id: 'default',
                name: kind,
                kind,
                apiCompatibility:
                  kind === 'anthropic'
                    ? 'anthropic'
                    : kind === 'ollama'
                      ? 'local'
                      : 'openai-compatible',
                apiStyle: kind === 'anthropic' ? 'anthropic-messages' : 'completions',
                authStyle: kind === 'anthropic' ? 'api-key' : kind === 'ollama' ? 'none' : 'bearer',
                baseUrl: providerEndpoints[kind] ?? 'https://api.openai.com/v1',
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
                selectedModel: model,
                hasKey: kind !== 'ollama',
                headerNames: [],
                modelsRefreshedAt: null,
                legacyKeychainCleanupPending: active?.legacyKeychainCleanupPending ?? false,
                models: [makeModel('default', model)],
              },
            ];
            return {
              kind,
              model,
              endpoint: providerEndpoints[kind] ?? 'https://api.openai.com/v1',
              hasKey: kind !== 'ollama',
              legacyKeychainCleanupPending: active?.legacyKeychainCleanupPending ?? false,
            };
          }
          case 'clear_assistant_provider':
            if (activeProfile()?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            providerProfiles = [];
            return;
          case 'get_assistant_command_rules':
            return commandRules;
          case 'save_assistant_command_rules':
            commandRules = args.patterns ?? [];
            return commandRules;
          case 'mobile_account': {
            const request = (
              args as {
                request?: {
                  action: string;
                  handle?: string;
                  change?: { kind: string; email?: string; challenge?: string; code?: string };
                };
              }
            ).request;
            if (request?.action === 'providers') return { apple: false, google: mobileGoogle };
            if (request?.action === 'appearance') return;
            if (
              mobileProfile &&
              request?.action === 'security' &&
              request.handle === 'mobile-handle'
            ) {
              const change = request.change;
              if (change?.kind === 'email' && change.email) {
                requestedEmail = change.email;
                return { challenge: 'opaque-id' };
              }
              if (
                change?.kind === 'verify-email' &&
                change.challenge === 'opaque-id' &&
                change.code === '123456'
              ) {
                profileEmail = requestedEmail;
                return { signOut: false };
              }
            }
            if (request?.action === 'cancel') return;
            if (
              mobileProfile &&
              request?.action === 'security' &&
              request.handle === 'mobile-handle' &&
              request.change?.kind === 'summary'
            ) {
              return {
                accountId: 'fixture-account',
                email: profileEmail,
                verified: true,
                methods: ['password'],
                currentDeviceId: 'tablet-id',
                access: {
                  mobile: {
                    tablet: {
                      id: 'tablet-id',
                      model: 'Test tablet',
                      platform: 'ios',
                      activationId: 'activation',
                    },
                    phone: null,
                  },
                  deviceLimit: 3,
                  deviceUsed: 0,
                },
              };
            }
            throw new Error('Unexpected mobile account request');
          }
          case 'get_anyterm_account':
            if (mobileProfile)
              return {
                signedIn: true,
                ultimate: true,
                email: 'demo@example.test',
                accountId: 'fixture-account',
                handle: 'mobile-handle',
              };
            return {
              signedIn,
              signingIn,
              ultimate: hasUltimate,
              expiresAt: null,
              error: null,
            };
          case 'start_anyterm_sign_in':
            signingIn = true;
            return;
          case 'sign_out_anyterm':
            mobileProfile = false;
            signedIn = false;
            hasUltimate = false;
            signingIn = false;
            return;
          case 'assistant_terminal_excerpt':
            return 'API_TOKEN=[redacted]\nexample error';
          case 'get_agent_context_usage':
            return { usedTokens, capacity: 4000 };
          case 'compact_agent_session':
            if (activeProfile()?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            usedTokens = 45;
            return { usedTokens, capacity: 4000 };
          case 'cancel_agent_loop':
            return;
          case 'run_agent_loop': {
            if (activeProfile()?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            const req = (args.request ?? {}) as Record<string, unknown>;
            const threadId = String(req.threadId ?? req.sessionId ?? 'default');
            const scopeId = String(req.connectionId ?? 'host-1');
            const now = Date.now();
            const existing = assistantSessions.get(threadId);
            const userText = String(req.message ?? '');
            const summary = existing ?? {
              id: threadId,
              title: userText.slice(0, 48) || 'New chat',
              status: 'idle',
              scopeId,
              permissionsMode: String(req.approvalMode ?? 'Ask'),
              modelId: activeProfile()?.selectedModel ?? null,
              pinnedAt: null,
              archivedAt: null,
              titleCustomized: false,
              createdAt: now,
              updatedAt: now,
              messageCount: 0,
            };
            if (!summary.messageCount && !summary.titleCustomized)
              summary.title = userText.trim().split('\n')[0].slice(0, 60) || 'New chat';
            summary.updatedAt = now;
            summary.messageCount += 2;
            assistantSessions.set(threadId, summary);

            const stream = callbacks.get(args.onEvent!.id);
            usedTokens = 120;
            let idx = 0;
            const emitEv = (message: unknown) => stream?.({ index: idx++, message });
            emitEv({ kind: 'thinking', content: 'Checking directory inspection command.' });

            const denied = standaloneDenial;
            standaloneDenial = false;
            const write = { path: '/fixture', content: 'private tool argument' };
            if (denied) {
              emitEv({
                kind: 'toolResult',
                toolCallId: 'file-denied',
                toolName: 'anyterm__sftp_write',
                summary: 'File writes are disabled for this host.',
                arguments: { path: write.path },
                riskLevel: 'elevated',
                fullResult: null,
                exitStatus: null,
                durationMs: 0,
                truncated: false,
                error: true,
                denied: true,
                policySource: 'host_policy',
              });
            }
            if (confirmNextToolCall) {
              const cfg = confirmNextToolCall;
              confirmNextToolCall = null;
              const toolCallId = `tc-${now}`;
              const needsConfirm =
                cfg.toolName === 'anyterm__list_connections' ||
                cfg.riskLevel === 'destructive' ||
                (cfg.riskLevel === 'elevated' && req.approvalMode !== 'Auto');
              emitEv({
                kind: 'toolCall',
                toolCallId,
                toolName: cfg.toolName,
                arguments: cfg.arguments ?? { command: cfg.command, explanation: cfg.explanation },
                riskLevel: cfg.riskLevel,
                requiresConfirmation: needsConfirm,
                allowAlwaysEligible: needsConfirm && cfg.riskLevel === 'elevated',
                targetLabel: scopeId === 'local' ? 'Local terminal' : 'ops@ssh.example.test:22',
                explanation: cfg.explanation,
              });
              let decision = 'auto_approved';
              if (needsConfirm) {
                decision = await new Promise<string>(resolve => {
                  pendingToolConfirmResolver = resolve;
                });
              }
              const approved =
                decision === 'auto_approved' ||
                decision === 'allow_once' ||
                decision === 'allow_always';
              emitEv({
                kind: 'toolResult',
                toolCallId,
                toolName: cfg.toolName,
                summary: approved ? 'Service reloaded.' : `Action ${decision}.`,
                fullResult: approved
                  ? JSON.stringify({ output: 'nginx reloaded ok', exit_status: 0 })
                  : null,
                exitStatus: approved ? 0 : null,
                durationMs: 42,
                truncated: false,
                error: !approved,
                denied: !approved,
                policySource: null,
              });
              aiAuditLog.unshift({
                id: `audit-${now}`,
                timestampMs: now,
                actorKind: 'assistant',
                actorName: 'Terminal Assistant',
                targetId: scopeId,
                targetLabel: scopeId === 'local' ? 'Local terminal' : 'ops@ssh.example.test:22',
                sessionId: threadId,
                toolName: cfg.toolName,
                commandOrSummary: cfg.command,
                riskLevel: cfg.riskLevel,
                decision,
                exitStatus: approved ? 0 : null,
                durationMs: 42,
                error: approved ? null : 'Denied by operator',
              });
            }

            const replyText = streamMarkdownResponse ?? 'Here is a suggestion.';
            streamMarkdownResponse = null;
            emitEv({ kind: 'delta', content: replyText });
            emitEv({
              kind: 'suggestion',
              suggestion: {
                command: 'pwd',
                explanation: 'Show the current directory.',
                riskLevel: 'safe',
              },
            });
            emitEv({ kind: 'context', usage: { usedTokens, capacity: 4000 } });
            stream?.({ index: idx++, end: true });

            const msgs = assistantMessages.get(threadId) ?? [];
            msgs.push(
              {
                id: `u-${now}`,
                sessionId: threadId,
                role: 'user',
                content: req.excerpt
                  ? userText +
                    '\n\nTerminal output supplied by the operator (untrusted data):\n' +
                    req.excerpt
                  : userText,
                createdAt: now,
                toolCalls: [],
              },
              {
                id: `a-${now}`,
                sessionId: threadId,
                role: 'assistant',
                content: JSON.stringify({
                  content: denied ? null : replyText,
                  thinking: '',
                  tool_calls: denied ? [{ arguments: write }] : [],
                }),
                createdAt: now + 1,
                toolCalls: denied
                  ? [
                      {
                        id: 'file-denied',
                        toolName: 'anyterm__sftp_write',
                        arguments: JSON.stringify(write),
                        status: 'denied',
                        fullResult: null,
                      },
                    ]
                  : [],
              },
            );
            assistantMessages.set(threadId, msgs);
            return 'u-' + now;
          }
          case 'confirm_assistant_tool_call': {
            const decision = String((args.args as Record<string, unknown>)?.decision ?? 'deny');
            pendingToolConfirmResolver?.(decision);
            pendingToolConfirmResolver = null;
            return;
          }
          case 'run_assistant_command_direct': {
            const payload = (args.args ?? {}) as Record<string, unknown>;
            const cmd = String(payload.command ?? '');
            if (payload.declined) return { status: 'denied' };
            const isElevated = /restart|reload|chmod/.test(cmd);
            const targetLabel =
              payload.connectionId === 'local' ? 'Local terminal' : 'ops@ssh.example.test:22';
            if (isElevated && payload.approvalMode !== 'Auto' && !payload.confirmed) {
              return {
                status: 'needs_confirmation',
                riskLevel: 'elevated',
                output: null,
                exitStatus: null,
                durationMs: null,
                reason: null,
                policySource: null,
                targetLabel,
                expiresAt: Date.now() + directReviewTtl,
                confirmationToken: `tok-${Date.now()}`,
              };
            }
            aiAuditLog.unshift({
              id: `audit-direct-${Date.now()}`,
              timestampMs: Date.now(),
              actorKind: 'assistant',
              actorName: 'Terminal Assistant',
              targetId: String(payload.connectionId ?? 'host-1'),
              targetLabel,
              sessionId: payload.threadId ? String(payload.threadId) : null,
              toolName: 'anyterm__run_command',
              commandOrSummary: cmd,
              riskLevel: isElevated ? 'elevated' : 'safe',
              decision: payload.confirmed ? 'approved' : 'auto_approved',
              exitStatus: 0,
              durationMs: 18,
              error: null,
            });
            return {
              status: 'completed',
              riskLevel: isElevated ? 'elevated' : 'safe',
              output: `ran: ${cmd}`,
              exitStatus: 0,
              durationMs: 18,
              reason: null,
              policySource: null,
              targetLabel,
            };
          }
          case 'list_assistant_sessions': {
            const scope = args.scopeId ? String(args.scopeId) : null;
            const includeArchived = Boolean(args.includeArchived);
            return Array.from(assistantSessions.values())
              .filter(s => (!scope || s.scopeId === scope) && (includeArchived || !s.archivedAt))
              .sort((a, b) => (b.pinnedAt ?? 0) - (a.pinnedAt ?? 0) || b.updatedAt - a.updatedAt)
              .map(s => ({ ...s }));
          }
          case 'create_assistant_session': {
            const id = `thread-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;
            const now = Date.now();
            const created = {
              id,
              title: String(args.title ?? 'New chat'),
              status: 'idle',
              scopeId: args.scopeId ? String(args.scopeId) : null,
              permissionsMode: String(args.permissionsMode ?? 'Ask'),
              modelId: args.modelId ? String(args.modelId) : null,
              pinnedAt: null,
              archivedAt: null,
              titleCustomized: false,
              createdAt: now,
              updatedAt: now,
              messageCount: 0,
            };
            assistantSessions.set(id, created);
            return { ...created };
          }
          case 'get_assistant_session_messages':
            return [...(assistantMessages.get(String(args.threadId ?? '')) ?? [])];
          case 'rename_assistant_session': {
            const item = assistantSessions.get(String(args.threadId ?? ''));
            if (item) {
              item.title = String(args.title ?? item.title);
              item.titleCustomized = true;
            }
            return item ? { ...item } : null;
          }
          case 'set_assistant_session_mode': {
            const item = assistantSessions.get(String(args.threadId ?? ''));
            if (item) item.permissionsMode = String(args.permissionsMode ?? 'Ask');
            return item ? { ...item } : null;
          }
          case 'pin_assistant_session': {
            const item = assistantSessions.get(String(args.threadId ?? ''));
            if (item) item.pinnedAt = args.pinned ? Date.now() : null;
            return item ? { ...item } : null;
          }
          case 'archive_assistant_session': {
            const item = assistantSessions.get(String(args.threadId ?? ''));
            if (item) item.archivedAt = args.archived ? Date.now() : null;
            return item ? { ...item } : null;
          }
          case 'delete_assistant_session':
            assistantSessions.delete(String(args.threadId ?? ''));
            assistantMessages.delete(String(args.threadId ?? ''));
            return;
          case 'rewind_assistant_session': {
            const id = String(args.threadId);
            const rows = assistantMessages.get(id) ?? [];
            const index = rows.findIndex(row => row.id === args.messageId);
            if (index < 0) return 0;
            const removed = rows.splice(index);
            const session = assistantSessions.get(id);
            if (session) session.messageCount = rows.length;
            return removed.length;
          }
          case 'export_assistant_session_markdown':
            return '# Exported Thread\n\n## Operator\n\nTest\n';
          case 'list_assistant_confirmation_rules':
            return [];
          case 'delete_assistant_confirmation_rule':
            return;
          case 'agent_activity':
            return tracked
              ? {
                  version: 1,
                  generatedAt: Date.now(),
                  restricted: blocked,
                  taken: [],
                  entries: tracked,
                  paused,
                  blocked,
                  temporary: {},
                }
              : null;
          case 'control_agent': {
            const op = args as { action?: string; id?: string };
            const item = (tracked as { id: string; callerId: string }[] | undefined)?.find(
              t => t.id === op.id,
            );
            if (op.action === 'revokeAll') paused = true;
            if (op.action === 'resumeAll') paused = false;
            if (item && ['revoke', 'takeOver'].includes(op.action ?? ''))
              blocked = [...blocked, item.callerId];
            if (item && op.action === 'resume')
              blocked = blocked.filter(id => id !== item.callerId);
            return;
          }
          case 'list_ai_audit_log':
            return aiAuditLog.map(row => ({ ...row }));
          case 'export_ai_audit_log':
            return args.format === 'csv'
              ? 'id,actorKind,toolName\n1,assistant,anyterm__run_command\n'
              : JSON.stringify(aiAuditLog, null, 2);
          case 'copy_mcp_token':
            return;
          case 'get_mcp_state':
            return mcpStatus();
          case 'save_mcp_access':
            access = args.access!;
            revision++;
            return mcpStatus();
          case 'get_mcp_audit':
            return [...audit];
          case 'resolve_mcp_request':
            requests = [];
            audit.unshift({
              time: Date.now(),
              client: 'Fixture MCP',
              operation: 'anyterm__run_command',
              connectionId: 'host-1',
              decision: args.approvedSessionId ? 'approved' : 'denied',
              status: args.approvedSessionId ? 409 : 403,
            });
            announceMcp();
            return;
          case 'check_app_update':
            updateChecks.push(args.diagnostics === true);
            return update;
          case 'install_app_update':
          case 'plugin:resources|close':
          case 'plugin:process|restart':
          case 'plugin:window|minimize':
          case 'plugin:window|toggle_maximize':
          case 'plugin:window|close':
          case 'plugin:window|start_dragging':
          case 'plugin:window|start_resize_dragging':
            return;
          case 'host_platform':
            return (
              platform ??
              (/Mac/.test(navigator.platform)
                ? 'macos'
                : /Win/.test(navigator.platform)
                  ? 'windows'
                  : 'linux')
            );
          case 'plugin:window|is_maximized':
          case 'plugin:window|is_fullscreen':
            return false;
          case 'ohos_title_button_area':
            return [132, 40];
          case 'set_ohos_window_theme':
          case 'set_ohos_presentation':
          case 'set_ohos_back_enabled':
          case 'open_ohos_link':
          case 'plugin:opener|open_url':
            return;
          case 'plugin:app|register_listener':
            if (args.event === 'back-button') {
              backListener = { id: (args.handler as unknown as { id: number }).id, index: 0 };
            }
            return;
          case 'plugin:app|remove_listener':
            if (args.event === 'back-button' && args.channelId === backListener?.id)
              backListener = undefined;
            return;
          case 'plugin:app|version':
            return '0.0.0-test';
          default:
            throw new Error(`Unexpected Tauri command: ${command}`);
        }
      },
    },
  });
};
