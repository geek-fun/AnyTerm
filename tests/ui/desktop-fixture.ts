type Fixture = {
  calls: string[];
  updateChecks: boolean[];
  setUpdate: (_update: { rid: number; version: string; notes: string } | null) => void;
  arguments: [string, unknown][];
  defer: (_command: string) => void;
  settle: (_command: string, _failure?: string) => void;
  requestCommand: () => void;
  lockVault: () => void;
  setLocalShells: (_shells: { id: string; name: string; wsl?: boolean }[]) => void;
  setClipboard: (_text: string) => void;
  localExit: (_pane: number) => void;
  terminalOutput: (_text: string, _pane?: number) => void;
  terminalRecordingError: (_pane: number) => void;
};

declare global {
  interface Window {
    anytermFixture: Fixture;
  }
}

export const installDesktopFixture = ({
  failInitialHostLoad = false,
  assistant = false,
  assistantConfig = undefined as
    | {
        kind: 'openai' | 'anthropic' | 'deepseek' | 'ollama';
        model: string;
        hasKey?: boolean;
        legacyKeychainCleanupPending?: boolean;
      }
    | undefined,
  hardenedVault = false,
  ultimate = true,
  sshAuthentication = undefined as 'keyboardInteractive' | 'passphrase' | undefined,
  jumpHost = false,
  routeAllowed = true,
  largeHostLibrary = false,
  echoTerminalInput = false,
  localCursorReport = false,
  monitoringHosts = 0,
  platform = undefined as 'macos' | 'windows' | 'linux' | undefined,
}) => {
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
  const terminalHistory: { id: number; hostName: string; command: string }[] = JSON.parse(
    sessionStorage.getItem('fixture-history') ?? '[]',
  );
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
  let clipboard = '';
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
        sshAuthentication === 'passphrase'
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
  const providerEndpoints = {
    openai: 'https://api.openai.com',
    anthropic: 'https://api.anthropic.com',
    deepseek: 'https://api.deepseek.com',
    ollama: 'http://127.0.0.1:11434',
  } as const;
  let savedProvider: {
    kind: keyof typeof providerEndpoints;
    model: string;
    endpoint: string;
    hasKey: boolean;
    legacyKeychainCleanupPending: boolean;
  } | null = assistantConfig
    ? {
        kind: assistantConfig.kind,
        model: assistantConfig.model,
        endpoint: providerEndpoints[assistantConfig.kind],
        hasKey: assistantConfig.hasKey ?? assistantConfig.kind !== 'ollama',
        legacyKeychainCleanupPending: assistantConfig.legacyKeychainCleanupPending ?? false,
      }
    : assistant
      ? {
          kind: 'ollama',
          model: 'fixture',
          endpoint: providerEndpoints.ollama,
          hasKey: false,
          legacyKeychainCleanupPending: false,
        }
      : null;
  let commandRules: string[] = [];
  let vault = {
    mode: hardenedVault ? 'hardened' : 'standard',
    locked: hardenedVault,
    keychainCleanupPending: false,
  };
  const announceVault = () => {
    listeners
      .get('credential-vault-status')
      ?.forEach(id => callbacks.get(id)?.({ payload: vault }));
  };
  let access = { enabled: false, hosts: {} };
  let revision = 0;
  let requests: unknown[] = [];
  const audit: unknown[] = [];
  const announceMcp = () => {
    revision++;
    listeners.get('mcp-state-changed')?.forEach(id => callbacks.get(id)?.({ payload: null }));
  };
  const mcpStatus = () => ({
    revision,
    access,
    port: access.enabled ? 9122 : null,
    shared: [],
    requests,
  });

  window.anytermFixture = {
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
    terminalRecordingError: pane => {
      const payload = Array.from(terminalChannels.keys())[pane];
      if (!payload) return;
      listeners.get('terminal-recording-error')?.forEach(id => callbacks.get(id)?.({ payload }));
    },
    lockVault: () => {
      vault = { ...vault, locked: true };
      announceVault();
    },
    requestCommand: () => {
      requests = [
        {
          id: 'approval-1',
          name: 'anyterm__run_command',
          client: 'Fixture MCP',
          connectionId: 'host-1',
          hostLabel: 'ssh.example.test:22',
          sessionId: 'fixture-terminal',
          command: 'pwd',
        },
      ];
      announceMcp();
    },
  };

  Object.assign(window, {
    isTauri: true,
    __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
    __TAURI_INTERNALS__: {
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
          kind?: keyof typeof providerEndpoints;
          model?: string;
          apiKey?: string;
          patterns?: string[];
          diagnostics?: boolean;
          handler?: number;
          event?: string;
          approvedSessionId?: string | null;
          access?: typeof access;
          onEvent?: { id: number };
          onAuth?: { id: number };
          onRoute?: { id: number };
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
        if (pending && command !== 'local_open') await pending;

        switch (command) {
          case 'use_webview_clipboard_shortcuts':
            return;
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
            return {
              version: 1,
              hosts: [
                {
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
              ],
            };
          case 'import_hosts':
            for (const host of args.archive?.hosts ?? [])
              hosts.set(host.id, { ...host, secretId: null });
            return Array.from(hosts.values());
          case 'export_hosts':
            return hosts.size;
          case 'save_host':
            if (args.host) hosts.set(args.host.id, args.host);
            return;
          case 'remove_host':
            if (args.id) hosts.delete(args.id);
            return;
          case 'list_keychains':
            return Array.from(keychains.values());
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
          case 'vault_retry_keychain_cleanup':
            vault = { ...vault, keychainCleanupPending: false };
            if (savedProvider) {
              savedProvider = { ...savedProvider, legacyKeychainCleanupPending: false };
            }
            return vault;
          case 'vault_change_mode':
            if (args.mode) {
              vault = { ...vault, mode: args.mode, locked: false };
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
            vault = { ...vault, locked: false };
            announceVault();
            return vault;
          case 'ssh_route_allowed':
            return routeAllowed;
          case 'ssh_host_fingerprint':
            return fingerprint;
          case 'unpin_ssh_host':
            fingerprint = null;
            return;
          case 'list_ssh_config_hosts':
            return [
              {
                host: 'fixture-ssh',
                hostName: 'fixture.example.test',
                port: 2202,
                user: 'tester',
                identityFile: '/test/key',
              },
            ];
          case 'ssh_test_connection':
            if (sshAuthentication && args.onAuth) {
              await requestAuthentication(args.onAuth.id, 'example@ssh.example.test:22');
            }
            return;
          case 'ssh_auth_answer': {
            const receive = sshAnswers.get(args.id!);
            if (!receive) throw new Error('SSH_AUTH_EXPIRED');
            sshAnswers.delete(args.id!);
            receive(args.answer ?? null);
            return;
          }
          case 'ssh_pick_key_file':
            return '/fixtures/id_ed25519';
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
              if (!routeAllowed) throw new Error('ACCOUNT_ULTIMATE_REQUIRED');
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
              if (next && forwardingRules.get(rule)?.rule.autoStart && routeAllowed)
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
          case 'list_terminal_history':
            return [...terminalHistory];
          case 'remember_terminal_command':
            terminalHistory.unshift({
              id: terminalHistory.length + 1,
              hostName: 'Example host',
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
            const host = hosts.get(args.args?.connectionId ?? '') as
              { routeHops?: string[]; useSystemProxy?: boolean } | undefined;
            if (args.onRoute) {
              const skipped = !routeAllowed && !!(host?.routeHops?.length || host?.useSystemProxy);
              callbacks.get(args.onRoute.id)?.({ index: 0, message: skipped });
            }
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
                routeAllowed &&
                rule.autoStart &&
                args.args?.connectionId === connectionId &&
                !runningForwards.has(rule.id)
              ) {
                runningForwards.set(rule.id, args.args.sessionId);
              }
            }
            return 'example';
          }
          case 'get_assistant_provider':
            return savedProvider;
          case 'save_assistant_provider': {
            const kind = args.kind ?? 'openai';
            const model = (args.model ?? '').trim();
            const key = (args.apiKey ?? '').trim();
            if (!model) throw new Error('ASSISTANT_PROVIDER_INVALID');
            const needsVault = kind !== 'ollama' || Boolean(savedProvider?.hasKey);
            if (needsVault && vault.locked) throw new Error('VAULT_LOCKED');
            const keep = savedProvider?.kind === kind && savedProvider.hasKey;
            if (kind !== 'ollama' && !key && !keep) throw new Error('ASSISTANT_KEY_REQUIRED');
            savedProvider = {
              kind,
              model,
              endpoint: providerEndpoints[kind],
              hasKey: kind !== 'ollama',
              legacyKeychainCleanupPending: savedProvider?.legacyKeychainCleanupPending ?? false,
            };
            return savedProvider;
          }
          case 'clear_assistant_provider':
            if (savedProvider?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            savedProvider = null;
            return;
          case 'get_assistant_command_rules':
            return commandRules;
          case 'save_assistant_command_rules':
            commandRules = args.patterns ?? [];
            return commandRules;
          case 'get_anyterm_account':
            return {
              signedIn: hasUltimate,
              signingIn,
              ultimate: hasUltimate,
              expiresAt: null,
              error: null,
            };
          case 'start_anyterm_sign_in':
            signingIn = true;
            return;
          case 'sign_out_anyterm':
            hasUltimate = false;
            signingIn = false;
            return;
          case 'assistant_terminal_excerpt':
            return 'API_TOKEN=[redacted]\nexample error';
          case 'get_agent_context_usage':
            return { usedTokens, capacity: 4000 };
          case 'compact_agent_session':
            if (savedProvider?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            usedTokens = 45;
            return { usedTokens, capacity: 4000 };
          case 'run_agent_loop': {
            if (savedProvider?.hasKey && vault.locked) throw new Error('VAULT_LOCKED');
            const stream = callbacks.get(args.onEvent!.id);
            usedTokens = 120;
            stream?.({ index: 0, message: { kind: 'delta', content: 'Here is a suggestion.' } });
            stream?.({
              index: 1,
              message: {
                kind: 'suggestion',
                suggestion: { command: 'pwd', explanation: 'Show the current directory.' },
              },
            });
            stream?.({
              index: 2,
              message: { kind: 'context', usage: { usedTokens, capacity: 4000 } },
            });
            stream?.({ index: 3, end: true });
            return;
          }
          case 'get_mcp_state':
            return mcpStatus();
          case 'save_mcp_access':
            access = args.access!;
            revision++;
            return mcpStatus();
          case 'get_mcp_audit':
            return audit;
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
          case 'plugin:app|version':
            return '0.0.0-test';
          default:
            throw new Error(`Unexpected Tauri command: ${command}`);
        }
      },
    },
  });
};
